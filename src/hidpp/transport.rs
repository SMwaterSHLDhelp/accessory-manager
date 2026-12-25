//! HID++ request/response transport over Linux hidraw.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::error::{AccessoryError, Result};
use crate::hidpp::packet::{
    HidppPacket, ReportKind, DEFAULT_SW_ID, LONG_LEN, REPORT_LONG, REPORT_SHORT, SHORT_LEN,
};

pub trait HidppTransport {
    fn request(
        &mut self,
        device_index: u8,
        feature_index: u8,
        function_id: u8,
        params: &[u8],
        long: bool,
    ) -> Result<HidppPacket>;

    fn software_id(&self) -> u8 {
        DEFAULT_SW_ID
    }
}

pub struct HidrawTransport {
    path: PathBuf,
    file: File,
    software_id: u8,
    timeout: Duration,
    prefer_long: bool,
}

impl HidrawTransport {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::open_with(path, DEFAULT_SW_ID, false)
    }

    pub fn open_with(path: impl AsRef<Path>, software_id: u8, prefer_long: bool) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    AccessoryError::Permission(format!(
                        "cannot open {} for HID++ I/O (install udev rules)",
                        path.display()
                    ))
                } else {
                    AccessoryError::Io(e)
                }
            })?;
        set_nonblocking(&file)?;
        Ok(Self {
            path,
            file,
            software_id,
            timeout: Duration::from_millis(800),
            prefer_long,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn drain(&mut self) {
        let mut buf = [0u8; 64];
        for _ in 0..64 {
            match self.file.read(&mut buf) {
                Ok(0) => break,
                Ok(_) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
    }

    fn write_packet(&mut self, packet: &HidppPacket) -> Result<()> {
        let bytes = packet.encode();
        self.file.write_all(&bytes)?;
        Ok(())
    }

    fn read_matching(&mut self, request: &HidppPacket) -> Result<HidppPacket> {
        let deadline = Instant::now() + self.timeout;
        let mut buf = [0u8; 64];
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(AccessoryError::Hidpp(format!(
                    "timeout waiting for HID++ reply on {}",
                    self.path.display()
                )));
            }
            let fd = self.file.as_raw_fd();
            let mut pollfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let timeout_ms = remaining.as_millis().min(i32::MAX as u128) as i32;
            let rc = unsafe { libc::poll(&mut pollfd, 1, timeout_ms) };
            if rc == 0 {
                continue;
            }
            if rc < 0 {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(AccessoryError::Hidpp(format!("poll failed: {err}")));
            }
            match self.file.read(&mut buf) {
                Ok(n) if n >= SHORT_LEN => {
                    if buf[0] != REPORT_SHORT && buf[0] != REPORT_LONG {
                        continue;
                    }
                    let slice = if buf[0] == REPORT_LONG {
                        if n < LONG_LEN {
                            continue;
                        }
                        &buf[..LONG_LEN]
                    } else {
                        &buf[..SHORT_LEN.min(n)]
                    };
                    let reply = HidppPacket::decode(slice)?;
                    if reply.matches_response(request) {
                        if let Some((feat, func, code)) = reply.hidpp20_error() {
                            return Err(AccessoryError::HidppProtocol {
                                feature: feat,
                                function: func,
                                code,
                            });
                        }
                        return Ok(reply);
                    }
                }
                Ok(_) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(e) => return Err(e.into()),
            }
        }
    }
}

impl HidppTransport for HidrawTransport {
    fn request(
        &mut self,
        device_index: u8,
        feature_index: u8,
        function_id: u8,
        params: &[u8],
        long: bool,
    ) -> Result<HidppPacket> {
        self.drain();
        let kind = if long || self.prefer_long || params.len() > 3 {
            ReportKind::Long
        } else {
            ReportKind::Short
        };
        let packet = HidppPacket::request(
            kind,
            device_index,
            feature_index,
            function_id,
            self.software_id,
            params,
        )?;
        self.write_packet(&packet)?;
        self.read_matching(&packet)
    }

    fn software_id(&self) -> u8 {
        self.software_id
    }
}

fn set_nonblocking(file: &File) -> Result<()> {
    let fd = file.as_raw_fd();
    let flags = nix::fcntl::fcntl(fd, nix::fcntl::FcntlArg::F_GETFL)
        .map_err(|e| AccessoryError::Hidpp(format!("fcntl GETFL: {e}")))?;
    let mut oflags = nix::fcntl::OFlag::from_bits_truncate(flags);
    oflags.insert(nix::fcntl::OFlag::O_NONBLOCK);
    nix::fcntl::fcntl(fd, nix::fcntl::FcntlArg::F_SETFL(oflags))
        .map_err(|e| AccessoryError::Hidpp(format!("fcntl SETFL: {e}")))?;
    Ok(())
}

/// In-memory transport used by unit tests for feature discovery.
#[derive(Default)]
pub struct MockTransport {
    pub software_id: u8,
    pub features: Vec<MockFeature>,
    pub log: Vec<(u8, u8, u8, Vec<u8>)>,
}

#[derive(Clone)]
pub struct MockFeature {
    pub index: u8,
    pub id: u16,
    pub version: u8,
    pub flags: u8,
    pub handler: fn(u8, &[u8]) -> Vec<u8>,
}

impl MockTransport {
    pub fn mx_master_4_sample() -> Self {
        fn empty(_fn: u8, _p: &[u8]) -> Vec<u8> {
            vec![0; 16]
        }
        fn feature_set(function: u8, params: &[u8]) -> Vec<u8> {
            match function {
                0 => {
                    let mut r = vec![0; 16];
                    r[0] = 5; // count excluding root; sample table below has 5 extra
                    r
                }
                1 => {
                    let idx = params.first().copied().unwrap_or(0);
                    let table = [
                        (0u8, 0x0000u16, 0u8, 0u8),
                        (1, 0x0001, 2, 0),
                        (2, 0x1004, 5, 0),
                        (3, 0x19B0, 0, 0),
                        (4, 0x2111, 0, 0),
                        (5, 0x2201, 2, 0),
                    ];
                    let mut r = vec![0; 16];
                    if let Some((_, id, ver, flags)) = table.iter().find(|(i, ..)| *i == idx) {
                        r[0] = (*id >> 8) as u8;
                        r[1] = (*id & 0xFF) as u8;
                        r[2] = *flags;
                        r[3] = *ver;
                    }
                    r
                }
                _ => vec![0; 16],
            }
        }
        fn root(function: u8, params: &[u8]) -> Vec<u8> {
            let mut r = vec![0; 16];
            match function {
                0 => {
                    let id = u16::from_be_bytes([
                        params.first().copied().unwrap_or(0),
                        params.get(1).copied().unwrap_or(0),
                    ]);
                    let table = [
                        (0x0001u16, 1u8, 2u8, 0u8),
                        (0x1004, 2, 5, 0),
                        (0x19B0, 3, 0, 0),
                        (0x2111, 4, 0, 0),
                        (0x2201, 5, 2, 0),
                    ];
                    if let Some((_, idx, ver, flags)) = table.iter().find(|(fid, ..)| *fid == id) {
                        r[0] = *idx;
                        r[1] = *flags;
                        r[2] = *ver;
                    }
                }
                1 => {
                    r[0] = 4;
                    r[1] = 5;
                    r[2] = params.get(2).copied().unwrap_or(0);
                }
                _ => {}
            }
            r
        }
        Self {
            software_id: DEFAULT_SW_ID,
            features: vec![
                MockFeature {
                    index: 0,
                    id: 0x0000,
                    version: 0,
                    flags: 0,
                    handler: root,
                },
                MockFeature {
                    index: 1,
                    id: 0x0001,
                    version: 2,
                    flags: 0,
                    handler: feature_set,
                },
                MockFeature {
                    index: 2,
                    id: 0x1004,
                    version: 5,
                    flags: 0,
                    handler: empty,
                },
                MockFeature {
                    index: 3,
                    id: 0x19B0,
                    version: 0,
                    flags: 0,
                    handler: empty,
                },
                MockFeature {
                    index: 4,
                    id: 0x2111,
                    version: 0,
                    flags: 0,
                    handler: empty,
                },
                MockFeature {
                    index: 5,
                    id: 0x2201,
                    version: 2,
                    flags: 0,
                    handler: empty,
                },
            ],
            log: Vec::new(),
        }
    }
}

impl HidppTransport for MockTransport {
    fn request(
        &mut self,
        _device_index: u8,
        feature_index: u8,
        function_id: u8,
        params: &[u8],
        long: bool,
    ) -> Result<HidppPacket> {
        self.log.push((
            feature_index,
            function_id,
            self.software_id,
            params.to_vec(),
        ));
        let feature = self
            .features
            .iter()
            .find(|f| f.index == feature_index)
            .ok_or_else(|| AccessoryError::HidppProtocol {
                feature: feature_index,
                function: function_id,
                code: 0x09,
            })?;
        let mut payload = (feature.handler)(function_id, params);
        payload.resize(16, 0);
        Ok(HidppPacket {
            kind: if long {
                ReportKind::Long
            } else {
                ReportKind::Short
            },
            device_index: _device_index,
            feature_index,
            function_id,
            software_id: self.software_id,
            params: payload,
        })
    }

    fn software_id(&self) -> u8 {
        if self.software_id == 0 {
            DEFAULT_SW_ID
        } else {
            self.software_id
        }
    }
}
