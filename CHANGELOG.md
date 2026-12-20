# Changelog

All notable changes to RTM are documented in this file.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versioning follows [SemVer](https://semver.org/).

## [0.1.5] — 2026-12-20

### Fixed
- **No more ~100% CPU core when closed to tray.** eframe 0.29 busy-looped
  when a repaint came due on a hidden window (Windows never sends it a
  paint). Close-to-tray now minimizes the window and removes its taskbar
  button instead of hiding it. Measured: 98.5% of a core → ~2%.
- Floating overlay keeps updating while the main window is in the tray.
- Taskbar widget can no longer be destroyed by a stray `WM_CLOSE`.

### Changed
- No repaints at all while minimized with the overlay off; theme is applied
  once at startup instead of every frame.

### Installer
- Detects an existing install and offers **Update** (older version),
  **Repair** (same version) or **Remove**; reuses the existing folder.
- Adds a **license agreement** page: AGPL-3.0 plus a plain-language
  "use at your own risk / no liability" disclaimer. `LICENSE.txt` is now
  installed next to `rtm.exe`.

## [0.1.4] — 2026-12-18

### Fixed
- **Taskbar/window icon now shows the RTM icon** instead of the generic exe
  icon. The .ico resource is embedded into `rtm.exe` at build time via a
  `build.rs` using `embed-resource`; the .ico now carries six sizes
  (16/32/48/64/128/256) so it renders crisply everywhere.
- **Close goes back to hiding to tray** when the "Hide to tray when closing
  window" setting is on (which it is by default). The Inno Setup installer
  already handles the running-exe lock via `CloseApplications=yes`, so this
  no longer blocks upgrades.

## [0.1.3] — 2026-12-18

### Added
- Built-in **Uninstall** button in **Settings → UNINSTALL**: runs the Inno Setup
  uninstaller (`unins000.exe`) so RTM can be removed from the Settings page.

### Fixed
- **App icon now visible** in the window, taskbar, and tray: the source PNG was
  1254×1254 (too large for Windows to render as an icon); it is now downscaled
  to ≤256×256 before being embedded.
- **Proper close**: closing the window now exits the app instead of minimizing
  to tray, releasing the executable lock so an installer/updater can replace
  `rtm.exe`. Settings are saved on every change, so nothing is lost.
- Installer closes a running RTM before installing/upgrading
  (`CloseApplications = rtm.exe`).

## [0.1.2] — 2026-12-18

### Added
- **Settings → UPDATES** section with:
  - Live status (Not checked / Checking / Up to date / Update available / Error)
  - **Check now** button for on-demand update check
  - **Auto-check on startup** checkbox (default on)
  - **Open GitHub repository** and **Open releases page** buttons
  - **Download** button when a new release is available
- Setting: `auto_check_updates` persisted to `settings.json`

### Changed
- Updater refactored with explicit `Status` enum (NeverChecked / Checking / UpToDate / UpdateAvailable / Error)

## [0.1.1] — 2026-12-17

### Added
- GitHub Actions release workflow — tag push builds the installer on
  `windows-latest` and attaches `RTM-Setup.exe` to a new GitHub release
- SignPath Foundation code-signing acknowledgement in README

### Changed
- License switched from PolyForm Noncommercial 1.0.0 to AGPL-3.0-or-later
  (required for SignPath Foundation eligibility)

### Fixed
- Unused `SWP_NOZORDER` import removed from `taskbar.rs`
- `f32` fallback warnings in `ui.rs` (explicit `1.0_f32` suffixes)

## [0.1.0] — 2026-12-17

Initial release.

### Added
- Native taskbar widget: live DL / UL rates, color-key transparent,
  double-buffered GDI paint, re-asserts topmost so it stays visible like
  other taskbar items
- Daily and monthly usage history (SQLite, in `%LOCALAPPDATA%\parroto\RTM\`)
- Physical-adapter-only sampling (filters Hyper-V vSwitches, WSL, VPN,
  loopback — so totals reflect real traffic)
- Settings: widget font/width/offset/bold/single-vs-two-lines, colors,
  sample interval, autostart, hide-on-fullscreen, hide-to-tray-on-close
- Floating draggable overlay as an alternative to the taskbar widget
- Tray icon with Open / Quit menu; left-click the widget reopens the window
- In-app update check against GitHub Releases
- Inno Setup installer with desktop shortcut and autostart options
