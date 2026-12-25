//! Low-level evdev grab and uinput Xbox 360 pad helpers.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::path::Path;

use crate::error::{AccessoryError, Result};
use crate::mapping::{
    ABS_HAT0X, ABS_HAT0Y, ABS_RX, ABS_RY, ABS_RZ, ABS_X, ABS_Y, ABS_Z, BTN_EAST, BTN_MODE,
    BTN_NORTH, BTN_SELECT, BTN_SOUTH, BTN_START, BTN_THUMBL, BTN_THUMBR, BTN_TL, BTN_TR, BTN_WEST,
    EV_ABS, EV_KEY, EV_SYN, STICK_MAX, STICK_MIN, SYN_REPORT, TRIGGER_DST_MAX, XBOX_NAME,
    XBOX_PRODUCT, XBOX_VENDOR, XBOX_VERSION,
};

const EVIOCGRAB: libc::Ioctl = 0x40044590;
const UI_SET_EVBIT: libc::Ioctl = 0x40045564;
const UI_SET_KEYBIT: libc::Ioctl = 0x40045565;
const UI_SET_ABSBIT: libc::Ioctl = 0x40045567;
const UI_DEV_CREATE: libc::Ioctl = 0x5501;
const UI_DEV_DESTROY: libc::Ioctl = 0x5502;
const UI_DEV_SETUP: libc::Ioctl = 0x405c5503;
const UI_ABS_SETUP: libc::Ioctl = 0x401c5504;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct InputEvent {
    pub time: libc::timeval,
    pub ev_type: u16,
    pub code: u16,
    pub value: i32,
}

#[repr(C)]
struct InputId {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
}

#[repr(C)]
struct UinputSetup {
    id: InputId,
    name: [u8; 80],
    ff_effects_max: u32,
}

#[repr(C)]
struct AbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

#[repr(C)]
struct UinputAbsSetup {
    code: u16,
    absinfo: AbsInfo,
}

pub struct EvdevDevice {
    file: File,
    grabbed: bool,
}

