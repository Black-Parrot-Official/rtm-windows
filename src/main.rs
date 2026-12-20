#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod db;
mod sampler;
mod settings;
mod taskbar;
mod ui;
mod updater;

use anyhow::Result;
use crossbeam_channel::{bounded, Sender};
use db::Db;
use directories::ProjectDirs;
use sampler::{sample, Sample};
use settings::Settings;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::TrayIconBuilder;

#[cfg(windows)]
fn show_main_window() {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };
    unsafe {
        let title: Vec<u16> = "RTM\0".encode_utf16().collect();
        if let Ok(h) = FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) {
            if !h.0.is_null() {
                let _ = ShowWindow(h, SW_RESTORE);
                let _ = SetForegroundWindow(h);
            }
        }
    }
}
#[cfg(not(windows))]
fn show_main_window() {}

use eframe::egui;

fn app_dir() -> PathBuf {
    ProjectDirs::from("", "parroto", "RTM")
        .map(|p| p.data_local_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

// Embedded app icon (compiled into the exe — no runtime file lookup needed).
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/rtm-icon.png");

// Max icon dimension Windows accepts for a window/taskbar icon. Larger images
// (e.g. the 1254x1254 source PNG) fail to create an icon and fall back to the
// generic app icon, so downscale before handing it to egui/winit.
const ICON_LIMIT: u32 = 256;

fn fit_icon_to_size(rgba: Vec<u8>, w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    if w <= ICON_LIMIT && h <= ICON_LIMIT {
        return (rgba, w, h);
    }
    let scale = w.max(h) as f32 / ICON_LIMIT as f32;
    let nw = (w as f32 / scale).round().max(1.0) as u32;
    let nh = (h as f32 / scale).round().max(1.0) as u32;
    let mut out = vec![0u8; nw as usize * nh as usize * 4];
    for dy in 0..nh {
        let sy0 = (dy as f32 * scale) as u32;
        let sy1 = (((dy + 1) as f32 * scale) as u32).max(sy0 + 1);
        for dx in 0..nw {
            let sx0 = (dx as f32 * scale) as u32;
            let sx1 = (((dx + 1) as f32 * scale) as u32).max(sx0 + 1);
            let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
            let mut n = 0u32;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let i = ((sy * w + sx) * 4) as usize;
                    r += rgba[i] as u32;
                    g += rgba[i + 1] as u32;
                    b += rgba[i + 2] as u32;
                    a += rgba[i + 3] as u32;
                    n += 1;
                }
            }
            if n > 0 {
                let o = ((dy * nw + dx) * 4) as usize;
                out[o] = (r / n) as u8;
                out[o + 1] = (g / n) as u8;
                out[o + 2] = (b / n) as u8;
                out[o + 3] = (a / n) as u8;
            }
        }
    }
    (out, nw, nh)
}

fn decode_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.to_rgba8();
    let (w, h) = (img.width(), img.height());
    let (rgba, w, h) = fit_icon_to_size(img.into_raw(), w, h);
    Some((rgba, w, h))
}

fn tray_icon_bytes() -> tray_icon::Icon {
    if let Some((rgba, w, h)) = decode_icon_rgba() {
        if let Ok(i) = tray_icon::Icon::from_rgba(rgba, w, h) {
            return i;
        }
    }
    // Fallback: solid blue square so the app still runs if the asset breaks.
    let px = vec![60, 140, 230, 255].repeat(16 * 16);
    tray_icon::Icon::from_rgba(px, 16, 16).expect("icon")
}

fn window_icon() -> Option<egui::IconData> {
    let (rgba, w, h) = decode_icon_rgba()?;
    Some(egui::IconData { rgba, width: w, height: h })
}

struct Shared {
    live: Arc<Mutex<ui::Live>>,
    db: Arc<Mutex<Db>>,
    settings: Arc<Mutex<Settings>>,
}

