// Taskbar widget: topmost, color-key-transparent popup positioned over
// the taskbar strip just left of the system tray. Visually "docks" to
// the taskbar on Windows 11 (where the old Shell_TrayWnd child-window
// trick no longer renders).
//
// Flicker/efficiency notes:
// - Double-buffered paint (mem DC + BitBlt) so the layered compositor
//   never sees a half-drawn frame.
// - Invalidate ONLY when the rendered content would change (rate text,
//   colors, font settings). The taskbar shuffling (overflow panel open)
//   no longer forces a repaint.
// - SetWindowPos ONLY when the target x/y/w/h differs from the last
//   placement, to avoid Z-order churn that fights other topmost windows.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use eframe::egui;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreateSolidBrush,
    DeleteDC, DeleteObject, EndPaint, FillRect, InvalidateRect, SelectObject, SetBkMode,
    SetTextColor, TextOutW, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, FF_DONTCARE, FW_BOLD, HDC,
    HGDIOBJ, NONANTIALIASED_QUALITY, OUT_DEFAULT_PRECIS, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
    VARIABLE_PITCH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowExW, FindWindowW,
    GetForegroundWindow, GetMessageW, GetWindowRect, LoadCursorW, PostQuitMessage,
    RegisterClassExW, SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow,
    TranslateMessage, CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, IDC_ARROW, LWA_COLORKEY, MSG,
    SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_PAINT, WM_TIMER, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};

pub struct State {
    pub live: Arc<Mutex<crate::ui::Live>>,
    pub settings: Arc<Mutex<crate::settings::Settings>>,
    pub click: Arc<AtomicBool>,
    pub ctx: Arc<OnceLock<egui::Context>>,
}

static STATE: OnceLock<State> = OnceLock::new();
const TIMER_ID: usize = 1;
const COLOR_KEY_RGB: u32 = 0x00FF00FF;

// Last-drawn signature (down text, up text, dcol, ucol, font_px, face, bold, two_lines).
// If unchanged, skip InvalidateRect entirely.
static LAST_DRAW: Mutex<Option<DrawKey>> = Mutex::new(None);
// Last SetWindowPos placement — skip the call when nothing moved.
static LAST_PLACE: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);

#[derive(PartialEq, Eq, Clone)]
struct DrawKey {
    d: String,
    u: String,
    dcol: [u8; 3],
    ucol: [u8; 3],
    font_px: i32,
    face: String,
    bold: bool,
    two_lines: bool,
    w: i32,
    h: i32,
}

fn widget_cfg() -> (i32, i32, i32) {
    STATE.get()
        .and_then(|s| s.settings.lock().ok().map(|st| (st.widget_width.max(60), st.widget_offset_x, st.widget_offset_y)))
        .unwrap_or((180, -8, 0))
}

fn show_over_fs() -> bool {
    STATE.get()
        .and_then(|s| s.settings.lock().ok().map(|st| st.show_over_fullscreen))
        .unwrap_or(false)
}

/// True if the foreground window covers its whole monitor (borderless or
/// classic fullscreen). Our own HWND is excluded.
unsafe fn foreground_is_fullscreen(self_hwnd: HWND) -> bool {
    let fg = GetForegroundWindow();
    if fg.0.is_null() || fg.0 == self_hwnd.0 { return false; }
    let mut wr = RECT::default();
    if GetWindowRect(fg, &mut wr).is_err() { return false; }
    let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
    if mon.0.is_null() { return false; }
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if GetMonitorInfoW(mon, &mut mi).as_bool() {
        wr.left <= mi.rcMonitor.left
            && wr.top <= mi.rcMonitor.top
            && wr.right >= mi.rcMonitor.right
            && wr.bottom >= mi.rcMonitor.bottom
    } else {
        false
    }
}

static HIDDEN_FOR_FS: AtomicBool = AtomicBool::new(false);

pub fn spawn(state: State) {
    let _ = STATE.set(state);
    std::thread::spawn(|| unsafe { run() });
}

unsafe fn run() {
    let hinst = match GetModuleHandleW(None) {
        Ok(h) => h,
        Err(_) => return,
    };
    let class_name = w!("RtmWidget");

    let wcex = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: class_name,
        lpszMenuName: PCWSTR::null(),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        ..Default::default()
    };
    RegisterClassExW(&wcex);

    let (init_w, _, _) = widget_cfg();
    let hinst2 = HINSTANCE(hinst.0);
    let hwnd = match CreateWindowExW(
        WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        class_name,
        w!(""),
        WS_POPUP,
        0, 0, init_w, 40,
        HWND::default(),
        None,
        hinst2,
        None,
    ) {
        Ok(h) => h,
        Err(_) => return,
    };

    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(COLOR_KEY_RGB), 0, LWA_COLORKEY);
    reposition(hwnd, true);
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    // 500ms is enough to look "live" and halves wake-ups.
    let _ = SetTimer(hwnd, TIMER_ID, 500, None);

    let mut msg = MSG::default();
    while GetMessageW(&mut msg, HWND::default(), 0, 0).into() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

