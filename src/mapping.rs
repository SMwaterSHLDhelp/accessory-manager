//! SCUF Envision Pro evdev → Xbox 360 mapping.
//!
//! Verified source layout:
//! - X = `BTN_C`, Y = `BTN_NORTH`
//! - LB/RB = `BTN_WEST` / `BTN_Z`
//! - View/Menu = `BTN_TL` / `BTN_TR`
//! - L3/R3 = `BTN_TL2` / `BTN_TR2`
//! - Guide = `BTN_SELECT`
//! - Right stick = `ABS_Z` / `ABS_RZ`
//! - 10-bit triggers = `ABS_RX` / `ABS_RY`
//! - D-pad = hat axes

use serde::{Deserialize, Serialize};

// linux/input-event-codes.h
pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_ABS: u16 = 0x03;
pub const SYN_REPORT: u16 = 0;

pub const ABS_X: u16 = 0x00;
pub const ABS_Y: u16 = 0x01;
pub const ABS_Z: u16 = 0x02;
pub const ABS_RX: u16 = 0x03;
pub const ABS_RY: u16 = 0x04;
pub const ABS_RZ: u16 = 0x05;
pub const ABS_HAT0X: u16 = 0x10;
pub const ABS_HAT0Y: u16 = 0x11;

pub const BTN_SOUTH: u16 = 0x130;
pub const BTN_EAST: u16 = 0x131;
pub const BTN_C: u16 = 0x132;
pub const BTN_NORTH: u16 = 0x133;
pub const BTN_WEST: u16 = 0x134;
pub const BTN_Z: u16 = 0x135;
pub const BTN_TL: u16 = 0x136;
pub const BTN_TR: u16 = 0x137;
pub const BTN_TL2: u16 = 0x138;
pub const BTN_TR2: u16 = 0x139;
pub const BTN_SELECT: u16 = 0x13a;
pub const BTN_START: u16 = 0x13b;
pub const BTN_MODE: u16 = 0x13c;
pub const BTN_THUMBL: u16 = 0x13d;
pub const BTN_THUMBR: u16 = 0x13e;

pub const XBOX_VENDOR: u16 = 0x045e;
pub const XBOX_PRODUCT: u16 = 0x028e;
pub const XBOX_VERSION: u16 = 0x0110;
pub const XBOX_NAME: &str = "Microsoft X-Box 360 pad";

pub const STICK_MIN: i32 = -32768;
pub const STICK_MAX: i32 = 32767;
pub const TRIGGER_SRC_MAX: i32 = 1023;
pub const TRIGGER_DST_MAX: i32 = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappedEvent {
    pub ev_type: u16,
    pub code: u16,
    pub value: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeSettings {
    pub enabled: bool,
    pub swap_ab: bool,
    pub deadzone: f32,
    pub auto_reconnect: bool,
    pub sdl_ignore: bool,
}

impl Default for BridgeSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            swap_ab: false,
            deadzone: 0.08,
            auto_reconnect: true,
            sdl_ignore: true,
        }
    }
}

pub fn map_button(code: u16, value: i32, swap_ab: bool) -> Option<MappedEvent> {
    let mapped = match code {
        BTN_SOUTH => {
            if swap_ab {
                BTN_EAST
            } else {
                BTN_SOUTH
            }
        }
        BTN_EAST => {
            if swap_ab {
                BTN_SOUTH
            } else {
                BTN_EAST
            }
        }
        BTN_C => BTN_NORTH,     // physical X → Xbox X
        BTN_NORTH => BTN_WEST,  // physical Y → Xbox Y
        BTN_WEST => BTN_TL,     // LB
        BTN_Z => BTN_TR,        // RB
        BTN_TL => BTN_SELECT,   // View
        BTN_TR => BTN_START,    // Menu
        BTN_TL2 => BTN_THUMBL,  // L3
        BTN_TR2 => BTN_THUMBR,  // R3
        BTN_SELECT => BTN_MODE, // Guide
        other => other,
    };
    Some(MappedEvent {
        ev_type: EV_KEY,
        code: mapped,
        value,
    })
}

pub fn apply_deadzone(value: i32, deadzone: f32) -> i32 {
    let dz = deadzone.clamp(0.0, 0.9);
    let norm = (value as f32) / (STICK_MAX as f32);
    if norm.abs() < dz {
        return 0;
    }
    let sign = if norm < 0.0 { -1.0 } else { 1.0 };
    let scaled = (norm.abs() - dz) / (1.0 - dz);
    (sign * scaled * STICK_MAX as f32).round() as i32
}

pub fn scale_trigger(value: i32) -> i32 {
    let v = value.clamp(0, TRIGGER_SRC_MAX);
    ((v as i64 * TRIGGER_DST_MAX as i64) / TRIGGER_SRC_MAX as i64) as i32
}

