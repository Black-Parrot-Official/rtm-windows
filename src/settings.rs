use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone)]
pub struct Settings {
    pub font_size: f32,
    pub down_color: [u8; 3],
    pub up_color: [u8; 3],
    pub bg_color: [u8; 3],
    pub transparency: f32,
    pub autostart: bool,
    pub sample_ms: u64,
    #[serde(default = "d_overlay")] pub overlay: bool,
    #[serde(default = "d_pos")] pub overlay_pos: [f32; 2],
    #[serde(default = "d_ofont")] pub overlay_font: f32,
    #[serde(default = "d_wfont")] pub widget_font: f32,
    #[serde(default = "d_wwidth")] pub widget_width: i32,
    #[serde(default = "d_wface")] pub widget_face: String,
    #[serde(default = "d_wbold")] pub widget_bold: bool,
    #[serde(default = "d_woffx")] pub widget_offset_x: i32,
    #[serde(default = "d_woffy")] pub widget_offset_y: i32,
    #[serde(default = "d_wtwo")] pub widget_two_lines: bool,
    #[serde(default = "d_min2tray")] pub minimize_to_tray: bool,
    #[serde(default = "d_fs")] pub show_over_fullscreen: bool,
    #[serde(default = "d_auto_check")] pub auto_check_updates: bool,
}
fn d_overlay() -> bool { true }
fn d_pos() -> [f32; 2] { [1600.0, 1000.0] }
fn d_ofont() -> f32 { 16.0 }
fn d_wfont() -> f32 { 14.0 }
fn d_wwidth() -> i32 { 180 }
fn d_wface() -> String { "Segoe UI".into() }
fn d_wbold() -> bool { true }
fn d_woffx() -> i32 { -8 }
fn d_woffy() -> i32 { 0 }
fn d_wtwo() -> bool { true }
fn d_min2tray() -> bool { true }
fn d_fs() -> bool { false }
fn d_auto_check() -> bool { true }

impl Default for Settings {
    fn default() -> Self {
        Self {
            font_size: 14.0,
            down_color: [120, 200, 255],
            up_color: [255, 180, 120],
            bg_color: [20, 22, 28],
            transparency: 0.95,
            autostart: false,
            sample_ms: 1000,
            overlay: true,
            overlay_pos: [1600.0, 1000.0],
            overlay_font: 16.0,
            widget_font: 14.0,
            widget_width: 180,
            widget_face: "Segoe UI".into(),
            widget_bold: true,
            widget_offset_x: -8,
            widget_offset_y: 0,
            widget_two_lines: true,
            minimize_to_tray: true,
            show_over_fullscreen: false,
            auto_check_updates: true,
        }
    }
}


impl Settings {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(p) = path.parent() { std::fs::create_dir_all(p)?; }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

#[cfg(windows)]
pub fn set_autostart(enabled: bool) -> Result<()> {
    use windows::core::w;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };
    unsafe {
        let mut hkey = HKEY::default();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if status.is_err() { return Err(anyhow::anyhow!("open Run key")); }
        let name = w!("RTM");
        if enabled {
            let exe = std::env::current_exe()?;
            let mut wide: Vec<u16> = exe.to_string_lossy().encode_utf16().collect();
            wide.push(0);
            let bytes = std::slice::from_raw_parts(
                wide.as_ptr() as *const u8,
                wide.len() * 2,
            );
            let _ = RegSetValueExW(hkey, name, 0, REG_SZ, Some(bytes));
        } else {
            let _ = RegDeleteValueW(hkey, name);
        }
        let _ = RegCloseKey(hkey);
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_autostart(_: bool) -> Result<()> { Ok(()) }

// Built-in uninstall: locate the Inno Setup uninstaller and run it silently,
// then let the caller exit the process. Works for installs made with
// installer/rtm.iss (unins000.exe lives next to the exe).
#[cfg(windows)]
pub fn uninstall() -> Result<()> {
    use std::env;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let exe = env::current_exe()?;
    let app_dir = exe
        .parent()
        .ok_or_else(|| anyhow::anyhow!("uninstall: no app directory"))?;

    // Inno Setup places unins000.exe next to the application executable.
    let uninstaller = app_dir.join("unins000.exe");
    let target = if uninstaller.is_file() {
        uninstaller.clone()
    } else {
        registry_uninstall_string()?
            .ok_or_else(|| anyhow::anyhow!("uninstall: RTM uninstaller not found"))?
    };

    let params = if target == uninstaller { "/VERYSILENT" } else { "" };

    let to_wide = |s: &std::path::Path| {
        s.to_string_lossy().encode_utf16().chain(Some(0)).collect::<Vec<u16>>()
    };
    let target_w = to_wide(&target);
    let params_w = params.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let dir_w = to_wide(app_dir);

    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            PCWSTR::null(),
            PCWSTR(target_w.as_ptr()),
            PCWSTR(params_w.as_ptr()),
            PCWSTR(dir_w.as_ptr()),
            SW_SHOWNORMAL,
        );
    }
    Ok(())
}

#[cfg(windows)]
fn registry_uninstall_string() -> Result<Option<std::path::PathBuf>> {
    use std::path::PathBuf;
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
    };
    const BASE: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    let candidates = ["RTM_is1"];
    let value_name = w!("UninstallString");
    unsafe {
        let mut base = HKEY::default();
        let base_w: Vec<u16> = BASE.encode_utf16().chain(Some(0)).collect();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(base_w.as_ptr()),
            0,
            KEY_READ,
            &mut base,
        )
        .is_err()
        {
            return Ok(None);
        }
        for name in candidates {
            let mut hkey = HKEY::default();
            let name_w: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            if RegOpenKeyExW(base, PCWSTR(name_w.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
                continue;
            }
            let mut len: u32 = 0;
            let status = RegQueryValueExW(hkey, value_name, None, None, None, Some(&mut len));
            if status.is_err() {
                let _ = RegCloseKey(hkey);
                continue;
            }
            let mut buf = vec![0u16; (len as usize).max(2) / 2];
            let status = RegQueryValueExW(
                hkey,
                value_name,
                None,
                None,
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut len),
            );
            let _ = RegCloseKey(hkey);
            if status.is_err() {
                continue;
            }
            // Trim terminating null(s) and strip surrounding quotes.
            let s = String::from_utf16_lossy(&buf);
            let s = s.trim_end_matches('\0').trim_matches('"').trim();
            if !s.is_empty() {
                let _ = RegCloseKey(base);
                return Ok(Some(PathBuf::from(s)));
            }
        }
        let _ = RegCloseKey(base);
    }
    Ok(None)
}

#[cfg(not(windows))]
pub fn uninstall() -> Result<()> {
    Ok(())
}
