//! Logitech MX Master 4 HID++ 2.0 plugin.

use std::path::PathBuf;

use crate::discovery::{
    is_logitech_hidpp_candidate, DiscoveredDevice, BOLT_PID, MX_MASTER_4_BT_PID,
};
use crate::error::{AccessoryError, Result};
use crate::hidpp::features::{
    control_name, diagnostic_read, discover_features, haptic_feature_id, list_controls,
    play_haptic, read_battery, read_device_name, read_dpi, read_haptic, read_hires_wheel,
    read_smartshift, read_thumbwheel, remap_control, set_dpi, set_haptic, set_hires_wheel,
    set_smartshift, set_thumbwheel, ControlInfo, DpiState, FeatureMap, HapticState,
    HiResWheelState, HidppDiagnostic, SmartShiftState, ThumbWheelState,
};
use crate::hidpp::transport::{HidppTransport, HidrawTransport};
use crate::plugin::{DevicePlugin, DeviceStatus, SettingField};
use crate::profiles::{AppConfig, MxMaster4Settings};

pub struct MxMaster4Plugin {
    attached: bool,
    hidraw: Option<PathBuf>,
    device_index: u8,
    transport: Option<HidrawTransport>,
    features: FeatureMap,
    battery: crate::hidpp::features::BatteryInfo,
    haptic: HapticState,
    smartshift: SmartShiftState,
    wheel: HiResWheelState,
    thumb: ThumbWheelState,
    dpi: DpiState,
    controls: Vec<ControlInfo>,
    device_name: String,
    settings: MxMaster4Settings,
    status: DeviceStatus,
    inspector_log: Vec<HidppDiagnostic>,
}

impl MxMaster4Plugin {
    pub fn new() -> Self {
        Self {
            attached: false,
            hidraw: None,
            device_index: 0xFF,
            transport: None,
            features: FeatureMap::default(),
            battery: Default::default(),
            haptic: Default::default(),
            smartshift: Default::default(),
            wheel: Default::default(),
            thumb: Default::default(),
            dpi: Default::default(),
            controls: Vec::new(),
            device_name: String::new(),
            settings: MxMaster4Settings::default(),
            status: DeviceStatus::default(),
            inspector_log: Vec::new(),
        }
    }

    pub fn features(&self) -> &FeatureMap {
        &self.features
    }
    pub fn haptic(&self) -> &HapticState {
        &self.haptic
    }
    pub fn smartshift(&self) -> &SmartShiftState {
        &self.smartshift
    }
    pub fn wheel(&self) -> &HiResWheelState {
        &self.wheel
    }
    pub fn thumb(&self) -> &ThumbWheelState {
        &self.thumb
    }
    pub fn dpi(&self) -> &DpiState {
        &self.dpi
    }
    pub fn controls(&self) -> &[ControlInfo] {
        &self.controls
    }
    pub fn inspector_log(&self) -> &[HidppDiagnostic] {
        &self.inspector_log
    }
    pub fn device_index(&self) -> u8 {
        self.device_index
    }

    fn transport_mut(&mut self) -> Result<&mut HidrawTransport> {
        self.transport
            .as_mut()
            .ok_or_else(|| AccessoryError::NotFound("MX Master 4 is not attached".into()))
    }

    fn probe_indices(pid: u16) -> Vec<u8> {
        if pid == BOLT_PID {
            (1u8..=6).collect()
        } else if pid == MX_MASTER_4_BT_PID {
            vec![0xFF, 0x00]
        } else {
            vec![0xFF, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06]
        }
    }

