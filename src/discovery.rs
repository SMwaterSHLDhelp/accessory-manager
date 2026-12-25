//! USB/Bluetooth accessory discovery via sysfs hidraw, evdev, and udev-style IDs.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::Result;

pub const LOGI_VID: u16 = 0x046d;
pub const BOLT_PID: u16 = 0xc548;
pub const MX_MASTER_4_BT_PID: u16 = 0xb042;
pub const CORSAIR_VID: u16 = 0x1b1c;
pub const SCUF_VID: u16 = 0x2e95;
pub const SCUF_WIRELESS_V2: u16 = 0x3a08;
pub const SCUF_WIRED_V2: u16 = 0x3a05;
pub const SCUF_V1: u16 = 0x434b;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BusKind {
    Usb,
    Bluetooth,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredDevice {
    pub vid: u16,
    pub pid: u16,
    pub name: String,
    pub bus: BusKind,
    pub hidraw_path: Option<PathBuf>,
    pub event_path: Option<PathBuf>,
    pub sysfs_path: PathBuf,
}

impl DiscoveredDevice {
    pub fn vid_pid(&self) -> String {
        format!("{:04x}:{:04x}", self.vid, self.pid)
    }

    pub fn key(&self) -> String {
        format!(
            "{}:{}:{}",
            self.vid_pid(),
            self.hidraw_path
                .as_ref()
                .or(self.event_path.as_ref())
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| self.sysfs_path.display().to_string()),
            self.name
        )
    }
}

pub fn scan_devices() -> Result<Vec<DiscoveredDevice>> {
    let mut devices = Vec::new();
    devices.extend(scan_hidraw()?);
    devices.extend(scan_evdev()?);
    devices.sort_by(|a, b| a.vid_pid().cmp(&b.vid_pid()).then(a.name.cmp(&b.name)));
    Ok(devices)
}

fn scan_hidraw() -> Result<Vec<DiscoveredDevice>> {
    let mut out = Vec::new();
    let class = Path::new("/sys/class/hidraw");
    if !class.exists() {
        return Ok(out);
    }
    for entry in fs::read_dir(class)? {
        let entry = entry?;
        let sysfs = entry.path();
        let hidraw_name = entry.file_name();
        let dev_node = PathBuf::from("/dev").join(&hidraw_name);
        let device_dir = sysfs.join("device");
        let (vid, pid, bus) = read_hid_ids(&device_dir).unwrap_or((0, 0, BusKind::Unknown));
        if vid == 0 {
            continue;
        }
        let name = read_hid_name(&device_dir).unwrap_or_else(|| format!("{:04x}:{:04x}", vid, pid));
        out.push(DiscoveredDevice {
            vid,
            pid,
            name,
            bus,
            hidraw_path: Some(dev_node),
            event_path: None,
            sysfs_path: sysfs,
        });
    }
    Ok(out)
}

fn scan_evdev() -> Result<Vec<DiscoveredDevice>> {
    let mut out = Vec::new();
    let class = Path::new("/sys/class/input");
    if !class.exists() {
        return Ok(out);
    }
    for entry in fs::read_dir(class)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("event") {
            continue;
        }
        let sysfs = entry.path();
        let id_dir = sysfs.join("device/id");
        let vid = read_hex_file(&id_dir.join("vendor")).unwrap_or(0);
        let pid = read_hex_file(&id_dir.join("product")).unwrap_or(0);
        if vid == 0 {
            continue;
        }
        let bustype = read_hex_file(&id_dir.join("bustype")).unwrap_or(0);
        let bus = match bustype {
            0x03 => BusKind::Usb,
            0x05 => BusKind::Bluetooth,
            _ => BusKind::Unknown,
        };
        let dev_name = fs::read_to_string(sysfs.join("device/name"))
            .unwrap_or_default()
            .trim()
            .to_string();
        // Prefer joystick-like nodes: skip keyboard/mouse companions when a better node exists later.
        let event_path = PathBuf::from("/dev/input").join(name.as_ref());
        out.push(DiscoveredDevice {
            vid,
            pid,
            name: if dev_name.is_empty() {
                format!("{:04x}:{:04x}", vid, pid)
            } else {
                dev_name
            },
            bus,
            hidraw_path: None,
            event_path: Some(event_path),
            sysfs_path: sysfs,
        });
    }
    Ok(out)
}

