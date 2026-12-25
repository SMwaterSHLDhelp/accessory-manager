//! Linux hidraw / uinput permission checks and udev rule generation.

use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::discovery::{
    BOLT_PID, CORSAIR_VID, LOGI_VID, MX_MASTER_4_BT_PID, SCUF_V1, SCUF_VID, SCUF_WIRED_V2,
    SCUF_WIRELESS_V2,
};

pub const UDEV_RULES_FILENAME: &str = "99-accessory-manager.rules";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeAccess {
    pub path: PathBuf,
    pub exists: bool,
    pub readable: bool,
    pub writable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionReport {
    pub hidraw: Vec<NodeAccess>,
    pub uinput: NodeAccess,
    pub hidraw_ok: bool,
    pub uinput_ok: bool,
}

pub fn udev_rules() -> String {
    format!(
        r#"# Accessory Manager — allow the active desktop user to configure HID++ devices
# and create virtual Xbox 360 pads for unsupported controllers.
# Install:
#   sudo cp 99-accessory-manager.rules /etc/udev/rules.d/
#   sudo udevadm control --reload-rules && sudo udevadm trigger
#   sudo modprobe uinput

KERNEL=="uinput", MODE="0660", TAG+="uaccess", OPTIONS+="static_node=uinput"
KERNEL=="hidraw*", ATTRS{{idVendor}}=="{LOGI_VID:04x}", MODE="0660", TAG+="uaccess"
KERNEL=="hidraw*", ATTRS{{idVendor}}=="{CORSAIR_VID:04x}", MODE="0660", TAG+="uaccess"
KERNEL=="hidraw*", ATTRS{{idVendor}}=="{SCUF_VID:04x}", MODE="0660", TAG+="uaccess"

# Logi Bolt receiver and MX Master 4 (Bluetooth)
SUBSYSTEM=="hidraw", ATTRS{{idVendor}}=="{LOGI_VID:04x}", ATTRS{{idProduct}}=="{BOLT_PID:04x}", MODE="0660", TAG+="uaccess"
SUBSYSTEM=="hidraw", ATTRS{{idVendor}}=="{LOGI_VID:04x}", ATTRS{{idProduct}}=="{MX_MASTER_4_BT_PID:04x}", MODE="0660", TAG+="uaccess"

# SCUF Envision Pro receivers / wired
SUBSYSTEM=="input", ATTRS{{idVendor}}=="{CORSAIR_VID:04x}", ATTRS{{idProduct}}=="{SCUF_WIRELESS_V2:04x}", MODE="0660", TAG+="uaccess"
SUBSYSTEM=="input", ATTRS{{idVendor}}=="{CORSAIR_VID:04x}", ATTRS{{idProduct}}=="{SCUF_WIRED_V2:04x}", MODE="0660", TAG+="uaccess"
SUBSYSTEM=="input", ATTRS{{idVendor}}=="{SCUF_VID:04x}", ATTRS{{idProduct}}=="{SCUF_V1:04x}", MODE="0660", TAG+="uaccess"
SUBSYSTEM=="hidraw", ATTRS{{idVendor}}=="{CORSAIR_VID:04x}", ATTRS{{idProduct}}=="{SCUF_WIRELESS_V2:04x}", MODE="0660", TAG+="uaccess"
SUBSYSTEM=="hidraw", ATTRS{{idVendor}}=="{CORSAIR_VID:04x}", ATTRS{{idProduct}}=="{SCUF_WIRED_V2:04x}", MODE="0660", TAG+="uaccess"
SUBSYSTEM=="hidraw", ATTRS{{idVendor}}=="{SCUF_VID:04x}", ATTRS{{idProduct}}=="{SCUF_V1:04x}", MODE="0660", TAG+="uaccess"
"#
    )
}

pub fn check_permissions() -> PermissionReport {
    let mut hidraw = Vec::new();
    if let Ok(entries) = fs::read_dir("/dev") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("hidraw") {
                hidraw.push(node_access(&entry.path()));
            }
        }
    }
    hidraw.sort_by(|a, b| a.path.cmp(&b.path));
    let uinput = node_access(Path::new("/dev/uinput"));
    let hidraw_ok = hidraw.iter().any(|n| n.readable && n.writable);
    let uinput_ok = uinput.exists && uinput.writable;
    PermissionReport {
        hidraw,
        uinput,
        hidraw_ok,
        uinput_ok,
    }
}

fn node_access(path: &Path) -> NodeAccess {
    let exists = path.exists();
    let readable = exists && File::open(path).is_ok();
    let writable = exists
        && fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .is_ok();
    NodeAccess {
        path: path.to_path_buf(),
        exists,
        readable,
        writable,
    }
}

pub fn export_rules(dest: &Path) -> std::io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(dest, udev_rules())?;
    let mut perms = fs::metadata(dest)?.permissions();
    perms.set_mode(0o644);
    fs::set_permissions(dest, perms)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_cover_required_devices() {
        let rules = udev_rules();
        assert!(rules.contains("uinput"));
        assert!(rules.contains("046d"));
        assert!(rules.contains("c548"));
        assert!(rules.contains("b042"));
        assert!(rules.contains("1b1c"));
        assert!(rules.contains("3a08"));
        assert!(rules.contains("3a05"));
        assert!(rules.contains("2e95"));
        assert!(rules.contains("434b"));
        assert!(rules.contains("uaccess"));
    }
}