impl EvdevDevice {
    pub fn open(path: &Path) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    AccessoryError::Permission(format!("cannot open {}", path.display()))
                } else {
                    AccessoryError::Io(e)
                }
            })?;
        set_nonblocking(&file)?;
        Ok(Self {
            file,
            grabbed: false,
        })
    }

    pub fn grab(&mut self) -> Result<()> {
        ioctl_int(self.file.as_raw_fd(), EVIOCGRAB, 1)?;
        self.grabbed = true;
        Ok(())
    }

    pub fn ungrab(&mut self) {
        if self.grabbed {
            let _ = ioctl_int(self.file.as_raw_fd(), EVIOCGRAB, 0);
            self.grabbed = false;
        }
    }

    pub fn read_event(&mut self) -> Result<Option<InputEvent>> {
        let mut ev = InputEvent::default();
        let size = std::mem::size_of::<InputEvent>();
        let buf = unsafe { std::slice::from_raw_parts_mut(&mut ev as *mut _ as *mut u8, size) };
        match self.file.read(buf) {
            Ok(n) if n == size => Ok(Some(ev)),
            Ok(_) => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn fd(&self) -> i32 {
        self.file.as_raw_fd()
    }
}

impl Drop for EvdevDevice {
    fn drop(&mut self) {
        self.ungrab();
    }
}

pub struct UinputXboxPad {
    file: File,
}

impl UinputXboxPad {
    pub fn create() -> Result<Self> {
        let file = OpenOptions::new()
            .write(true)
            .open("/dev/uinput")
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    AccessoryError::Permission(
                        "cannot open /dev/uinput (install udev rules and load the uinput module)"
                            .into(),
                    )
                } else {
                    AccessoryError::Io(e)
                }
            })?;
        let fd = file.as_raw_fd();
        ioctl_int(fd, UI_SET_EVBIT, EV_KEY as i32)?;
        ioctl_int(fd, UI_SET_EVBIT, EV_ABS as i32)?;
        ioctl_int(fd, UI_SET_EVBIT, EV_SYN as i32)?;
        for key in [
            BTN_SOUTH, BTN_EAST, BTN_NORTH, BTN_WEST, BTN_TL, BTN_TR, BTN_SELECT, BTN_START,
            BTN_MODE, BTN_THUMBL, BTN_THUMBR,
        ] {
            ioctl_int(fd, UI_SET_KEYBIT, key as i32)?;
        }
        for abs in [
            ABS_X, ABS_Y, ABS_RX, ABS_RY, ABS_Z, ABS_RZ, ABS_HAT0X, ABS_HAT0Y,
        ] {
            ioctl_int(fd, UI_SET_ABSBIT, abs as i32)?;
        }

        for (code, min, max, flat) in [
            (ABS_X, STICK_MIN, STICK_MAX, 128),
            (ABS_Y, STICK_MIN, STICK_MAX, 128),
            (ABS_RX, STICK_MIN, STICK_MAX, 128),
            (ABS_RY, STICK_MIN, STICK_MAX, 128),
            (ABS_Z, 0, TRIGGER_DST_MAX, 0),
            (ABS_RZ, 0, TRIGGER_DST_MAX, 0),
            (ABS_HAT0X, -1, 1, 0),
            (ABS_HAT0Y, -1, 1, 0),
        ] {
            let setup = UinputAbsSetup {
                code,
                absinfo: AbsInfo {
                    value: 0,
                    minimum: min,
                    maximum: max,
                    fuzz: 16,
                    flat,
                    resolution: 0,
                },
            };
            ioctl_ptr(fd, UI_ABS_SETUP, &setup)?;
        }

        let mut setup = UinputSetup {
            id: InputId {
                bustype: 0x03,
                vendor: XBOX_VENDOR,
                product: XBOX_PRODUCT,
                version: XBOX_VERSION,
            },
            name: [0; 80],
            ff_effects_max: 0,
        };
        let name = XBOX_NAME.as_bytes();
        setup.name[..name.len()].copy_from_slice(name);
        ioctl_ptr(fd, UI_DEV_SETUP, &setup)?;
        ioctl_none(fd, UI_DEV_CREATE)?;
        Ok(Self { file })
    }

    pub fn emit(&mut self, ev_type: u16, code: u16, value: i32) -> Result<()> {
        let ev = InputEvent {
            time: libc::timeval {
                tv_sec: 0,
                tv_usec: 0,
            },
            ev_type,
            code,
            value,
        };
        let size = std::mem::size_of::<InputEvent>();
        let buf = unsafe { std::slice::from_raw_parts(&ev as *const _ as *const u8, size) };
        self.file.write_all(buf)?;
        Ok(())
    }

    pub fn syn(&mut self) -> Result<()> {
        self.emit(EV_SYN, SYN_REPORT, 0)
    }
}

impl Drop for UinputXboxPad {
    fn drop(&mut self) {
        let _ = ioctl_none(self.file.as_raw_fd(), UI_DEV_DESTROY);
    }
}

fn set_nonblocking(file: &File) -> Result<()> {
    let fd = file.as_raw_fd();
    let flags = nix::fcntl::fcntl(fd, nix::fcntl::FcntlArg::F_GETFL)
        .map_err(|e| AccessoryError::Message(format!("fcntl: {e}")))?;
    let mut oflags = nix::fcntl::OFlag::from_bits_truncate(flags);
    oflags.insert(nix::fcntl::OFlag::O_NONBLOCK);
    nix::fcntl::fcntl(fd, nix::fcntl::FcntlArg::F_SETFL(oflags))
        .map_err(|e| AccessoryError::Message(format!("fcntl: {e}")))?;
    Ok(())
}

fn ioctl_int(fd: i32, req: libc::Ioctl, value: i32) -> Result<()> {
    let rc = unsafe { libc::ioctl(fd, req, value) };
    if rc < 0 {
        Err(std::io::Error::last_os_error().into())
    } else {
        Ok(())
    }
}

fn ioctl_none(fd: i32, req: libc::Ioctl) -> Result<()> {
    let rc = unsafe { libc::ioctl(fd, req) };
    if rc < 0 {
        Err(std::io::Error::last_os_error().into())
    } else {
        Ok(())
    }
}

fn ioctl_ptr<T>(fd: i32, req: libc::Ioctl, value: &T) -> Result<()> {
    let rc = unsafe { libc::ioctl(fd, req, value as *const T) };
    if rc < 0 {
        Err(std::io::Error::last_os_error().into())
    } else {
        Ok(())
    }
}
