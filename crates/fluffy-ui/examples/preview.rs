//! Standalone preview and headless PNG snapshot renderer for `fluffy-ui`.
//!
//! Run interactively:
//!   cargo run -p fluffy-ui --example preview
//!
//! Render PNG snapshots at 100% and 125% DPI across all themes, glass modes, and views:
//!   cargo run -p fluffy-ui --example preview -- --snapshot target/ui-snapshots

use fluffy_ui::{
    show, window_config, ActiveTab, GlassMaterial, ModeOptionSpec, ModeSpec, ModuleEntry, Notice,
    NoticeLevel, ProcessEntry, StylePreset, UiCommand, UiPrefs, UiState, UiView,
    DEFAULT_SPLIT_RATIO, DEFAULT_WINDOW_SIZE, MIN_WINDOW_SIZE,
};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};
use taut::geom::Size;
use taut::{LocalClipboard, Picture, Surface, Ui};

struct MockApp {
    state: UiState,
    processes: Vec<ProcessEntry>,
    blocked: Vec<String>,
    selected_pid: Option<u32>,
    remembered_process: Option<String>,
    multiple_matches: bool,
    is_loading: bool,
    scan_failed: bool,
    modules: Vec<ModuleEntry>,
    modes: Vec<ModeSpec>,
    selected_mode: usize,
    is_busy: bool,
    busy_until: Option<Instant>,
    last_run_summary: Option<String>,
    split_ratio: f32,
    prefs: UiPrefs,
    notices: Vec<Notice>,
    next_notice: u64,
    primary_label: &'static str,
    primary_busy_label: &'static str,
    icons_loaded: bool,
    proc_icons: HashMap<String, Picture>,
    dll_icon: Option<Picture>,
    app_icon: Option<Picture>,
}

