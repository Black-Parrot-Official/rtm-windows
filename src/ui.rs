use crate::db::{fmt_day, fmt_month, Db};
use crate::sampler::fmt_bytes;
use crate::settings::{set_autostart, Settings};
use crossbeam_channel::Receiver;
use eframe::egui;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tray_icon::TrayIcon;

#[cfg(windows)]
fn open_url(url: &str) -> std::io::Result<()> {
    std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn().map(|_| ())
}
#[cfg(not(windows))]
fn open_url(url: &str) -> std::io::Result<()> {
    std::process::Command::new("xdg-open").arg(url).spawn().map(|_| ())
}

pub struct Live {
    pub down_bps: u64,
    pub up_bps: u64,
}

pub struct App {
    pub db: Arc<Mutex<Db>>,
    pub live: Arc<Mutex<Live>>,
    pub settings: Settings,
    pub settings_shared: Arc<Mutex<Settings>>,
    pub settings_path: PathBuf,
    pub _rx: Receiver<()>,
    pub tab: Tab,
    pub _tray: TrayIcon,
    pub click_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub open_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub uninstall_confirm: bool,
}

#[derive(PartialEq, Clone, Copy)]
pub enum Tab { Live, History, Monthly, Appearance }

// Dark, professional palette. Keep consistent across tabs.
const BG: egui::Color32 = egui::Color32::from_rgb(18, 20, 26);
const PANEL: egui::Color32 = egui::Color32::from_rgb(26, 29, 38);
const CARD: egui::Color32 = egui::Color32::from_rgb(32, 36, 46);
const STROKE: egui::Color32 = egui::Color32::from_rgb(48, 54, 68);
const TEXT: egui::Color32 = egui::Color32::from_rgb(220, 225, 235);
const MUTED: egui::Color32 = egui::Color32::from_rgb(140, 150, 170);
const ACCENT: egui::Color32 = egui::Color32::from_rgb(100, 170, 255);

pub fn apply_theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.window_fill = BG;
    v.panel_fill = BG;
    v.extreme_bg_color = PANEL;
    v.faint_bg_color = CARD;
    v.override_text_color = Some(TEXT);
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, STROKE);
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, STROKE);
    v.widgets.hovered.bg_fill = egui::Color32::from_rgb(42, 48, 62);
    v.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(42, 48, 62);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, ACCENT);
    v.widgets.active.bg_fill = ACCENT.linear_multiply(0.35);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, ACCENT);
    v.selection.bg_fill = ACCENT.linear_multiply(0.45);
    v.selection.stroke = egui::Stroke::new(1.0_f32, ACCENT);
    v.window_rounding = 8.0.into();
    v.menu_rounding = 6.0.into();
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
        s.spacing.button_padding = egui::vec2(10.0, 6.0);
        s.spacing.window_margin = egui::Margin::same(0.0);
    });
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let [r, g, b, _] = BG.to_array();
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Nothing on screen to refresh while minimized without the overlay, so
        // don't schedule frames; tray/widget clicks call request_repaint().
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if !minimized || self.settings.overlay {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }

        // Show window when tray-thread or taskbar widget asks for it.
        let want_show = self.click_flag.swap(false, std::sync::atomic::Ordering::Relaxed)
            | self.open_flag.swap(false, std::sync::atomic::Ordering::Relaxed);
        if want_show {
            crate::taskbar::set_main_taskbar_tab(true);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }

        // Close → "hide" to tray when the setting is on. The installer handles
        // the running-exe lock via `CloseApplications=yes` in rtm.iss, so
        // minimize-to-tray no longer blocks upgrades.
        // Minimize + drop the taskbar button instead of Visible(false):
        // eframe 0.29 busy-loops a full CPU core when a repaint is due on a
        // hidden window (Windows never sends it WM_PAINT, so the loop stays in
        // ControlFlow::Poll). Minimized windows still get paints.
        if ctx.input(|i| i.viewport().close_requested()) && self.settings.minimize_to_tray {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            crate::taskbar::set_main_taskbar_tab(false);
        }

        let (d, u) = {
            let l = self.live.lock().unwrap();
            (l.down_bps, l.up_bps)
        };

        self.top_bar(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(16.0)))
            .show(ctx, |ui| {
                match self.tab {
                    Tab::Live => self.ui_live(ui, d, u),
                    Tab::History => self.ui_history(ui),
                    Tab::Monthly => self.ui_monthly(ui),
                    Tab::Appearance => self.ui_appearance(ui),
                }
            });

        if self.settings.overlay {
            self.show_overlay(ctx, d, u);
        }
    }
}

