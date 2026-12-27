# Working defaults

These are revisable defaults, not acceptance gates. Follow current owner intent and explicit constraints within higher-priority instructions and access controls. Depart when a better approach serves the result; explain consequential departures briefly.

## Ownership

- Translate rough wording into the intended outcome; do not mistake terminology for a technical prescription. Preserve explicit constraints. Validate consequential assumptions, numbers and inherited decisions, whoever supplied them.
- Own the result across the project and machine. The repository root, existing code and prior documents do not bound the solution. Make relevant changes wherever authorized; preserve unrelated work.
- Decide routine technical questions independently. Continue authorized work to completion. Ask only for consequential ambiguity, missing information, access or authorization. Planning and review alone do not authorize implementation.

## Execution and code

- Establish current behavior and observable success. Inspect the owning code, interfaces and relevant evidence before editing. Compare alternatives only for consequential tradeoffs; choose the simplest sufficient design and fix the cause.
- Use conventional patterns, precise names, cohesive functions and explicit dependencies. Reuse established functionality and consolidate duplicated knowledge. Add abstractions or dependencies only when they solve a current problem and justify their cost.
- Remove obsolete paths when replacing them. Preserve required contracts and unrelated behavior. Favor clarity over cleverness or minimum line count.
- Where correctness depends on them, make ownership, units, ordering, failure and cancellation explicit. Validate input at boundaries; bound queues, retries and background work. Release or abort must stop output. Keep diagnostics off critical paths.
- Comment only for non-obvious intent, constraints or hazards. Do not narrate code, add decorative banners or duplicate explanations.

## Token and output budget

- Spend tokens on decisions and evidence. Keep required updates to meaningful findings, decisions or blockers. Use plain language. Final responses need only the result, essential verification and material limitations; add a next step when needed. Omit routine narration and repeated summaries.
- Start with scoped `rg` searches, filenames and narrow line ranges. Expand only to resolve a specific uncertainty. Reuse gathered facts; reread when changed or unresolved. Batch independent reads; keep dependent actions sequential.
- Use quiet flags and small output limits sufficient for the result. For noisy builds/tests, save full output to a temporary log and return exit status plus a short result. On failure, inspect relevant excerpts and expand as needed. Preserve failure status; never infer success from silence or truncation. Keep secrets out of logs.
- Avoid duplicate plans, reports and receipt files. Keep one concise checkpoint only when work needs resuming: decisions, exact working state, essential evidence and next action. Use skills, research and reviews only when they resolve a concrete need; stop when actionable uncertainty is resolved.

## Verification and progress

- Verify changed behavior through the actual integration path when practical, including relevant failure and boundary cases. Use proportionate checks; inspection can suffice for simple edits. Add tests for meaningful contracts and regressions, not implementation details.
- Run necessary checks once; repeat or broaden for changes, failures, remaining risk or explicit requirements. Investigate the first loss of progress before adding workarounds.
- Before further experiments, preserve a reproducible working candidate, including uncommitted source, build, settings and results. Compare observable behavior; long runs must advance the product or resolve a decision. Define a stopping condition and clean up owned processes.
- Claim only observed results. Distinguish inference and unverified behavior. Passing tests or low latency alone do not establish product quality.

## Git

- Before editing, check branch, working-tree status and affected-file changes. Preserve unrelated tracked and untracked work. Follow current authorization for commits, pushes and destructive operations.
- Stage exact paths or hunks; inspect the staged diff. Exclude secrets, logs, local state, plans, prompts and generated artifacts unless explicitly requested.
- Subject: `<type>: <lower-case imperative summary>`. Types: `feat`, `fix`, `refactor`, `perf`, `test`, `docs`, `build`, `ci`, `chore`, `revert`.
- Omit the body when the subject suffices. Otherwise use concise lowercase `-` bullets for useful context or rationale. No scope, trailers, attribution, authorship/tool references, process narration or filler.

## Repository map

Cargo workspace (`resolver = "2"`, pinned to `nightly-2026-11-24` in `rust-toolchain.toml`; root uses `#![feature(random)]` and `#![windows_subsystem = "windows"]`).