impl MockApp {
    fn populated() -> Self {
        Self {
            state: UiState::new(),
            processes: vec![
                ProcessEntry {
                    pid: 28412,
                    name: "notepad.exe".into(),
                    exe_path: r"C:\Windows\System32\notepad.exe".into(),
                    is_favorite: true,
                },
                ProcessEntry {
                    pid: 14820,
                    name: "shader_studio.exe".into(),
                    exe_path: r"C:\Workspace\ShaderStudio\shader_studio.exe".into(),
                    is_favorite: true,
                },
                ProcessEntry {
                    pid: 52664,
                    name: "sample_app.exe".into(),
                    exe_path: r"C:\Workspace\SampleApp\sample_app.exe".into(),
                    is_favorite: false,
                },
                ProcessEntry {
                    pid: 37200,
                    name: "render_sandbox_x64.exe".into(),
                    exe_path: r"D:\Dev\RenderSandbox\bin\render_sandbox_x64.exe".into(),
                    is_favorite: false,
                },
                ProcessEntry {
                    pid: 44620,
                    name: "audio_preview_host.exe".into(),
                    exe_path: r"D:\Dev\AudioHost\audio_preview_host.exe".into(),
                    is_favorite: false,
                },
                ProcessEntry {
                    pid: 19004,
                    name: "very_long_application_binary_name_for_truncation_check.exe".into(),
                    exe_path: r"D:\Dev\LongPath\very_long_application_binary_name_for_truncation_check.exe".into(),
                    is_favorite: false,
                },
            ],
            blocked: vec!["background_updater.exe".into()],
            selected_pid: Some(28412),
            remembered_process: Some("notepad.exe".into()),
            multiple_matches: false,
            is_loading: false,
            scan_failed: false,
            modules: vec![
                ModuleEntry {
                    path: r"D:\Dev\Projects\overlay\target\release\overlay_hud.dll".into(),
                    selected: true,
                    exists: true,
                },
                ModuleEntry {
                    path: r"D:\Dev\Projects\profiler\target\release\frame_profiler.dll".into(),
                    selected: true,
                    exists: true,
                },
                ModuleEntry {
                    path: r"D:\Dev\Projects\hotreload\target\debug\ui_inspector_bridge.dll".into(),
                    selected: false,
                    exists: true,
                },
                ModuleEntry {
                    path: r"D:\Dev\OldBuild\archived\v0.4\missing_plugin.dll".into(),
                    selected: false,
                    exists: false,
                },
            ],
            modes: vec![
                ModeSpec {
                    id: "standard",
                    label: "Standard (LoadLibrary)",
                    short_label: "Standard",
                    description: "Loads each module through the standard Windows library loader.",
                    options: vec![
                        ModeOptionSpec {
                            id: "copy",
                            label: "Copy before load",
                            description: "Loads a temporary copy so your build output stays unlocked.",
                            checked: true,
                            enabled: true,
                        },
                        ModeOptionSpec {
                            id: "unique_name",
                            label: "Unique copy name",
                            description: "Gives each temporary copy a unique file name for side-by-side reloads.",
                            checked: false,
                            enabled: true,
                        },
                    ],
                },
                ModeSpec {
                    id: "direct",
                    label: "Direct loader",
                    short_label: "Direct",
                    description: "Uses an alternate host-provided loading path.",
                    options: vec![ModeOptionSpec {
                        id: "copy",
                        label: "Copy before load",
                        description: "Loads a temporary copy so your build output stays unlocked.",
                        checked: true,
                        enabled: true,
                    }],
                },
                ModeSpec {
                    id: "apc",
                    label: "Queued loader",
                    short_label: "Queued",
                    description: "Dispatches loading onto an alertable worker thread.",
                    options: vec![ModeOptionSpec {
                        id: "copy",
                        label: "Copy before load",
                        description: "Loads a temporary copy so your build output stays unlocked.",
                        checked: true,
                        enabled: true,
                    }],
                },
                ModeSpec {
                    id: "in_memory",
                    label: "In-memory loader",
                    short_label: "In-memory",
                    description: "Loads the module image directly without locking the source file on disk.",
                    options: vec![ModeOptionSpec {
                        id: "cleanup",
                        label: "Trim metadata",
                        description: "Optional post-load cleanup supplied by the host.",
                        checked: false,
                        enabled: true,
                    }],
                },
            ],
            selected_mode: 0,
            is_busy: false,
            busy_until: None,
            last_run_summary: Some("Last reload · 18 ms".into()),
            split_ratio: DEFAULT_SPLIT_RATIO,
            prefs: UiPrefs::default(),
            notices: Vec::new(),
            next_notice: 1,
            primary_label: "Load",
            primary_busy_label: "Loading…",
            icons_loaded: false,
            proc_icons: HashMap::new(),
            dll_icon: None,
            app_icon: None,
        }
    }

    fn readme_showcase() -> Self {
        let mut app = Self::populated();
        app.primary_label = "Inject";
        app.primary_busy_label = "Injecting…";
        app.last_run_summary = Some("Injected 2 · 14 ms".into());
        app.modes = vec![
            ModeSpec {
                id: "standard",
                label: "Standard (LoadLibrary)",
                short_label: "Standard",
                description: "CreateRemoteThread calls LoadLibraryW.",
                options: vec![
                    ModeOptionSpec {
                        id: "copy",
                        label: "Copy on inject",
                        description: "Keeps the original DLL free for rebuilding.",
                        checked: true,
                        enabled: true,
                    },
                    ModeOptionSpec {
                        id: "unique_name",
                        label: "Random name",
                        description: "Gives the copied DLL a random name.",
                        checked: false,
                        enabled: true,
                    },
                ],
            },
            ModeSpec {
                id: "stealth_thread",
                label: "Stealth thread",
                short_label: "Stealth",
                description: "NtCreateThreadEx calls LoadLibraryW.",
                options: vec![],
            },
            ModeSpec {
                id: "thread_hijack",
                label: "Thread hijack",
                short_label: "Hijack",
                description: "Redirects an existing target thread.",
                options: vec![],
            },
            ModeSpec {
                id: "queue_apc",
                label: "Queue APC",
                short_label: "APC",
                description: "Queues a user-mode APC to target threads.",
                options: vec![],
            },
            ModeSpec {
                id: "ldr_load",
                label: "Ldr load",
                short_label: "Ldr",
                description: "Calls ntdll!LdrLoadDll directly.",
                options: vec![],
            },
            ModeSpec {
                id: "manual_map",
                label: "Manual map",
                short_label: "Manual map",
                description: "Maps and relocates the image without the Windows loader.",
                options: vec![],
            },
        ];
        app
    }

