//! System tray initialization with a graceful fallback.
//!
//! `tray-icon` loads `libayatana-appindicator3` / `libappindicator3` through
//! `libappindicator-sys`, which panics if those libraries cannot be opened.
//! Accessory Manager must keep launching the main GUI when the tray is missing
//! or ABI-incompatible with the host.

use std::panic::{catch_unwind, AssertUnwindSafe};

use log::warn;

/// Create the desktop tray icon, or return `None` after logging a warning.
pub fn init_tray() -> Option<tray_icon::TrayIcon> {
    init_tray_with(try_build_tray)
}

/// Run tray creation and convert load/init failures (including panics) into `None`.
pub fn init_tray_with<T, E, F>(create: F) -> Option<T>
where
    E: std::fmt::Display,
    F: FnOnce() -> Result<T, E>,
{
    // libappindicator-sys panics on dlopen failure. Catch that without printing a
    // crash backtrace so a missing tray never looks like a fatal GUI abort.
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let outcome = catch_unwind(AssertUnwindSafe(create));
    std::panic::set_hook(previous_hook);

    match outcome {
        Ok(Ok(tray)) => Some(tray),
        Ok(Err(err)) => {
            warn!("system tray unavailable ({err}); continuing without a tray icon");
            None
        }
        Err(payload) => {
            warn!(
                "system tray failed to initialize ({}); continuing without a tray icon",
                panic_message(&payload)
            );
            None
        }
    }
}

fn try_build_tray() -> Result<tray_icon::TrayIcon, String> {
    let icon = tray_icon_image().ok_or_else(|| "failed to decode tray icon".to_string())?;
    tray_icon::TrayIconBuilder::new()
        .with_tooltip("Accessory Manager")
        .with_icon(icon)
        .build()
        .map_err(|err| err.to_string())
}

fn tray_icon_image() -> Option<tray_icon::Icon> {
    let png = include_bytes!("../packaging/accessory-manager.png");
    let image = image::load_from_memory(png).ok()?.into_rgba8();
    let (w, h) = image.dimensions();
    tray_icon::Icon::from_rgba(image.into_raw(), w, h).ok()
}

fn panic_message(payload: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(msg) = payload.downcast_ref::<&str>() {
        (*msg).to_string()
    } else if let Some(msg) = payload.downcast_ref::<String>() {
        msg.clone()
    } else {
        "panic while loading tray libraries".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::init_tray_with;

    #[test]
    fn tray_init_falls_back_when_creation_returns_error() {
        let tray: Option<()> =
            init_tray_with(|| Err("libayatana-appindicator3 failed to load".to_string()));
        assert!(tray.is_none());
    }

    #[test]
    fn tray_init_falls_back_when_creation_panics() {
        let tray: Option<()> = init_tray_with(|| -> Result<(), String> {
            panic!(
                "Failed to load ayatana-appindicator3 or appindicator3 dynamic library\n/lib64/libgio-2.0.so.0: undefined symbol: g_hash_table_get_values_as_ptr_array"
            );
        });
        assert!(tray.is_none());
    }

    #[test]
    fn tray_init_returns_handle_when_creation_succeeds() {
        let tray = init_tray_with(|| Ok::<_, String>("tray"));
        assert_eq!(tray, Some("tray"));
    }
}
