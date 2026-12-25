//! Device plugin interface and registry.

use serde::{Deserialize, Serialize};

use crate::discovery::DiscoveredDevice;
use crate::error::Result;
use crate::hidpp::features::{FeatureMap, HidppDiagnostic};
use crate::profiles::AppConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceStatus {
    pub connected: bool,
    pub battery_percent: Option<u8>,
    pub charging: bool,
    pub detail: String,
}

impl Default for DeviceStatus {
    fn default() -> Self {
        Self {
            connected: false,
            battery_percent: None,
            charging: false,
            detail: "disconnected".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingField {
    pub key: String,
    pub label: String,
    pub kind: String,
}

pub trait DevicePlugin: Send {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn matches(&self, device: &DiscoveredDevice) -> bool;
    fn attach(&mut self, device: &DiscoveredDevice, config: &AppConfig) -> Result<()>;
    fn detach(&mut self);
    fn is_attached(&self) -> bool;
    fn status(&self) -> DeviceStatus;
    fn refresh(&mut self) -> Result<DeviceStatus>;
    fn settings_schema(&self) -> Vec<SettingField>;
    fn apply_config(&mut self, config: &AppConfig) -> Result<()>;
    fn start_worker(&mut self) -> Result<()>;
    fn stop_worker(&mut self);
    fn feature_map(&self) -> Option<&FeatureMap> {
        None
    }
    fn inspector_read(
        &mut self,
        _feature_id: u16,
        _function_id: u8,
        _params: &[u8],
    ) -> Result<HidppDiagnostic> {
        Err(crate::error::AccessoryError::Plugin(
            "feature inspector is only available on HID++ devices".into(),
        ))
    }
}

pub struct PluginRegistry {
    plugins: Vec<Box<dyn DevicePlugin>>,
}

impl PluginRegistry {
    pub fn new() -> Self {
        Self {
            plugins: Vec::new(),
        }
    }

    pub fn register(&mut self, plugin: Box<dyn DevicePlugin>) {
        self.plugins.push(plugin);
    }

    pub fn ids(&self) -> Vec<&'static str> {
        self.plugins.iter().map(|p| p.id()).collect()
    }

    pub fn plugins(&self) -> &[Box<dyn DevicePlugin>] {
        &self.plugins
    }

    pub fn plugins_mut(&mut self) -> &mut [Box<dyn DevicePlugin>] {
        &mut self.plugins
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Box<dyn DevicePlugin>> {
        self.plugins.iter_mut().find(|p| p.id() == id)
    }

    pub fn match_device(&self, device: &DiscoveredDevice) -> Option<&'static str> {
        self.plugins
            .iter()
            .find(|p| p.matches(device))
            .map(|p| p.id())
    }
}

impl Default for PluginRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discovery::{BusKind, DiscoveredDevice};
    use crate::plugins::{MxMaster4Plugin, ScufEnvisionPlugin};

    #[test]
    fn registry_matches_known_hardware() {
        let mut registry = PluginRegistry::new();
        registry.register(Box::new(MxMaster4Plugin::new()));
        registry.register(Box::new(ScufEnvisionPlugin::new()));
        assert_eq!(
            registry.ids(),
            vec!["logitech-mx-master-4", "scuf-envision-pro"]
        );

        let bolt = DiscoveredDevice {
            vid: 0x046d,
            pid: 0xc548,
            name: "Logitech USB Receiver".into(),
            bus: BusKind::Usb,
            hidraw_path: Some("/dev/hidraw3".into()),
            event_path: None,
            sysfs_path: "/sys/class/hidraw/hidraw3".into(),
        };
        assert_eq!(registry.match_device(&bolt), Some("logitech-mx-master-4"));

        let scuf = DiscoveredDevice {
            vid: 0x1b1c,
            pid: 0x3a08,
            name: "SCUF Envision Pro".into(),
            bus: BusKind::Usb,
            hidraw_path: None,
            event_path: Some("/dev/input/event12".into()),
            sysfs_path: "/sys/class/input/event12".into(),
        };
        assert_eq!(registry.match_device(&scuf), Some("scuf-envision-pro"));
    }
}