    fn ensure_mock_icons(&mut self, ui: &mut Ui) {
        if self.icons_loaded {
            return;
        }
        self.icons_loaded = true;
        self.proc_icons.insert(
            r"C:\Windows\System32\notepad.exe".into(),
            ui.add_picture(32, mock_notepad_icon()),
        );
        self.proc_icons.insert(
            r"C:\Workspace\ShaderStudio\shader_studio.exe".into(),
            ui.add_picture(32, mock_app_icon(0x7c3aed, 0x38bdf8, 0xf5eeff)),
        );
        self.proc_icons.insert(
            r"C:\Workspace\SampleApp\sample_app.exe".into(),
            ui.add_picture(32, mock_app_icon(0x0f8a66, 0x34d399, 0xecfdf5)),
        );
        self.proc_icons.insert(
            r"D:\Dev\RenderSandbox\bin\render_sandbox_x64.exe".into(),
            ui.add_picture(32, mock_app_icon(0xd97706, 0xfbbf24, 0xfffbeb)),
        );
        self.proc_icons.insert(
            r"D:\Dev\AudioHost\audio_preview_host.exe".into(),
            ui.add_picture(32, mock_app_icon(0xdb2777, 0xf472b6, 0xfdf2f8)),
        );
        self.dll_icon = Some(ui.add_picture(32, mock_dll_icon()));
        if let Some((w, px)) = taut::png::decode(include_bytes!("../../../assets/icon.png")) {
            self.app_icon = Some(ui.add_picture(w, px));
        }
    }

    fn add_notice(&mut self, level: NoticeLevel, message: impl Into<String>) {
        self.notices.push(Notice {
            id: self.next_notice,
            level,
            message: message.into(),
            expires: Instant::now() + Duration::from_secs(4),
        });
        self.next_notice += 1;
    }

    fn describe(&mut self, ui: &mut Ui) {
        self.ensure_mock_icons(ui);
        let now = Instant::now();
        if let Some(until) = self.busy_until {
            if now >= until {
                self.busy_until = None;
                self.is_busy = false;
                self.last_run_summary = Some("Reloaded · 14 ms".into());
                self.add_notice(NoticeLevel::Success, "Loaded 2 module(s) into target.");
            } else {
                ui.wake_after(until.saturating_duration_since(now));
            }
        }
        self.notices.retain(|n| n.expires > now);

        let icons = &self.proc_icons;
        let process_icon = |path: &str| icons.get(path).copied();
        let view = UiView {
            app_title: "Fluffy",
            processes: &self.processes,
            blocked_processes: &self.blocked,
            selected_pid: self.selected_pid,
            remembered_process: self.remembered_process.as_deref(),
            multiple_matches: self.multiple_matches,
            is_loading_processes: self.is_loading,
            scan_failed: self.scan_failed,
            modules: &self.modules,
            modes: &self.modes,
            selected_mode: self.selected_mode,
            is_busy: self.is_busy,
            can_run: !self.is_loading
                && !self.scan_failed
                && !self.is_busy
                && self.selected_pid.is_some(),
            primary_action_label: self.primary_label,
            primary_busy_label: self.primary_busy_label,
            last_run_summary: self.last_run_summary.as_deref(),
            notices: &self.notices,
            split_ratio: self.split_ratio,
            prefs: &self.prefs,
            process_icon: &process_icon,
            module_icon: self.dll_icon,
            app_icon: self.app_icon,
            live_backdrop: false,
            now,
        };
        let commands = show(ui, &mut self.state, &view);
        for cmd in commands {
            self.apply(cmd, ui);
        }
    }

