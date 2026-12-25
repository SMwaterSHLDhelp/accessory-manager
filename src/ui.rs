//! egui desktop interface: sidebar, device panels, permissions, inspector.

use std::time::Duration;

use eframe::egui::{self, Color32, RichText, ScrollArea, Stroke, Vec2};

use crate::hidpp::features::{control_name, FeatureMap};
use crate::permissions::{export_rules, udev_rules, UDEV_RULES_FILENAME};
use crate::plugin::DevicePlugin;
use crate::runtime::Runtime;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    MxMaster4,
    Scuf,
    Permissions,
    Settings,
}

pub struct AccessoryApp {
    runtime: Runtime,
    page: Page,
    profile_name: String,
    inspector_feature: String,
    inspector_function: String,
    inspector_params: String,
    rules_export_msg: String,
    last_error: String,
    background: bool,
}

impl AccessoryApp {
    pub fn new(runtime: Runtime, background: bool) -> Self {
        Self {
            runtime,
            page: Page::MxMaster4,
            profile_name: "default".into(),
            inspector_feature: "19B0".into(),
            inspector_function: "0".into(),
            inspector_params: String::new(),
            rules_export_msg: String::new(),
            last_error: String::new(),
            background,
        }
    }
}

impl eframe::App for AccessoryApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.runtime.tick();
        ctx.request_repaint_after(Duration::from_millis(250));

        egui::SidePanel::left("sidebar")
            .exact_width(260.0)
            .show(ctx, |ui| {
                ui.add_space(12.0);
                ui.label(RichText::new("Accessory Manager").size(20.0).strong());
                ui.label(
                    RichText::new("Linux control for vendor-locked gear")
                        .color(Color32::from_gray(160)),
                );
                ui.add_space(16.0);
                device_row(
                    ui,
                    &mut self.page,
                    Page::MxMaster4,
                    "Logitech MX Master 4",
                    &self.runtime.mx_status(),
                );
                device_row(
                    ui,
                    &mut self.page,
                    Page::Scuf,
                    "SCUF Envision Pro",
                    &self.runtime.scuf_status(),
                );
                ui.add_space(12.0);
                ui.separator();
                if ui
                    .selectable_label(self.page == Page::Permissions, "Linux permissions")
                    .clicked()
                {
                    self.page = Page::Permissions;
                }
                if ui
                    .selectable_label(self.page == Page::Settings, "Profiles & background")
                    .clicked()
                {
                    self.page = Page::Settings;
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!(
                            "{} hidraw node(s) visible",
                            self.runtime.permissions.hidraw.len()
                        ))
                        .small()
                        .color(Color32::from_gray(140)),
                    );
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            if !self.last_error.is_empty() {
                ui.colored_label(Color32::from_rgb(220, 80, 80), &self.last_error);
            }
            match self.page {
                Page::MxMaster4 => self.mx_panel(ui),
                Page::Scuf => self.scuf_panel(ui),
                Page::Permissions => self.permissions_panel(ui),
                Page::Settings => self.settings_panel(ui),
            }
        });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.runtime.mx.detach();
        self.runtime.scuf.detach();
        let _ = self.runtime.store.save(&self.runtime.config);
    }
}

impl AccessoryApp {
    fn mx_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Logitech MX Master 4");
        status_line(ui, &self.runtime.mx_status());
        if !self.runtime.mx.is_attached() {
            ui.label("Connect the mouse over a Logi Bolt receiver (046d:c548) or Bluetooth (046d:b042). HID++ 2.0 is spoken directly over /dev/hidraw.");
            return;
        }