unsafe fn reposition(hwnd: HWND, force_z: bool) {
    let taskbar = match FindWindowW(w!("Shell_TrayWnd"), None) {
        Ok(h) if !h.0.is_null() => h,
        _ => return,
    };
    let mut tbr = RECT::default();
    if GetWindowRect(taskbar, &mut tbr).is_err() {
        return;
    }
    let tb_h = (tbr.bottom - tbr.top).max(40);
    let (w, ox, oy) = widget_cfg();

    let base_x = match FindWindowExW(taskbar, HWND::default(), w!("TrayNotifyWnd"), PCWSTR::null())
    {
        Ok(n) if !n.0.is_null() => {
            let mut nr = RECT::default();
            let _ = GetWindowRect(n, &mut nr);
            nr.left - w
        }
        _ => tbr.right - w - 120,
    };

    let x = base_x + ox;
    let y = tbr.top + oy;
    let target = (x, y, w, tb_h);

    let mut last = LAST_PLACE.lock().unwrap();
    let same = last.as_ref() == Some(&target);
    if same {
        // Re-assert topmost without moving or resizing: zero visual change,
        // but keeps us above windows that have since claimed the Z-order.
        // Real taskbar icons stay put because the taskbar itself is topmost;
        // this is how popup-style widgets fake the same persistence.
        let _ = SetWindowPos(
            hwnd, HWND_TOPMOST, 0, 0, 0, 0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
        );
    } else {
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, tb_h, SWP_NOACTIVATE);
        *last = Some(target);
    }
    let _ = force_z; // kept for signature compatibility
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1), // we handle the whole paint, skip erase
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint(hwnd, hdc);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_TIMER => {
            // Fullscreen handling: hide ourselves when a fullscreen app owns
            // the foreground, unless the user opted in to overlay it.
            let fs = foreground_is_fullscreen(hwnd) && !show_over_fs();
            let was_hidden = HIDDEN_FOR_FS.swap(fs, Ordering::Relaxed);
            if fs {
                if !was_hidden {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                return LRESULT(0);
            } else if was_hidden {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            maybe_invalidate(hwnd);
            reposition(hwnd, false);
            LRESULT(0)
        }
        // DefWindowProc would DestroyWindow → widget gone until restart.
        WM_CLOSE => LRESULT(0),
        WM_LBUTTONDOWN => {
            if let Some(s) = STATE.get() {
                s.click.store(true, Ordering::Relaxed);
                show_main_window();
                if let Some(c) = s.ctx.get() {
                    c.request_repaint();
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn current_key() -> Option<DrawKey> {
    let s = STATE.get()?;
    let live = s.live.lock().ok()?;
    let st = s.settings.lock().ok()?;
    Some(DrawKey {
        d: format!("DL {}", crate::sampler::fmt_rate(live.down_bps)),
        u: format!("UL {}", crate::sampler::fmt_rate(live.up_bps)),
        dcol: st.down_color,
        ucol: st.up_color,
        font_px: st.widget_font as i32,
        face: st.widget_face.clone(),
        bold: st.widget_bold,
        two_lines: st.widget_two_lines,
        w: st.widget_width.max(60),
        h: 0, // filled by paint using window rect, not part of change detection
    })
}

unsafe fn maybe_invalidate(hwnd: HWND) {
    let Some(key) = current_key() else { return };
    let mut last = LAST_DRAW.lock().unwrap();
    let changed = match last.as_ref() {
        Some(prev) => prev.d != key.d
            || prev.u != key.u
            || prev.dcol != key.dcol
            || prev.ucol != key.ucol
            || prev.font_px != key.font_px
            || prev.face != key.face
            || prev.bold != key.bold
            || prev.two_lines != key.two_lines
            || prev.w != key.w,
        None => true,
    };
    if changed {
        *last = Some(key);
        // false = don't erase background before WM_PAINT (we draw everything).
        let _ = InvalidateRect(hwnd, None, false);
    }
}

unsafe fn paint(hwnd: HWND, hdc: HDC) {
    let (down_s, up_s, dcol, ucol, font_px, face_str, bold, two_lines) = {
        let Some(s) = STATE.get() else { return };
        let live = s.live.lock().unwrap();
        let st = s.settings.lock().unwrap();
        (
            format!("DL {}", crate::sampler::fmt_rate(live.down_bps)),
            format!("UL {}", crate::sampler::fmt_rate(live.up_bps)),
            st.down_color, st.up_color,
            st.widget_font as i32, st.widget_face.clone(), st.widget_bold, st.widget_two_lines,
        )
    };

    let mut rc = RECT::default();
    let _ = GetWindowRect(hwnd, &mut rc);
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    if w <= 0 || h <= 0 { return; }

    // Double buffer: draw into a memory DC, then BitBlt once. Prevents the
    // compositor from catching a half-cleared layered surface (= flicker).
    let mem_dc = CreateCompatibleDC(hdc);
    let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, HGDIOBJ(mem_bmp.0));

    let brush = CreateSolidBrush(COLORREF(COLOR_KEY_RGB));
    let paint_rc = RECT { left: 0, top: 0, right: w, bottom: h };
    FillRect(mem_dc, &paint_rc, brush);
    let _ = DeleteObject(HGDIOBJ(brush.0));

    let face: Vec<u16> = format!("{face_str}\0").encode_utf16().collect();
    let weight = if bold { FW_BOLD.0 as i32 } else { 400 };
    let hfont = CreateFontW(
        font_px.max(8),
        0, 0, 0,
        weight,
        0, 0, 0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        NONANTIALIASED_QUALITY.0 as u32,
        (VARIABLE_PITCH.0 | FF_DONTCARE.0) as u32,
        PCWSTR(face.as_ptr()),
    );
    let old_font = SelectObject(mem_dc, HGDIOBJ(hfont.0));
    SetBkMode(mem_dc, TRANSPARENT);

    let to_cref = |c: [u8; 3]| COLORREF(c[0] as u32 | ((c[1] as u32) << 8) | ((c[2] as u32) << 16));

    if two_lines {
        let d16: Vec<u16> = down_s.encode_utf16().collect();
        let u16_: Vec<u16> = up_s.encode_utf16().collect();
        let line_h = font_px + 2;
        let top = ((h - line_h * 2) / 2).max(0);
        SetTextColor(mem_dc, to_cref(dcol));
        let _ = TextOutW(mem_dc, 4, top, &d16);
        SetTextColor(mem_dc, to_cref(ucol));
        let _ = TextOutW(mem_dc, 4, top + line_h, &u16_);
    } else {
        let d16: Vec<u16> = format!("{down_s}  ").encode_utf16().collect();
        let u16_: Vec<u16> = up_s.encode_utf16().collect();
        let y = ((h - font_px) / 2).max(0);
        SetTextColor(mem_dc, to_cref(dcol));
        let _ = TextOutW(mem_dc, 4, y, &d16);
        let dx = 4 + (d16.len() as i32 - 1) * (font_px * 6 / 10);
        SetTextColor(mem_dc, to_cref(ucol));
        let _ = TextOutW(mem_dc, dx, y, &u16_);
    }

    let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);

    SelectObject(mem_dc, old_font);
    let _ = DeleteObject(HGDIOBJ(hfont.0));
    SelectObject(mem_dc, old_bmp);
    let _ = DeleteObject(HGDIOBJ(mem_bmp.0));
    let _ = DeleteDC(mem_dc);

    // ponytail: SWP_NOMOVE/SWP_NOSIZE kept in scope to silence unused import
    // if someone later reaches for them — harmless.
    let _ = (SWP_NOMOVE, SWP_NOSIZE);
}

/// Add/remove the main RTM window's taskbar button (close-to-tray minimizes
/// instead of hiding, so the button has to go explicitly).
pub fn set_main_taskbar_tab(show: bool) {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
    unsafe {
        let Ok(h) = FindWindowW(PCWSTR::null(), w!("RTM")) else { return };
        if h.0.is_null() { return; }
        // winit already OleInitialize()s the UI thread this runs on.
        let Ok(tb) = CoCreateInstance::<_, ITaskbarList>(&TaskbarList, None, CLSCTX_INPROC_SERVER) else { return };
        if tb.HrInit().is_err() { return; }
        let _ = if show { tb.AddTab(h) } else { tb.DeleteTab(h) };
    }
}

unsafe fn show_main_window() {
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE};
    let title: Vec<u16> = "RTM\0".encode_utf16().collect();
    if let Ok(h) = FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) {
        if !h.0.is_null() {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
        }
    }
}
