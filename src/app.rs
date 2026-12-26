use crate::core::{
    icon_loader::{self, IconData, IconRequest},
    injector, process_scanner,
};
use crate::models::{Config, Dll, InjectionMethod, ProcessInfo, StoredPlacement, APP_NAME};
use crate::settings::SettingsWriter;
use fluffy_ui::{
    ModeOptionSpec, ModeSpec, ModuleEntry, Notice, NoticeLevel, ProcessEntry, UiCommand, UiState,
    UiView,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use taut::{FileDialog, Picture, Ui};
use windows::core::{w, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const BACKGROUND_BATCH: usize = 16;
const MAX_ICON_REQUESTS: usize = 24;
const WORKER_CHECK: Duration = Duration::from_millis(150);
// Scan the process list often while the window is in use, slower when it is not,
// and barely at all while minimized: nobody is watching an idle background app.
const SCAN_FOCUSED_MS: u64 = 500;
const SCAN_BACKGROUND_MS: u64 = 2_000;
const SCAN_MINIMIZED_MS: u64 = 5_000;

pub(crate) enum BackgroundMessage {
    Processes(Vec<ProcessInfo>),
    ScanError(String),
    SettingsSaved(u64, Result<(), String>),
}

enum IconState {
    Pending,
    Ready(Option<Picture>),
}

enum CloseAfterSave {
    Waiting,
    SavedAt(Instant),
    Failed,
}

impl IconState {
    fn picture(&self) -> Option<Picture> {
        match self {
            Self::Ready(picture) => *picture,
            Self::Pending => None,
        }
    }
}

struct InjectionResult {
    total: usize,
    failures: Vec<String>,
    cleanup_warnings: Vec<String>,
}

pub(crate) struct InjectorApp {
    pub processes: Vec<ProcessInfo>,
    pub selected_process: Option<u32>,
    pub config: Config,
    pub is_loading_processes: bool,
    pub scan_failed: bool,
    icon_cache: HashMap<PathBuf, IconState>,
    app_icon: Option<IconState>,
    dll_icon: Option<IconState>,
    pub settings_writable: bool,
    pub live_backdrop: bool,
    pub use_host_file_picker: bool,
    pending_file_pick: bool,
    ui_state: UiState,
    notices: Vec<Notice>,
    next_notice: u64,
    settings: Option<SettingsWriter>,
    close_after_save: Option<CloseAfterSave>,
    files: FileDialog,
    background_rx: Receiver<BackgroundMessage>,
    background_tx: Sender<BackgroundMessage>,
    icon_worker: Option<icon_loader::Worker>,
    scan_control: Option<Sender<process_scanner::ScanControl>>,
    scan_interval: Arc<AtomicU64>,
    was_focused: bool,
    injection: Option<Receiver<InjectionResult>>,
    injection_started: Option<Instant>,
    last_run_summary: Option<String>,
    close_requested_by_ui: bool,
}

impl InjectorApp {
    pub(crate) fn new(config: Config) -> Self {
        let (background_tx, background_rx) = mpsc::channel();
        let mut files = FileDialog::native();
        files.only(&[".dll"]);

        Self {
            processes: Vec::new(),
            selected_process: None,
            config,
            is_loading_processes: true,
            scan_failed: false,
            icon_cache: HashMap::new(),
            app_icon: None,
            dll_icon: None,
            settings_writable: true,
            live_backdrop: false,
            use_host_file_picker: false,
            pending_file_pick: false,
            ui_state: UiState::new(),
            notices: Vec::new(),
            next_notice: 0,
            settings: None,
            close_after_save: None,
            files,
            background_rx,
            background_tx,
            icon_worker: None,
            scan_control: None,
            scan_interval: Arc::new(AtomicU64::new(SCAN_FOCUSED_MS)),
            was_focused: true,
            injection: None,
            injection_started: None,
            last_run_summary: None,
            close_requested_by_ui: false,
        }
    }

    pub(crate) fn describe(&mut self, ui: &mut Ui) {
        if self.scan_control.is_none() {
            let (control_tx, control_rx) = mpsc::channel();
            self.scan_control = Some(control_tx);
            let process_tx = self.background_tx.clone();
            let interval = Arc::clone(&self.scan_interval);
            thread::spawn(move || process_scanner::scan_loop(process_tx, control_rx, interval));
            self.icon_worker = Some(icon_loader::Worker::spawn());
        }
        self.update_scan_rate(ui);
        let mut received = 0;
        while received < BACKGROUND_BATCH {
            let Ok(message) = self.background_rx.try_recv() else {
                break;
            };
            received += 1;
            self.apply_background_message(ui, message);
        }
        if received == BACKGROUND_BATCH {
            ui.wake_after(Duration::ZERO);
        } else if self
            .settings
            .as_mut()
            .is_some_and(SettingsWriter::worker_stopped)
        {
            self.save_finished(Some("The settings writer stopped unexpectedly.".into()));
        }
        self.poll_icons(ui);
        self.poll_injection(ui);
        if self.request_icons() {
            ui.wake_after(WORKER_CHECK);
        }

        let now = Instant::now();
        self.notices.retain(|notice| notice.expires > now);

        let visible_processes: Vec<ProcessEntry> = self
            .processes
            .iter()
            .filter(|process| !self.config.is_blocked(&process.name))
            .map(|process| ProcessEntry {
                pid: process.pid,
                name: process.name.clone(),
                exe_path: process.exe.to_string_lossy().into_owned(),
                is_favorite: self.config.is_favorite(&process.name),
            })
            .collect();
        let modules: Vec<ModuleEntry> = self
            .config
            .dlls
            .iter()
            .map(|dll| ModuleEntry {
                path: dll.path.clone(),
                selected: dll.selected,
                exists: Path::new(&dll.path).is_file(),
            })
            .collect();
        let modes = self.build_mode_specs();
        let icon_cache = &self.icon_cache;
        let process_icon = |path: &str| {
            icon_cache
                .get(Path::new(path))
                .and_then(IconState::picture)
        };
        let can_run = self.can_inject();
        let multiple_matches = self.multiple_matches();

        let view = UiView {
            app_title: APP_NAME,
            processes: &visible_processes,
            blocked_processes: &self.config.blocked,
            selected_pid: self.selected_process,
            remembered_process: self.config.last_selected_app.as_deref(),
            multiple_matches,
            is_loading_processes: self.is_loading_processes,
            scan_failed: self.scan_failed,
            modules: &modules,
            modes: &modes,
            selected_mode: self.config.method.index(),
            is_busy: self.is_injecting(),
            can_run,
            primary_action_label: "Inject",
            primary_busy_label: "Injecting…",
            last_run_summary: self.last_run_summary.as_deref(),
            notices: &self.notices,
            split_ratio: self.config.split_ratio,
            prefs: &self.config.ui,
            process_icon: &process_icon,
            module_icon: self.dll_icon(),
            app_icon: self.app_icon(),
            live_backdrop: self.live_backdrop,
            now,
        };

        let commands = fluffy_ui::show(ui, &mut self.ui_state, &view);
        let mut changed = false;
        let mut needs_rerun = false;
        for command in commands {
            let (cmd_changed, cmd_rerun) = self.apply_ui_command(command);
            changed |= cmd_changed;
            needs_rerun |= cmd_rerun;
        }
        if needs_rerun {
            ui.rerun();
        }

        if !self.files.shown && ui.popup_anchor().is_none() && ui.keys("Ctrl+O") {
            self.pending_file_pick = true;
        }
        if std::mem::take(&mut self.pending_file_pick) {
            if self.use_host_file_picker {
                let folder = if self.files.folder.is_dir() {
                    self.files.folder.clone()
                } else {
                    std::env::current_dir().unwrap_or_default()
                };
                if let Some(path) =
                    crate::glass_host::pick_dll_file(ui.native_window_handle(), &folder)
                {
                    if let Some(parent) = path.parent() {
                        self.files.folder = parent.to_path_buf();
                    }
                    if self.add_dll(path) {
                        changed = true;
                        ui.rerun();
                    }
                }
            } else {
                self.pick_dll();
            }
        }
        if let Some(path) = ui.file_dialog(&mut self.files) {
            if self.add_dll(path) {
                changed = true;
                ui.rerun();
            }
        }
        if let Some(window) = ui.window_placement() {
            let placement = StoredPlacement {
                position: window.position,
                width: window.width,
                height: window.height,
                maximized: window.maximized,
            };
            if self.config.window != Some(placement) {
                self.config.window = Some(placement);
                changed = true;
            }
        }
        self.finish_frame(ui, changed);
    }

    fn finish_frame(&mut self, ui: &mut Ui, changed: bool) {
        if changed && self.settings_writable {
            if !self
                .settings
                .get_or_insert_with(|| SettingsWriter::new(self.background_tx.clone()))
                .submit(&self.config)
            {
                self.save_finished(Some("The settings writer stopped unexpectedly.".into()));
            }
        }
        if self.settings.as_ref().is_some_and(SettingsWriter::saving) {
            ui.wake_after(WORKER_CHECK);
        }
        self.handle_close(ui);
    }

    fn build_mode_specs(&self) -> Vec<ModeSpec> {
        InjectionMethod::ALL
            .into_iter()
            .map(|method| {
                let options = if method == InjectionMethod::ManualMap {
                    vec![ModeOptionSpec {
                        id: "erase_pe_header",
                        label: "Erase PE headers",
                        description:
                            "Wipes the mapped DLL's PE headers after load, so a scanner cannot read them.",
                        checked: self.config.erase_pe_header,
                        enabled: true,
                    }]
                } else {
                    vec![
                        ModeOptionSpec {
                            id: "copy_on_inject",
                            label: "Copy on inject",
                            description: "Keeps the original DLL free for rebuilding.",
                            checked: self.config.copy_dll_on_inject,
                            enabled: true,
                        },
                        ModeOptionSpec {
                            id: "randomize_name",
                            label: "Random name",
                            description: "Gives the copied DLL a random name.",
                            checked: self.config.randomize_dll_name,
                            enabled: self.config.copy_dll_on_inject,
                        },
                    ]
                };
                ModeSpec {
                    id: method.id(),
                    label: method.label(),
                    short_label: method.short_label(),
                    description: method.description(),
                    options,
                }
            })
            .collect()
    }

    fn apply_ui_command(&mut self, command: UiCommand) -> (bool, bool) {
        match command {
            UiCommand::RequestClose => {
                self.close_requested_by_ui = true;
                (false, false)
            }
            UiCommand::SelectProcess { pid, name } => {
                if self.selected_process == Some(pid) {
                    return (false, false);
                }
                self.selected_process = Some(pid);
                self.config.last_selected_app = Some(name);
                (true, true)
            }
            UiCommand::ToggleFavorite(name) => {
                self.config.toggle_favorite(&name);
                (true, true)
            }
            UiCommand::BlockProcess(name) => {
                self.config.block_process(&name);
                self.resolve_selection();
                (true, true)
            }
            UiCommand::UnblockProcess(index) => {
                self.config.unblock_at(index);
                self.resolve_selection();
                (true, true)
            }
            UiCommand::PickModule => {
                self.pending_file_pick = true;
                (false, false)
            }
            UiCommand::DropModules(paths) => {
                let mut added = false;
                for path in paths {
                    added |= self.add_dll(path);
                }
                (added, added)
            }
            UiCommand::ToggleModule { index, selected } => {
                if let Some(dll) = self.config.dlls.get_mut(index) {
                    dll.selected = selected;
                    return (true, true);
                }
                (false, false)
            }
            UiCommand::SetAllModulesSelected(selected) => {
                let mut changed = false;
                for dll in &mut self.config.dlls {
                    if dll.selected != selected {
                        dll.selected = selected;
                        changed = true;
                    }
                }
                (changed, changed)
            }
            UiCommand::RemoveModule(index) => {
                if index < self.config.dlls.len() {
                    self.config.dlls.remove(index);
                    self.add_toast(NoticeLevel::Info, "Removed 1 DLL.");
                    return (true, true);
                }
                (false, false)
            }
            UiCommand::RemoveSelectedModules => {
                let before = self.config.dlls.len();
                self.config.dlls.retain(|dll| !dll.selected);
                let removed = before - self.config.dlls.len();
                if removed > 0 {
                    self.add_toast(NoticeLevel::Info, format!("Removed {removed} DLL(s)."));
                    return (true, true);
                }
                (false, false)
            }
            UiCommand::OpenModuleLocation(index) => {
                if let Some(dll) = self.config.dlls.get(index) {
                    if let Err(error) = open_location(&dll.path) {
                        self.add_toast(NoticeLevel::Error, error);
                        return (false, true);
                    }
                }
                (false, false)
            }
            UiCommand::SelectMode(index) => {
                let next = InjectionMethod::from_index(index);
                if self.config.method != next {
                    self.config.method = next;
                    return (true, true);
                }
                (false, false)
            }
            UiCommand::ToggleModeOption {
                mode_id: _,
                option_id,
                checked,
            } => {
                match option_id {
                    "copy_on_inject" => self.config.copy_dll_on_inject = checked,
                    "randomize_name" => self.config.randomize_dll_name = checked,
                    "erase_pe_header" => self.config.erase_pe_header = checked,
                    _ => return (false, false),
                }
                (true, true)
            }
            UiCommand::RunModules(paths) => {
                self.start_injection(paths);
                (false, true)
            }
            UiCommand::SetSplitRatio(ratio) => {
                if ratio.is_finite() {
                    self.config.split_ratio = ratio;
                    return (true, false);
                }
                (false, false)
            }
            UiCommand::UpdatePrefs(prefs) => {
                if self.config.ui != prefs {
                    self.config.ui = prefs;
                    return (true, true);
                }
                (false, false)
            }
            UiCommand::DismissNotice(id) => {
                self.notices.retain(|n| n.id != id);
                (false, true)
            }
        }
    }

    /// Match the scan cadence to whether the user can see the window, and scan
    /// at once when it regains focus so a restarted target appears immediately.
    fn update_scan_rate(&mut self, ui: &mut Ui) {
        let focused = ui.window_focused();
        let interval = if ui.window_minimized() {
            SCAN_MINIMIZED_MS
        } else if focused {
            SCAN_FOCUSED_MS
        } else {
            SCAN_BACKGROUND_MS
        };
        self.scan_interval.store(interval, Ordering::Relaxed);
        if focused && !self.was_focused {
            if let Some(control) = &self.scan_control {
                let _ = control.send(process_scanner::ScanControl::Nudge);
            }
        }
        self.was_focused = focused;
    }

    fn apply_background_message(&mut self, ui: &mut Ui, message: BackgroundMessage) {
        match message {
            BackgroundMessage::Processes(processes) => self.update_processes(ui, processes),
            BackgroundMessage::ScanError(error) => {
                self.is_loading_processes = false;
                self.scan_failed = true;
                self.add_toast(NoticeLevel::Error, error);
            }
            BackgroundMessage::SettingsSaved(revision, result) => {
                if self
                    .settings
                    .as_mut()
                    .is_some_and(|writer| writer.acknowledge(revision, result.is_ok()))
                {
                    self.save_finished(
                        result
                            .err()
                            .map(|error| format!("Failed to save settings: {error}")),
                    );
                }
            }
        }
    }

    fn save_finished(&mut self, error: Option<String>) {
        if let Some(error) = error {
            self.close_after_save = Some(CloseAfterSave::Failed);
            self.add_toast(NoticeLevel::Error, error);
        } else if matches!(self.close_after_save, Some(CloseAfterSave::Waiting)) {
            self.add_toast(NoticeLevel::Success, "Settings saved.");
            self.close_after_save = Some(CloseAfterSave::SavedAt(
                Instant::now() + Duration::from_secs(1),
            ));
        }
    }

    fn handle_close(&mut self, ui: &mut Ui) {
        let ui_close = std::mem::take(&mut self.close_requested_by_ui);
        let native_close = ui.close_requested();
        if matches!(self.close_after_save, Some(CloseAfterSave::Failed)) {
            self.close_after_save = None;
            if native_close {
                ui.cancel_close("Settings save failed");
            }
            // A submission can fail after this frame has drawn its notices.
            ui.wake_after(Duration::ZERO);
            return;
        }
        if ui_close || native_close {
            if self.settings.as_ref().is_some_and(SettingsWriter::saving) {
                if native_close {
                    ui.cancel_close("Saving settings");
                }
                self.close_after_save = Some(CloseAfterSave::Waiting);
            } else if ui_close {
                ui.quit();
            }
            return;
        }
        if let Some(CloseAfterSave::SavedAt(until)) = self.close_after_save {
            if self.settings.as_ref().is_some_and(SettingsWriter::unsaved) {
                self.close_after_save = Some(CloseAfterSave::Waiting);
                return;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                ui.quit();
            } else {
                ui.wake_after(left);
            }
        }
    }

    fn update_processes(&mut self, ui: &mut Ui, processes: Vec<ProcessInfo>) {
        let live: HashSet<&Path> = processes.iter().map(|p| p.exe.as_path()).collect();
        self.icon_cache.retain(|path, state| {
            // Keep one request per path even if it disappears before the reply.
            let keep = matches!(state, IconState::Pending) || live.contains(path.as_path());
            if let (false, IconState::Ready(Some(picture))) = (keep, state) {
                ui.drop_picture(*picture);
            }
            keep
        });
        self.processes = processes;
        self.resolve_selection();
        self.is_loading_processes = false;
        self.scan_failed = false;
    }

    fn poll_icons(&mut self, ui: &mut Ui) {
        for _ in 0..BACKGROUND_BATCH {
            let Some(worker) = &self.icon_worker else {
                return;
            };
            match worker.results.try_recv() {
                Ok((request, data)) => self.apply_icon(ui, request, data),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.icon_worker = None;
                    self.icon_cache
                        .retain(|_, state| matches!(state, IconState::Ready(_)));
                    self.add_toast(
                        NoticeLevel::Warning,
                        "The icon worker stopped unexpectedly.",
                    );
                    return;
                }
            }
        }
        ui.wake_after(Duration::ZERO);
    }

    fn apply_icon(&mut self, ui: &mut Ui, request: IconRequest, data: IconData) {
        let ready = || IconState::Ready(data.map(|(width, pixels)| ui.add_picture(width, pixels)));
        match request {
            IconRequest::App => self.app_icon = Some(ready()),
            IconRequest::Dll => self.dll_icon = Some(ready()),
            IconRequest::Process(path) => {
                if self.processes.iter().any(|process| process.exe == path) {
                    self.icon_cache.insert(path, ready());
                } else {
                    self.icon_cache.remove(&path);
                }
            }
        }
    }

    fn request_icons(&mut self) -> bool {
        let Some(worker) = &self.icon_worker else {
            return false;
        };
        let mut pending = self
            .icon_cache
            .values()
            .chain(self.app_icon.iter())
            .chain(self.dll_icon.iter())
            .filter(|state| matches!(state, IconState::Pending))
            .count();
        if self.app_icon.is_none() && pending < MAX_ICON_REQUESTS {
            if worker.requests.send(IconRequest::App).is_err() {
                return true;
            }
            self.app_icon = Some(IconState::Pending);
            pending += 1;
        }
        if self.dll_icon.is_none() && !self.config.dlls.is_empty() && pending < MAX_ICON_REQUESTS {
            if worker.requests.send(IconRequest::Dll).is_err() {
                return true;
            }
            self.dll_icon = Some(IconState::Pending);
            pending += 1;
        }
        // Prioritize the selected target and pinned favorites first so their icons appear instantly.
        let selected_pid = self.selected_process;
        let mut priority_indices: Vec<usize> = (0..self.processes.len()).collect();
        priority_indices.sort_by_key(|&i| {
            let p = &self.processes[i];
            if selected_pid == Some(p.pid) {
                0u8
            } else if self.config.is_favorite(&p.name) {
                1u8
            } else {
                2u8
            }
        });
        for idx in priority_indices {
            if pending == MAX_ICON_REQUESTS {
                break;
            }
            let process = &self.processes[idx];
            if process.exe.as_os_str().is_empty() || self.icon_cache.contains_key(&process.exe) {
                continue;
            }
            if worker
                .requests
                .send(IconRequest::Process(process.exe.clone()))
                .is_err()
            {
                return true;
            }
            self.icon_cache
                .insert(process.exe.clone(), IconState::Pending);
            pending += 1;
        }
        pending != 0
    }

    fn app_icon(&self) -> Option<Picture> {
        self.app_icon.as_ref().and_then(IconState::picture)
    }

    fn dll_icon(&self) -> Option<Picture> {
        self.dll_icon.as_ref().and_then(IconState::picture)
    }

    pub(crate) fn resolve_selection(&mut self) {
        self.selected_process = self.remembered_matches().and_then(|mut matches| {
            if let Some(pid) = self
                .selected_process
                .filter(|&pid| matches.clone().any(|process| process.pid == pid))
            {
                return Some(pid);
            }
            let first = matches.next()?;
            matches.next().is_none().then_some(first.pid)
        });
    }

    pub(crate) fn multiple_matches(&self) -> bool {
        self.selected_process.is_none()
            && self
                .remembered_matches()
                .is_some_and(|mut matches| matches.nth(1).is_some())
    }

    fn remembered_matches(&self) -> Option<impl Iterator<Item = &ProcessInfo> + Clone> {
        let name = self
            .config
            .last_selected_app
            .as_deref()
            .filter(|name| !self.config.is_blocked(name))?;
        Some(
            self.processes
                .iter()
                .filter(move |process| process.name.eq_ignore_ascii_case(name)),
        )
    }

    pub(crate) fn add_toast(&mut self, level: NoticeLevel, message: impl Into<String>) {
        self.notices.push(Notice {
            id: self.next_notice,
            level,
            message: message.into(),
            expires: Instant::now() + Duration::from_secs(3),
        });
        self.next_notice += 1;
    }

    pub(crate) fn pick_dll(&mut self) {
        let folder = if self.files.folder.is_dir() {
            self.files.folder.clone()
        } else {
            std::env::current_dir().unwrap_or_default()
        };
        self.files.pick(folder);
    }

    pub(crate) fn add_dll(&mut self, path: PathBuf) -> bool {
        match self.validate_dll(&path) {
            Ok(path) => self.config.dlls.push(Dll {
                path,
                selected: false,
            }),
            Err(error) => {
                self.add_toast(NoticeLevel::Warning, format!("{}: {error}", path.display()));
                return false;
            }
        }
        true
    }

    fn validate_dll(&self, path: &Path) -> Result<String, &'static str> {
        if !path.is_file() {
            return Err("File not found.");
        }
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
        {
            return Err("Choose a .dll file.");
        }
        let identity = path
            .canonicalize()
            .map_err(|_| "Could not resolve file path.")?;
        if self.config.dlls.iter().any(|dll| {
            Path::new(&dll.path)
                .canonicalize()
                .is_ok_and(|stored| stored == identity)
        }) {
            return Err("DLL is already in the list.");
        }
        let stored = if path.is_absolute() { path } else { &identity };
        stored
            .to_str()
            .map(str::to_owned)
            .ok_or("File path is not valid Unicode.")
    }

    pub(crate) fn start_injection(&mut self, dlls: Vec<String>) {
        let Some(pid) = self.selected_process.filter(|_| self.can_inject()) else {
            return;
        };
        if dlls.is_empty() {
            return;
        }
        let copy = self.config.copy_dll_on_inject;
        let randomize = self.config.randomize_dll_name;
        let method = self.config.method;
        let erase = self.config.erase_pe_header;
        let (tx, rx) = mpsc::channel();
        self.injection = Some(rx);
        self.injection_started = Some(Instant::now());
        thread::spawn(move || {
            let _ = tx.send(inject_dlls(pid, &dlls, method, copy, randomize, erase));
            crate::glass_host::wake();
        });
    }

    pub(crate) fn is_injecting(&self) -> bool {
        self.injection.is_some()
    }

    pub(crate) fn can_inject(&self) -> bool {
        !self.is_loading_processes
            && !self.scan_failed
            && !self.is_injecting()
            && self.selected_process.is_some()
    }

    fn poll_injection(&mut self, ui: &mut Ui) {
        let Some(rx) = &self.injection else { return };
        match rx.try_recv() {
            Ok(result) => self.finish_injection(result),
            Err(TryRecvError::Disconnected) => {
                self.add_toast(
                    NoticeLevel::Error,
                    "The injection worker stopped unexpectedly.",
                );
            }
            Err(TryRecvError::Empty) => {
                ui.wake_after(WORKER_CHECK);
                return;
            }
        }
        self.injection = None;
    }

    fn finish_injection(&mut self, result: InjectionResult) {
        let elapsed_ms = self
            .injection_started
            .take()
            .map(|started| started.elapsed().as_millis());
        let InjectionResult {
            total,
            failures,
            cleanup_warnings,
        } = result;
        if !cleanup_warnings.is_empty() {
            self.add_toast(NoticeLevel::Warning, cleanup_warnings.join("; "));
        }
        if failures.is_empty() {
            self.last_run_summary = Some(match elapsed_ms {
                Some(ms) => format!("Injected {total} · {ms} ms"),
                None => format!("Injected {total} DLL(s)"),
            });
            self.add_toast(NoticeLevel::Success, format!("Injected {total} DLL(s)."));
            return;
        }
        self.last_run_summary = None;
        self.add_toast(
            NoticeLevel::Error,
            format!(
                "Injected {}/{}. Failed: {}",
                total - failures.len(),
                total,
                failures.join("; ")
            ),
        );
    }
}

