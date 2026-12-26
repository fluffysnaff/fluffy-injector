# Changelog

Changes that affect people who use or build Fluffy Injector. Dates are release tag dates.

## 0.7.2 - 2026-12-26

### Added

- True Windows 11 hardware-accelerated frosted glass via a 2-layer WinRT DirectComposition host (`HostBackdropBrush` -> D2D1 `GaussianBlur` + `Saturation` + `Blend` behind a premultiplied D3D11 DXGI swap chain driven by `taut::Surface`), with automatic fallback to `taut::run` on unsupported systems.
- Restored **Clear**, **Smoked**, **Frosted**, and **Solid** glass material presets plus live **Opacity** (`45%–100%`) and GPU **Frost** (`0–36 px`) sliders in the compact right-anchored **Appearance** popover (fitting cleanly even at minimum `620×460` window size).

### Fixed

- Removed stretched low-resolution noise grain and fake color orbs on the live glass path so the real GPU-blurred desktop shines cleanly through without overlay texture artifacts.
- Fixed HiDPI startup sizing so saved logical window bounds scale cleanly to monitor DPI before creating the swap chain.

## 0.7.1 - 2026-12-26

### Changed

- Restored an opaque Direct3D GPU-accelerated frameless window with native Windows 11 rounded corners and drop shadow, replacing unblurred layered transparency with honest **Ambient**, **Quiet**, and **Solid** studio surface presets and GPU `backdrop_blur` on floating overlays.
- Moved **Appearance** out of the workspace tab bar into a dedicated right-aligned titlebar button (`Ctrl+,`) anchored directly above its popover, leaving **Inject** and **Processes** centered across the window.
- Updated README screenshots to dual-theme dark/light captures of the redesigned UI.

### Fixed

- Fixed the **Density** (`Comfortable` / `Compact`) control overflowing past the bottom of the Appearance popover and window at compact heights, and aligned the Accent swatches and Title Bar navigation optically.

## 0.7.0 - 2026-12-26

### Added

- Separated the desktop UI into a standalone pure-Rust `fluffy-ui` workspace crate on `taut 1.0`.
- Added a frameless translucent frosted-glass window with four themes (**Dusk**, **Tide**, **Obsidian**, **Daylight**), four glass materials (**Clear**, **Smoked**, **Frosted**, **Solid**), live **Opacity** and **Frost** sliders, seven accent swatches, and comfortable/compact density in the floating **Appearance** studio.
- Bundled variable **Figtree** and **JetBrains Mono** WOFF2 fonts with quarter-pixel subpixel positioning and gamma 2.2 contrast compensation.
- Added real 32×32 process and app icons across the Hero Target tile, Title Bar target chip, pinned quick-switch pills, and Processes browser, with `SHGetFileInfoW` and mask-alpha fallbacks for Windows 11 apps such as Notepad.

### Changed

- Replaced the legacy split layout with a focused single-screen workspace featuring a target hero header, pinned process quick-switch strip, full-width staged DLL card, in-flow notice rail, and one-click method pills.
- Hardened frameless window close handling so pending or failed settings saves never discard errors silently, and normalized legacy `config.ron` UI preferences safely.

## 0.6.0 - 2026-12-26

### Added

- Choose how a DLL loads, in the app or with `--method`. Six methods: **Standard** (the previous `LoadLibraryW` path), **Stealth thread** (`NtCreateThreadEx`), **Thread hijack** (redirect an existing target thread, creating no new thread), **Queue APC** (`QueueUserAPC` to every target thread), **Ldr load** (call `ntdll!LdrLoadDll` directly), and **Manual map**, which builds and relocates the image itself and runs it without the Windows loader, so the module leaves no entry in the loader lists and the DLL file is never locked.
- `--erase-header` (an "Erase PE headers" checkbox in the app) zeros the mapped PE headers in the target after a manual map, so a header scan finds less.
- A 32-bit target is now rejected up front with a clear error instead of failing partway. All methods support 64-bit targets only.

### Changed

- The process list scans every 2 seconds while the window is unfocused and every 5 seconds while it is minimized, instead of twice a second always, and scans at once when the window regains focus. This lowers idle CPU use.

## 0.5.1 - 2026-11-25

### Fixed

- DLL names and checkboxes are visible again. In 0.5.0, a large icon covered each row.

## 0.5.0 - 2026-11-24

### Added

- Drag DLL files into the list. Use `Ctrl+O` to add a DLL and `Ctrl+F` to filter processes.
- Opening the app twice shows the window that is already open.
- When several processes share the remembered name, the app asks you to choose one.

### Changed

- The desktop app uses taut instead of eframe and never opens a console window.
- PowerShell and an interactive Command Prompt no longer wait for the command. See [how to wait for the result](docs/cli.md#wait-for-the-result).
- Settings moved to `%APPDATA%\fluffy-injector\config.ron`. Older settings are imported once, and invalid settings are backed up.

### Known issues

- DLL names and checkboxes are hidden in the desktop app. Fixed in 0.5.1.
- Copy on inject can warn that it could not remove the temporary DLL after a successful injection. See [temporary copies](docs/cli.md#temporary-copies). Also applies to 0.5.1.

## 0.4.2 - 2026-08-23

### Fixed

- The setup program can add the command to PATH when it installs for all users.

## 0.4.1 - 2026-08-23

### Added

- Command line for injection from a terminal or build script, with `--copy` and `--random`.
- Setup program and PowerShell install script.

### Fixed

- **Open file location** opens the DLL folder in Explorer.

## 0.4.0 - 2026-07-23

### Added

- Right-click menus in the DLL list to inject, delete, add, or open the file location.

## 0.3.0 - 2026-07-22

### Added

- Select and inject several DLLs at once.
- Copy on inject, with an optional random name.
- Live process list that follows a restarted process.
- Favorite and blocked processes.
- Saved window position and size.

### Changed

- New split layout with adjustable panels.
- The executable is now named `fluffy_injector.exe`.

## 0.2.0 - 2025-07-10

### Changed

- Reorganized the application code.

## 0.1.1 - 2025-02-28

### Added

- Process and DLL icons.
- Saved process and DLL selection.
- Remove button and duplicate DLL check.

## 0.1.0 - 2025-02-28

- First release.
