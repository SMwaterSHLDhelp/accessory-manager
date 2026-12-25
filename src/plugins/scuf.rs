//! SCUF Envision Pro userspace Xbox 360 bridge.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use parking_lot::Mutex;

use crate::discovery::{is_scuf_envision, scuf_ids, DiscoveredDevice};
use crate::error::{AccessoryError, Result};
use crate::linux_input::{EvdevDevice, UinputXboxPad};
use crate::mapping::{map_event, sdl_ignore_devices, BridgeSettings, EV_SYN};
use crate::plugin::{DevicePlugin, DeviceStatus, SettingField};
use crate::profiles::{AppConfig, ProfileStore};

pub struct ScufEnvisionPlugin {
    attached: bool,
    event_path: Option<PathBuf>,
    vid: u16,
    pid: u16,
    name: String,
    settings: BridgeSettings,
    status: DeviceStatus,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    live: Arc<Mutex<DeviceStatus>>,
}

impl ScufEnvisionPlugin {
    pub fn new() -> Self {
        Self {
            attached: false,
            event_path: None,
            vid: 0,
            pid: 0,
            name: "SCUF Envision Pro".into(),
            settings: BridgeSettings::default(),
            status: DeviceStatus::default(),
            stop: Arc::new(AtomicBool::new(false)),
            worker: None,
            live: Arc::new(Mutex::new(DeviceStatus::default())),
        }
    }

    pub fn settings(&self) -> &BridgeSettings {
        &self.settings
    }

    fn apply_sdl_ignore(&self, store: Option<&ProfileStore>) -> Result<()> {
        let value = if self.settings.sdl_ignore {
            sdl_ignore_devices(&scuf_ids())
        } else {
            String::new()
        };
        if let Some(store) = store {
            let env_path = store.root().join("sdl-gamecontroller-ignore.env");
            if value.is_empty() {
                let _ = std::fs::remove_file(&env_path);
            } else {
                std::fs::write(
                    &env_path,
                    format!("SDL_GAMECONTROLLER_IGNORE_DEVICES={value}\n"),
                )?;
            }
        }
        if let Some(home) = directories::BaseDirs::new() {
            let envd = home.config_dir().join("environment.d");
            let _ = std::fs::create_dir_all(&envd);
            let path = envd.join("99-accessory-manager.conf");
            if value.is_empty() {
                let _ = std::fs::remove_file(&path);
            } else {
                std::fs::write(path, format!("SDL_GAMECONTROLLER_IGNORE_DEVICES={value}\n"))?;
            }
        }
        if !value.is_empty() {
            std::env::set_var("SDL_GAMECONTROLLER_IGNORE_DEVICES", &value);
        }
        Ok(())
    }
}