fn open_location(path: &str) -> Result<(), String> {
    if !Path::new(path).exists() {
        return Err("DLL file not found.".into());
    }
    let params: Vec<u16> = format!("/select,\"{path}\"")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let rc = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("explorer.exe"),
            PCWSTR(params.as_ptr()),
            None,
            SW_SHOWNORMAL,
        )
    };
    if (rc.0 as isize) > 32 {
        return Ok(());
    }
    Err(format!("Failed to open location: error {}", rc.0 as isize))
}

fn inject_dlls(
    pid: u32,
    dlls: &[String],
    method: InjectionMethod,
    copy: bool,
    randomize: bool,
    erase: bool,
) -> InjectionResult {
    let mut failures = Vec::new();
    let mut cleanup_warnings = Vec::new();
    for path in dlls {
        let (result, warning) = injector::inject_dll(pid, path, method, copy, randomize, erase);
        cleanup_warnings.extend(warning);
        if let Err(error) = result {
            let name = Path::new(path)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            failures.push(format!("{name}: {error}"));
        }
    }
    InjectionResult {
        total: dlls.len(),
        failures,
        cleanup_warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use taut::testing::Trial;

    #[test]
    fn close_command_quits_without_a_pending_save() {
        let mut trial = Trial::new(InjectorApp::new(Config::default()), |_, _| {});
        trial.app.apply_ui_command(UiCommand::RequestClose);
        trial.app.finish_frame(&mut trial.ui, false);
        assert!(trial.ui.quitting());
    }

    #[test]
    fn close_command_waits_for_a_change_submitted_in_the_same_frame() {
        let mut trial = Trial::new(InjectorApp::new(Config::default()), |_, _| {});
        let (app, ui) = (&mut trial.app, &mut trial.ui);
        app.settings = Some(SettingsWriter::with_save(
            app.background_tx.clone(),
            |config| {
                assert_eq!(config.split_ratio, 0.42);
                Ok(())
            },
        ));
        let (changed, _) = app.apply_ui_command(UiCommand::SetSplitRatio(0.42));
        app.apply_ui_command(UiCommand::RequestClose);
        app.finish_frame(ui, changed);
        assert!(matches!(app.close_after_save, Some(CloseAfterSave::Waiting)));
        assert!(!ui.quitting());
        assert!(ui.wake_in().is_some());

        app.apply_background_message(ui, BackgroundMessage::SettingsSaved(0, Ok(())));
        app.apply_ui_command(UiCommand::RequestClose);
        app.finish_frame(ui, false);
        assert!(!ui.quitting());
        assert!(matches!(app.close_after_save, Some(CloseAfterSave::Waiting)));

        let saved = app
            .background_rx
            .recv_timeout(Duration::from_secs(3))
            .unwrap();
        app.apply_background_message(ui, saved);
        ui.run(&mut |ui| app.finish_frame(ui, false));
        assert!(!ui.quitting());
        assert!(ui.wake_in().is_some());
        assert!(matches!(
            app.close_after_save,
            Some(CloseAfterSave::SavedAt(_))
        ));

        app.close_after_save = Some(CloseAfterSave::SavedAt(Instant::now()));
        app.finish_frame(ui, false);
        assert!(ui.quitting());
    }

    #[test]
    fn save_failure_cancels_close_even_if_close_is_clicked_again_in_that_frame() {
        let mut trial = Trial::new(InjectorApp::new(Config::default()), |_, _| {});
        let (app, ui) = (&mut trial.app, &mut trial.ui);
        app.settings = Some(SettingsWriter::with_save(
            app.background_tx.clone(),
            |_| Err("disk full".into()),
        ));
        app.apply_ui_command(UiCommand::RequestClose);
        app.finish_frame(ui, true);
        assert!(!ui.quitting());

        let failed = app
            .background_rx
            .recv_timeout(Duration::from_secs(3))
            .unwrap();
        app.apply_background_message(ui, failed);
        app.apply_ui_command(UiCommand::RequestClose);
        app.finish_frame(ui, false);
        assert!(!ui.quitting());
        assert!(app.close_after_save.is_none());
        assert!(app.settings.as_ref().unwrap().unsaved());
        assert!(app
            .notices
            .iter()
            .any(|notice| notice.level == NoticeLevel::Error && notice.message.contains("disk full")));
        assert_eq!(ui.wake_in(), Some(Duration::ZERO));

        app.apply_ui_command(UiCommand::RequestClose);
        app.finish_frame(ui, false);
        assert!(ui.quitting());
    }

    #[test]
    fn native_close_is_cancelled_when_the_same_frame_submits_settings() {
        let mut trial = Trial::new(InjectorApp::new(Config::default()), |_, _| {});
        let (app, ui) = (&mut trial.app, &mut trial.ui);
        app.settings = Some(SettingsWriter::with_save(
            app.background_tx.clone(),
            |_| Ok(()),
        ));

        ui.request_close();
        app.finish_frame(ui, true);
        assert!(ui.take_closing().unwrap().is_err());
        assert!(!ui.quitting());
        assert!(matches!(app.close_after_save, Some(CloseAfterSave::Waiting)));
    }

    #[test]
    fn in_flight_icon_is_not_requeued_and_absent_result_is_discarded() {
        let mut trial = Trial::new(InjectorApp::new(Config::default()), |_, _| {});
        let (app, ui) = (&mut trial.app, &mut trial.ui);
        let (requests, rx) = mpsc::channel();
        let (tx, results) = mpsc::channel();
        app.icon_worker = Some(icon_loader::Worker { requests, results });
        app.app_icon = Some(IconState::Ready(None));
        let path = PathBuf::from("test.exe");
        let rows = vec![ProcessInfo {
            name: "test.exe".into(),
            pid: 1,
            exe: path.clone(),
        }];
        app.update_processes(ui, rows.clone());
        assert!(app.request_icons());
        let request = rx.try_recv().unwrap();

        app.update_processes(ui, vec![]);
        app.update_processes(ui, rows.clone());
        assert!(app.request_icons());
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));

        app.update_processes(ui, vec![]);
        tx.send((request, Some((1, vec![0])))).unwrap();
        app.poll_icons(ui);
        assert!(!app.icon_cache.contains_key(&path));
        app.update_processes(ui, rows);
        assert!(app.request_icons());
        tx.send((rx.try_recv().unwrap(), None)).unwrap();
        app.poll_icons(ui);
        assert!(!app.request_icons(), "a live path caches a negative result");
    }

    #[test]
    fn selection_after_a_process_disappears_requires_a_unique_match() {
        let mut app = InjectorApp::new(Config::default());
        app.is_loading_processes = false;
        let cases: [(&[(&str, u32)], Option<u32>, bool); 4] = [
            (&[("Beta.exe", 1)], None, false),
            (&[("ALPHA.EXE", 4)], Some(4), false),
            (&[("Alpha.exe", 4), ("alpha.exe", 5)], None, true),
            (&[("Alpha.exe", 1), ("Alpha.exe", 4)], Some(1), false),
        ];
        for (rows, expected, ambiguous) in cases {
            app.selected_process = Some(1);
            app.config.last_selected_app = Some("Alpha.exe".into());
            app.processes = rows
                .iter()
                .map(|&(name, pid)| ProcessInfo {
                    name: name.into(),
                    pid,
                    exe: Default::default(),
                })
                .collect();
            app.resolve_selection();
            assert_eq!(app.selected_process, expected, "{rows:?}");
            assert_eq!(app.multiple_matches(), ambiguous, "{rows:?}");
            assert_eq!(app.can_inject(), expected.is_some(), "{rows:?}");
        }
    }
}