        ScrollArea::vertical().show(ui, |ui| {
            let mut cfg = self.runtime.config.mx_master_4.clone();
            ui.group(|ui| {
                ui.label(RichText::new("Haptic feedback").strong());
                ui.checkbox(&mut cfg.haptic_enabled, "Enable haptics");
                ui.add(egui::Slider::new(&mut cfg.haptic_intensity, 0..=100).text("Intensity"));
                ui.horizontal(|ui| {
                    ui.label("Waveform");
                    ui.add(egui::DragValue::new(&mut cfg.haptic_waveform).range(0..=0x1B));
                    if ui.button("Test pulse").clicked() {
                        self.runtime.config.mx_master_4 = cfg.clone();
                        if let Err(e) = self.runtime.mx.test_haptic_pulse() {
                            self.last_error = e.to_string();
                        }
                    }
                });
                ui.checkbox(&mut cfg.haptic_on_connect, "Pulse on connect");
                ui.checkbox(&mut cfg.haptic_on_dpi, "Pulse on DPI change");
                ui.checkbox(&mut cfg.haptic_on_smartshift, "Pulse on SmartShift change");
                if self.runtime.mx.haptic().supported {
                    ui.label(format!(
                        "Feature 0x{:04X} · live intensity {}",
                        self.runtime.mx.haptic().feature_id,
                        self.runtime.mx.haptic().intensity
                    ));
                } else {
                    ui.label("Haptic feature 0x19B0 / 0x0B4E was not reported. Use the inspector to probe undocumented IDs.");
                }
            });

            ui.group(|ui| {
                ui.label(RichText::new("Pointer & wheels").strong());
                let dpi_values = self.runtime.mx.dpi().values.clone();
                if dpi_values.is_empty() {
                    ui.add(egui::Slider::new(&mut cfg.dpi, 200..=8000).text("DPI"));
                } else {
                    ui.add(egui::Slider::new(&mut cfg.dpi, *dpi_values.first().unwrap()..=*dpi_values.last().unwrap()).text("DPI"));
                }
                ui.checkbox(&mut cfg.smartshift_ratchet, "SmartShift ratchet mode");
                ui.add(
                    egui::Slider::new(&mut cfg.smartshift_threshold, 1..=50)
                        .text("Auto-disengage threshold"),
                );
                ui.add(egui::Slider::new(&mut cfg.smartshift_torque, 1..=100).text("Ratchet torque"));
                ui.checkbox(&mut cfg.hires_wheel, "HiRes wheel");
                ui.checkbox(&mut cfg.invert_wheel, "Invert scroll wheel");
                ui.checkbox(&mut cfg.invert_thumbwheel, "Invert thumb wheel");
                ui.checkbox(&mut cfg.divert_thumbwheel, "Divert thumb wheel to HID++");
            });

            ui.group(|ui| {
                ui.label(RichText::new("Button / gesture remapping (0x1B04)").strong());
                let controls = self.runtime.mx.controls().to_vec();
                if controls.is_empty() {
                    ui.label("No reprogrammable controls reported.");
                }
                for control in controls.iter().filter(|c| c.reprogrammable) {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "{} (CID 0x{:04X})",
                            control_name(control.cid),
                            control.cid
                        ));
                        let mut target = cfg
                            .button_remaps
                            .iter()
                            .find(|r| r.cid == control.cid)
                            .map(|r| r.target)
                            .unwrap_or(control.cid);
                        let before = target;
                        egui::ComboBox::from_id_salt(format!("cid-{}", control.cid))
                            .selected_text(format!("{} (0x{:04X})", control_name(target), target))
                            .show_ui(ui, |ui| {
                                for other in &controls {
                                    ui.selectable_value(
                                        &mut target,
                                        other.cid,
                                        format!("{} (0x{:04X})", control_name(other.cid), other.cid),
                                    );
                                }
                            });
                        if target != before {
                            cfg.button_remaps.retain(|r| r.cid != control.cid);
                            cfg.button_remaps.push(crate::profiles::ButtonRemap {
                                cid: control.cid,
                                target,
                            });
                        }
                    });
                }
            });

            if ui.button("Apply to mouse").clicked() {
                let dpi_changed = cfg.dpi != self.runtime.config.mx_master_4.dpi;
                let ss_changed = cfg.smartshift_ratchet != self.runtime.config.mx_master_4.smartshift_ratchet;
                self.runtime.config.mx_master_4 = cfg.clone();
                if let Err(e) = self.runtime.save_config() {
                    self.last_error = e.to_string();
                } else {
                    self.last_error.clear();
                    if cfg.haptic_enabled && dpi_changed && cfg.haptic_on_dpi {
                        let _ = self.runtime.mx.test_haptic_pulse();
                    }
                    if cfg.haptic_enabled && ss_changed && cfg.haptic_on_smartshift {
                        let _ = self.runtime.mx.test_haptic_pulse();
                    }
                }
            }

            ui.add_space(12.0);
            self.inspector(ui);
        });
    }

    fn inspector(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.label(RichText::new("HID++ Feature Inspector").strong());
            ui.label("Every HID++ 2.0 feature reported by the connected mouse. Send diagnostic reads to inspect undocumented haptic IDs live.");
            if let Some(map) = self.runtime.mx.feature_map() {
                feature_table(ui, map);
            }
            ui.horizontal(|ui| {
                ui.label("Feature ID");
                ui.text_edit_singleline(&mut self.inspector_feature);
                ui.label("Function");
                ui.text_edit_singleline(&mut self.inspector_function);
                ui.label("Params hex");
                ui.text_edit_singleline(&mut self.inspector_params);
                if ui.button("Send read").clicked() {
                    match parse_inspector(
                        &self.inspector_feature,
                        &self.inspector_function,
                        &self.inspector_params,
                    ) {
                        Ok((fid, func, params)) => {
                            match self.runtime.mx.inspector_read(fid, func, &params) {
                                Ok(_) => self.last_error.clear(),
                                Err(e) => self.last_error = e.to_string(),
                            }
                        }
                        Err(e) => self.last_error = e,
                    }
                }
            });
            ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                for entry in self.runtime.mx.inspector_log().iter().rev() {
                    let line = if let Some(err) = &entry.error {
                        format!(
                            "0x{:04X} idx {} fn {} req [{}] ERROR {err}",
                            entry.feature_id,
                            entry.feature_index,
                            entry.function_id,
                            hex_bytes(&entry.request)
                        )
                    } else {
                        format!(
                            "0x{:04X} idx {} fn {} req [{}] → [{}]",
                            entry.feature_id,
                            entry.feature_index,
                            entry.function_id,
                            hex_bytes(&entry.request),
                            hex_bytes(&entry.response)
                        )
                    };
                    ui.monospace(line);
                }
            });
        });
    }

    fn scuf_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("SCUF Envision Pro Wireless");
        status_line(ui, &self.runtime.scuf_status());
        ui.label("Userspace bridge: grab the physical pad with EVIOCGRAB and emit a virtual Xbox 360 controller (045e:028e) through /dev/uinput.");
        ui.add_space(8.0);
        let mut cfg = self.runtime.config.scuf.clone();
        ui.checkbox(&mut cfg.enabled, "Enable Xbox 360 bridge");
        ui.checkbox(&mut cfg.swap_ab, "Swap A/B");
        ui.add(egui::Slider::new(&mut cfg.deadzone, 0.0..=0.4).text("Stick deadzone"));
        ui.checkbox(&mut cfg.auto_reconnect, "Hotplug auto-reconnect");
        ui.checkbox(
            &mut cfg.sdl_ignore,
            "Hide the physical pad from Steam/SDL (SDL_GAMECONTROLLER_IGNORE_DEVICES)",
        );
        let ignore = crate::mapping::sdl_ignore_devices(&crate::discovery::scuf_ids());
        ui.horizontal(|ui| {
            ui.monospace(format!("SDL_GAMECONTROLLER_IGNORE_DEVICES={ignore}"));
            if ui.button("Copy").clicked() {
                ui.output_mut(|o| {
                    o.copied_text = format!("SDL_GAMECONTROLLER_IGNORE_DEVICES={ignore}")
                });
            }
        });
        ui.label(
            "Supported IDs: Wireless Receiver V2 1b1c:3a08 · Wired V2 1b1c:3a05 · V1 2e95:434b",
        );
        if ui.button("Apply bridge settings").clicked() {
            self.runtime.config.scuf = cfg;
            if let Err(e) = self.runtime.save_config() {
                self.last_error = e.to_string();
            } else {
                self.last_error.clear();
            }
        }
        ui.add_space(8.0);
        ui.label("Verified mapping: X=BTN_C, Y=BTN_NORTH, LB/RB=BTN_WEST/BTN_Z, View/Menu=BTN_TL/BTN_TR, L3/R3=BTN_TL2/BTN_TR2, Guide=BTN_SELECT, right stick=ABS_Z/ABS_RZ, triggers=ABS_RX/ABS_RY (10-bit), D-pad=hat.");
    }

    fn permissions_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Linux permissions / udev helper");
        let report = &self.runtime.permissions;
        ui.label(format!(
            "hidraw access: {}",
            if report.hidraw_ok {
                "available"
            } else {
                "blocked for this user"
            }
        ));
        ui.label(format!(
            "/dev/uinput: {}",
            if report.uinput_ok {
                "writable"
            } else if report.uinput.exists {
                "present but not writable"
            } else {
                "missing (modprobe uinput)"
            }
        ));
        ui.add_space(6.0);
        for node in &report.hidraw {
            ui.monospace(format!(
                "{}  read={} write={}",
                node.path.display(),
                node.readable,
                node.writable
            ));
        }
        ui.add_space(10.0);
        ui.label("Copy or export this udev rules file, then install it as /etc/udev/rules.d/99-accessory-manager.rules:");
        let rules = udev_rules();
        ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
            ui.monospace(&rules);
        });
        ui.horizontal(|ui| {
            if ui.button("Copy rules").clicked() {
                ui.output_mut(|o| o.copied_text = rules.clone());
            }
            if ui.button("Export 99-accessory-manager.rules").clicked() {
                let dest = self.runtime.store.root().join(UDEV_RULES_FILENAME);
                match export_rules(&dest) {
                    Ok(()) => {
                        self.rules_export_msg = format!("Wrote {}", dest.display());
                    }
                    Err(e) => self.rules_export_msg = e.to_string(),
                }
            }
        });
        if !self.rules_export_msg.is_empty() {
            ui.label(&self.rules_export_msg);
        }
        ui.add_space(8.0);
        ui.monospace("sudo cp ~/.config/accessory-manager/99-accessory-manager.rules /etc/udev/rules.d/\nsudo udevadm control --reload-rules && sudo udevadm trigger\nsudo modprobe uinput");
    }

    fn settings_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Profiles & background mode");
        ui.checkbox(&mut self.runtime.config.autostart, "Start at login");
        ui.checkbox(
            &mut self.runtime.config.start_in_background,
            "Launch in background / tray-ready mode",
        );
        ui.checkbox(
            &mut self.runtime.config.close_to_tray,
            "Keep running when the window is closed",
        );
        ui.horizontal(|ui| {
            ui.label("Profile name");
            ui.text_edit_singleline(&mut self.profile_name);
            if ui.button("Save profile").clicked() {
                match self
                    .runtime
                    .store
                    .save_named_profile(&self.profile_name, &self.runtime.config)
                {
                    Ok(path) => self.last_error = format!("Saved {}", path.display()),
                    Err(e) => self.last_error = e.to_string(),
                }
            }
            if ui.button("Restore profile").clicked() {
                match self.runtime.store.load_named_profile(&self.profile_name) {
                    Ok(cfg) => {
                        self.runtime.config = cfg;
                        let _ = self.runtime.save_config();
                    }
                    Err(e) => self.last_error = e.to_string(),
                }
            }
        });
        if let Ok(names) = self.runtime.store.list_profiles() {
            ui.label(format!("Saved profiles: {}", names.join(", ")));
        }
        if ui.button("Save current settings").clicked() {
            if let Err(e) = self.runtime.save_config() {
                self.last_error = e.to_string();
            }
        }
        ui.add_space(8.0);
        ui.label("Launch with --background to keep bridges and HID++ sessions alive without opening the window. A tray icon is registered when the desktop provides a StatusNotifier host.");
        if self.background {
            ui.label("Currently running in background mode.");
        }
    }
}

