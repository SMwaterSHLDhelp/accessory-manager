use thiserror::Error;

#[derive(Debug, Error)]
pub enum AccessoryError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("HID++ error: {0}")]
    Hidpp(String),
    #[error("HID++ protocol error code {code} (feature 0x{feature:02X}, function {function})")]
    HidppProtocol { feature: u8, function: u8, code: u8 },
    #[error("device not found: {0}")]
    NotFound(String),
    #[error("permission denied: {0}")]
    Permission(String),
    #[error("plugin error: {0}")]
    Plugin(String),
    #[error("profile error: {0}")]
    Profile(String),
    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, AccessoryError>;
