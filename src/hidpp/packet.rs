//! HID++ 1.0 / 2.0 packet framing.
//!
//! Short reports use ID `0x10` (7 bytes). Long reports use ID `0x11` (20 bytes).
//! Byte 3 packs `(function_id << 4) | software_id`.

use crate::error::{AccessoryError, Result};

pub const REPORT_SHORT: u8 = 0x10;
pub const REPORT_LONG: u8 = 0x11;
pub const SHORT_LEN: usize = 7;
pub const LONG_LEN: usize = 20;
pub const HIDPP20_ERROR: u8 = 0xFF;
pub const HIDPP10_ERROR: u8 = 0x8F;
pub const FEATURE_ROOT: u8 = 0x00;
pub const FEATURE_SET: u16 = 0x0001;
pub const DEFAULT_SW_ID: u8 = 0x0A;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportKind {
    Short,
    Long,
}

impl ReportKind {
    pub fn id(self) -> u8 {
        match self {
            ReportKind::Short => REPORT_SHORT,
            ReportKind::Long => REPORT_LONG,
        }
    }

    pub fn len(self) -> usize {
        match self {
            ReportKind::Short => SHORT_LEN,
            ReportKind::Long => LONG_LEN,
        }
    }

    pub fn param_capacity(self) -> usize {
        self.len() - 4
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidppPacket {
    pub kind: ReportKind,
    pub device_index: u8,
    pub feature_index: u8,
    pub function_id: u8,
    pub software_id: u8,
    pub params: Vec<u8>,
}

impl HidppPacket {
    pub fn request(
        kind: ReportKind,
        device_index: u8,
        feature_index: u8,
        function_id: u8,
        software_id: u8,
        params: &[u8],
    ) -> Result<Self> {
        if function_id > 0x0F {
            return Err(AccessoryError::Hidpp(format!(
                "function id {function_id} exceeds 4 bits"
            )));
        }
        if software_id == 0 || software_id > 0x0F {
            return Err(AccessoryError::Hidpp(format!(
                "software id {software_id} must be in 1..=15"
            )));
        }
        if params.len() > kind.param_capacity() {
            return Err(AccessoryError::Hidpp(format!(
                "payload of {} bytes exceeds {:?} capacity {}",
                params.len(),
                kind,
                kind.param_capacity()
            )));
        }
        Ok(Self {
            kind,
            device_index,
            feature_index,
            function_id,
            software_id,
            params: params.to_vec(),
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut buf = vec![0u8; self.kind.len()];
        buf[0] = self.kind.id();
        buf[1] = self.device_index;
        buf[2] = self.feature_index;
        buf[3] = (self.function_id << 4) | (self.software_id & 0x0F);
        let n = self.params.len().min(self.kind.param_capacity());
        buf[4..4 + n].copy_from_slice(&self.params[..n]);
        buf
    }

    pub fn decode(buf: &[u8]) -> Result<Self> {
        if buf.len() < SHORT_LEN {
            return Err(AccessoryError::Hidpp(format!(
                "packet too short: {} bytes",
                buf.len()
            )));
        }
        let kind = match buf[0] {
            REPORT_SHORT => ReportKind::Short,
            REPORT_LONG => ReportKind::Long,
            other => {
                return Err(AccessoryError::Hidpp(format!(
                    "unknown HID++ report id 0x{other:02X}"
                )))
            }
        };
        if buf.len() < kind.len() {
            return Err(AccessoryError::Hidpp(format!(
                "{:?} report truncated: {} < {}",
                kind,
                buf.len(),
                kind.len()
            )));
        }
        Ok(Self {
            kind,
            device_index: buf[1],
            feature_index: buf[2],
            function_id: buf[3] >> 4,
            software_id: buf[3] & 0x0F,
            params: buf[4..kind.len()].to_vec(),
        })
    }

    pub fn is_hidpp20_error(&self) -> bool {
        self.feature_index == HIDPP20_ERROR
    }

    pub fn is_hidpp10_error(&self) -> bool {
        self.feature_index == HIDPP10_ERROR
    }

    /// HID++ 2.0 error: `[id, dev, 0xFF, feature_index, function|sw, code, ...]`
    /// The original feature index occupies byte 3 as a full byte, not a packed nibble pair.
    pub fn hidpp20_error(&self) -> Option<(u8, u8, u8)> {
        if !self.is_hidpp20_error() || self.params.len() < 2 {
            return None;
        }
        let original_feature = (self.function_id << 4) | self.software_id;
        Some((original_feature, self.params[0] >> 4, self.params[1]))
    }

    pub fn matches_response(&self, request: &HidppPacket) -> bool {
        if self.device_index != request.device_index {
            return false;
        }
        if self.is_hidpp20_error() {
            if let Some((feat, func, _)) = self.hidpp20_error() {
                return feat == request.feature_index
                    && func == request.function_id
                    && (self.params[0] & 0x0F) == request.software_id;
            }
        }
        self.feature_index == request.feature_index
            && self.function_id == request.function_id
            && self.software_id == request.software_id
    }
}

pub fn encode_function_byte(function_id: u8, software_id: u8) -> u8 {
    (function_id << 4) | (software_id & 0x0F)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_long_hidpp20_request() {
        let pkt = HidppPacket::request(
            ReportKind::Long,
            0x02,
            0x00,
            0x00,
            DEFAULT_SW_ID,
            &[0x19, 0xB0],
        )
        .unwrap();
        let bytes = pkt.encode();
        assert_eq!(bytes.len(), LONG_LEN);
        assert_eq!(bytes[0], REPORT_LONG);
        assert_eq!(bytes[1], 0x02);
        assert_eq!(bytes[2], 0x00);
        assert_eq!(bytes[3], 0x0A);
        assert_eq!(&bytes[4..6], &[0x19, 0xB0]);
        assert!(bytes[6..].iter().all(|b| *b == 0));
    }

    #[test]
    fn encodes_short_report() {
        let pkt = HidppPacket::request(
            ReportKind::Short,
            0xFF,
            0x00,
            0x01,
            0x01,
            &[0x00, 0x00, 0x5A],
        )
        .unwrap();
        let bytes = pkt.encode();
        assert_eq!(bytes, vec![0x10, 0xFF, 0x00, 0x11, 0x00, 0x00, 0x5A]);
    }

    #[test]
    fn roundtrip_decode() {
        let original =
            HidppPacket::request(ReportKind::Long, 0x01, 0x0B, 0x04, 0x0A, &[0x05]).unwrap();
        let decoded = HidppPacket::decode(&original.encode()).unwrap();
        assert_eq!(decoded.kind, ReportKind::Long);
        assert_eq!(decoded.device_index, 0x01);
        assert_eq!(decoded.feature_index, 0x0B);
        assert_eq!(decoded.function_id, 0x04);
        assert_eq!(decoded.software_id, 0x0A);
        assert_eq!(decoded.params[0], 0x05);
    }

    #[test]
    fn rejects_zero_software_id() {
        let err = HidppPacket::request(ReportKind::Long, 1, 0, 0, 0, &[]).unwrap_err();
        assert!(err.to_string().contains("software id"));
    }

    #[test]
    fn parses_hidpp20_error_reply() {
        // 11 02 FF 0B 4A 05 ...
        let mut buf = vec![0u8; LONG_LEN];
        buf[0] = REPORT_LONG;
        buf[1] = 0x02;
        buf[2] = HIDPP20_ERROR;
        buf[3] = 0x0B;
        buf[4] = 0x4A;
        buf[5] = 0x05;
        let pkt = HidppPacket::decode(&buf).unwrap();
        assert!(pkt.is_hidpp20_error());
        assert_eq!(pkt.hidpp20_error(), Some((0x0B, 0x04, 0x05)));

        let req = HidppPacket::request(ReportKind::Long, 0x02, 0x0B, 0x04, 0x0A, &[]).unwrap();
        assert!(pkt.matches_response(&req));
    }

    #[test]
    fn function_byte_packs_nibbles() {
        assert_eq!(encode_function_byte(2, 5), 0x25);
        assert_eq!(encode_function_byte(0, 0x0A), 0x0A);
    }
}