fn read_hid_ids(device_dir: &Path) -> Option<(u16, u16, BusKind)> {
    // Walk up looking for HID_ID in uevent or idVendor/idProduct.
    let mut current = device_dir.to_path_buf();
    for _ in 0..6 {
        if let Ok(uevent) = fs::read_to_string(current.join("uevent")) {
            if let Some(ids) = parse_hid_id(&uevent) {
                return Some(ids);
            }
        }
        let vendor = current.join("idVendor");
        let product = current.join("idProduct");
        if vendor.exists() && product.exists() {
            let vid = read_hex_file(&vendor)?;
            let pid = read_hex_file(&product)?;
            return Some((vid, pid, BusKind::Usb));
        }
        current = current.parent()?.to_path_buf();
    }
    None
}

fn parse_hid_id(uevent: &str) -> Option<(u16, u16, BusKind)> {
    for line in uevent.lines() {
        if let Some(rest) = line.strip_prefix("HID_ID=") {
            // bustype:vendor:product
            let parts: Vec<_> = rest.split(':').collect();
            if parts.len() == 3 {
                let bus = u16::from_str_radix(parts[0], 16).ok()?;
                let vid = u16::from_str_radix(parts[1], 16).ok()?;
                let pid = u16::from_str_radix(parts[2], 16).ok()?;
                let kind = match bus {
                    0x0003 => BusKind::Usb,
                    0x0005 => BusKind::Bluetooth,
                    _ => BusKind::Unknown,
                };
                return Some((vid, pid, kind));
            }
        }
    }
    None
}

fn read_hid_name(device_dir: &Path) -> Option<String> {
    let mut current = device_dir.to_path_buf();
    for _ in 0..6 {
        if let Ok(uevent) = fs::read_to_string(current.join("uevent")) {
            for line in uevent.lines() {
                if let Some(name) = line.strip_prefix("HID_NAME=") {
                    return Some(name.to_string());
                }
            }
        }
        if let Ok(name) = fs::read_to_string(current.join("product")) {
            let name = name.trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
        current = current.parent()?.to_path_buf();
    }
    None
}

fn read_hex_file(path: &Path) -> Option<u16> {
    let text = fs::read_to_string(path).ok()?;
    u16::from_str_radix(text.trim(), 16).ok()
}

pub fn is_logitech_hidpp_candidate(dev: &DiscoveredDevice) -> bool {
    dev.hidraw_path.is_some()
        && dev.vid == LOGI_VID
        && (dev.pid == BOLT_PID || dev.pid == MX_MASTER_4_BT_PID || dev.bus == BusKind::Bluetooth)
}

pub fn is_scuf_envision(dev: &DiscoveredDevice) -> bool {
    matches!(
        (dev.vid, dev.pid),
        (CORSAIR_VID, SCUF_WIRELESS_V2) | (CORSAIR_VID, SCUF_WIRED_V2) | (SCUF_VID, SCUF_V1)
    )
}

pub fn scuf_ids() -> [(u16, u16); 3] {
    [
        (CORSAIR_VID, SCUF_WIRELESS_V2),
        (CORSAIR_VID, SCUF_WIRED_V2),
        (SCUF_VID, SCUF_V1),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hid_id_line() {
        let uevent =
            "DRIVER=hid-generic\nHID_ID=0003:0000046D:0000C548\nHID_NAME=Logitech USB Receiver\n";
        let (vid, pid, bus) = parse_hid_id(uevent).unwrap();
        assert_eq!(vid, 0x046d);
        assert_eq!(pid, 0xc548);
        assert_eq!(bus, BusKind::Usb);
    }

    #[test]
    fn recognizes_scuf_ids() {
        let dev = DiscoveredDevice {
            vid: 0x1b1c,
            pid: 0x3a08,
            name: "SCUF".into(),
            bus: BusKind::Usb,
            hidraw_path: None,
            event_path: Some("/dev/input/event9".into()),
            sysfs_path: "/sys/class/input/event9".into(),
        };
        assert!(is_scuf_envision(&dev));
    }
}
