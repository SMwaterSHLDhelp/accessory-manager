use std::env;

use accessory_manager::runtime::Runtime;
use accessory_manager::tray::init_tray;
use accessory_manager::ui::AccessoryApp;

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args: Vec<String> = env::args().collect();
    let background = args.iter().any(|a| a == "--background" || a == "--tray");
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Accessory Manager\n\nUsage: accessory-manager [--background] [--help]\n\n  --background    Keep device bridges running without focusing the window\n"
        );
        return Ok(());
    }

    let runtime = Runtime::new().unwrap_or_else(|e| {
        eprintln!("failed to start Accessory Manager: {e}");
        std::process::exit(1);
    });

    let _tray = init_tray();

    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([900.0, 600.0])
        .with_title("Accessory Manager");
    if background {
        viewport = viewport.with_visible(false);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Accessory Manager",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(eframe::egui::Visuals::dark());
            Ok(Box::new(AccessoryApp::new(runtime, background)))
        }),
    )
}