fn spawn_sampler(sh: Shared, wake: Sender<()>) {
    std::thread::spawn(move || {
        let mut last: Option<Sample> = None;
        let mut flush_accum = (0u64, 0u64);
        let mut last_flush = std::time::Instant::now();
        loop {
            let period = {
                let s = sh.settings.lock().unwrap();
                s.sample_ms.max(100)
            };
            std::thread::sleep(Duration::from_millis(period));
            let cur = match sample() {
                Ok(s) => s,
                Err(_) => continue,
            };
            if let Some(prev) = last {
                let drx = cur.rx.saturating_sub(prev.rx);
                let dtx = cur.tx.saturating_sub(prev.tx);
                let elapsed_s = (period as f64) / 1000.0;
                {
                    let mut l = sh.live.lock().unwrap();
                    l.down_bps = (drx as f64 / elapsed_s) as u64;
                    l.up_bps = (dtx as f64 / elapsed_s) as u64;
                }
                flush_accum.0 += drx;
                flush_accum.1 += dtx;
                if last_flush.elapsed() >= Duration::from_secs(60) {
                    let _ = sh.db.lock().unwrap().add_today(flush_accum.0, flush_accum.1);
                    flush_accum = (0, 0);
                    last_flush = std::time::Instant::now();
                }
                let _ = wake.try_send(());
            }
            last = Some(cur);
        }
    });
}

fn main() -> Result<()> {
    let dir = app_dir();
    std::fs::create_dir_all(&dir).ok();
    let db_path = dir.join("usage.db");
    let settings_path = dir.join("settings.json");

    let db = Arc::new(Mutex::new(Db::open(&db_path)?));
    let settings = Arc::new(Mutex::new(Settings::load(&settings_path)));
    let live = Arc::new(Mutex::new(ui::Live { down_bps: 0, up_bps: 0 }));

    let (wake_tx, wake_rx) = bounded::<()>(4);

    if settings.lock().unwrap().auto_check_updates {
        updater::check_in_background();
    }

    spawn_sampler(
        Shared {
            live: live.clone(),
            db: db.clone(),
            settings: settings.clone(),
        },
        wake_tx,
    );

    // Shared egui context — set once eframe calls our creation closure.
    // The widget and tray-menu threads use it to request repaints that
    // wake the UI (even when hidden) so Open and Quit actually fire.
    let ctx_cell: Arc<OnceLock<egui::Context>> = Arc::new(OnceLock::new());
    let open_flag = Arc::new(AtomicBool::new(false));

    let click_flag = Arc::new(AtomicBool::new(false));
    taskbar::spawn(taskbar::State {
        live: live.clone(),
        settings: settings.clone(),
        click: click_flag.clone(),
        ctx: ctx_cell.clone(),
    });

    // Single static tray icon just to host the Open/Quit menu.
    // The live speed display lives in the native taskbar widget (taskbar.rs).
    let menu = Menu::new();
    let open_item = MenuItem::new("Open", true, None);
    let quit_item = MenuItem::new("Quit", true, None);
    menu.append(&open_item)?;
    menu.append(&quit_item)?;
    let open_id = open_item.id().clone();
    let quit_id = quit_item.id().clone();

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("RTM — Rust Traffic Monitor")
        .with_icon(tray_icon_bytes())
        .build()?;

    // Dedicated thread for tray menu events — runs even when the window is
    // hidden. Processing them inside eframe's update() misses events because
    // update() stops ticking while the viewport is invisible.
    {
        let quit_ids = vec![quit_id.clone()];
        let open_ids = vec![open_id.clone()];
        let open_flag_t = open_flag.clone();
        let ctx_t = ctx_cell.clone();
        std::thread::spawn(move || {
            let rx = MenuEvent::receiver();
            loop {
                match rx.recv() {
                    Ok(ev) => {
                        if quit_ids.contains(&ev.id) {
                            std::process::exit(0);
                        }
                        if open_ids.contains(&ev.id) {
                            open_flag_t.store(true, Ordering::Relaxed);
                            show_main_window();
                            if let Some(c) = ctx_t.get() {
                                c.request_repaint();
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
        });
    }

    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([520.0, 420.0])
        .with_min_inner_size([360.0, 280.0])
        .with_transparent(true)
        .with_title("RTM");
    if let Some(ic) = window_icon() {
        vp = vp.with_icon(ic);
    }
    let native = eframe::NativeOptions { viewport: vp, ..Default::default() };

    let settings_snapshot = settings.lock().unwrap().clone();

    let app = ui::App {
        db: db.clone(),
        live: live.clone(),
        settings: settings_snapshot,
        settings_shared: settings.clone(),
        settings_path,
        _rx: wake_rx,
        tab: ui::Tab::Live,
        _tray: tray,
        click_flag,
        open_flag,
        uninstall_confirm: false,
    };

    eframe::run_native(
        "RTM",
        native,
        Box::new(move |cc| {
            let _ = ctx_cell.set(cc.egui_ctx.clone());
            ui::apply_theme(&cc.egui_ctx); // once, not every frame
            Ok(Box::new(app))
        }),
    ).map_err(|e| anyhow::anyhow!("eframe: {e}"))?;

    Ok(())
}
