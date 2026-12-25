//! Profile persistence under `~/.config/accessory-manager/`.

use std::fs;
use std::path::{Path, PathBuf};

use directories::BaseDirs;
use serde::{Deserialize, Serialize};

use crate::error::{AccessoryError, Result};
use crate::mapping::BridgeSettings;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MxMaster4Settings {
    pub haptic_enabled: bool,
    pub haptic_intensity: u8,
    pub haptic_waveform: u8,
    pub haptic_on_connect: bool,
    pub haptic_on_dpi: bool,
    pub haptic_on_smartshift: bool,
    pub dpi: u16,
    pub smartshift_ratchet: bool,
    pub smartshift_threshold: u8,
    pub smartshift_torque: u8,
    pub hires_wheel: bool,
    pub invert_wheel: bool,
    pub invert_thumbwheel: bool,
    pub divert_thumbwheel: bool,
    pub button_remaps: Vec<ButtonRemap>,
}

impl Default for MxMaster4Settings {
    fn default() -> Self {
        Self {
            haptic_enabled: true,
            haptic_intensity: 80,
            haptic_waveform: 0x05,
            haptic_on_connect: true,
            haptic_on_dpi: true,
            haptic_on_smartshift: true,
            dpi: 1000,
            smartshift_ratchet: true,
            smartshift_threshold: 16,
            smartshift_torque: 50,
            hires_wheel: true,
            invert_wheel: false,
            invert_thumbwheel: false,
            divert_thumbwheel: false,
            button_remaps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ButtonRemap {
    pub cid: u16,
    pub target: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub autostart: bool,
    pub start_in_background: bool,
    pub close_to_tray: bool,
    pub mx_master_4: MxMaster4Settings,
    pub scuf: BridgeSettings,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            autostart: false,
            start_in_background: false,
            close_to_tray: true,
            mx_master_4: MxMaster4Settings::default(),
            scuf: BridgeSettings::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProfileStore {
    root: PathBuf,
}

impl ProfileStore {
    pub fn system() -> Result<Self> {
        let root = if let Ok(override_dir) = std::env::var("ACCESSORY_MANAGER_CONFIG") {
            PathBuf::from(override_dir)
        } else if let Some(dirs) = BaseDirs::new() {
            dirs.config_dir().join("accessory-manager")
        } else {
            PathBuf::from(".config/accessory-manager")
        };
        Self::at(root)
    }

    pub fn at(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(&root)?;
        fs::create_dir_all(root.join("profiles"))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_path(&self) -> PathBuf {
        self.root.join("config.toml")
    }

    pub fn load(&self) -> Result<AppConfig> {
        let path = self.config_path();
        if !path.exists() {
            return Ok(AppConfig::default());
        }
        let text = fs::read_to_string(&path)?;
        toml::from_str(&text).map_err(|e| AccessoryError::Profile(e.to_string()))
    }

    pub fn save(&self, config: &AppConfig) -> Result<()> {
        let text =
            toml::to_string_pretty(config).map_err(|e| AccessoryError::Profile(e.to_string()))?;
        fs::write(self.config_path(), text)?;
        Ok(())
    }

    pub fn save_named_profile(&self, name: &str, config: &AppConfig) -> Result<PathBuf> {
        let safe: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let path = self.root.join("profiles").join(format!("{safe}.toml"));
        let text =
            toml::to_string_pretty(config).map_err(|e| AccessoryError::Profile(e.to_string()))?;
        fs::write(&path, text)?;
        Ok(path)
    }

    pub fn load_named_profile(&self, name: &str) -> Result<AppConfig> {
        let path = self.root.join("profiles").join(format!("{name}.toml"));
        let text = fs::read_to_string(&path)?;
        toml::from_str(&text).map_err(|e| AccessoryError::Profile(e.to_string()))
    }

    pub fn list_profiles(&self) -> Result<Vec<String>> {
        let dir = self.root.join("profiles");
        let mut names = Vec::new();
        if dir.exists() {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("toml") {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        names.push(stem.to_string());
                    }
                }
            }
        }
        names.sort();
        Ok(names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_config_and_named_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProfileStore::at(tmp.path()).unwrap();
        let mut cfg = AppConfig::default();
        cfg.mx_master_4.dpi = 1600;
        cfg.scuf.swap_ab = true;
        cfg.scuf.deadzone = 0.12;
        store.save(&cfg).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.mx_master_4.dpi, 1600);
        assert!(loaded.scuf.swap_ab);
        assert!((loaded.scuf.deadzone - 0.12).abs() < f32::EPSILON);

        store.save_named_profile("gaming", &cfg).unwrap();
        let names = store.list_profiles().unwrap();
        assert_eq!(names, vec!["gaming".to_string()]);
        let restored = store.load_named_profile("gaming").unwrap();
        assert_eq!(restored.mx_master_4.dpi, 1600);
    }
}