    fn apply(&mut self, cmd: UiCommand, ui: &mut Ui) {
        match cmd {
            UiCommand::RequestClose => {
                ui.quit();
                return;
            }
            UiCommand::SelectProcess { pid, name } => {
                self.selected_pid = Some(pid);
                self.remembered_process = Some(name);
            }
            UiCommand::ToggleFavorite(name) => {
                for p in &mut self.processes {
                    if p.name.eq_ignore_ascii_case(&name) {
                        p.is_favorite = !p.is_favorite;
                    }
                }
            }
            UiCommand::BlockProcess(name) => {
                self.processes.retain(|p| !p.name.eq_ignore_ascii_case(&name));
                if !self.blocked.iter().any(|b| b.eq_ignore_ascii_case(&name)) {
                    self.blocked.push(name);
                }
            }
            UiCommand::UnblockProcess(index) => {
                if index < self.blocked.len() {
                    let name = self.blocked.remove(index);
                    self.processes.push(ProcessEntry {
                        pid: 60000 + index as u32,
                        name: name.clone(),
                        exe_path: format!(r"C:\Apps\{name}"),
                        is_favorite: false,
                    });
                }
            }
            UiCommand::PickModule => {
                let n = self.modules.len() + 1;
                self.modules.push(ModuleEntry {
                    path: format!(r"D:\Dev\Plugins\plugin_{n}.dll"),
                    selected: true,
                    exists: true,
                });
                self.add_notice(NoticeLevel::Info, format!("Added plugin_{n}.dll"));
            }
            UiCommand::DropModules(paths) => {
                for path in paths {
                    self.modules.push(ModuleEntry {
                        path: path.display().to_string(),
                        selected: true,
                        exists: true,
                    });
                }
            }
            UiCommand::ToggleModule { index, selected } => {
                if let Some(m) = self.modules.get_mut(index) {
                    m.selected = selected;
                }
            }
            UiCommand::SetAllModulesSelected(selected) => {
                for m in &mut self.modules {
                    m.selected = selected;
                }
            }
            UiCommand::RemoveModule(index) => {
                if index < self.modules.len() {
                    self.modules.remove(index);
                    self.add_notice(NoticeLevel::Info, "Removed 1 module.");
                }
            }
            UiCommand::RemoveSelectedModules => {
                let before = self.modules.len();
                self.modules.retain(|m| !m.selected);
                let removed = before - self.modules.len();
                self.add_notice(NoticeLevel::Info, format!("Removed {removed} module(s)."));
            }
            UiCommand::OpenModuleLocation(index) => {
                if let Some(m) = self.modules.get(index) {
                    self.add_notice(NoticeLevel::Info, format!("Open folder: {}", m.file_name()));
                }
            }
            UiCommand::SelectMode(index) => {
                if index < self.modes.len() {
                    self.selected_mode = index;
                }
            }
            UiCommand::ToggleModeOption {
                mode_id,
                option_id,
                checked,
            } => {
                if let Some(mode) = self.modes.iter_mut().find(|m| m.id == mode_id) {
                    if let Some(opt) = mode.options.iter_mut().find(|o| o.id == option_id) {
                        opt.checked = checked;
                    }
                    if option_id == "copy" {
                        if let Some(unique) = mode.options.iter_mut().find(|o| o.id == "unique_name")
                        {
                            unique.enabled = checked;
                        }
                    }
                }
            }
            UiCommand::RunModules(paths) => {
                if !paths.is_empty() {
                    self.is_busy = true;
                    self.busy_until = Some(Instant::now() + Duration::from_millis(850));
                }
            }
            UiCommand::SetSplitRatio(ratio) => self.split_ratio = ratio,
            UiCommand::UpdatePrefs(prefs) => self.prefs = prefs,
            UiCommand::DismissNotice(id) => self.notices.retain(|n| n.id != id),
        }
        ui.rerun();
    }
}

