# Changelog

All notable changes to RTM are documented in this file.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versioning follows [SemVer](https://semver.org/).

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
