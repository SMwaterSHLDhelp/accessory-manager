use std::fs;
use std::path::PathBuf;

use directories::BaseDirs;

use crate::error::Result;

pub fn autostart_path() -> Option<PathBuf> {
    BaseDirs::new().map(|d| d.config_dir().join("autostart/accessory-manager.desktop"))
}

pub fn set_autostart(enabled: bool, background: bool) -> Result<()> {
    let Some(path) = autostart_path() else {
        return Ok(());
    };
    if enabled {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.to_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "accessory-manager".into());
        let exec = if background {
            format!("{exe} --background")
        } else {
            exe
        };
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName=Accessory Manager\nComment=Manage unsupported Linux accessories\nExec={exec}\nIcon=accessory-manager\nTerminal=false\nCategories=Utility;Settings;HardwareSettings;\nX-GNOME-Autostart-enabled=true\n"
        );
        fs::write(path, desktop)?;
    } else if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn is_autostart_enabled() -> bool {
    autostart_path().map(|p| p.exists()).unwrap_or(false)
}
