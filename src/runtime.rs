//! Hotplug supervisor that attaches plugins and keeps live status fresh.

use std::time::{Duration, Instant};

use crate::discovery::{scan_devices, DiscoveredDevice};
use crate::error::Result;
use crate::permissions::{check_permissions, PermissionReport};
use crate::plugin::{DevicePlugin, DeviceStatus};
use crate::plugins::{MxMaster4Plugin, ScufEnvisionPlugin};
use crate::profiles::{AppConfig, ProfileStore};

pub struct Runtime {
    pub store: ProfileStore,
    pub config: AppConfig,
    pub devices: Vec<DiscoveredDevice>,
    pub mx: MxMaster4Plugin,
    pub scuf: ScufEnvisionPlugin,
    pub permissions: PermissionReport,
    last_scan: Instant,
}

impl Runtime {
    pub fn new() -> Result<Self> {
        let store = ProfileStore::system()?;
        let config = store.load().unwrap_or_default();
        Ok(Self {
            store,
            config,
            devices: Vec::new(),
            mx: MxMaster4Plugin::new(),
            scuf: ScufEnvisionPlugin::new(),
            permissions: check_permissions(),
            last_scan: Instant::now() - Duration::from_secs(10),
        })
    }

    pub fn tick(&mut self) {
        if self.last_scan.elapsed() < Duration::from_millis(900) {
            return;
        }
        self.last_scan = Instant::now();
        self.permissions = check_permissions();
        if let Ok(devices) = scan_devices() {
            self.devices = devices;
        }
        self.reconcile();
        let _ = self.mx.refresh();
        let _ = self.scuf.refresh();
    }

    fn reconcile(&mut self) {
        let mx_dev = self.devices.iter().find(|d| self.mx.matches(d)).cloned();
        match (self.mx.is_attached(), mx_dev) {
            (false, Some(dev)) => {
                if let Err(err) = self.mx.attach(&dev, &self.config) {
                    log::debug!("MX Master 4 attach: {err}");
                }
            }
            (true, None) => self.mx.detach(),
            (true, Some(dev)) => {
                if let Some(path) = &dev.hidraw_path {
                    if !path.exists() {
                        self.mx.detach();
                    }
                }
            }
            _ => {}
        }

        let scuf_dev = pick_scuf_node(&self.devices, &self.scuf);
        match (self.scuf.is_attached(), scuf_dev) {
            (false, Some(dev)) => {
                if let Err(err) = self.scuf.attach(&dev, &self.config) {
                    log::warn!("SCUF attach: {err}");
                }
            }
            (true, None) => {
                if self.config.scuf.auto_reconnect {
                    self.scuf.detach();
                }
            }
            _ => {}
        }
    }

    pub fn save_config(&mut self) -> Result<()> {
        self.store.save(&self.config)?;
        crate::autostart::set_autostart(self.config.autostart, self.config.start_in_background)?;
        self.mx.apply_config(&self.config)?;
        self.scuf.apply_config(&self.config)?;
        Ok(())
    }

    pub fn mx_status(&self) -> DeviceStatus {
        self.mx.status()
    }

    pub fn scuf_status(&self) -> DeviceStatus {
        self.scuf.status()
    }
}

fn pick_scuf_node(
    devices: &[DiscoveredDevice],
    plugin: &ScufEnvisionPlugin,
) -> Option<DiscoveredDevice> {
    let mut candidates: Vec<_> = devices
        .iter()
        .filter(|d| plugin.matches(d))
        .cloned()
        .collect();
    candidates.sort_by_key(|d| {
        let n = d.name.to_lowercase();
        if n.contains("keyboard") || n.contains("mouse") || n.contains("consumer") {
            2
        } else if n.contains("joystick") || n.contains("gamepad") || n.contains("controller") {
            0
        } else {
            1
        }
    });
    candidates.into_iter().find(|d| {
        let n = d.name.to_lowercase();
        !(n.contains("keyboard") || n.contains("consumer control"))
    })
}