fn device_row(
    ui: &mut egui::Ui,
    page: &mut Page,
    target: Page,
    title: &str,
    status: &crate::plugin::DeviceStatus,
) {
    let selected = *page == target;
    let fill = if selected {
        Color32::from_rgb(36, 48, 72)
    } else {
        Color32::from_rgb(28, 30, 36)
    };
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(50, 54, 64)))
        .inner_margin(10.0)
        .show(ui, |ui| {
            if ui
                .selectable_label(selected, RichText::new(title).strong())
                .clicked()
            {
                *page = target;
            }
            ui.horizontal(|ui| {
                badge(
                    ui,
                    if status.connected {
                        "Connected"
                    } else {
                        "Offline"
                    },
                    if status.connected {
                        Color32::from_rgb(46, 160, 90)
                    } else {
                        Color32::from_rgb(90, 90, 96)
                    },
                );
                if let Some(pct) = status.battery_percent {
                    badge(
                        ui,
                        &format!("{pct}%"),
                        if pct < 20 {
                            Color32::from_rgb(200, 80, 70)
                        } else {
                            Color32::from_rgb(70, 120, 200)
                        },
                    );
                }
            });
        });
    ui.add_space(8.0);
}

fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::none()
        .fill(color)
        .inner_margin(Vec2::new(6.0, 2.0))
        .rounding(4.0)
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(Color32::WHITE));
        });
}

