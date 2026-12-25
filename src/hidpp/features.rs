//! HID++ 2.0 feature discovery and typed helpers for MX Master 4 controls.

use serde::{Deserialize, Serialize};

use crate::error::{AccessoryError, Result};
use crate::hidpp::packet::FEATURE_SET;
use crate::hidpp::transport::HidppTransport;

pub const FEAT_ROOT: u16 = 0x0000;
pub const FEAT_FEATURE_SET: u16 = 0x0001;
pub const FEAT_DEVICE_NAME: u16 = 0x0005;
pub const FEAT_FRIENDLY_NAME: u16 = 0x0007;
pub const FEAT_BATTERY_STATUS: u16 = 0x1000;
pub const FEAT_UNIFIED_BATTERY: u16 = 0x1004;
pub const FEAT_HAPTIC: u16 = 0x19B0;
pub const FEAT_HAPTIC_ALT: u16 = 0x0B4E;
pub const FEAT_FORCE_BUTTON: u16 = 0x19C0;
pub const FEAT_REPROG_V4: u16 = 0x1B04;
pub const FEAT_SMARTSHIFT: u16 = 0x2110;
pub const FEAT_SMARTSHIFT_ENHANCED: u16 = 0x2111;
pub const FEAT_HIRES_WHEEL: u16 = 0x2121;
pub const FEAT_THUMBWHEEL: u16 = 0x2150;
pub const FEAT_ADJUSTABLE_DPI: u16 = 0x2201;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FeatureInfo {
    pub index: u8,
    pub id: u16,
    pub version: u8,
    pub flags: u8,
}

impl FeatureInfo {
    pub fn name(&self) -> &'static str {
        feature_name(self.id)
    }

    pub fn hidden(&self) -> bool {
        self.flags & 0x40 != 0
    }

    pub fn obsolete(&self) -> bool {
        self.flags & 0x80 != 0
    }
}