    fn identify(transport: &mut HidrawTransport, pid: u16) -> Result<(u8, FeatureMap, String)> {
        let mut last_err = AccessoryError::NotFound("no HID++ 2.0 MX Master 4 endpoint".into());
        for index in Self::probe_indices(pid) {
            match discover_features(transport, index) {
                Ok(map) if map.protocol_major >= 2 || !map.features.is_empty() => {
                    let name = read_device_name(transport, index, &map).unwrap_or_default();
                    let looks_mx4 = name.to_lowercase().contains("mx master 4")
                        || haptic_feature_id(&map).is_some()
                        || pid == MX_MASTER_4_BT_PID;
                    if looks_mx4 || pid == BOLT_PID && map.haptic_index().is_some() {
                        return Ok((index, map, name));
                    }
                    // Bolt slot might be another Logitech device; keep scanning.
                    if pid != BOLT_PID && map.protocol_major >= 2 {
                        return Ok((index, map, name));
                    }
                    last_err = AccessoryError::NotFound(format!(
                        "HID++ device at index {index} is not an MX Master 4 ({name})"
                    ));
                }
                Ok(_) => {}
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    fn refresh_state(&mut self) -> Result<()> {
        let index = self.device_index;
        let map = self.features.clone();
        let mut transport = self
            .transport
            .take()
            .ok_or_else(|| AccessoryError::NotFound("MX Master 4 is not attached".into()))?;
        let battery = read_battery(&mut transport, index, &map).unwrap_or_default();
        let haptic = read_haptic(&mut transport, index, &map).unwrap_or_default();
        let smartshift = read_smartshift(&mut transport, index, &map).unwrap_or_default();
        let wheel = read_hires_wheel(&mut transport, index, &map).unwrap_or_default();
        let thumb = read_thumbwheel(&mut transport, index, &map).unwrap_or_default();
        let dpi = read_dpi(&mut transport, index, &map).unwrap_or_default();
        let controls = list_controls(&mut transport, index, &map).unwrap_or_default();
        self.transport = Some(transport);
        self.battery = battery;
        self.haptic = haptic;
        self.smartshift = smartshift;
        self.wheel = wheel;
        self.thumb = thumb;
        self.dpi = dpi;
        self.controls = controls;
        self.status = DeviceStatus {
            connected: true,
            battery_percent: self.battery.percentage,
            charging: self.battery.charging,
            detail: format!(
                "{} · HID++ {}.{} · slot 0x{:02X}",
                if self.device_name.is_empty() {
                    "MX Master 4"
                } else {
                    &self.device_name
                },
                self.features.protocol_major,
                self.features.protocol_minor,
                self.device_index
            ),
        };
        Ok(())
    }

    pub fn test_haptic_pulse(&mut self) -> Result<()> {
        let waveform = self.settings.haptic_waveform;
        let index = self.device_index;
        let map = self.features.clone();
        play_haptic(self.transport_mut()?, index, &map, waveform)
    }

    pub fn apply_live_settings(&mut self) -> Result<()> {
        let index = self.device_index;
        let map = self.features.clone();
        let s = self.settings.clone();
        {
            let t = self.transport_mut()?;
            if haptic_feature_id(&map).is_some() {
                let _ = set_haptic(t, index, &map, s.haptic_enabled, s.haptic_intensity);
            }
            if map.index_of(0x2201).is_some() {
                let _ = set_dpi(t, index, &map, s.dpi);
            }
            if map.index_of(0x2111).is_some() || map.index_of(0x2110).is_some() {
                let _ = set_smartshift(
                    t,
                    index,
                    &map,
                    s.smartshift_ratchet,
                    s.smartshift_threshold,
                    Some(s.smartshift_torque),
                );
            }
            if map.index_of(0x2121).is_some() {
                let _ = set_hires_wheel(t, index, &map, s.hires_wheel, s.invert_wheel);
            }
            if map.index_of(0x2150).is_some() {
                let _ = set_thumbwheel(t, index, &map, s.divert_thumbwheel, s.invert_thumbwheel);
            }
            for remap in &s.button_remaps {
                let _ = remap_control(t, index, &map, remap.cid, remap.target);
            }
        }
        if s.haptic_enabled && s.haptic_on_connect {
            let _ = self.test_haptic_pulse();
        }
        self.refresh_state()
    }

    pub fn set_settings_local(&mut self, settings: MxMaster4Settings) {
        self.settings = settings;
    }

    pub fn control_label(cid: u16) -> &'static str {
        control_name(cid)
    }
}

impl DevicePlugin for MxMaster4Plugin {
    fn id(&self) -> &'static str {
        "logitech-mx-master-4"
    }

    fn display_name(&self) -> &'static str {
        "Logitech MX Master 4"
    }