/// Crisp 32x32 Windows 11-inspired Notepad icon for visual preview verification.
fn mock_notepad_icon() -> Vec<u32> {
    let mut px = vec![0u32; 32 * 32];
    for y in 0..32usize {
        for x in 0..32usize {
            // Rounded blue cover
            let in_body = (4..28).contains(&x) && (5..30).contains(&y);
            let corner = (x <= 5 || x >= 26) && (y <= 6 || y >= 28);
            if in_body && !corner {
                let t = (y - 5) as f32 / 25.0;
                let r = (36.0 + t * 18.0) as u32;
                let g = (146.0 + t * 50.0) as u32;
                let b = (224.0 + t * 24.0) as u32;
                px[y * 32 + x] = 0xff00_0000 | (r << 16) | (g << 8) | b;
            }
            // Top binding bar
            if (4..28).contains(&x) && (5..10).contains(&y) && !(x <= 5 && y <= 6) && !(x >= 26 && y <= 6) {
                px[y * 32 + x] = 0xff0f_6cbd;
            }
            // Spiral tabs
            if (y == 3 || y == 4 || y == 5) && (x == 9 || x == 10 || x == 15 || x == 16 || x == 21 || x == 22) {
                px[y * 32 + x] = 0xffa8_d8ff;
            }
            // White ruled lines inside page
            if (9..23).contains(&x) && (y == 14 || y == 18 || y == 22) {
                px[y * 32 + x] = 0xffe8_f6ff;
            }
            if (9..18).contains(&x) && y == 25 {
                px[y * 32 + x] = 0xffd0_ecff;
            }
        }
    }
    px
}

fn mock_app_icon(c1: u32, c2: u32, glyph: u32) -> Vec<u32> {
    let mut px = vec![0u32; 32 * 32];
    let (r1, g1, b1) = (((c1 >> 16) & 255) as f32, ((c1 >> 8) & 255) as f32, (c1 & 255) as f32);
    let (r2, g2, b2) = (((c2 >> 16) & 255) as f32, ((c2 >> 8) & 255) as f32, (c2 & 255) as f32);
    for y in 0..32usize {
        for x in 0..32usize {
            let dx = (x as f32 - 15.5).abs();
            let dy = (y as f32 - 15.5).abs();
            let dist = ((dx - 9.0).max(0.0).powi(2) + (dy - 9.0).max(0.0).powi(2)).sqrt();
            if dist <= 5.5 {
                let t = ((x + y) as f32 / 62.0).clamp(0.0, 1.0);
                let r = (r1 * (1.0 - t) + r2 * t) as u32;
                let g = (g1 * (1.0 - t) + g2 * t) as u32;
                let b = (b1 * (1.0 - t) + b2 * t) as u32;
                px[y * 32 + x] = 0xff00_0000 | (r << 16) | (g << 8) | b;
            }
            if (dx + dy) <= 6.5 && (dx + dy) >= 3.2 {
                px[y * 32 + x] = 0xff00_0000 | glyph;
            }
        }
    }
    px
}

fn mock_dll_icon() -> Vec<u32> {
    let mut px = vec![0u32; 32 * 32];
    for y in 4..28usize {
        for x in 5..27usize {
            let corner = (x == 5 || x == 26) && (y == 4 || y == 27);
            if !corner {
                px[y * 32 + x] = 0xff2b_2445;
            }
            if x == 6 || x == 25 || y == 5 || y == 26 {
                px[y * 32 + x] = 0xff7c_66b8;
            }
            if (10..22).contains(&x) && (y == 11 || y == 16 || y == 21) {
                px[y * 32 + x] = 0xffd6_b8ff;
            }
        }
    }
    px
}