impl DevicePlugin for ScufEnvisionPlugin {
    fn id(&self) -> &'static str {
        "scuf-envision-pro"
    }

    fn display_name(&self) -> &'static str {
        "SCUF Envision Pro Wireless"
    }

    fn matches(&self, device: &DiscoveredDevice) -> bool {
        is_scuf_envision(device) && device.event_path.is_some() && looks_like_joystick(device)
    }

    fn attach(&mut self, device: &DiscoveredDevice, config: &AppConfig) -> Result<()> {
        self.detach();
        self.event_path = device.event_path.clone();
        self.vid = device.vid;
        self.pid = device.pid;
        self.name = device.name.clone();
        self.settings = config.scuf.clone();
        self.attached = true;
        self.status = DeviceStatus {
            connected: true,
            battery_percent: None,
            charging: false,
            detail: format!("{} ({:04x}:{:04x})", self.name, self.vid, self.pid),
        };
        *self.live.lock() = self.status.clone();
        if self.settings.enabled {
            self.start_worker()?;
        }
        let _ = self.apply_sdl_ignore(ProfileStore::system().ok().as_ref());
        Ok(())
    }

    fn detach(&mut self) {
        self.stop_worker();
        self.attached = false;
        self.event_path = None;
        self.status = DeviceStatus::default();
        *self.live.lock() = self.status.clone();
    }

    fn is_attached(&self) -> bool {
        self.attached
    }

    fn status(&self) -> DeviceStatus {
        self.live.lock().clone()
    }

    fn refresh(&mut self) -> Result<DeviceStatus> {
        if let Some(path) = &self.event_path {
            if !path.exists() {
                self.status.connected = false;
                self.status.detail = "controller disconnected".into();
            } else {
                self.status.connected = true;
            }
        }
        *self.live.lock() = self.status.clone();
        Ok(self.status.clone())
    }

    fn settings_schema(&self) -> Vec<SettingField> {
        vec![
            field("enabled", "Enable Xbox 360 bridge", "toggle"),
            field("swap_ab", "Swap A/B", "toggle"),
            field("deadzone", "Stick deadzone", "slider"),
            field("auto_reconnect", "Hotplug auto-reconnect", "toggle"),
            field("sdl_ignore", "SDL_GAMECONTROLLER_IGNORE_DEVICES", "toggle"),
        ]
    }

    fn apply_config(&mut self, config: &AppConfig) -> Result<()> {
        let was_enabled = self.settings.enabled;
        self.settings = config.scuf.clone();
        let _ = self.apply_sdl_ignore(ProfileStore::system().ok().as_ref());
        if self.attached {
            if self.settings.enabled && !was_enabled {
                self.start_worker()?;
            } else if !self.settings.enabled && was_enabled {
                self.stop_worker();
            } else if self.settings.enabled {
                // Restart so deadzone / swap take effect immediately.
                self.stop_worker();
                self.start_worker()?;
            }
        }
        Ok(())
    }

    fn start_worker(&mut self) -> Result<()> {
        if self.worker.is_some() {
            return Ok(());
        }
        let path = self
            .event_path
            .clone()
            .ok_or_else(|| AccessoryError::NotFound("SCUF event node missing".into()))?;
        self.stop.store(false, Ordering::SeqCst);
        let stop = self.stop.clone();
        let settings = self.settings.clone();
        let live = self.live.clone();
        let auto = settings.auto_reconnect;
        self.worker = Some(
            thread::Builder::new()
                .name("scuf-bridge".into())
                .spawn(move || loop {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    match run_bridge(&path, &settings, &stop, &live) {
                        Ok(()) => break,
                        Err(err) => {
                            live.lock().detail = format!("bridge error: {err}");
                            live.lock().connected = false;
                            if !auto || stop.load(Ordering::SeqCst) {
                                break;
                            }
                            thread::sleep(Duration::from_millis(750));
                        }
                    }
                })?,
        );
        Ok(())
    }

    fn stop_worker(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn looks_like_joystick(device: &DiscoveredDevice) -> bool {
    let n = device.name.to_lowercase();
    n.contains("scuf")
        || n.contains("envision")
        || n.contains("controller")
        || n.contains("gamepad")
        || n.contains("joystick")
        || n.contains("xbox")
        || device.event_path.is_some()
}

fn run_bridge(
    path: &PathBuf,
    settings: &BridgeSettings,
    stop: &AtomicBool,
    live: &Mutex<DeviceStatus>,
) -> Result<()> {
    let mut evdev = EvdevDevice::open(path)?;
    evdev.grab()?;
    let mut pad = UinputXboxPad::create()?;
    {
        let mut st = live.lock();
        st.connected = true;
        st.detail = format!("bridging {} → Xbox 360 pad", path.display());
    }
    while !stop.load(Ordering::SeqCst) {
        match evdev.read_event()? {
            Some(ev) => {
                if let Some(mapped) = map_event(ev.ev_type, ev.code, ev.value, settings) {
                    pad.emit(mapped.ev_type, mapped.code, mapped.value)?;
                    if mapped.ev_type == EV_SYN {
                        // already forwarded SYN
                    }
                } else if ev.ev_type == EV_SYN {
                    pad.syn()?;
                }
            }
            None => thread::sleep(Duration::from_millis(2)),
        }
        if !path.exists() {
            return Err(AccessoryError::NotFound("controller unplugged".into()));
        }
    }
    Ok(())
}

fn field(key: &str, label: &str, kind: &str) -> SettingField {
    SettingField {
        key: key.into(),
        label: label.into(),
        kind: kind.into(),
    }
}