    fn matches(&self, device: &DiscoveredDevice) -> bool {
        is_logitech_hidpp_candidate(device)
    }

    fn attach(&mut self, device: &DiscoveredDevice, config: &AppConfig) -> Result<()> {
        self.detach();
        let path = device
            .hidraw_path
            .clone()
            .ok_or_else(|| AccessoryError::NotFound("hidraw node missing".into()))?;
        let prefer_long = device.pid == MX_MASTER_4_BT_PID;
        let mut transport = HidrawTransport::open_with(&path, 0x0A, prefer_long)?;
        let (index, map, name) = Self::identify(&mut transport, device.pid)?;
        self.hidraw = Some(path);
        self.device_index = index;
        self.features = map;
        self.device_name = name;
        self.transport = Some(transport);
        self.settings = config.mx_master_4.clone();
        self.attached = true;
        self.apply_live_settings()?;
        Ok(())
    }

    fn detach(&mut self) {
        self.attached = false;
        self.transport = None;
        self.hidraw = None;
        self.features = FeatureMap::default();
        self.status = DeviceStatus::default();
        self.controls.clear();
        self.inspector_log.clear();
    }

    fn is_attached(&self) -> bool {
        self.attached
    }

    fn status(&self) -> DeviceStatus {
        self.status.clone()
    }

    fn refresh(&mut self) -> Result<DeviceStatus> {
        if self.attached {
            if let Some(path) = &self.hidraw {
                if !path.exists() {
                    self.status.connected = false;
                    self.status.detail = "mouse disconnected".into();
                    return Ok(self.status.clone());
                }
            }
            let _ = self.refresh_state();
        }
        Ok(self.status.clone())
    }

    fn settings_schema(&self) -> Vec<SettingField> {
        vec![
            field("haptic_enabled", "Haptic feedback", "toggle"),
            field("haptic_intensity", "Haptic intensity", "slider"),
            field("dpi", "Pointer DPI", "slider"),
            field("smartshift", "SmartShift", "group"),
            field("hires_wheel", "HiRes wheel", "toggle"),
            field("thumbwheel", "Thumb wheel", "group"),
            field("buttons", "Button remapping", "group"),
        ]
    }

    fn apply_config(&mut self, config: &AppConfig) -> Result<()> {
        self.settings = config.mx_master_4.clone();
        if self.attached {
            self.apply_live_settings()?;
        }
        Ok(())
    }

    fn start_worker(&mut self) -> Result<()> {
        Ok(())
    }

    fn stop_worker(&mut self) {}

    fn feature_map(&self) -> Option<&FeatureMap> {
        if self.attached {
            Some(&self.features)
        } else {
            None
        }
    }

    fn inspector_read(
        &mut self,
        feature_id: u16,
        function_id: u8,
        params: &[u8],
    ) -> Result<HidppDiagnostic> {
        let index = self.device_index;
        let map = self.features.clone();
        let diag = diagnostic_read(
            self.transport_mut()?,
            index,
            &map,
            feature_id,
            function_id,
            params,
        )?;
        self.inspector_log.push(diag.clone());
        if self.inspector_log.len() > 200 {
            self.inspector_log.remove(0);
        }
        Ok(diag)
    }
}

fn field(key: &str, label: &str, kind: &str) -> SettingField {
    SettingField {
        key: key.into(),
        label: label.into(),
        kind: kind.into(),
    }
}

// Silence unused import if HidppTransport methods are only used through HidrawTransport.
#[allow(dead_code)]
fn _transport_trait_obj(t: &mut dyn HidppTransport) {
    let _ = t.software_id();
}