- Root binary crate `fluffy_injector` (`Cargo.toml`, `build.rs`):
  - `src/main.rs`: CLI dispatch (`cli::run`), `taut::single_instance("fluffy-injector")`, config load, `glass_host::run` with `taut::run` fallback.
  - `src/app.rs`: `InjectorApp` state machine bridging background workers (process scanner, icon loader, debounced `SettingsWriter`, injection worker) to `fluffy_ui::show`.
  - `src/glass_host.rs`: Custom Win32 frameless window host (`WS_EX_NOREDIRECTIONBITMAP`) driving `taut::Ui` + `taut::Surface` directly over `GlassCompositor`, plus `wake()`, native `.dll` file picker (`pick_dll_file`), Win32 clipboard, drag-and-drop, DPI/Snap Layouts, and close save-hold.
  - `src/window_material.rs`: `GlassCompositor` (WinRT `Compositor` + `HostBackdropBrush` -> D2D1 `GaussianBlur`/`Saturation`/`Blend` + premultiplied D3D11/DXGI `FLIP_SEQUENTIAL` swap chain, DWM rounded corners/dark mode/host backdrop, High Contrast & `AdvancedEffectsEnabled` checks).
  - `src/cli.rs`: Headless CLI mode (`AttachConsole(ATTACH_PARENT_PROCESS)`).
  - `src/models.rs`: `Config` (RON persistence via `taut::storage`), `Dll`, `ProcessInfo`, `InjectionMethod` (6 methods: Standard, NtCreateThreadEx, ThreadHijack, QueueUserApc, LdrLoadDll, ManualMap), `StoredPlacement`.
  - `src/settings.rs`: Debounced (`250ms`), coalescing background `SettingsWriter` with revision ACKs.
  - `src/core/injector.rs`: Loader-based injection paths, temp copy/rename handling, target architecture checks.
  - `src/core/manual_map.rs`: 64-bit remote PE manual mapper (`wraith-rs`), relocations, TLS callbacks, import resolution, optional PE header erasure.
  - `src/core/process_scanner.rs`: Background ToolHelp32 scanner with adaptive focus/background/minimized intervals (`500ms`/`2000ms`/`5000ms`) and `ScanControl::Nudge`.
  - `src/core/icon_loader.rs`: Background icon extractor (`ExtractIconExW`/`SHGetFileInfoW` + legacy `hbmMask` alpha reconstruction + bundled PNG decode).
- Pure UI crate `fluffy-ui` (`crates/fluffy-ui/Cargo.toml`):
  - Zero Win32 dependencies; pure `taut 1.0` (`gpu`, `gpu-draw`, `woff2`, `cff`) + `serde`.
  - `crates/fluffy-ui/src/lib.rs`: Public re-exports (`show`, `window_config`, `UiView`, `UiState`, `UiCommand`, `UiPrefs`, `Palette`, `Metrics`).
  - `crates/fluffy-ui/src/model.rs`: Pure UI view/command/preference structs, window size constants (`DEFAULT_WINDOW_SIZE`, `MIN_WINDOW_SIZE`), presets (`Dusk`, `Tide`, `Obsidian`, `Daylight`), glass materials (`Frosted`, `Clear`, `Smoked`, `Solid`).
  - `crates/fluffy-ui/src/view.rs`: Complete Studio UI tree (`Inject`, `Processes`, `Appearance` popover), keyboard shortcuts, titlebar hit-testing.
  - `crates/fluffy-ui/src/theme.rs`: `Palette`, `Metrics`, and `taut::Theme` derivation.
  - `crates/fluffy-ui/src/backdrop.rs`: `BackdropCache` — tinted veil over live WinRT glass vs. opaque procedural orb/grain mesh in headless/fallback mode.
  - `crates/fluffy-ui/src/text.rs`: Bundled variable WOFF2 `Figtree` + `JetBrains Mono` (`crates/fluffy-ui/assets/fonts/`) with quarter-pixel subpixel placement and gamma 2.2 `SkMaskGamma`.
  - `crates/fluffy-ui/src/icons.rs`: Brand SVG emblem and 16x16 vector icon paths.
  - `crates/fluffy-ui/examples/preview.rs`: Standalone interactive preview, headless PNG snapshot suite, and README screenshot generator.
- Packaging, scripts & docs:
  - `scripts/dev-check.ps1`: Fast local build/test/clippy/preview runner with automatic `lld-link.exe` detection.
  - `DESIGN.md`: Visual tokens, typography, materials, and layout specification.
  - `installer/fluffy-injector.iss`, `installer/Install-FluffyInjector.ps1`, `.github/workflows/rust.yml`: Release build & Inno Setup packaging.

## Fast dev & verification loop

- Prefer `scripts/dev-check.ps1` for local loops. It auto-detects `lld-link.exe` (`PATH` or `C:\Program Files\LLVM\bin\lld-link.exe`), isolates `lld-link` outputs in `target/lld` (so mixing `dev-check.ps1` and plain `cargo` never thrashes dependency fingerprints in `target/`), and falls back safely to MSVC `link.exe`:
  - Default fast unit tests (skips empty doc-tests): `.\scripts\dev-check.ps1`
  - Link-free typecheck across all targets: `.\scripts\dev-check.ps1 -Check`
  - Unit tests + clippy + UI preview compile: `.\scripts\dev-check.ps1 -Clippy -Preview`
  - Fast optimized local binary (`[profile.fast-release]`): `.\scripts\dev-check.ps1 -NoTest -FastRelease`
  - Full CI-parity verification before handoff: `cargo test --workspace` and `cargo clippy --workspace --all-targets`