fn status_line(ui: &mut egui::Ui, status: &crate::plugin::DeviceStatus) {
    ui.label(&status.detail);
    ui.add_space(8.0);
}

fn feature_table(ui: &mut egui::Ui, map: &FeatureMap) {
    ui.label(format!(
        "Protocol HID++ {}.{} · {} features",
        map.protocol_major,
        map.protocol_minor,
        map.features.len()
    ));
    egui::Grid::new("features").striped(true).show(ui, |ui| {
        ui.strong("Index");
        ui.strong("ID");
        ui.strong("Name");
        ui.strong("Ver");
        ui.strong("Flags");
        ui.end_row();
        for feat in &map.features {
            ui.monospace(format!("{}", feat.index));
            ui.monospace(format!("0x{:04X}", feat.id));
            ui.label(feat.name());
            ui.label(format!("{}", feat.version));
            ui.monospace(format!("0x{:02X}", feat.flags));
            ui.end_row();
        }
    });
}

fn hex_bytes(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_inspector(
    feature: &str,
    function: &str,
    params: &str,
) -> Result<(u16, u8, Vec<u8>), String> {
    let fid = u16::from_str_radix(feature.trim().trim_start_matches("0x"), 16)
        .map_err(|_| "feature ID must be hex".to_string())?;
    let func: u8 = function
        .trim()
        .parse()
        .map_err(|_| "function must be a decimal 0-15".to_string())?;
    let mut out = Vec::new();
    for tok in params.split(|c: char| c.is_whitespace() || c == ',') {
        if tok.is_empty() {
            continue;
        }
        let b = u8::from_str_radix(tok.trim_start_matches("0x"), 16)
            .map_err(|_| format!("bad param byte {tok}"))?;
        out.push(b);
    }
    Ok((fid, func, out))
}