impl App {
    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("tabs")
            .frame(egui::Frame::none()
                .fill(PANEL)
                .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                .stroke(egui::Stroke::new(1.0_f32, STROKE)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("RTM").size(16.0).strong().color(ACCENT));
                    ui.add_space(14.0);
                    for (t, label) in [
                        (Tab::Live, "Live"),
                        (Tab::History, "History"),
                        (Tab::Monthly, "Monthly"),
                        (Tab::Appearance, "Settings"),
                    ] {
                        let selected = self.tab == t;
                        let txt = egui::RichText::new(label).size(13.0)
                            .color(if selected { TEXT } else { MUTED });
                        let r = ui.add(egui::SelectableLabel::new(selected, txt));
                        if r.clicked() { self.tab = t; }
                    }
                });
            });
    }

    fn stat_card(ui: &mut egui::Ui, title: &str, value: &str, color: egui::Color32) {
        egui::Frame::none()
            .fill(CARD)
            .stroke(egui::Stroke::new(1.0_f32, STROKE))
            .rounding(10.0)
            .inner_margin(egui::Margin::symmetric(18.0, 14.0))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(title).size(11.0).color(MUTED));
                    ui.add_space(2.0);
                    ui.label(egui::RichText::new(value).size(26.0).strong().color(color));
                });
            });
    }

    fn ui_live(&self, ui: &mut egui::Ui, d: u64, u_: u64) {
        if let Some(info) = crate::updater::available() {
            let banner = egui::Frame::none()
                .fill(egui::Color32::from_rgb(40, 60, 90))
                .stroke(egui::Stroke::new(1.0_f32, ACCENT))
                .rounding(8.0)
                .inner_margin(egui::Margin::symmetric(14.0, 10.0));
            banner.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Update available:")
                        .color(TEXT).strong());
                    ui.label(egui::RichText::new(format!("v{} → v{}",
                        crate::updater::CURRENT_VERSION, info.version))
                        .color(MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Download").clicked() {
                            let _ = open_url(&info.url);
                        }
                    });
                });
            });
            ui.add_space(10.0);
        }

        let dc = self.settings.down_color;
        let uc = self.settings.up_color;
        let dcol = egui::Color32::from_rgb(dc[0], dc[1], dc[2]);
        let ucol = egui::Color32::from_rgb(uc[0], uc[1], uc[2]);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            Self::stat_card(ui, "DOWNLOAD", &crate::sampler::fmt_rate(d), dcol);
            Self::stat_card(ui, "UPLOAD", &crate::sampler::fmt_rate(u_), ucol);
        });

        ui.add_space(14.0);

        let today = self.db.lock().unwrap().today().unwrap_or(crate::db::DayUsage {
            day: "".into(), rx_bytes: 0, tx_bytes: 0,
        });
        let avail = ui.available_width();
        egui::Frame::none()
            .fill(PANEL)
            .stroke(egui::Stroke::new(1.0_f32, STROKE))
            .rounding(10.0)
            .inner_margin(egui::Margin::symmetric(18.0, 14.0))
            .show(ui, |ui| {
                ui.set_min_width(avail - 36.0);
                ui.label(egui::RichText::new(format!("TODAY · {}", fmt_day(&today.day)))
                    .size(11.0).color(MUTED));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Downloaded").size(11.0).color(MUTED));
                        ui.label(egui::RichText::new(fmt_bytes(today.rx_bytes)).size(16.0).color(dcol));
                    });
                    ui.add_space(30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Uploaded").size(11.0).color(MUTED));
                        ui.label(egui::RichText::new(fmt_bytes(today.tx_bytes)).size(16.0).color(ucol));
                    });
                    ui.add_space(30.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Total").size(11.0).color(MUTED));
                        ui.label(egui::RichText::new(fmt_bytes(today.rx_bytes + today.tx_bytes))
                            .size(16.0).color(TEXT));
                    });
                });
            });
    }

    fn table_frame<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) {
        ui.label(egui::RichText::new(title).size(11.0).color(MUTED));
        ui.add_space(6.0);
        let avail = ui.available_width();
        egui::Frame::none()
            .fill(PANEL)
            .stroke(egui::Stroke::new(1.0_f32, STROKE))
            .rounding(10.0)
            .inner_margin(egui::Margin::same(12.0))
            .show(ui, |ui| {
                ui.set_min_width(avail - 24.0);
                add(ui);
            });
    }

    fn ui_history(&self, ui: &mut egui::Ui) {
        let rows = self.db.lock().unwrap().range(30).unwrap_or_default();
        Self::table_frame(ui, "LAST 30 DAYS", |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("history").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
                    for h in ["Date", "Download", "Upload", "Total"] {
                        ui.label(egui::RichText::new(h).size(11.0).color(MUTED).strong());
                    }
                    ui.end_row();
                    for r in rows {
                        ui.label(fmt_day(&r.day));
                        ui.label(fmt_bytes(r.rx_bytes));
                        ui.label(fmt_bytes(r.tx_bytes));
                        ui.label(egui::RichText::new(fmt_bytes(r.rx_bytes + r.tx_bytes)).strong());
                        ui.end_row();
                    }
                });
            });
        });
    }

    fn ui_monthly(&self, ui: &mut egui::Ui) {
        let rows = self.db.lock().unwrap().monthly().unwrap_or_default();
        Self::table_frame(ui, "MONTHLY", |ui| {
            egui::Grid::new("monthly").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
                for h in ["Month", "Download", "Upload", "Total"] {
                    ui.label(egui::RichText::new(h).size(11.0).color(MUTED).strong());
                }
                ui.end_row();
                for (m, rx, tx) in rows {
                    ui.label(fmt_month(&m));
                    ui.label(fmt_bytes(rx));
                    ui.label(fmt_bytes(tx));
                    ui.label(egui::RichText::new(fmt_bytes(rx + tx)).strong());
                    ui.end_row();
                }
            });
        });
    }

    fn section<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) {
        ui.label(egui::RichText::new(title).size(11.0).color(MUTED).strong());
        ui.add_space(4.0);
        let avail = ui.available_width();
        egui::Frame::none()
            .fill(PANEL)
            .stroke(egui::Stroke::new(1.0_f32, STROKE))
            .rounding(10.0)
            .inner_margin(egui::Margin::same(14.0))
            .show(ui, |ui| {
                ui.set_min_width(avail - 28.0); // frame inner margin on both sides
                add(ui);
            });
        ui.add_space(12.0);
    }

    fn ui_appearance(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
            let s = &mut self.settings;

            Self::section(ui, "TASKBAR WIDGET", |ui| {
                changed |= ui.add(egui::Slider::new(&mut s.widget_font, 8.0..=22.0).text("Font size")).changed();
                changed |= ui.add(egui::Slider::new(&mut s.widget_width, 80..=360).text("Width")).changed();
                changed |= ui.add(egui::Slider::new(&mut s.widget_offset_x, -400..=100).text("Offset X")).changed();
                changed |= ui.add(egui::Slider::new(&mut s.widget_offset_y, -20..=20).text("Offset Y")).changed();
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut s.widget_bold, "Bold").changed();
                    changed |= ui.checkbox(&mut s.widget_two_lines, "Two lines").changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Font face");
                    changed |= ui.text_edit_singleline(&mut s.widget_face).changed();
                });
            });

            Self::section(ui, "COLORS", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Download");
                    changed |= ui.color_edit_button_srgb(&mut s.down_color).changed();
                    ui.add_space(20.0);
                    ui.label("Upload");
                    changed |= ui.color_edit_button_srgb(&mut s.up_color).changed();
                });
            });

            Self::section(ui, "APP WINDOW", |ui| {
                changed |= ui.add(egui::Slider::new(&mut s.font_size, 10.0..=22.0).text("Base font size")).changed();
                changed |= ui.add(egui::Slider::new(&mut s.sample_ms, 250..=5000).text("Sample interval (ms)")).changed();
            });

            Self::section(ui, "FLOATING OVERLAY", |ui| {
                changed |= ui.checkbox(&mut s.overlay, "Show floating overlay").changed();
                changed |= ui.add(egui::Slider::new(&mut s.overlay_font, 10.0..=28.0).text("Overlay font size")).changed();
            });

            Self::section(ui, "UPDATES", |ui| {
                let status = crate::updater::status();
                let (label, color) = match &status {
                    crate::updater::Status::NeverChecked =>
                        ("Not checked yet".to_string(), MUTED),
                    crate::updater::Status::Checking =>
                        ("Checking GitHub…".to_string(), MUTED),
                    crate::updater::Status::UpToDate =>
                        (format!("Up to date (v{})", crate::updater::CURRENT_VERSION), TEXT),
                    crate::updater::Status::UpdateAvailable(info) =>
                        (format!("Update available: v{} → v{}", crate::updater::CURRENT_VERSION, info.version), ACCENT),
                    crate::updater::Status::Error(e) =>
                        (format!("Check failed: {}", e), egui::Color32::from_rgb(230, 130, 130)),
                };

                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(label).color(color));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let checking = matches!(status, crate::updater::Status::Checking);
                        if ui.add_enabled(!checking, egui::Button::new("Check now")).clicked() {
                            crate::updater::check_in_background();
                        }
                    });
                });

                if let crate::updater::Status::UpdateAvailable(info) = &status {
                    ui.add_space(4.0);
                    if ui.button(format!("Download v{} from GitHub", info.version)).clicked() {
                        let _ = open_url(&info.url);
                    }
                }

                ui.add_space(6.0);
                changed |= ui.checkbox(&mut s.auto_check_updates, "Automatically check for updates on startup").changed();

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Open GitHub repository").clicked() {
                        let _ = open_url(crate::updater::REPO_URL);
                    }
                    if ui.button("Open releases page").clicked() {
                        let _ = open_url(crate::updater::RELEASES_URL);
                    }
                });
            });

            Self::section(ui, "BEHAVIOR", |ui| {
                changed |= ui.checkbox(&mut s.minimize_to_tray, "Hide to tray when closing window")
                    .on_hover_text("When on, pressing X hides the window. Quit via the tray icon menu.")
                    .changed();
                changed |= ui.checkbox(&mut s.show_over_fullscreen, "Show widget over fullscreen apps")
                    .on_hover_text("Off: widget hides when a fullscreen app (game, video) is active, so it doesn't get in the way. On: widget always stays on top.")
                    .changed();
                if ui.checkbox(&mut s.autostart, "Start with Windows").changed() {
                    let _ = set_autostart(s.autostart);
                    changed = true;
                }
            });

            Self::section(ui, "UNINSTALL", |ui| {
                ui.label(egui::RichText::new("Removes RTM from this PC. Your usage data under %LOCALAPPDATA%\\parroto\\RTM is kept.").size(11.0).color(MUTED));
                ui.add_space(4.0);
                if self.uninstall_confirm {
                    ui.colored_label(
                        egui::Color32::from_rgb(230, 130, 130),
                        "Uninstall RTM now?",
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Yes, uninstall").clicked() {
                            let _ = crate::settings::uninstall();
                            std::process::exit(0);
                        }
                        if ui.button("Cancel").clicked() {
                            self.uninstall_confirm = false;
                        }
                    });
                } else if ui.button("Uninstall RTM").clicked() {
                    self.uninstall_confirm = true;
                }
            });
        });

        if changed {
            let _ = self.settings.save(&self.settings_path);
            *self.settings_shared.lock().unwrap() = self.settings.clone();
        }
    }
}

