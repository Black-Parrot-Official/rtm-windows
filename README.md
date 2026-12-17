# RTM — Rust Traffic Monitor

Real-time internet traffic monitor for Windows 11. Shows live upload/download
speeds as a native widget pinned to the taskbar, plus per-day and per-month
usage history.

![icon](assets/rtm-icon.png)

## Features

- **Live taskbar widget** — two-line DL / UL rate, re-asserts topmost so it
  stays visible next to the system tray
- **Daily + monthly history** persisted in SQLite
- **Hides on fullscreen apps** (toggleable) — no overlay during games/video
- **Hide-to-tray on close**, right-click the tray icon to reopen or quit
- **Customizable** — font size, width, offset, colors, bold, 1 or 2 lines,
  font face
- **Autostart with Windows** (toggle)
- **Floating overlay** (draggable, always on top) as an alternative to the
  taskbar widget
- **Auto-update check** — compares against latest GitHub release on startup

Counts only physical network adapters (filters Hyper-V vSwitches, WSL, VPN,
loopback), so totals reflect real traffic.

## Install

Download `RTM-Setup.exe` from the [latest release][releases] and run it.
Default install path is `C:\Program Files\RTM`.

The installer offers checkboxes for a desktop shortcut and start-with-Windows.
Uninstall from Windows Settings → Apps; it asks whether to keep your usage
history.

[releases]: https://github.com/Black-Parrot-Official/rtm-windows/releases/latest

## Build from source

Requires Rust (stable) on Windows.

```powershell
cargo build --release --bin rtm
# optional: build the installer (needs Inno Setup 6)
iscc installer\rtm.iss
```

Settings and history live in `%LOCALAPPDATA%\parroto\RTM\data\`.

## License

[PolyForm Noncommercial 1.0.0](LICENSE). Free for personal, hobby, research,
educational, government, and nonprofit use. **Commercial use is not
permitted** — contact the author if you want a commercial license.