- Profiles in `Cargo.toml`:
  - `[profile.dev]` uses `debug = "line-tables-only"` and `codegen-units = 256` to minimize PDB/link time.
  - `[profile.dev.package."*"]` sets `opt-level = 1` so `taut` rasterization, WOFF2 shaping, snapshots, and UI tests run fast while workspace crates stay at `opt-level = 0`.
  - `[profile.fast-release]` (`opt-level = 2`, `lto = "thin"`, `codegen-units = 16`, `strip = "symbols"`) produces a stripped ThinLTO local binary (note: default `[profile.release]` uses `lto = false`, so plain `cargo build --release` is faster for single-file incremental release rebuilds); `[profile.release]` remains untouched for CI releases.
- `build.rs` embeds `assets/icon.ico` and `Cargo.toml` version info via `winresource` with explicit `cargo:rerun-if-changed` directives (`build.rs`, `Cargo.toml`, `assets/icon.ico`) so `.rs` edits do not re-invoke `rc.exe`. CI verifies `fluffy_injector.exe` `ProductVersion` matches `Cargo.toml`.

## UI preview & snapshot workflow

- Keep UI changes isolated in `crates/fluffy-ui` whenever possible so you can iterate without relinking the Win32/WinRT host:
  - Interactive mock preview: `cargo run -p fluffy-ui --example preview`
  - Headless 10-variant PNG snapshot suite (100% & 125% DPI, dark/light, narrow, appearance sheet, solid/processes): `cargo run -p fluffy-ui --example preview -- --snapshot target/ui-snapshots` (or `.\scripts\dev-check.ps1 -NoTest -SnapshotDir target/ui-snapshots`)
  - Regenerate README screenshots (`docs/assets/readme/app-{dark,light}.png`, `assets/screenshot.png`): `cargo run -p fluffy-ui --example preview -- --readme`
- Consult `DESIGN.md` before changing colors, spacing, radii, typography weights, or motion springs.

## WinRT DirectComposition & taut 1.0 invariants

- **Two-layer glass composition (`src/window_material.rs` + `src/glass_host.rs`)**:
  - The host window MUST use `WS_EX_NOREDIRECTIONBITMAP` with `DwmExtendFrameIntoClientArea(-1)` and `DWMWA_USE_HOSTBACKDROPBRUSH`.
  - Layer 0 (`backdrop_visual`) is a WinRT `HostBackdropBrush` -> D2D1 `GaussianBlur` -> `Saturation(1.65)` -> `Blend(Darken)` ceiling brush; Layer 1 (`ui_visual`) is a `B8G8R8A8_UNORM` `DXGI_ALPHA_MODE_PREMULTIPLIED` `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL` swap chain fed by `taut::Surface::pixels`.
  - `DispatcherQueue` (`DQTYPE_THREAD_CURRENT`, `DQTAT_COM_NONE`) must exist on the UI thread before `Compositor::new()`, and the `DispatcherQueueController` must stay alive for the process lifetime.
  - Live blur slider updates hit `brush.Properties().InsertScalar("Blur.StandardDeviation", sd)` (zero-alloc) when `CreateEffectFactoryWithProperties` succeeds; note `blur_sd <= 0.01` builds a non-blur graph, so initial creation uses `init_blur.max(1.0)`.
- **Transparent root page invariant (`crates/fluffy-ui/src/view.rs` + `backdrop.rs`)**:
  - When `view.live_backdrop && material != GlassMaterial::Solid`, `ui.theme.bg` MUST be `Color::NONE` so `taut::Surface` clears dirty rects to `0x00000000` instead of opaque background pixels.
  - When `live_backdrop == true`, `BackdropCache` must only paint a clean tinted veil + subtle top sheen (never fake color orbs or upscaled noise grain); fake orbs/grain are exclusively for `live_backdrop == false` (headless snapshots and `taut::run` fallback).
  - Respect `system_transparency_allowed()` (`SPI_GETHIGHCONTRAST` + `UISettings::AdvancedEffectsEnabled`); refresh on `WM_SETTINGCHANGE` and `WM_THEMECHANGED`.
- **Host/UI seam (`src/glass_host.rs`, `src/app.rs`, `crates/fluffy-ui`)**:
  - Background threads (`process_scanner`, `icon_loader`, `settings`, injection worker) MUST wake via `crate::glass_host::wake()` (posts `WM_APP_WAKE` to `HOST_HWND`, falling back to `taut::Waker.wake()`).
  - `glass_host` runs `ui.set_native_file_dialog(false)` and sets `app.use_host_file_picker = true` so `.dll` picking uses `glass_host::pick_dll_file` anchored to the live `HWND`.
  - Frameless resize/drag/Snap Layouts rely on `WM_NCCALCSIZE` + `WM_NCHITTEST` delegating to `ui.hit_test(logical, resizable)` (including `HTMAXBUTTON` handling) and `WM_CLOSE` routing through `ui.request_close()` so `InjectorApp::handle_close` can flush pending settings before `DestroyWindow`.
  - Never couple `crates/fluffy-ui` to `windows` or `wraith-rs`; host capabilities pass through `UiView` and `UiCommand`.