pub fn map_axis(code: u16, value: i32, deadzone: f32) -> Option<MappedEvent> {
    let (out_code, out_value) = match code {
        ABS_X => (ABS_X, apply_deadzone(value, deadzone)),
        ABS_Y => (ABS_Y, apply_deadzone(value, deadzone)),
        ABS_Z => (ABS_RX, apply_deadzone(value, deadzone)), // right stick X
        ABS_RZ => (ABS_RY, apply_deadzone(value, deadzone)), // right stick Y
        ABS_RX => (ABS_Z, scale_trigger(value)),            // LT
        ABS_RY => (ABS_RZ, scale_trigger(value)),           // RT
        ABS_HAT0X => (ABS_HAT0X, value.clamp(-1, 1)),
        ABS_HAT0Y => (ABS_HAT0Y, value.clamp(-1, 1)),
        _ => return None,
    };
    Some(MappedEvent {
        ev_type: EV_ABS,
        code: out_code,
        value: out_value,
    })
}

pub fn map_event(
    ev_type: u16,
    code: u16,
    value: i32,
    settings: &BridgeSettings,
) -> Option<MappedEvent> {
    match ev_type {
        EV_KEY => map_button(code, value, settings.swap_ab),
        EV_ABS => map_axis(code, value, settings.deadzone),
        EV_SYN => Some(MappedEvent {
            ev_type,
            code,
            value,
        }),
        _ => None,
    }
}

pub fn sdl_ignore_devices(ids: &[(u16, u16)]) -> String {
    ids.iter()
        .map(|(vid, pid)| format!("0x{vid:04x}/0x{pid:04x}"))
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_face_buttons_and_shoulders() {
        let x = map_button(BTN_C, 1, false).unwrap();
        assert_eq!(x.code, BTN_NORTH);
        let y = map_button(BTN_NORTH, 1, false).unwrap();
        assert_eq!(y.code, BTN_WEST);
        let lb = map_button(BTN_WEST, 1, false).unwrap();
        assert_eq!(lb.code, BTN_TL);
        let rb = map_button(BTN_Z, 1, false).unwrap();
        assert_eq!(rb.code, BTN_TR);
        let view = map_button(BTN_TL, 1, false).unwrap();
        assert_eq!(view.code, BTN_SELECT);
        let menu = map_button(BTN_TR, 1, false).unwrap();
        assert_eq!(menu.code, BTN_START);
        let l3 = map_button(BTN_TL2, 1, false).unwrap();
        assert_eq!(l3.code, BTN_THUMBL);
        let r3 = map_button(BTN_TR2, 1, false).unwrap();
        assert_eq!(r3.code, BTN_THUMBR);
        let guide = map_button(BTN_SELECT, 1, false).unwrap();
        assert_eq!(guide.code, BTN_MODE);
    }

    #[test]
    fn swap_ab_exchanges_south_and_east() {
        let a = map_button(BTN_SOUTH, 1, true).unwrap();
        let b = map_button(BTN_EAST, 1, true).unwrap();
        assert_eq!(a.code, BTN_EAST);
        assert_eq!(b.code, BTN_SOUTH);
        let a_off = map_button(BTN_SOUTH, 1, false).unwrap();
        assert_eq!(a_off.code, BTN_SOUTH);
    }

    #[test]
    fn translates_sticks_triggers_and_hat() {
        let rx = map_axis(ABS_Z, 1000, 0.0).unwrap();
        assert_eq!(rx.code, ABS_RX);
        assert_eq!(rx.value, 1000);
        let ry = map_axis(ABS_RZ, -2000, 0.0).unwrap();
        assert_eq!(ry.code, ABS_RY);
        let lt = map_axis(ABS_RX, 1023, 0.0).unwrap();
        assert_eq!(lt.code, ABS_Z);
        assert_eq!(lt.value, 255);
        let rt = map_axis(ABS_RY, 0, 0.0).unwrap();
        assert_eq!(rt.code, ABS_RZ);
        assert_eq!(rt.value, 0);
        let hat = map_axis(ABS_HAT0X, -1, 0.0).unwrap();
        assert_eq!(hat.code, ABS_HAT0X);
        assert_eq!(hat.value, -1);
    }

    #[test]
    fn deadzone_zeros_small_stick_values() {
        assert_eq!(apply_deadzone(100, 0.1), 0);
        assert_ne!(apply_deadzone(20000, 0.1), 0);
        let mid = map_axis(ABS_RX, 512, 0.0).unwrap();
        assert!(mid.value > 120 && mid.value < 140);
    }

    #[test]
    fn sdl_ignore_formats_vid_pid() {
        let s = sdl_ignore_devices(&[(0x1b1c, 0x3a08), (0x1b1c, 0x3a05)]);
        assert_eq!(s, "0x1b1c/0x3a08,0x1b1c/0x3a05");
    }
}