fn render_png(app: &mut MockApp, size: [f32; 2], scale: f32, out: &Path) {
    let mut ui = Ui::new(
        taut::platform::system_text(),
        Box::new(LocalClipboard::default()),
    );
    ui.resize(Size { w: size[0], h: size[1] }, scale);
    for _ in 0..4 {
        ui.run(&mut |ui| app.describe(ui));
    }
    let png = Surface::draw(&mut ui, 64).to_png();
    std::fs::write(out, png).expect("failed to write snapshot PNG");
}

fn run_snapshots(out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("failed to create snapshot directory");

    let variants: &[(&str, [f32; 2], f32, fn(&mut MockApp))] = &[
        ("dusk-100-home.png", DEFAULT_WINDOW_SIZE, 1.0, |_| {}),
        ("dusk-125-home.png", DEFAULT_WINDOW_SIZE, 1.25, |_| {}),
        ("dusk-100-appearance.png", DEFAULT_WINDOW_SIZE, 1.0, |app| {
            app.state.appearance_open = true;
        }),
        ("dusk-125-appearance.png", DEFAULT_WINDOW_SIZE, 1.25, |app| {
            app.state.appearance_open = true;
        }),
        ("dusk-100-narrow-appearance.png", MIN_WINDOW_SIZE, 1.0, |app| {
            app.state.appearance_open = true;
        }),
        ("dusk-125-narrow-appearance.png", MIN_WINDOW_SIZE, 1.25, |app| {
            app.state.appearance_open = true;
        }),
        ("dusk-100-solid.png", DEFAULT_WINDOW_SIZE, 1.0, |app| {
            app.prefs.set_material(GlassMaterial::Solid);
        }),
        ("daylight-100-home.png", DEFAULT_WINDOW_SIZE, 1.0, |app| {
            app.prefs.set_preset(StylePreset::Daylight);
        }),
        ("dusk-100-processes.png", DEFAULT_WINDOW_SIZE, 1.0, |app| {
            app.state.active_tab = ActiveTab::Processes;
        }),
        ("dusk-100-narrow.png", MIN_WINDOW_SIZE, 1.0, |_| {}),
    ];

    for (name, size, scale, setup) in variants {
        let mut app = MockApp::populated();
        setup(&mut app);
        let path = out_dir.join(name);
        render_png(&mut app, *size, *scale, &path);
        println!("saved {}", path.display());
    }
}

fn run_readme_screenshots() {
    let dark_path = Path::new("docs/assets/readme/app-dark.png");
    let light_path = Path::new("docs/assets/readme/app-light.png");
    let legacy_path = Path::new("assets/screenshot.png");

    let mut dark = MockApp::readme_showcase();
    render_png(&mut dark, DEFAULT_WINDOW_SIZE, 1.25, dark_path);
    std::fs::copy(dark_path, legacy_path).expect("failed to copy screenshot to assets/");
    println!("saved {} and {}", dark_path.display(), legacy_path.display());

    let mut light = MockApp::readme_showcase();
    light.prefs.set_preset(StylePreset::Daylight);
    render_png(&mut light, DEFAULT_WINDOW_SIZE, 1.25, light_path);
    println!("saved {}", light_path.display());
}

fn main() {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--snapshot") => {
            let dir = args
                .next()
                .unwrap_or_else(|| "target/ui-snapshots".to_string());
            run_snapshots(Path::new(&dir));
            return;
        }
        Some("--readme") => {
            run_readme_screenshots();
            return;
        }
        _ => {}
    }

    let mut app = MockApp::populated();
    let window = window_config("Fluffy", None);
    taut::run(window, move |ui| app.describe(ui));
}