impl App {
    fn show_overlay(&mut self, ctx: &egui::Context, down_bps: u64, up_bps: u64) {
        let pos = self.settings.overlay_pos;
        let font = self.settings.overlay_font;
        let dc = self.settings.down_color;
        let uc = self.settings.up_color;
        let settings_path = self.settings_path.clone();
        let saved_pos = std::sync::Arc::new(std::sync::Mutex::new(pos));
        let saved_pos_clone = saved_pos.clone();

        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("overlay"),
            egui::ViewportBuilder::default()
                .with_title("RTM overlay")
                .with_inner_size([150.0, 54.0])
                .with_position([pos[0], pos[1]])
                .with_decorations(false)
                .with_always_on_top()
                .with_transparent(true)
                .with_resizable(false)
                .with_taskbar(false),
            |ctx, _class| {
                let frame = egui::Frame::none()
                    .fill(egui::Color32::from_rgba_unmultiplied(18, 20, 26, 230))
                    .stroke(egui::Stroke::new(1.0_f32, STROKE))
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                    .rounding(8.0);
                egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
                    let r = ui.interact(ui.max_rect(), egui::Id::new("drag_overlay"), egui::Sense::click_and_drag());
                    if r.dragged() {
                        let delta = r.drag_delta();
                        let mut p = saved_pos_clone.lock().unwrap();
                        p[0] += delta.x;
                        p[1] += delta.y;
                        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
                            egui::pos2(p[0], p[1]),
                        ));
                    }
                    ui.vertical(|ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(dc[0], dc[1], dc[2]),
                            egui::RichText::new(format!("DL {}", crate::sampler::fmt_rate(down_bps))).size(font).strong(),
                        );
                        ui.colored_label(
                            egui::Color32::from_rgb(uc[0], uc[1], uc[2]),
                            egui::RichText::new(format!("UL {}", crate::sampler::fmt_rate(up_bps))).size(font).strong(),
                        );
                    });
                });
            },
        );

        let new_pos = *saved_pos.lock().unwrap();
        if (new_pos[0] - self.settings.overlay_pos[0]).abs() > 1.0
            || (new_pos[1] - self.settings.overlay_pos[1]).abs() > 1.0
        {
            self.settings.overlay_pos = new_pos;
            let _ = self.settings.save(&settings_path);
        }
    }
}