pub fn feature_name(id: u16) -> &'static str {
    match id {
        0x0000 => "IRoot",
        0x0001 => "IFeatureSet",
        0x0003 => "Firmware Version",
        0x0005 => "Device Name",
        0x0007 => "Friendly Name",
        0x0020 => "Config Change",
        0x1000 => "Battery Status",
        0x1001 => "Battery Voltage",
        0x1004 => "Unified Battery",
        0x19B0 => "Haptic Feedback",
        0x0B4E => "Haptic Feedback (alt)",
        0x19C0 => "Force Sensing Button",
        0x1B04 => "Reprog Controls V4",
        0x2110 => "SmartShift",
        0x2111 => "SmartShift Enhanced",
        0x2121 => "HiRes Wheel",
        0x2150 => "Thumb Wheel",
        0x2201 => "Adjustable DPI",
        0x1D4B => "Wireless Device Status",
        0x1814 => "Change Host",
        0x1815 => "Hosts Info",
        _ => "Unknown",
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FeatureMap {
    pub protocol_major: u8,
    pub protocol_minor: u8,
    pub features: Vec<FeatureInfo>,
}

impl FeatureMap {
    pub fn index_of(&self, id: u16) -> Option<u8> {
        self.features.iter().find(|f| f.id == id).map(|f| f.index)
    }

    pub fn get(&self, id: u16) -> Option<&FeatureInfo> {
        self.features.iter().find(|f| f.id == id)
    }

    pub fn haptic_index(&self) -> Option<u8> {
        self.index_of(FEAT_HAPTIC)
            .or_else(|| self.index_of(FEAT_HAPTIC_ALT))
    }
}

pub fn ping_protocol(transport: &mut dyn HidppTransport, device_index: u8) -> Result<(u8, u8)> {
    let reply = transport.request(device_index, 0x00, 0x01, &[0x00, 0x00, 0x5A], false)?;
    Ok((reply.params[0], reply.params[1]))
}

pub fn root_get_feature(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    feature_id: u16,
) -> Result<Option<FeatureInfo>> {
    if feature_id == 0 {
        return Ok(Some(FeatureInfo {
            index: 0,
            id: 0,
            version: 0,
            flags: 0,
        }));
    }
    let params = [(feature_id >> 8) as u8, (feature_id & 0xFF) as u8, 0x00];
    match transport.request(device_index, 0x00, 0x00, &params, false) {
        Ok(reply) => {
            let index = reply.params[0];
            if index == 0 {
                Ok(None)
            } else {
                Ok(Some(FeatureInfo {
                    index,
                    id: feature_id,
                    flags: reply.params[1],
                    version: reply.params[2],
                }))
            }
        }
        Err(AccessoryError::HidppProtocol { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn discover_features(
    transport: &mut dyn HidppTransport,
    device_index: u8,
) -> Result<FeatureMap> {
    let (major, minor) = ping_protocol(transport, device_index).unwrap_or((0, 0));
    let mut features = vec![FeatureInfo {
        index: 0,
        id: 0x0000,
        version: 0,
        flags: 0,
    }];

    if let Some(set) = root_get_feature(transport, device_index, FEATURE_SET)? {
        let count_reply = transport.request(device_index, set.index, 0x00, &[], false)?;
        let count = count_reply.params[0];
        for i in 1..=count {
            match transport.request(device_index, set.index, 0x01, &[i], true) {
                Ok(reply) => {
                    let id = u16::from_be_bytes([reply.params[0], reply.params[1]]);
                    features.push(FeatureInfo {
                        index: i,
                        id,
                        flags: reply.params[2],
                        version: reply.params[3],
                    });
                }
                Err(_) => {
                    // Fall back to IRoot lookups for well-known IDs if a row fails.
                }
            }
        }
        features[0].index = 0;
        if let Some(root_set) = features.iter_mut().find(|f| f.id == FEATURE_SET) {
            root_set.version = set.version;
            root_set.flags = set.flags;
        } else {
            features.push(set);
        }
    } else {
        // Last-resort probe of features this app knows how to drive.
        for id in [
            FEAT_DEVICE_NAME,
            FEAT_BATTERY_STATUS,
            FEAT_UNIFIED_BATTERY,
            FEAT_HAPTIC,
            FEAT_HAPTIC_ALT,
            FEAT_REPROG_V4,
            FEAT_SMARTSHIFT,
            FEAT_SMARTSHIFT_ENHANCED,
            FEAT_HIRES_WHEEL,
            FEAT_THUMBWHEEL,
            FEAT_ADJUSTABLE_DPI,
        ] {
            if let Some(info) = root_get_feature(transport, device_index, id)? {
                features.push(info);
            }
        }
    }

    features.sort_by_key(|f| f.index);
    features.dedup_by_key(|f| f.index);
    Ok(FeatureMap {
        protocol_major: major,
        protocol_minor: minor,
        features,
    })
}

pub fn read_device_name(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
) -> Result<String> {
    let Some(index) = map.index_of(FEAT_DEVICE_NAME) else {
        return Ok(String::new());
    };
    let count = transport.request(device_index, index, 0x00, &[], false)?;
    let len = count.params[0] as usize;
    let mut name = Vec::new();
    let mut offset = 0u8;
    while name.len() < len && offset < 64 {
        let chunk = transport.request(device_index, index, 0x01, &[offset], true)?;
        for b in chunk.params.iter().copied() {
            if b == 0 || name.len() >= len {
                break;
            }
            name.push(b);
        }
        offset = offset.saturating_add(16);
        if chunk.params.iter().all(|b| *b == 0) {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&name).trim().to_string())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BatteryInfo {
    pub percentage: Option<u8>,
    pub charging: bool,
    pub status: String,
}

pub fn read_battery(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
) -> Result<BatteryInfo> {
    if let Some(index) = map.index_of(FEAT_UNIFIED_BATTERY) {
        let caps = transport
            .request(device_index, index, 0x00, &[], false)
            .ok();
        let info = transport.request(device_index, index, 0x01, &[], false)?;
        let has_pct = caps
            .as_ref()
            .map(|c| c.params.get(1).copied().unwrap_or(0) & 0x02 != 0)
            .unwrap_or(true);
        let status = info.params.get(2).copied().unwrap_or(0);
        return Ok(BatteryInfo {
            percentage: if has_pct { Some(info.params[0]) } else { None },
            charging: matches!(status, 1 | 2 | 4),
            status: battery_status_label(status).into(),
        });
    }
    if let Some(index) = map.index_of(FEAT_BATTERY_STATUS) {
        let info = transport.request(device_index, index, 0x00, &[], false)?;
        let status = info.params.get(2).copied().unwrap_or(0);
        return Ok(BatteryInfo {
            percentage: Some(info.params[0]),
            charging: matches!(status, 1 | 2 | 4),
            status: battery_status_label(status).into(),
        });
    }
    Ok(BatteryInfo::default())
}

fn battery_status_label(status: u8) -> &'static str {
    match status {
        0 => "discharging",
        1 => "charging",
        2 => "charging (nearly full)",
        3 => "full",
        4 => "charging slowly",
        5 => "invalid battery",
        6 => "thermal error",
        7 => "charging error",
        _ => "unknown",
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HapticState {
    pub supported: bool,
    pub feature_id: u16,
    pub enabled: bool,
    pub intensity: u8,
    pub waveforms: Vec<u8>,
}

pub fn haptic_feature_id(map: &FeatureMap) -> Option<u16> {
    if map.index_of(FEAT_HAPTIC).is_some() {
        Some(FEAT_HAPTIC)
    } else if map.index_of(FEAT_HAPTIC_ALT).is_some() {
        Some(FEAT_HAPTIC_ALT)
    } else {
        None
    }
}

pub fn read_haptic(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
) -> Result<HapticState> {
    let Some(fid) = haptic_feature_id(map) else {
        return Ok(HapticState::default());
    };
    let index = map.index_of(fid).unwrap();
    let caps = transport.request(device_index, index, 0x00, &[], true).ok();
    let level = transport.request(device_index, index, 0x01, &[], false)?;
    let mut waveforms = Vec::new();
    if let Some(caps) = caps {
        // Observed MX Master 4 layout: waveform bitmask in bytes 4..8 (BE).
        let mask_bytes = if caps.params.len() >= 8 {
            &caps.params[4..8]
        } else {
            &caps.params[..]
        };
        let mut mask: u32 = 0;
        for b in mask_bytes {
            mask = (mask << 8) | u32::from(*b);
        }
        for i in 0..32 {
            if mask & (1 << i) != 0 {
                waveforms.push(i as u8);
            }
        }
        if waveforms.is_empty() {
            waveforms.extend(0u8..=14);
            waveforms.push(0x1B);
        }
    }
    Ok(HapticState {
        supported: true,
        feature_id: fid,
        enabled: level.params[0] & 0x01 != 0,
        intensity: level.params.get(1).copied().unwrap_or(0),
        waveforms,
    })
}

pub fn set_haptic(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
    enabled: bool,
    intensity: u8,
) -> Result<()> {
    let fid = haptic_feature_id(map)
        .ok_or_else(|| AccessoryError::Plugin("haptic feature missing".into()))?;
    let index = map.index_of(fid).unwrap();
    transport.request(
        device_index,
        index,
        0x02,
        &[u8::from(enabled), intensity.min(100)],
        false,
    )?;
    Ok(())
}

pub fn play_haptic(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
    waveform: u8,
) -> Result<()> {
    let fid = haptic_feature_id(map)
        .ok_or_else(|| AccessoryError::Plugin("haptic feature missing".into()))?;
    let index = map.index_of(fid).unwrap();
    transport.request(device_index, index, 0x04, &[waveform], false)?;
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SmartShiftState {
    pub supported: bool,
    pub enhanced: bool,
    pub ratchet: bool,
    pub auto_disengage: u8,
    pub torque: u8,
}

pub fn read_smartshift(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
) -> Result<SmartShiftState> {
    if let Some(index) = map.index_of(FEAT_SMARTSHIFT_ENHANCED) {
        let status = transport.request(device_index, index, 0x01, &[], false)?;
        return Ok(SmartShiftState {
            supported: true,
            enhanced: true,
            ratchet: status.params[0] == 2,
            auto_disengage: status.params[1],
            torque: status.params.get(2).copied().unwrap_or(0),
        });
    }
    if let Some(index) = map.index_of(FEAT_SMARTSHIFT) {
        let status = transport.request(device_index, index, 0x00, &[], false)?;
        return Ok(SmartShiftState {
            supported: true,
            enhanced: false,
            ratchet: status.params[0] == 2,
            auto_disengage: status.params[1],
            torque: 0,
        });
    }
    Ok(SmartShiftState::default())
}

pub fn set_smartshift(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
    ratchet: bool,
    auto_disengage: u8,
    torque: Option<u8>,
) -> Result<()> {
    let mode = if ratchet { 2 } else { 1 };
    if let Some(index) = map.index_of(FEAT_SMARTSHIFT_ENHANCED) {
        transport.request(
            device_index,
            index,
            0x02,
            &[mode, auto_disengage, torque.unwrap_or(0)],
            false,
        )?;
        return Ok(());
    }
    if let Some(index) = map.index_of(FEAT_SMARTSHIFT) {
        transport.request(device_index, index, 0x01, &[mode, auto_disengage, 0], false)?;
        return Ok(());
    }
    Err(AccessoryError::Plugin("SmartShift feature missing".into()))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HiResWheelState {
    pub supported: bool,
    pub high_res: bool,
    pub inverted: bool,
    pub diverted: bool,
}

pub fn read_hires_wheel(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
) -> Result<HiResWheelState> {
    let Some(index) = map.index_of(FEAT_HIRES_WHEEL) else {
        return Ok(HiResWheelState::default());
    };
    let mode = transport.request(device_index, index, 0x01, &[], false)?;
    let bits = mode.params[0];
    Ok(HiResWheelState {
        supported: true,
        diverted: bits & 0x01 != 0,
        high_res: bits & 0x02 != 0,
        inverted: bits & 0x04 != 0,
    })
}

pub fn set_hires_wheel(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
    high_res: bool,
    inverted: bool,
) -> Result<()> {
    let index = map
        .index_of(FEAT_HIRES_WHEEL)
        .ok_or_else(|| AccessoryError::Plugin("HiRes wheel missing".into()))?;
    let current = transport.request(device_index, index, 0x01, &[], false)?;
    let mut b0 = current.params[0] & !0x06;
    if high_res {
        b0 |= 0x02;
    }
    if inverted {
        b0 |= 0x04;
    }
    transport.request(
        device_index,
        index,
        0x02,
        &[b0, current.params[1], current.params[2]],
        false,
    )?;
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThumbWheelState {
    pub supported: bool,
    pub diverted: bool,
    pub inverted: bool,
}

pub fn read_thumbwheel(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
) -> Result<ThumbWheelState> {
    let Some(index) = map.index_of(FEAT_THUMBWHEEL) else {
        return Ok(ThumbWheelState::default());
    };
    let status = transport.request(device_index, index, 0x01, &[], false)?;
    Ok(ThumbWheelState {
        supported: true,
        diverted: status.params[0] == 1,
        inverted: status.params[1] & 0x01 != 0,
    })
}

pub fn set_thumbwheel(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
    diverted: bool,
    inverted: bool,
) -> Result<()> {
    let index = map
        .index_of(FEAT_THUMBWHEEL)
        .ok_or_else(|| AccessoryError::Plugin("thumb wheel missing".into()))?;
    transport.request(
        device_index,
        index,
        0x02,
        &[u8::from(diverted), u8::from(inverted), 0],
        false,
    )?;
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DpiState {
    pub supported: bool,
    pub current: u16,
    pub default: u16,
    pub values: Vec<u16>,
}

pub fn read_dpi(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
) -> Result<DpiState> {
    let Some(index) = map.index_of(FEAT_ADJUSTABLE_DPI) else {
        return Ok(DpiState::default());
    };
    let current = transport.request(device_index, index, 0x02, &[0], true)?;
    let dpi = u16::from_be_bytes([current.params[1], current.params[2]]);
    let default = u16::from_be_bytes([
        current.params.get(3).copied().unwrap_or(0),
        current.params.get(4).copied().unwrap_or(0),
    ]);
    let list = transport.request(device_index, index, 0x01, &[0, 0, 0], true)?;
    let values = decode_dpi_list(&list.params[1..]);
    Ok(DpiState {
        supported: true,
        current: dpi,
        default,
        values,
    })
}

pub fn decode_dpi_list(bytes: &[u8]) -> Vec<u16> {
    let mut words = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let w = u16::from_be_bytes([bytes[i], bytes[i + 1]]);
        if w == 0 {
            break;
        }
        words.push(w);
        i += 2;
    }
    let mut out = Vec::new();
    let mut idx = 0;
    while idx < words.len() {
        let w = words[idx];
        if w >> 13 == 0b111 {
            let step = w & 0x1FFF;
            if idx == 0 || step == 0 || idx + 1 >= words.len() {
                break;
            }
            let start: u16 = *out.last().unwrap_or(&0);
            let end = words[idx + 1];
            let mut v = start.saturating_add(step);
            while v < end {
                out.push(v);
                v = v.saturating_add(step);
            }
            out.push(end);
            idx += 2;
        } else {
            out.push(w);
            idx += 1;
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

pub fn set_dpi(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
    dpi: u16,
) -> Result<()> {
    let index = map
        .index_of(FEAT_ADJUSTABLE_DPI)
        .ok_or_else(|| AccessoryError::Plugin("DPI feature missing".into()))?;
    transport.request(
        device_index,
        index,
        0x03,
        &[0, (dpi >> 8) as u8, (dpi & 0xFF) as u8],
        false,
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlInfo {
    pub index: u8,
    pub cid: u16,
    pub tid: u16,
    pub flags: u16,
    pub reprogrammable: bool,
    pub divertable: bool,
    pub remap: u16,
    pub diverted: bool,
}

pub fn list_controls(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
) -> Result<Vec<ControlInfo>> {
    let Some(index) = map.index_of(FEAT_REPROG_V4) else {
        return Ok(Vec::new());
    };
    let count = transport
        .request(device_index, index, 0x00, &[], false)?
        .params[0];
    let mut controls = Vec::new();
    for i in 0..count {
        let info = transport.request(device_index, index, 0x01, &[i], true)?;
        let cid = u16::from_be_bytes([info.params[0], info.params[1]]);
        let tid = u16::from_be_bytes([info.params[2], info.params[3]]);
        let flags =
            u16::from(info.params[4]) | (u16::from(info.params.get(8).copied().unwrap_or(0)) << 8);
        let reporting = transport
            .request(
                device_index,
                index,
                0x02,
                &[(cid >> 8) as u8, (cid & 0xFF) as u8],
                false,
            )
            .ok();
        let (diverted, remap) = reporting
            .map(|r| {
                (
                    r.params.get(2).copied().unwrap_or(0) & 0x01 != 0,
                    u16::from_be_bytes([
                        r.params.get(3).copied().unwrap_or(0),
                        r.params.get(4).copied().unwrap_or(0),
                    ]),
                )
            })
            .unwrap_or((false, 0));
        controls.push(ControlInfo {
            index: i,
            cid,
            tid,
            flags,
            reprogrammable: info.params[4] & 0x10 != 0,
            divertable: info.params[4] & 0x20 != 0,
            remap,
            diverted,
        });
    }
    Ok(controls)
}

pub fn remap_control(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
    cid: u16,
    target: u16,
) -> Result<()> {
    let index = map
        .index_of(FEAT_REPROG_V4)
        .ok_or_else(|| AccessoryError::Plugin("ReprogControlsV4 missing".into()))?;
    let remap = if target == 0 { cid } else { target };
    transport.request(
        device_index,
        index,
        0x03,
        &[
            (cid >> 8) as u8,
            (cid & 0xFF) as u8,
            0x00,
            (remap >> 8) as u8,
            (remap & 0xFF) as u8,
        ],
        true,
    )?;
    Ok(())
}

pub fn control_name(cid: u16) -> &'static str {
    match cid {
        0x0050 => "Left click",
        0x0051 => "Right click",
        0x0052 => "Middle click",
        0x0053 => "Back",
        0x0056 => "Forward",
        0x005B => "DPI cycle",
        0x00C3 => "Gesture",
        0x00C4 => "SmartShift",
        0x00D7 => "Virtual gesture",
        0x01A0 => "Haptic panel",
        _ => "Control",
    }
}

pub fn diagnostic_read(
    transport: &mut dyn HidppTransport,
    device_index: u8,
    map: &FeatureMap,
    feature_id: u16,
    function_id: u8,
    params: &[u8],
) -> Result<HidppDiagnostic> {
    let index = if feature_id == 0 {
        0
    } else {
        map.index_of(feature_id)
            .or_else(|| {
                root_get_feature(transport, device_index, feature_id)
                    .ok()
                    .flatten()
                    .map(|f| f.index)
            })
            .ok_or_else(|| {
                AccessoryError::Hidpp(format!("feature 0x{feature_id:04X} not present"))
            })?
    };
    let long = params.len() > 3;
    match transport.request(device_index, index, function_id, params, long) {
        Ok(reply) => Ok(HidppDiagnostic {
            feature_id,
            feature_index: index,
            function_id,
            request: params.to_vec(),
            response: reply.params,
            error: None,
        }),
        Err(e) => Ok(HidppDiagnostic {
            feature_id,
            feature_index: index,
            function_id,
            request: params.to_vec(),
            response: Vec::new(),
            error: Some(e.to_string()),
        }),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HidppDiagnostic {
    pub feature_id: u16,
    pub feature_index: u8,
    pub function_id: u8,
    pub request: Vec<u8>,
    pub response: Vec<u8>,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hidpp::transport::MockTransport;

    #[test]
    fn discovers_features_via_feature_set() {
        let mut mock = MockTransport::mx_master_4_sample();
        let map = discover_features(&mut mock, 0x02).unwrap();
        assert_eq!(map.protocol_major, 4);
        assert_eq!(map.protocol_minor, 5);
        assert_eq!(map.index_of(0x0000), Some(0));
        assert_eq!(map.index_of(0x0001), Some(1));
        assert_eq!(map.index_of(0x19B0), Some(3));
        assert_eq!(map.index_of(0x2111), Some(4));
        assert_eq!(map.index_of(0x2201), Some(5));
        assert_eq!(map.haptic_index(), Some(3));
    }

    #[test]
    fn root_get_feature_maps_id_to_index() {
        let mut mock = MockTransport::mx_master_4_sample();
        let haptic = root_get_feature(&mut mock, 1, 0x19B0).unwrap().unwrap();
        assert_eq!(haptic.index, 3);
        assert_eq!(haptic.id, 0x19B0);
        assert!(root_get_feature(&mut mock, 1, 0x9999).unwrap().is_none());
    }

    #[test]
    fn dpi_list_expands_range_markers() {
        // 200, then range step 50 (0xE000 | 50), then 8000
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&200u16.to_be_bytes());
        bytes.extend_from_slice(&(0xE000u16 | 50).to_be_bytes());
        bytes.extend_from_slice(&8000u16.to_be_bytes());
        bytes.extend_from_slice(&0u16.to_be_bytes());
        let values = decode_dpi_list(&bytes);
        assert_eq!(values.first().copied(), Some(200));
        assert_eq!(values.last().copied(), Some(8000));
        assert!(values.contains(&250));
        assert!(values.contains(&1000));
        assert_eq!(values.len(), ((8000 - 200) / 50) + 1);
    }
}
