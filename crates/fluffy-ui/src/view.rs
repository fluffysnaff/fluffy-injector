use crate::backdrop::BackdropCache;
use crate::icons::{self, BRAND_EMBLEM_SVG};
use crate::model::{
    Density, GlassMaterial, ModuleEntry, Notice, NoticeLevel, ProcessEntry, StylePreset, UiCommand,
    UiPrefs, UiView, ACCENT_SWATCHES, DEFAULT_WINDOW_SIZE, MIN_WINDOW_SIZE,
};
use crate::text;
use crate::theme::{palette, theme, Metrics, Palette};
use std::borrow::Cow;
use taut::{
    Align, Backdrop, Color, Drawing, Flow, Font, Icon, Key, Length, Mods, Picture, Renderer, Role,
    Shadow, Spring, Ui, Window, WindowPlacement,
};

const TITLEBAR_HEIGHT: f32 = 48.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActiveTab {
    #[default]
    Inject,
    Processes,
}

#[derive(Default)]
pub struct UiState {
    pub active_tab: ActiveTab,
    pub appearance_open: bool,
    pub process_search: String,
    pub process_filter_tab: usize, // 0 = All, 1 = Pinned
    pub module_menu: Option<usize>,
    filtered_rows: Vec<usize>,
    brand_emblem: Option<Drawing>,
    brand_emblem_loaded: bool,
    fonts_installed: bool,
    focus_search_next: bool,
    backdrop: BackdropCache,
}

impl UiState {
    pub fn new() -> Self {
        Self::default()
    }

    fn rebuild_rows(&mut self, processes: &[ProcessEntry]) {
        let query = self.process_search.as_bytes();
        let pinned_only = self.process_filter_tab == 1;
        self.filtered_rows.clear();
        self.filtered_rows.extend(
            processes
                .iter()
                .enumerate()
                .filter_map(|(index, process)| {
                    if pinned_only && !process.is_favorite {
                        return None;
                    }
                    let matches = query.is_empty()
                        || process
                            .name
                            .as_bytes()
                            .windows(query.len())
                            .any(|part| part.eq_ignore_ascii_case(query));
                    matches.then_some(index)
                }),
        );
        self.filtered_rows
            .sort_by_key(|&index| !processes[index].is_favorite);
    }

    fn selected_row(&self, processes: &[ProcessEntry], selected_pid: Option<u32>) -> Option<usize> {
        let pid = selected_pid?;
        self.filtered_rows
            .iter()
            .position(|&index| processes[index].pid == pid)
    }

    fn ensure_resources(&mut self, ui: &mut Ui) -> Option<Drawing> {
        if !self.fonts_installed {
            text::install(ui);
            self.fonts_installed = true;
        }
        if !self.brand_emblem_loaded {
            self.brand_emblem = ui.add_drawing(BRAND_EMBLEM_SVG);
            self.brand_emblem_loaded = true;
        }
        self.brand_emblem
    }
}

pub fn window_config<'a>(title: &'a str, placement: Option<WindowPlacement>) -> Window<'a> {
    Window {
        title,
        width: DEFAULT_WINDOW_SIZE[0],
        height: DEFAULT_WINDOW_SIZE[1],
        min_width: MIN_WINDOW_SIZE[0],
        min_height: MIN_WINDOW_SIZE[1],
        screen: Some(0),
        frameless: true,
        transparent: false,
        backdrop: Backdrop::None,
        renderer: Renderer::Auto,
        ..Default::default()
    }
    .with_placement(placement)
}

pub fn show(ui: &mut Ui, state: &mut UiState, view: &UiView<'_>) -> Vec<UiCommand> {
    let emblem = state.ensure_resources(ui);
    let mut t = theme(view.prefs);
    let material = view.prefs.effective_material();
    let opacity = view.prefs.effective_opacity();
    let blur = view.prefs.effective_blur();
    if view.live_backdrop && material != GlassMaterial::Solid {
        // Keep taut's root page transparent so Surface::update erases dirty rects to 0x00000000
        // and composites our tinted glass cleanly over the WinRT HostBackdropBrush GPU blur layer.
        t.bg = Color::NONE;
    }
    ui.theme = t;
    let p = palette(view.prefs);
    let m = Metrics::for_density(view.prefs.effective_density());
    state.rebuild_rows(view.processes);
    let backdrop_pic = state
        .backdrop
        .ensure(ui, p, material, opacity, blur, view.live_backdrop);

    let mut commands = Vec::new();

    let selected_paths: Vec<String> = view
        .modules
        .iter()
        .filter(|entry| entry.selected)
        .map(|entry| entry.path.clone())
        .collect();

    // Global keyboard shortcuts when no popup is open.
    if ui.popup_anchor().is_none() {
        if ui.keys("Ctrl+1") {
            state.active_tab = ActiveTab::Inject;
            state.appearance_open = false;
            ui.rerun();
        } else if ui.keys("Ctrl+2") {
            state.active_tab = ActiveTab::Processes;
            state.appearance_open = false;
            ui.rerun();
        } else if ui.keys("Ctrl+,") {
            state.appearance_open = !state.appearance_open;
            ui.rerun();
        } else if ui.keys("Ctrl+F") || ui.keys("Ctrl+K") {
            state.active_tab = ActiveTab::Processes;
            state.appearance_open = false;
            state.focus_search_next = true;
            ui.rerun();
        } else if view.can_run && !selected_paths.is_empty() && ui.keys("Ctrl+Enter") {
            commands.push(UiCommand::RunModules(selected_paths.clone()));
        } else if state.appearance_open && ui.key(Key::Escape, Mods::NONE) {
            state.appearance_open = false;
            ui.rerun();
        }
    }

    if let Some(expires) = view.notices.iter().map(|n| n.expires).min() {
        ui.wake_after(expires.saturating_duration_since(view.now));
    }

    // Root: frameless studio shell (transparent over WinRT HostBackdropBrush when live_backdrop && material != Solid).
    let size = ui.size();
    let mut root = ui
        .el()
        .flow(Flow::Stack)
        .align(Align::Spread, Align::Spread)
        .grow();
    if !view.live_backdrop || material == GlassMaterial::Solid {
        root = root.fill(p.ground);
    }
    root.open();

    // Layer 0: Cached tinted glass veil + subtle overhead sheen + frost grain (premultiplied alpha when live_backdrop).
    ui.el()
        .picture(backdrop_pic)
        .size(size.w.max(1.0), size.h.max(1.0))
        .show();

    // Layer 1: Main vertical shell (48px Title Bar + Content Area).
    ui.column().grow().clip().open();
    title_bar(ui, state, view, p, emblem, &mut commands);

    ui.el()
        .flow(Flow::Stack)
        .align(Align::Spread, Align::Spread)
        .grow()
        .clip()
        .open();

    // Primary workspace view (only true views live in tabs)
    match state.active_tab {
        ActiveTab::Inject => {
            inject_view(ui, state, view, p, m, &selected_paths, &mut commands);
        }
        ActiveTab::Processes => {
            processes_view(ui, state, view, p, m, &mut commands);
        }
    }

    // Anchored Appearance popover triggered from the dedicated titlebar button (never a tab)
    if state.appearance_open {
        appearance_sheet_overlay(ui, state, view.prefs, p, &mut commands);
    }

    // Whole-window frosted drag-and-drop overlay
    if ui.files_hovered() {
        drop_overlay(ui, p);
    }

    ui.close(); // content stack
    ui.close(); // main shell
    ui.close(); // root stack

    commands
}

fn title_bar(
    ui: &mut Ui,
    state: &mut UiState,
    view: &UiView<'_>,
    p: Palette,
    emblem: Option<Drawing>,
    commands: &mut Vec<UiCommand>,
) {
    let win_w = ui.size().w;
    let wide = win_w >= 780.0;
    let bar = ui
        .title_bar()
        .height(TITLEBAR_HEIGHT)
        .fill(p.titlebar_bg)
        .border_bottom(p.titlebar_border)
        .pad((16.0, 0.0, 6.0, 0.0))
        .gap(8.0)
        .intercept_close(true)
        .show(|ui| {
            // Left track: compensate for the 132px native window controls on wide windows so the
            // center [Inject | Processes] switcher aligns to the true geometric center of the window.
            let left_w = if win_w >= 820.0 {
                Length::Px((win_w * 0.5 - 104.0).max(200.0))
            } else {
                Length::Grow(1.0)
            };
            ui.row()
                .w(left_w)
                .gap(10.0)
                .align(Align::Start, Align::Center)
                .clip()
                .open();
            if let Some(pic) = view.app_icon {
                ui.el().picture(pic).size(20.0, 20.0).radius(5.0).clip().show();
            } else if let Some(drawing) = emblem {
                ui.el().drawing(drawing, Color::WHITE).size(20.0, 20.0).show();
            }
            ui.text(view.app_title, text::strong(14.5), p.ink);

            if wide {
                ui.el().size(1.0, 14.0).fill(p.hairline).show();
                titlebar_target_chip(ui, state, view, p);
            }
            ui.close();

            // Center: 2 true workspace views (Inject | Processes)
            top_nav_segmented(ui, state, view, p);

            // Right: Dedicated Appearance popover trigger + hairline divider before window controls
            ui.row()
                .w(Length::Grow(1.0))
                .gap(8.0)
                .align(Align::End, Align::Center)
                .open();
            titlebar_appearance_btn(ui, state, wide, p);
            ui.el().size(1.0, 14.0).fill(p.hairline).show();
            ui.close();
        });

    if bar.controls.close.clicked {
        commands.push(UiCommand::RequestClose);
    }
}

fn titlebar_appearance_btn(ui: &mut Ui, state: &mut UiState, wide: bool, p: Palette) {
    let key = "tb_appearance_btn";
    let resp = ui.press(ui.id(key));
    let h = ui.spring(ui.id((key, "h")), resp.hovered as u8 as f32, Spring::SNAPPY);
    let open = state.appearance_open;

    let fill = if open {
        p.accent_soft
    } else {
        Color::NONE.lerp(p.control_hover, h)
    };
    let border = if open {
        p.accent_border
    } else {
        Color::NONE.lerp(p.hairline, h)
    };
    let ink = if open {
        if p.is_light { p.accent } else { p.ink }
    } else {
        p.ink_dim.lerp(p.ink, h)
    };

    let mut btn = ui
        .row()
        .key(key)
        .h(Length::Px(28.0))
        .gap(6.0)
        .align(Align::Center, Align::Center)
        .fill(fill)
        .border(border, 1.0)
        .radius(7.0)
        .sense()
        .focusable();
    if wide {
        btn = btn.pad((9.0, 0.0, 10.0, 0.0));
    } else {
        btn = btn.w(Length::Px(28.0));
    }
    btn.open();
    ui.el().icon(icons::APPEARANCE, 13.5, ink).show();
    if wide {
        ui.text("Appearance", text::medium(12.0), ink);
    }
    ui.close();

    ui.tooltip(&resp, "Appearance & theme (Ctrl+,)");
    ui.tell(&resp, Role::Button, Some(open), "Appearance");

    if resp.clicked {
        state.appearance_open = !state.appearance_open;
        ui.rerun();
    }
}

fn titlebar_target_chip(ui: &mut Ui, state: &mut UiState, view: &UiView<'_>, p: Palette) {
    let selected = view
        .selected_pid
        .and_then(|pid| view.processes.iter().find(|proc| proc.pid == pid));

    let (dot, label) = match selected {
        Some(proc) => (p.ok, Cow::Borrowed(proc.name.as_str())),
        None if view.multiple_matches => (p.heat, Cow::Borrowed("Pick PID")),
        None if view.remembered_process.is_some() => (
            p.heat,
            Cow::Owned(format!(
                "Waiting · {}",
                view.remembered_process.unwrap_or_default()
            )),
        ),
        None => (p.ink_faint, Cow::Borrowed("No target")),
    };

    let key = "tb_target_chip";
    let resp = ui.press(ui.id(key));
    let h = ui.spring(ui.id((key, "h")), resp.hovered as u8 as f32, Spring::SNAPPY);
    let active = state.active_tab == ActiveTab::Processes;
    let fill = if active {
        p.control_active
    } else {
        Color::NONE.lerp(p.control_hover, h)
    };

    ui.row()
        .key(key)
        .h(Length::Px(28.0))
        .pad((8.0, 0.0, 10.0, 0.0))
        .gap(7.0)
        .align(Align::Start, Align::Center)
        .fill(fill)
        .radius(6.0)
        .sense()
        .focusable()
        .open();

    let proc_icon = selected.and_then(|proc| (view.process_icon)(&proc.exe_path));
    if let Some(pic) = proc_icon {
        ui.el().picture(pic).size(15.0, 15.0).radius(3.0).clip().show();
    } else {
        ui.el().size(6.5, 6.5).radius(4.0).fill(dot).show();
    }
    let display = middle_truncate(ui, &label, text::medium(12.5), 160.0);
    ui.text(&display, text::medium(12.5), p.ink_dim.lerp(p.ink, h));
    if proc_icon.is_some() {
        ui.el().size(5.5, 5.5).radius(3.0).fill(dot).show();
    }
    ui.close();

    ui.tooltip(&resp, "Browse or switch target process (Ctrl+K)");
    ui.tell(&resp, Role::Button, None, "Switch target process");

    if resp.clicked {
        state.active_tab = if state.active_tab == ActiveTab::Processes {
            ActiveTab::Inject
        } else {
            ActiveTab::Processes
        };
        state.appearance_open = false;
        ui.rerun();
    }
}

fn top_nav_segmented(ui: &mut Ui, state: &mut UiState, view: &UiView<'_>, p: Palette) {
    let items = [
        (ActiveTab::Inject, view.primary_action_label),
        (ActiveTab::Processes, "Processes"),
    ];

    ui.row()
        .h(Length::Px(32.0))
        .pad(3.0)
        .gap(2.0)
        .align(Align::Center, Align::Center)
        .fill(p.control_bg)
        .border(p.hairline, 1.0)
        .radius(8.0)
        .open();

    for (tab, label) in items {
        let selected = state.active_tab == tab;
        let key = ("nav", label);
        let resp = ui.press(ui.id(key));
        let h = ui.spring(ui.id((key, "h")), resp.hovered as u8 as f32, Spring::SNAPPY);
        let fill = if selected {
            p.control_active
        } else {
            Color::NONE.lerp(p.control_hover, h)
        };
        let border = if selected { p.card_border } else { Color::NONE };
        let ink = if selected {
            p.ink
        } else {
            p.ink_dim.lerp(p.ink, h)
        };

        ui.row()
            .key(key)
            .h(Length::Px(26.0))
            .pad((16.0, 0.0))
            .align(Align::Center, Align::Center)
            .fill(fill)
            .border(border, if selected { 1.0 } else { 0.0 })
            .radius(5.5)
            .sense()
            .focusable()
            .open();
        ui.text(label, text::medium(12.5), ink);
        ui.close();
        ui.tell(&resp, Role::Tab, Some(selected), label);

        if resp.clicked {
            state.active_tab = tab;
            state.appearance_open = false;
            ui.rerun();
        }
    }

    ui.close();
}

fn inject_view(
    ui: &mut Ui,
    state: &mut UiState,
    view: &UiView<'_>,
    p: Palette,
    m: Metrics,
    selected_paths: &[String],
    commands: &mut Vec<UiCommand>,
) {
    let drop_area = ui.column().grow().clip().sense().open();

    // 1. Calm Hero Target & Primary Action Band (Lull home rhythm)
    hero_band(ui, state, view, p, m, selected_paths, commands);

    // 2. Full-Width Staged DLLs Frosted Card
    staged_modules_section(ui, state, view, p, m, selected_paths.len(), commands);

    // 3. In-Flow Non-Overlapping Notice Rail
    if !view.notices.is_empty() {
        inline_notice_rail(ui, view.notices, p, m, commands);
    }

    // 4. Bottom Unified Instrument Dock (Method + Options + Remove)
    bottom_instrument_dock(ui, view, p, m, selected_paths.len(), commands);

    ui.close();

    if let Some(paths) = ui.files_dropped(&drop_area) {
        commands.push(UiCommand::DropModules(paths));
    }
}

fn hero_band(
    ui: &mut Ui,
    state: &mut UiState,
    view: &UiView<'_>,
    p: Palette,
    m: Metrics,
    selected_paths: &[String],
    commands: &mut Vec<UiCommand>,
) {
    let selected_proc = view
        .selected_pid
        .and_then(|pid| view.processes.iter().find(|proc| proc.pid == pid));
    let count = selected_paths.len();
    let can_fire = count > 0 && view.can_run;
    let avail_w = ui.size().w - 2.0 * m.pad_x;

    ui.column()
        .w(Length::Grow(1.0))
        .pad((m.pad_x, m.hero_top, m.pad_x, 14.0))
        .gap(12.0)
        .open();

    // Top row: Big Target Readout (Left) + Luminous Primary CTA & Caption (Right)
    ui.row()
        .w(Length::Grow(1.0))
        .gap(20.0)
        .align(Align::Start, Align::Center)
        .open();

    // Left: App Icon Tile + Display Target Name + Live Status Subline
    let selected_icon = selected_proc.and_then(|proc| (view.process_icon)(&proc.exe_path));
    ui.row()
        .w(Length::Grow(1.0))
        .gap(14.0)
        .align(Align::Start, Align::Center)
        .shrink(1)
        .clip()
        .open();

    // Target app icon tile (shows real Windows .exe icon e.g. Notepad!)
    let icon_resp = ui.press(ui.id("hero_target_icon"));
    ui.row()
        .key("hero_target_icon")
        .size(44.0, 44.0)
        .align(Align::Center, Align::Center)
        .fill(if selected_proc.is_some() {
            p.control_bg
        } else {
            p.control_bg.with_alpha(0.5)
        })
        .border(
            if selected_proc.is_some() {
                p.card_border
            } else {
                p.hairline
            },
            1.0,
        )
        .radius(11.0)
        .sense()
        .open();
    if let Some(pic) = selected_icon {
        ui.el().picture(pic).size(30.0, 30.0).radius(6.0).clip().show();
    } else {
        ui.el()
            .icon(
                icons::PROCESS_WINDOW,
                20.0,
                if selected_proc.is_some() {
                    p.accent
                } else {
                    p.ink_faint
                },
            )
            .show();
    }
    ui.close();
    if icon_resp.clicked {
        state.active_tab = ActiveTab::Processes;
        ui.rerun();
    }

    ui.column()
        .w(Length::Grow(1.0))
        .gap(5.0)
        .shrink(1)
        .clip()
        .open();

    let (title_text, title_ink) = match selected_proc {
        Some(proc) => (Cow::Borrowed(proc.name.as_str()), p.ink),
        None if view.multiple_matches => (Cow::Borrowed("Multiple matches"), p.ink),
        None if view.remembered_process.is_some() => (
            Cow::Borrowed(view.remembered_process.unwrap_or("No target")),
            p.ink_dim,
        ),
        None => (Cow::Borrowed("Select a process"), p.ink_dim),
    };

    let title_budget = (avail_w - 290.0).max(150.0);
    let title_font = text::strong(25.0);
    let display_title = middle_truncate(ui, &title_text, title_font, title_budget);

    let title_resp = ui.press(ui.id("hero_target_title"));
    ui.row()
        .key("hero_target_title")
        .gap(10.0)
        .align(Align::Start, Align::Center)
        .sense()
        .open();
    ui.text(&display_title, title_font, title_ink);
    ui.close();
    if title_resp.clicked {
        state.active_tab = ActiveTab::Processes;
        ui.rerun();
    }

    // Status subline
    ui.row().gap(8.0).align(Align::Start, Align::Center).open();
    match selected_proc {
        Some(proc) => {
            ui.el().size(7.0, 7.0).radius(4.0).fill(p.ok).show();
            ui.text("Attached", text::medium(12.5), p.ok);
            ui.text("·", text::body(12.5), p.ink_faint);
            ui.text(&format!("PID {}", proc.pid), text::mono(12.0), p.ink_dim);
        }
        None if view.multiple_matches => {
            ui.el().size(7.0, 7.0).radius(4.0).fill(p.heat).show();
            ui.text("Multiple PIDs match", text::medium(12.5), p.heat);
            if subtle_pill_btn(ui, "pick_pid_cta", None, "Choose PID", p, true).clicked {
                state.active_tab = ActiveTab::Processes;
                ui.rerun();
            }
        }
        None if view.remembered_process.is_some() => {
            ui.el().size(7.0, 7.0).radius(4.0).fill(p.heat).show();
            ui.text("Waiting for process to launch…", text::medium(12.5), p.heat);
        }
        None => {
            ui.el().size(7.0, 7.0).radius(4.0).fill(p.ink_faint).show();
            ui.text("No target locked", text::body(12.5), p.ink_dim);
            if subtle_pill_btn(ui, "pick_proc_cta", None, "Browse processes", p, true).clicked {
                state.active_tab = ActiveTab::Processes;
                ui.rerun();
            }
        }
    }
    ui.close();
    ui.close(); // title + status column
    ui.close(); // left icon + identity row

    // Right: Primary CTA Pill + Calm Subcaption (Lull right-aligned mode/status rhythm)
    ui.column().gap(6.0).align(Align::End, Align::End).open();

    let cta_label = if view.is_busy {
        view.primary_busy_label.to_string()
    } else if count > 1 {
        format!("{} {} DLLs", view.primary_action_label, count)
    } else if count == 1 {
        format!("{} 1 DLL", view.primary_action_label)
    } else {
        view.primary_action_label.to_string()
    };

    if hero_primary_cta(ui, &cta_label, can_fire, view.is_busy, p).clicked {
        commands.push(UiCommand::RunModules(selected_paths.to_vec()));
    }

    let caption = if view.is_busy {
        Cow::Borrowed("Working in background…")
    } else if let Some(reason) = disabled_reason(view, count) {
        Cow::Borrowed(reason)
    } else if let Some(summary) = view.last_run_summary {
        Cow::Owned(format!("{summary}  ·  Ctrl+Enter"))
    } else {
        Cow::Borrowed("Ready  ·  Ctrl+Enter")
    };
    let caption_ink = if !can_fire && !view.is_busy {
        p.ink_faint
    } else if view.last_run_summary.is_some() && !view.is_busy {
        p.ok
    } else {
        p.ink_dim
    };
    ui.text(&caption, text::body(11.5), caption_ink);

    ui.close(); // right column
    ui.close(); // top row

    // Pinned Quick-Target Switcher Strip (1-click switching between favorite processes)
    let favorites: Vec<&ProcessEntry> = view
        .processes
        .iter()
        .filter(|proc| proc.is_favorite)
        .take(4)
        .collect();
    if !favorites.is_empty() {
        ui.wrapping_row().gap(6.0).line_gap(6.0).open();
        for proc in favorites {
            let is_sel = view.selected_pid == Some(proc.pid);
            let key = ("pin_quick", proc.pid);
            let resp = ui.press(ui.id(key));
            let h = ui.spring(ui.id((key, "h")), resp.hovered as u8 as f32, Spring::SNAPPY);
            let fill = if is_sel {
                p.accent_soft
            } else {
                p.control_bg.lerp(p.control_hover, h)
            };
            let border = if is_sel { p.accent_border } else { p.hairline };
            let ink = if is_sel {
                p.ink
            } else {
                p.ink_dim.lerp(p.ink, h)
            };

            ui.row()
                .key(key)
                .h(Length::Px(26.0))
                .pad((8.0, 0.0, 10.0, 0.0))
                .gap(6.0)
                .align(Align::Center, Align::Center)
                .fill(fill)
                .border(border, 1.0)
                .radius(7.0)
                .sense()
                .focusable()
                .open();
            if let Some(pic) = (view.process_icon)(&proc.exe_path) {
                ui.el().picture(pic).size(14.0, 14.0).radius(3.0).clip().show();
            } else {
                ui.el()
                    .icon(icons::STAR_SOLID, 10.5, if is_sel { p.accent } else { p.heat })
                    .show();
            }
            ui.text(&proc.name, text::medium(12.0), ink);
            ui.text(&format!("{}", proc.pid), text::mono(10.5), p.ink_faint);
            ui.close();
            ui.tell(&resp, Role::Button, Some(is_sel), &proc.name);

            if resp.clicked && !is_sel {
                commands.push(UiCommand::SelectProcess {
                    pid: proc.pid,
                    name: proc.name.clone(),
                });
            }
        }

        let browse_label = format!("All {} processes", view.processes.len());
        if subtle_pill_btn(ui, "quick_browse_all", None, &browse_label, p, false).clicked {
            state.active_tab = ActiveTab::Processes;
            ui.rerun();
        }
        ui.close();
    }

    ui.close();
}

fn hero_primary_cta(
    ui: &mut Ui,
    label: &str,
    enabled: bool,
    busy: bool,
    p: Palette,
) -> taut::Response {
    let id = ui.id("hero_primary_cta");
    let resp = if enabled {
        ui.press(id)
    } else {
        taut::Response::default()
    };
    let hover = ui.spring(
        ui.id("hero_cta_h"),
        (enabled && resp.hovered) as u8 as f32,
        Spring::SNAPPY,
    );
    let press = ui.spring(
        ui.id("hero_cta_p"),
        (enabled && resp.pressed) as u8 as f32,
        Spring::SNAPPY,
    );

    let fill = if enabled || busy {
        let base = if p.is_light {
            p.accent.lighter(hover * 0.06).darker(press * 0.08)
        } else {
            p.accent.lighter(hover * 0.08).darker(press * 0.06)
        };
        base
    } else {
        p.control_bg
    };
    let border = if enabled || busy {
        Color::rgba(255, 255, 255, if p.is_light { 36 } else { 90 })
    } else {
        p.hairline
    };
    let ink = if enabled || busy {
        p.on_accent
    } else {
        p.ink_faint
    };

    let glow = Shadow::drop(
        14.0 + hover * 6.0,
        if enabled {
            p.accent.with_alpha(if p.is_light { 0.28 } else { 0.22 + hover * 0.14 })
        } else {
            Color::NONE
        },
    )
    .offset(0.0, 4.0)
    .spread(-2.0);

    let mut btn = ui
        .row()
        .key("hero_primary_cta")
        .w(Length::Px(196.0))
        .h(Length::Px(40.0))
        .pad((16.0, 0.0))
        .gap(8.0)
        .align(Align::Center, Align::Center)
        .fill(fill)
        .border(border, 1.0)
        .radius(10.0)
        .shadow_with(glow);
    if enabled {
        btn = btn.sense().focusable();
    }
    btn.open();

    if busy {
        let prev_accent = ui.theme.accent;
        ui.theme.accent = ink;
        ui.spinner();
        ui.theme.accent = prev_accent;
    } else {
        ui.el().icon(icons::PLAY, 12.0, ink).show();
    }
    ui.text(label, text::strong(13.5), ink);
    ui.close();

    ui.tell(&resp, Role::Button, None, label);
    resp
}

fn staged_modules_section(
    ui: &mut Ui,
    state: &mut UiState,
    view: &UiView<'_>,
    p: Palette,
    m: Metrics,
    selected_count: usize,
    commands: &mut Vec<UiCommand>,
) {
    let total = view.modules.len();

    // Clean quiet section header
    ui.row()
        .w(Length::Grow(1.0))
        .pad((m.pad_x, 0.0, m.pad_x, 8.0))
        .gap(8.0)
        .align(Align::Start, Align::Center)
        .open();

    ui.text("Staged DLLs", text::strong(13.0), p.ink);
    if total > 0 {
        ui.text(
            &format!("·  {selected_count} of {total} active"),
            text::body(12.0),
            if selected_count > 0 {
                p.accent
            } else {
                p.ink_dim
            },
        );
    }
    ui.spacer();

    if total > 0 {
        let all_selected = selected_count == total;
        let toggle_label = if all_selected { "Clear" } else { "Select all" };
        if subtle_pill_btn(ui, "mod_select_all", None, toggle_label, p, false).clicked {
            commands.push(UiCommand::SetAllModulesSelected(!all_selected));
        }

        let add = subtle_pill_btn(ui, "mod_add_hdr", Some(icons::PLUS), "Add DLL", p, true);
        ui.tooltip(&add, "Choose a .dll file (Ctrl+O)");
        if add.clicked {
            commands.push(UiCommand::PickModule);
        }
    }
    ui.close();

    // Full-width frosted glass card (or serene empty dropzone)
    ui.column()
        .grow()
        .pad((m.pad_x, 0.0, m.pad_x, 12.0))
        .clip()
        .open();

    let card_shadow = Shadow::drop(16.0, p.shadow.with_alpha(if p.is_light { 0.10 } else { 0.28 }))
        .offset(0.0, 4.0)
        .spread(-2.0);

    let mut open_menu = None;
    let list_resp = if view.modules.is_empty() {
        let area = ui
            .column()
            .grow()
            .pad(28.0)
            .gap(12.0)
            .align(Align::Center, Align::Center)
            .fill(p.card_bg)
            .border(p.card_border, 1.0)
            .radius(12.0)
            .shadow_with(card_shadow)
            .sense()
            .open();

        ui.el().icon(icons::UPLOAD, 26.0, p.accent).show();
        ui.column().gap(4.0).align(Align::Center, Align::Center).open();
        ui.text("Drop .dll files here", text::strong(15.0), p.ink);
        ui.text(
            "Drag builds anywhere onto this window or browse to stage them",
            text::body(12.5),
            p.ink_dim,
        );
        ui.close();
        if subtle_pill_btn(ui, "empty_add", Some(icons::PLUS), "Choose DLL…  Ctrl+O", p, true)
            .clicked
        {
            commands.push(UiCommand::PickModule);
        }
        ui.close();
        area
    } else {
        ui.column()
            .grow()
            .fill(p.card_bg)
            .border(p.card_border, 1.0)
            .radius(12.0)
            .shadow_with(card_shadow)
            .clip()
            .open();

        let area = ui.column().grow().pad(4.0).scroll().clip().sense().open();
        let avail_w = ui.available_size().w;
        for index in ui.rows(total, m.row_h + 2.0) {
            let next_sel = view.modules.get(index + 1).is_some_and(|n| n.selected);
            let show_div = index + 1 < total && !view.modules[index].selected && !next_sel;
            let menu_open = module_row(
                ui,
                &view.modules[index],
                view.module_icon,
                index,
                show_div,
                view.can_run,
                view.primary_action_label,
                avail_w,
                state.module_menu == Some(index),
                p,
                m,
                commands,
            );
            if menu_open {
                open_menu = Some(index);
            }
        }
        ui.close(); // rows
        ui.close(); // scroll
        ui.close(); // card
        area
    };

    ui.close();

    if state.module_menu != open_menu {
        state.module_menu = open_menu;
        ui.rerun();
    }
    if ui.context_menu(&list_resp) {
        if ui.menu_item("Add DLL…").clicked {
            commands.push(UiCommand::PickModule);
        }
        ui.close();
    }
}

#[allow(clippy::too_many_arguments)]
fn module_row(
    ui: &mut Ui,
    module: &ModuleEntry,
    picture: Option<Picture>,
    index: usize,
    has_divider_below: bool,
    can_run: bool,
    primary_label: &str,
    avail_w: f32,
    was_open: bool,
    p: Palette,
    m: Metrics,
    commands: &mut Vec<UiCommand>,
) -> bool {
    let key = ("mod", &module.path);
    let row_resp = ui.press(ui.id(key));
    let mut sub_clicked = false;

    let hovered = row_resp.hovered || row_resp.contains_pointer || was_open;
    let h = ui.spring(ui.id((key, "h")), hovered as u8 as f32, Spring::SNAPPY);
    let s = ui.spring(ui.id((key, "s")), module.selected as u8 as f32, Spring::SNAPPY);

    let bg = Color::NONE
        .lerp(p.row_hover, h * (1.0 - s * 0.5))
        .lerp(p.row_selected, s);
    let path_ink = if module.selected {
        p.ink_selected_dim
    } else {
        p.ink_dim
    };

    ui.column()
        .w(Length::Grow(1.0))
        .pad((0.0, 0.0, 0.0, 2.0))
        .open();

    ui.column()
        .key(key)
        .w(Length::Grow(1.0))
        .h(Length::Px(m.row_h))
        .fill(bg)
        .radius(8.0)
        .sense()
        .focusable()
        .clip()
        .open();

    ui.row()
        .grow()
        .pad((14.0, 0.0, 12.0, 0.0))
        .gap(14.0)
        .align(Align::Start, Align::Center)
        .open();

    // Tactile Apple-style rounded checkmark circle (20x20)
    let check_bg = Color::NONE.lerp(p.accent, s);
    let check_border = p.card_border.lerp(p.accent, s);
    ui.row()
        .size(20.0, 20.0)
        .align(Align::Center, Align::Center)
        .fill(check_bg)
        .border(check_border, 1.25)
        .radius(10.0)
        .open();
    if s > 0.15 {
        ui.el()
            .icon(icons::CHECK, 12.0, p.on_accent.with_alpha(s))
            .show();
    }
    ui.close();

    // Clean module icon
    if let Some(pic) = picture {
        ui.el().picture(pic).size(18.0, 18.0).radius(3.0).clip().show();
    } else {
        ui.el()
            .icon(
                icons::MODULE_CUBE,
                16.0,
                if module.selected { p.accent } else { p.ink_faint },
            )
            .show();
    }

    // Spacious full-width two-line identity
    let actions_w = if hovered { 96.0 } else { 12.0 };
    let text_budget = (avail_w - 96.0 - actions_w).max(140.0);

    ui.column()
        .w(Length::Grow(1.0))
        .gap(2.0)
        .align(Align::Start, Align::Start)
        .clip()
        .open();

    ui.row().gap(8.0).align(Align::Start, Align::Center).open();
    let name_font = text::strong(13.5);
    let name_str = middle_truncate(ui, module.file_name(), name_font, text_budget);
    ui.text(&name_str, name_font, p.ink);
    if !module.exists {
        ui.row()
            .pad((7.0, 1.5))
            .gap(4.0)
            .align(Align::Center, Align::Center)
            .fill(p.heat_soft)
            .border(p.heat.with_alpha(0.35), 1.0)
            .radius(5.0)
            .open();
        ui.el().icon(icons::ALERT, 10.0, p.heat).show();
        ui.text("Missing", text::medium(10.5), p.heat);
        ui.close();
    }
    ui.close();

    let dir = module.parent_dir();
    if !dir.is_empty() {
        let dir_font = text::mono(11.0);
        let dir_str = middle_truncate(ui, dir, dir_font, text_budget);
        ui.text(&dir_str, dir_font, path_ink);
    }

    ui.close();

    // Hover quick actions
    if hovered {
        ui.row().gap(4.0).align(Align::End, Align::Center).open();
        if can_run && module.exists {
            let run_btn = mini_icon_btn(
                ui,
                ("mod_run", index),
                icons::PLAY,
                &format!("{primary_label} this DLL"),
                p.accent,
                p.accent_soft,
                p,
            );
            if run_btn.clicked {
                sub_clicked = true;
                commands.push(UiCommand::RunModules(vec![module.path.clone()]));
            }
        }
        let open_btn = mini_icon_btn(
            ui,
            ("mod_open", index),
            icons::FOLDER,
            "Open file location",
            p.ink,
            p.control_hover,
            p,
        );
        if open_btn.clicked {
            sub_clicked = true;
            commands.push(UiCommand::OpenModuleLocation(index));
        }
        let del_btn = mini_icon_btn(
            ui,
            ("mod_del", index),
            icons::TRASH,
            "Remove from list",
            p.danger,
            p.danger_soft,
            p,
        );
        if del_btn.clicked {
            sub_clicked = true;
            commands.push(UiCommand::RemoveModule(index));
        }
        ui.close();
    }

    ui.close(); // row inner

    if has_divider_below {
        ui.row()
            .w(Length::Grow(1.0))
            .pad((48.0, 0.0, 14.0, 0.0))
            .open();
        ui.el()
            .w(Length::Grow(1.0))
            .h(Length::Px(1.0))
            .fill(p.hairline)
            .show();
        ui.close();
    }

    ui.close(); // row card
    ui.close(); // row spacing

    ui.tooltip(&row_resp, &module.path);
    ui.tell(&row_resp, Role::CheckBox, Some(module.selected), module.file_name());

    if row_resp.clicked && !sub_clicked {
        commands.push(UiCommand::ToggleModule {
            index,
            selected: !module.selected,
        });
    }

    let menu_open = ui.context_menu(&row_resp);
    if menu_open {
        if ui.menu_item("Open file location").clicked {
            commands.push(UiCommand::OpenModuleLocation(index));
        }
        ui.set_enabled(can_run && module.exists);
        if ui.menu_item(primary_label).clicked {
            commands.push(UiCommand::RunModules(vec![module.path.clone()]));
        }
        ui.set_enabled(true);
        if ui.menu_item("Remove").clicked {
            commands.push(UiCommand::RemoveModule(index));
        }
        ui.close();
    }
    menu_open
}

fn bottom_instrument_dock(
    ui: &mut Ui,
    view: &UiView<'_>,
    p: Palette,
    m: Metrics,
    selected_count: usize,
    commands: &mut Vec<UiCommand>,
) {
    if view.modes.is_empty() && selected_count == 0 {
        return;
    }

    let dock_shadow = Shadow::drop(18.0, p.shadow.with_alpha(if p.is_light { 0.12 } else { 0.34 }))
        .offset(0.0, 6.0)
        .spread(-2.0);

    ui.column()
        .w(Length::Grow(1.0))
        .pad((m.pad_x, 0.0, m.pad_x, 20.0))
        .open();

    ui.column()
        .w(Length::Grow(1.0))
        .pad((m.dock_pad_x, m.dock_pad_y))
        .gap(10.0)
        .fill(p.dock_bg)
        .border(p.dock_border, 1.0)
        .radius(12.0)
        .shadow_with(dock_shadow)
        .open();

    if !view.modes.is_empty() {
        let mode_index = view.selected_mode.min(view.modes.len() - 1);
        let current = &view.modes[mode_index];

        // Row 1: One-click Method Segmented Pills (no clunky combo dropdown!)
        ui.row()
            .w(Length::Grow(1.0))
            .gap(12.0)
            .align(Align::Start, Align::Center)
            .open();

        ui.text("Method", text::medium(12.0), p.ink_faint);

        ui.wrapping_row().gap(4.0).line_gap(4.0).open();
        for (idx, mode) in view.modes.iter().enumerate() {
            let active = idx == mode_index;
            let key = ("mode_pill", mode.id);
            let resp = ui.press(ui.id(key));
            let h = ui.spring(ui.id((key, "h")), resp.hovered as u8 as f32, Spring::SNAPPY);
            let fill = if active {
                p.accent_soft
            } else {
                p.control_bg.lerp(p.control_hover, h)
            };
            let border = if active { p.accent_border } else { p.hairline };
            let ink = if active {
                if p.is_light { p.accent } else { p.ink }
            } else {
                p.ink_dim.lerp(p.ink, h)
            };

            ui.row()
                .key(key)
                .h(Length::Px(28.0))
                .pad((11.0, 0.0))
                .align(Align::Center, Align::Center)
                .fill(fill)
                .border(border, 1.0)
                .radius(7.0)
                .sense()
                .focusable()
                .open();
            ui.text(mode.short_label, text::medium(12.0), ink);
            ui.close();

            if !mode.description.is_empty() {
                ui.tooltip(&resp, mode.description);
            }
            ui.tell(&resp, Role::RadioButton, Some(active), mode.label);

            if resp.clicked && !active {
                commands.push(UiCommand::SelectMode(idx));
            }
        }
        ui.close();
        ui.close(); // row 1

        // Row 2: Contextual Options + Quiet Remove Selected
        if !current.options.is_empty() || selected_count > 0 {
            ui.el()
                .w(Length::Grow(1.0))
                .h(Length::Px(1.0))
                .fill(p.hairline)
                .show();

            ui.row()
                .w(Length::Grow(1.0))
                .gap(12.0)
                .align(Align::Start, Align::Center)
                .open();

            ui.wrapping_row().gap(16.0).line_gap(6.0).open();
            for option in &current.options {
                let mut checked = option.checked;
                ui.set_enabled(option.enabled);
                let sw = ui.switch(&mut checked, option.label);
                ui.set_enabled(true);
                if !option.description.is_empty() {
                    ui.tooltip(&sw, option.description);
                }
                if sw.changed {
                    commands.push(UiCommand::ToggleModeOption {
                        mode_id: current.id,
                        option_id: option.id,
                        checked,
                    });
                }
            }
            ui.close();

            ui.spacer();

            if selected_count > 0 {
                let rem_label = format!("Remove ({selected_count})");
                if destructive_ghost_btn(ui, "dock_remove_sel", &rem_label, p).clicked {
                    commands.push(UiCommand::RemoveSelectedModules);
                }
            }

            ui.close();
        }
    }

    ui.close(); // dock card
    ui.close(); // outer pad
}

fn processes_view(
    ui: &mut Ui,
    state: &mut UiState,
    view: &UiView<'_>,
    p: Palette,
    m: Metrics,
    commands: &mut Vec<UiCommand>,
) {
    ui.column()
        .grow()
        .pad((m.pad_x, 18.0, m.pad_x, 20.0))
        .gap(12.0)
        .clip()
        .open();

    // Spacious Header Row
    ui.row()
        .w(Length::Grow(1.0))
        .gap(10.0)
        .align(Align::Start, Align::Center)
        .open();

    ui.text("Running Processes", text::strong(18.0), p.ink);
    ui.text(
        &format!("·  {}", state.filtered_rows.len()),
        text::mono(13.0),
        p.ink_dim,
    );
    ui.spacer();

    // All / Pinned segmented filter
    let pinned_count = view.processes.iter().filter(|proc| proc.is_favorite).count();
    let pinned_label = if pinned_count > 0 {
        format!("Pinned ({pinned_count})")
    } else {
        "Pinned".into()
    };
    let tabs = ["All", pinned_label.as_str()];
    if ui.segmented(&mut state.process_filter_tab, &tabs).changed {
        state.rebuild_rows(view.processes);
        ui.rerun();
    }

    // Blocked manager button
    if !view.blocked_processes.is_empty() {
        let blocked_label = format!("Blocked ({})", view.blocked_processes.len());
        let blocked_btn = subtle_pill_btn(ui, "blocked_mgr_btn", None, &blocked_label, p, false);
        if blocked_btn.clicked {
            ui.open_popup(blocked_btn.id, blocked_btn.rect);
        }
        if ui.menu(blocked_btn.id) {
            for (index, name) in view.blocked_processes.iter().enumerate() {
                if ui.menu_item(&format!("Unblock {}", name.replace('&', "&&"))).clicked {
                    commands.push(UiCommand::UnblockProcess(index));
                }
            }
            ui.close();
        }
    }
    ui.close();

    if view.scan_failed {
        inline_alert_banner(
            ui,
            "Process scan failed. Showing last known list.",
            p.heat,
            p.heat_soft,
            p,
        );
    }

    // Full-width crisp search bar
    let search = ui.search(&mut state.process_search, "Filter processes…");
    if state.focus_search_next {
        state.focus_search_next = false;
        ui.set_focus(search.id);
        ui.select_all();
    }
    if search.focused && ui.key(Key::Enter, Mods::NONE) {
        ui.set_focus(0);
    }
    if search.changed {
        state.rebuild_rows(view.processes);
        if !state.filtered_rows.is_empty() {
            let row = if state.process_search.is_empty() {
                state.selected_row(view.processes, view.selected_pid)
            } else {
                None
            };
            ui.scroll_to_row(row.unwrap_or(0));
        }
    }

    if (!state.process_search.is_empty() || state.process_filter_tab == 1)
        && view.selected_pid.is_some()
        && state
            .selected_row(view.processes, view.selected_pid)
            .is_none()
    {
        ui.row()
            .w(Length::Grow(1.0))
            .pad((12.0, 8.0))
            .gap(10.0)
            .align(Align::Start, Align::Center)
            .fill(p.accent_soft)
            .border(p.accent_border, 1.0)
            .radius(9.0)
            .open();
        ui.text("Current target is hidden by filter", text::body(12.0), p.ink);
        ui.spacer();
        if subtle_pill_btn(ui, "clear_proc_filter", None, "Clear filter", p, true).clicked {
            state.process_search.clear();
            state.process_filter_tab = 0;
            state.rebuild_rows(view.processes);
            ui.rerun();
        }
        ui.close();
    }

    // Full-width frosted glass process list
    let card_shadow = Shadow::drop(16.0, p.shadow.with_alpha(if p.is_light { 0.10 } else { 0.28 }))
        .offset(0.0, 4.0)
        .spread(-2.0);
    ui.column()
        .grow()
        .fill(p.card_bg)
        .border(p.card_border, 1.0)
        .radius(12.0)
        .shadow_with(card_shadow)
        .clip()
        .open();

    let list = ui.column().grow().pad(4.0).scroll().clip().sense().open();
    if view.is_loading_processes && view.processes.is_empty() {
        ui.column()
            .grow()
            .pad((0.0, 32.0))
            .gap(10.0)
            .align(Align::Center, Align::Center)
            .open();
        ui.spinner();
        ui.text("Scanning running processes…", text::body(12.5), p.ink_dim);
        ui.close();
    } else if state.filtered_rows.is_empty() {
        ui.column()
            .grow()
            .pad((16.0, 32.0))
            .gap(6.0)
            .align(Align::Center, Align::Center)
            .open();
        let msg = if state.process_filter_tab == 1 {
            "No pinned processes yet"
        } else {
            "No matching processes"
        };
        ui.text(msg, text::strong(13.5), p.ink_dim);
        ui.close();
    } else {
        let avail_w = ui.available_size().w;
        for row in ui.rows(state.filtered_rows.len(), m.proc_row_h + 2.0) {
            let index = state.filtered_rows[row];
            let process = &view.processes[index];
            let selected = view.selected_pid == Some(process.pid);
            let picture = (view.process_icon)(&process.exe_path);
            process_row_full(ui, state, process, selected, picture, avail_w, p, m, commands);
        }
        ui.close();
    }
    ui.close(); // scroll
    ui.close(); // card

    if ui.context_menu(&list) {
        if view.blocked_processes.is_empty() {
            ui.set_enabled(false);
            ui.menu_item("Blocked processes (none)");
            ui.set_enabled(true);
        } else if ui.submenu(&format!("Blocked ({})", view.blocked_processes.len())) {
            for (index, name) in view.blocked_processes.iter().enumerate() {
                if ui.menu_item(&name.replace('&', "&&")).clicked {
                    commands.push(UiCommand::UnblockProcess(index));
                }
            }
            ui.close();
        }
        ui.close();
    }

    ui.close();
}

#[allow(clippy::too_many_arguments)]
fn process_row_full(
    ui: &mut Ui,
    state: &mut UiState,
    process: &ProcessEntry,
    selected: bool,
    picture: Option<Picture>,
    avail_w: f32,
    p: Palette,
    m: Metrics,
    commands: &mut Vec<UiCommand>,
) {
    let key = ("proc_full", process.pid);
    let resp = ui.press(ui.id(key));
    let mut star_clicked = false;

    let h = ui.spring(
        ui.id((key, "h")),
        (resp.hovered || resp.contains_pointer) as u8 as f32,
        Spring::SNAPPY,
    );
    let s = ui.spring(ui.id((key, "s")), selected as u8 as f32, Spring::SMOOTH);

    let bg = Color::NONE
        .lerp(p.row_hover, h * (1.0 - s * 0.5))
        .lerp(p.row_selected, s);

    ui.column()
        .w(Length::Grow(1.0))
        .pad((0.0, 0.0, 0.0, 2.0))
        .open();

    let row_resp = ui
        .row()
        .key(key)
        .w(Length::Grow(1.0))
        .h(Length::Px(m.proc_row_h))
        .pad((12.0, 0.0, 10.0, 0.0))
        .gap(12.0)
        .align(Align::Start, Align::Center)
        .fill(bg)
        .radius(8.0)
        .sense()
        .focusable()
        .open();

    if let Some(pic) = picture {
        ui.el().picture(pic).size(20.0, 20.0).radius(4.0).clip().show();
    } else {
        ui.el()
            .icon(
                icons::PROCESS_WINDOW,
                16.0,
                if selected { p.accent } else { p.ink_faint },
            )
            .show();
    }

    let name_font = if selected {
        text::strong(13.0)
    } else {
        text::medium(13.0)
    };
    let budget = (avail_w - 220.0).max(160.0);
    let name_disp = middle_truncate(ui, &process.name, name_font, budget);
    ui.el()
        .w(Length::Grow(1.0))
        .text(&name_disp, name_font, p.ink)
        .shrink(1)
        .clip()
        .show();
    if matches!(name_disp, Cow::Owned(_)) {
        ui.tooltip(&resp, &process.name);
    }

    if selected {
        ui.row()
            .pad((8.0, 2.0))
            .gap(5.0)
            .align(Align::Center, Align::Center)
            .fill(p.ok_soft)
            .radius(6.0)
            .open();
        ui.el().size(6.0, 6.0).radius(3.0).fill(p.ok).show();
        ui.text("Attached", text::medium(11.0), p.ok);
        ui.close();
    }

    ui.text(
        &format!("PID {}", process.pid),
        text::mono(11.5),
        if selected { p.ink_selected_dim } else { p.ink_faint },
    );

    let star_key = ("proc_full_star", process.pid);
    let star_resp = ui.press(ui.id(star_key));
    let star_icon = if process.is_favorite {
        icons::STAR_SOLID
    } else {
        icons::STAR_OUTLINE
    };
    let star_color = if process.is_favorite {
        p.heat
    } else if star_resp.hovered {
        p.ink
    } else {
        p.ink_faint
    };
    ui.row()
        .key(star_key)
        .size(26.0, 26.0)
        .align(Align::Center, Align::Center)
        .fill(if star_resp.hovered {
            p.control_hover
        } else {
            Color::NONE
        })
        .radius(6.0)
        .sense()
        .open();
    ui.el().icon(star_icon, 13.0, star_color).show();
    ui.close();
    ui.tooltip(
        &star_resp,
        if process.is_favorite {
            "Unpin process"
        } else {
            "Pin to workspace"
        },
    );
    if star_resp.clicked {
        star_clicked = true;
        commands.push(UiCommand::ToggleFavorite(process.name.clone()));
    }

    ui.close(); // row
    ui.close(); // spacing

    if (row_resp.clicked || resp.clicked) && !star_clicked {
        commands.push(UiCommand::SelectProcess {
            pid: process.pid,
            name: process.name.clone(),
        });
        state.active_tab = ActiveTab::Inject;
        ui.rerun();
    }

    if ui.context_menu(&row_resp) {
        let label = if process.is_favorite {
            "Unpin process"
        } else {
            "Pin to top"
        };
        if ui.menu_item(label).clicked {
            commands.push(UiCommand::ToggleFavorite(process.name.clone()));
        }
        if ui.menu_item("Block from list").clicked {
            commands.push(UiCommand::BlockProcess(process.name.clone()));
        }
        ui.close();
    }

    ui.tell(
        &row_resp,
        Role::ListItem,
        Some(selected),
        &format!("{} ({})", process.name, process.pid),
    );
}

/// Anchored Appearance popover triggered from the titlebar Appearance button.
/// Compact vertical rhythm (~366 px) so all controls — including Density — fit completely
/// inside even MIN_WINDOW_SIZE (620x460).
fn appearance_sheet_overlay(
    ui: &mut Ui,
    state: &mut UiState,
    prefs: &UiPrefs,
    p: Palette,
    commands: &mut Vec<UiCommand>,
) {
    let mut next = prefs.clone();
    let mut changed = false;

    let avail_h = (ui.size().h - TITLEBAR_HEIGHT - 20.0).max(240.0);

    ui.row()
        .grow()
        .pad((14.0, 8.0, 14.0, 12.0))
        .align(Align::End, Align::Start)
        .open();

    // Clicking the backdrop outside the popover closes it cleanly.
    let dismiss = ui.el().grow().sense().show();
    if dismiss.clicked {
        state.appearance_open = false;
        ui.rerun();
    }

    let material = prefs.effective_material();
    let sheet_blur = if material == GlassMaterial::Solid {
        0.0
    } else {
        prefs.effective_blur().clamp(10.0, 22.0)
    };
    let sheet_shadow = Shadow::drop(26.0, p.shadow.with_alpha(if p.is_light { 0.20 } else { 0.52 }))
        .offset(0.0, 8.0)
        .spread(-2.0);

    let mut sheet = ui
        .column()
        .w(Length::Px(340.0))
        .max(340.0, avail_h)
        .pad(14.0)
        .gap(10.0)
        .fill(p.sheet_bg)
        .border(p.sheet_border, 1.0)
        .radius(14.0)
        .shadow_with(sheet_shadow)
        .clip();
    if sheet_blur > 0.0 {
        sheet = sheet.backdrop_blur(sheet_blur);
    }
    sheet.open();

    // Header: Appearance + compact Reset pill
    ui.row()
        .w(Length::Grow(1.0))
        .align(Align::Start, Align::Center)
        .open();
    ui.text("Appearance", text::strong(15.0), p.ink);
    ui.spacer();
    let reset_resp = subtle_pill_btn(
        ui,
        "studio_reset",
        Some(icons::RESET),
        "Reset",
        p,
        false,
    );
    ui.tooltip(&reset_resp, "Reset to recommended defaults");
    if reset_resp.clicked && !prefs.is_recommended() {
        next = UiPrefs::recommended();
        changed = true;
    }
    ui.close();

    // 1. Theme (4 equal miniature cards, flush edge-to-edge)
    ui.column().w(Length::Grow(1.0)).gap(5.0).open();
    ui.text("Theme", text::medium(11.5), p.ink_dim);
    ui.row().w(Length::Grow(1.0)).gap(7.0).open();
    let active_preset = prefs.preset();
    for preset in StylePreset::ALL {
        let is_active = preset == active_preset;
        let sample = {
            let mut sp = UiPrefs::recommended();
            sp.set_preset(preset);
            sp
        };
        let sp = palette(&sample);
        let key = ("studio_theme", preset.id());
        let resp = ui.press(ui.id(key));

        ui.column()
            .key(key)
            .w(Length::Grow(1.0))
            .gap(4.0)
            .align(Align::Center, Align::Center)
            .sense()
            .focusable()
            .open();

        ui.el()
            .flow(Flow::Stack)
            .align(Align::Spread, Align::Spread)
            .w(Length::Grow(1.0))
            .h(Length::Px(34.0))
            .radius(8.0)
            .clip()
            .open();

        ui.el().grow().fill(sp.ground).show();
        ui.el()
            .grow()
            .gradient_along(
                135.0,
                &[
                    (0.0, sp.accent.with_alpha(if sp.is_light { 0.18 } else { 0.26 })),
                    (1.0, sp.ok.with_alpha(0.14)),
                ],
            )
            .show();

        ui.column()
            .grow()
            .pad(5.0)
            .gap(3.5)
            .align(Align::Start, Align::Start)
            .open();
        ui.row()
            .w(Length::Grow(1.0))
            .align(Align::Start, Align::Center)
            .open();
        ui.el()
            .size(16.0, 3.5)
            .radius(2.0)
            .fill(sp.ink.with_alpha(0.85))
            .show();
        ui.spacer();
        ui.el()
            .size(10.0, 4.5)
            .radius(2.0)
            .fill(sp.accent)
            .show();
        ui.close();
        ui.el()
            .w(Length::Grow(1.0))
            .h(Length::Px(9.0))
            .radius(3.0)
            .fill(sp.card_bg)
            .border(sp.card_border, 1.0)
            .show();
        ui.close();

        ui.el()
            .grow()
            .radius(8.0)
            .border(
                if is_active { p.accent } else { p.card_border },
                if is_active { 1.75 } else { 1.0 },
            )
            .show();
        ui.close(); // stack

        ui.row().gap(3.5).align(Align::Center, Align::Center).open();
        ui.text(
            preset.label(),
            if is_active {
                text::strong(11.0)
            } else {
                text::body(11.0)
            },
            if is_active { p.ink } else { p.ink_dim },
        );
        if preset == StylePreset::Dusk {
            ui.el().size(4.0, 4.0).radius(2.0).fill(p.accent).show();
        }
        ui.close();

        ui.close();
        ui.tell(&resp, Role::RadioButton, Some(is_active), preset.label());

        if resp.clicked && !is_active {
            next.set_preset(preset);
            next.accent_index = None;
            changed = true;
        }
    }
    ui.close();
    ui.close();

    // 2. Glass Material (4 real Win11 HostBackdropBrush finishes: Clear, Smoked, Frosted, Solid)
    ui.column().w(Length::Grow(1.0)).gap(5.0).open();
    ui.text("Glass", text::medium(11.5), p.ink_dim);
    ui.row().w(Length::Grow(1.0)).gap(7.0).open();
    for mat in GlassMaterial::ALL {
        let is_active = mat == material;
        let key = ("studio_glass", mat.id());
        let resp = ui.press(ui.id(key));

        ui.column()
            .key(key)
            .w(Length::Grow(1.0))
            .gap(4.0)
            .align(Align::Center, Align::Center)
            .sense()
            .focusable()
            .open();

        ui.el()
            .flow(Flow::Stack)
            .align(Align::Spread, Align::Spread)
            .w(Length::Grow(1.0))
            .h(Length::Px(26.0))
            .radius(7.0)
            .clip()
            .open();

        ui.el()
            .grow()
            .gradient_along(
                130.0,
                &[
                    (0.0, p.accent),
                    (0.55, Color::rgb(0x38bdf8)),
                    (1.0, p.ok),
                ],
            )
            .show();

        let veil_alpha = match mat {
            GlassMaterial::Clear => if p.is_light { 0.42 } else { 0.38 },
            GlassMaterial::Smoked => if p.is_light { 0.68 } else { 0.68 },
            GlassMaterial::Frosted => if p.is_light { 0.78 } else { 0.72 },
            GlassMaterial::Solid => 1.0,
        };
        ui.el().grow().fill(p.ground.with_alpha(veil_alpha)).show();

        if mat == GlassMaterial::Frosted {
            ui.el()
                .grow()
                .gradient_along(
                    180.0,
                    &[
                        (0.0, Color::rgba(255, 255, 255, if p.is_light { 60 } else { 28 })),
                        (1.0, Color::rgba(255, 255, 255, 0)),
                    ],
                )
                .show();
        }

        ui.el()
            .grow()
            .radius(7.0)
            .border(
                if is_active { p.accent } else { p.card_border },
                if is_active { 1.75 } else { 1.0 },
            )
            .show();
        ui.close(); // stack

        ui.text(
            mat.label(),
            if is_active {
                text::strong(11.0)
            } else {
                text::body(11.0)
            },
            if is_active { p.ink } else { p.ink_dim },
        );
        ui.close();
        ui.tell(&resp, Role::RadioButton, Some(is_active), mat.label());

        if resp.clicked && !is_active {
            next.set_material(mat);
            changed = true;
        }
    }
    ui.close();
    ui.close();

    // 3. Live Opacity (Tint) & GPU Frost Blur sliders — optically aligned side-by-side
    ui.row().w(Length::Grow(1.0)).gap(16.0).open();

    ui.column().w(Length::Grow(1.0)).gap(4.0).open();
    let mut opacity = prefs.effective_opacity();
    let opacity_pct = (opacity * 100.0).round() as u32;
    ui.row()
        .w(Length::Grow(1.0))
        .align(Align::Start, Align::Center)
        .open();
    ui.text("Opacity", text::medium(11.5), p.ink_dim);
    ui.spacer();
    ui.text(&format!("{opacity_pct}%"), text::mono(11.5), p.ink_dim);
    ui.close();
    if ui.slider(&mut opacity, 0.45..=1.0).changed {
        next.set_opacity(opacity);
        changed = true;
    }
    ui.close();

    ui.column().w(Length::Grow(1.0)).gap(4.0).open();
    let mut blur = prefs.effective_blur();
    let blur_px = blur.round() as u32;
    ui.row()
        .w(Length::Grow(1.0))
        .align(Align::Start, Align::Center)
        .open();
    ui.text("Frost", text::medium(11.5), p.ink_dim);
    ui.spacer();
    ui.text(&format!("{blur_px}px"), text::mono(11.5), p.ink_dim);
    ui.close();
    if ui.slider(&mut blur, 0.0..=36.0).changed {
        next.set_blur(blur);
        changed = true;
    }
    ui.close();

    ui.close(); // sliders row

    // 4. Accent (7 circular swatches distributed flush edge-to-edge)
    ui.column().w(Length::Grow(1.0)).gap(5.0).open();
    ui.text("Accent", text::medium(11.5), p.ink_dim);
    ui.row()
        .w(Length::Grow(1.0))
        .align(Align::Spread, Align::Center)
        .open();
    let active_accent = prefs.effective_accent_index();
    for (idx, &(dark_hex, light_hex, name)) in ACCENT_SWATCHES.iter().enumerate() {
        let is_active = idx == active_accent;
        let swatch = Color::rgb(if p.is_light { light_hex } else { dark_hex });
        let key = ("swatch", idx);
        let resp = ui.press(ui.id(key));

        ui.row()
            .key(key)
            .size(26.0, 26.0)
            .align(Align::Center, Align::Center)
            .border(
                if is_active { p.ink } else { Color::NONE },
                if is_active { 1.75 } else { 0.0 },
            )
            .radius(13.0)
            .sense()
            .focusable()
            .open();
        ui.el()
            .size(18.0, 18.0)
            .radius(9.0)
            .fill(swatch)
            .border(Color::rgba(255, 255, 255, 45), 1.0)
            .show();
        ui.close();
        ui.tooltip(&resp, name);
        ui.tell(&resp, Role::RadioButton, Some(is_active), name);

        if resp.clicked {
            next.accent_index = Some(idx);
            changed = true;
        }
    }
    ui.close();
    ui.close();

    // 5. Density (custom full-width segmented pill matching top navigation)
    ui.column().w(Length::Grow(1.0)).gap(5.0).open();
    ui.text("Density", text::medium(11.5), p.ink_dim);
    let current_density = prefs.effective_density();
    ui.row()
        .w(Length::Grow(1.0))
        .h(Length::Px(30.0))
        .pad(3.0)
        .gap(2.0)
        .align(Align::Center, Align::Center)
        .fill(p.control_bg)
        .border(p.hairline, 1.0)
        .radius(8.0)
        .open();
    for (density, label) in [
        (Density::Comfortable, "Comfortable"),
        (Density::Compact, "Compact"),
    ] {
        let selected = current_density == density;
        let key = ("studio_density", label);
        let resp = ui.press(ui.id(key));
        let h = ui.spring(ui.id((key, "h")), resp.hovered as u8 as f32, Spring::SNAPPY);
        let fill = if selected {
            p.control_active
        } else {
            Color::NONE.lerp(p.control_hover, h)
        };
        let border = if selected { p.card_border } else { Color::NONE };
        let ink = if selected {
            p.ink
        } else {
            p.ink_dim.lerp(p.ink, h)
        };
        ui.row()
            .key(key)
            .w(Length::Grow(1.0))
            .h(Length::Px(24.0))
            .align(Align::Center, Align::Center)
            .fill(fill)
            .border(border, if selected { 1.0 } else { 0.0 })
            .radius(5.5)
            .sense()
            .focusable()
            .open();
        ui.text(label, text::medium(11.5), ink);
        ui.close();
        ui.tell(&resp, Role::RadioButton, Some(selected), label);
        if resp.clicked && !selected {
            next.set_density(density);
            changed = true;
        }
    }
    ui.close();
    ui.close();

    ui.close(); // sheet
    ui.close(); // outer alignment row

    if changed {
        commands.push(UiCommand::UpdatePrefs(next));
    }
}

fn drop_overlay(ui: &mut Ui, p: Palette) {
    ui.column()
        .grow()
        .pad(24.0)
        .open();
    ui.column()
        .grow()
        .backdrop_blur(14.0)
        .fill(p.drop_bg)
        .border(p.accent, 2.0)
        .radius(14.0)
        .gap(10.0)
        .align(Align::Center, Align::Center)
        .open();
    ui.el().icon(icons::UPLOAD, 28.0, p.accent).show();
    ui.text("Drop .dll files to stage", text::strong(16.0), p.ink);
    ui.text(
        "Files are validated and added immediately",
        text::body(12.5),
        p.ink_dim,
    );
    ui.close();
    ui.close();
}

fn inline_notice_rail(
    ui: &mut Ui,
    notices: &[Notice],
    p: Palette,
    m: Metrics,
    commands: &mut Vec<UiCommand>,
) {
    ui.column()
        .w(Length::Grow(1.0))
        .pad((m.pad_x, 0.0, m.pad_x, 10.0))
        .gap(6.0)
        .open();

    for notice in notices {
        let (accent, bg, icon) = match notice.level {
            NoticeLevel::Info => (p.accent, p.accent_soft, icons::MODULE_CUBE),
            NoticeLevel::Success => (p.ok, p.ok_soft, icons::CHECK),
            NoticeLevel::Warning => (p.heat, p.heat_soft, icons::ALERT),
            NoticeLevel::Error => (p.danger, p.danger_soft, icons::ALERT),
        };

        ui.row()
            .key(("notice", notice.id))
            .w(Length::Grow(1.0))
            .pad((12.0, 8.0))
            .gap(10.0)
            .align(Align::Start, Align::Center)
            .fill(bg)
            .border(accent.with_alpha(0.32), 1.0)
            .radius(9.0)
            .open();

        ui.el().icon(icon, 13.0, accent).show();
        ui.el()
            .w(Length::Grow(1.0))
            .text(&notice.message, text::body(12.0), p.ink)
            .wrap()
            .show();

        let close_key = ("notice_close", notice.id);
        let close_resp = ui.press(ui.id(close_key));
        ui.row()
            .key(close_key)
            .size(20.0, 20.0)
            .align(Align::Center, Align::Center)
            .radius(5.0)
            .fill(if close_resp.hovered {
                p.control_hover
            } else {
                Color::NONE
            })
            .sense()
            .open();
        ui.el().icon(icons::CLOSE_SM, 10.0, p.ink_dim).show();
        ui.close();
        if close_resp.clicked {
            commands.push(UiCommand::DismissNotice(notice.id));
        }

        ui.close();
    }

    ui.close();
}

fn disabled_reason(view: &UiView<'_>, selected_count: usize) -> Option<&'static str> {
    if view.is_busy {
        return None;
    }
    if view.is_loading_processes {
        return Some("Scanning running processes…");
    }
    if view.scan_failed {
        return Some("Process scan unavailable");
    }
    if view.selected_pid.is_none() {
        return Some(if view.multiple_matches {
            "Pick a specific PID"
        } else {
            "Select a target process"
        });
    }
    if selected_count == 0 {
        return Some("Select a DLL to continue");
    }
    None
}

fn subtle_pill_btn(
    ui: &mut Ui,
    key: &str,
    icon: Option<Icon>,
    label: &str,
    p: Palette,
    accented: bool,
) -> taut::Response {
    let resp = ui.press(ui.id(key));
    let h = ui.spring(ui.id((key, "h")), resp.hovered as u8 as f32, Spring::SNAPPY);
    let fill = if accented {
        p.accent_soft.lerp(p.accent.with_alpha(0.24), h)
    } else {
        p.control_bg.lerp(p.control_hover, h)
    };
    let border = if accented {
        p.accent_border
    } else {
        p.hairline.lerp(p.card_border, h)
    };
    let ink = if accented {
        if p.is_light { p.accent } else { p.ink }
    } else {
        p.ink_dim.lerp(p.ink, h)
    };

    ui.row()
        .key(key)
        .h(Length::Px(26.0))
        .pad((10.0, 0.0))
        .gap(5.0)
        .align(Align::Center, Align::Center)
        .fill(fill)
        .border(border, 1.0)
        .radius(7.0)
        .sense()
        .focusable()
        .open();
    if let Some(ic) = icon {
        ui.el().icon(ic, 12.0, ink).show();
    }
    ui.text(label, text::medium(12.0), ink);
    ui.close();
    ui.tell(&resp, Role::Button, None, label);
    resp
}

fn mini_icon_btn(
    ui: &mut Ui,
    key: (&str, usize),
    icon: Icon,
    tip: &str,
    hover_ink: Color,
    hover_bg: Color,
    p: Palette,
) -> taut::Response {
    let resp = ui.press(ui.id(key));
    let h = ui.spring(ui.id((key, "h")), resp.hovered as u8 as f32, Spring::SNAPPY);
    ui.row()
        .key(key)
        .size(26.0, 26.0)
        .align(Align::Center, Align::Center)
        .fill(Color::NONE.lerp(hover_bg, h))
        .radius(6.0)
        .sense()
        .open();
    ui.el().icon(icon, 13.0, p.ink_dim.lerp(hover_ink, h)).show();
    ui.close();
    ui.tooltip(&resp, tip);
    ui.tell(&resp, Role::Button, None, tip);
    resp
}

fn destructive_ghost_btn(ui: &mut Ui, key: &str, label: &str, p: Palette) -> taut::Response {
    let resp = ui.press(ui.id(key));
    let h = ui.spring(ui.id((key, "h")), resp.hovered as u8 as f32, Spring::SNAPPY);
    let fill = Color::NONE.lerp(p.danger_soft, h);
    let border = p.hairline.lerp(p.danger.with_alpha(0.4), h);
    let ink = p.ink_dim.lerp(p.danger, h);

    ui.row()
        .key(key)
        .h(Length::Px(28.0))
        .pad((10.0, 0.0))
        .gap(6.0)
        .align(Align::Center, Align::Center)
        .fill(fill)
        .border(border, 1.0)
        .radius(7.0)
        .sense()
        .focusable()
        .open();
    ui.el().icon(icons::TRASH, 12.5, ink).show();
    ui.text(label, text::medium(12.0), ink);
    ui.close();
    ui.tell(&resp, Role::Button, None, label);
    resp
}

fn inline_alert_banner(ui: &mut Ui, text: &str, accent: Color, bg: Color, p: Palette) {
    ui.row()
        .w(Length::Grow(1.0))
        .pad((12.0, 8.0))
        .gap(8.0)
        .align(Align::Start, Align::Center)
        .fill(bg)
        .border(accent.with_alpha(0.35), 1.0)
        .radius(9.0)
        .open();
    ui.el().icon(icons::ALERT, 13.0, accent).show();
    ui.el()
        .w(Length::Grow(1.0))
        .text(text, text::body(12.0), p.ink)
        .wrap()
        .show();
    ui.close();
}

/// F59: Middle-truncation preserving the start and extension/leaf of filenames and paths.
fn middle_truncate<'a>(ui: &mut Ui, text: &'a str, font: Font, max_width: f32) -> Cow<'a, str> {
    if max_width <= 24.0 || ui.text_width(text, font).ceil() <= max_width {
        return Cow::Borrowed(text);
    }
    let ellipsis = "…";
    let ell_w = ui.text_width(ellipsis, font).ceil();
    let budget = (max_width - ell_w).max(8.0);
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    if chars.len() <= 4 {
        return Cow::Borrowed(text);
    }

    let mut left_n = 0usize;
    let mut right_n = 0usize;
    let total = chars.len();

    while left_n + right_n + 1 < total {
        let try_right = right_n <= left_n + 2;
        let next_left = if try_right { left_n } else { left_n + 1 };
        let next_right = if try_right { right_n + 1 } else { right_n };
        let left_end = chars[next_left].0;
        let right_start = chars[total - next_right].0;
        let candidate = format!("{}{ellipsis}{}", &text[..left_end], &text[right_start..]);
        if ui.text_width(&candidate, font).ceil() <= budget + ell_w {
            left_n = next_left;
            right_n = next_right;
        } else {
            break;
        }
    }

    if left_n == 0 && right_n == 0 {
        return Cow::Borrowed(ellipsis);
    }
    let left_end = chars[left_n].0;
    let right_start = chars[total - right_n].0;
    Cow::Owned(format!("{}{ellipsis}{}", &text[..left_end], &text[right_start..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ModeOptionSpec, ModeSpec, ModuleEntry, DEFAULT_SPLIT_RATIO};
    use std::time::Instant;
    use taut::testing::Trial;

    struct Harness {
        state: UiState,
        processes: Vec<ProcessEntry>,
        blocked: Vec<String>,
        selected_pid: Option<u32>,
        modules: Vec<ModuleEntry>,
        modes: Vec<ModeSpec>,
        selected_mode: usize,
        split_ratio: f32,
        prefs: UiPrefs,
        commands: Vec<UiCommand>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                state: UiState::new(),
                processes: vec![
                    ProcessEntry {
                        pid: 1,
                        name: "Alpha.exe".into(),
                        exe_path: String::new(),
                        is_favorite: false,
                    },
                    ProcessEntry {
                        pid: 2,
                        name: "Beta.exe".into(),
                        exe_path: String::new(),
                        is_favorite: false,
                    },
                    ProcessEntry {
                        pid: 3,
                        name: "Gamma.exe".into(),
                        exe_path: String::new(),
                        is_favorite: false,
                    },
                ],
                blocked: Vec::new(),
                selected_pid: None,
                modules: vec![ModuleEntry {
                    path: r"C:\dev\overlay.dll".into(),
                    selected: true,
                    exists: true,
                }],
                modes: vec![ModeSpec {
                    id: "standard",
                    label: "Standard (LoadLibrary)",
                    short_label: "Standard",
                    description: "Loads the module using the standard system loader.",
                    options: vec![ModeOptionSpec {
                        id: "copy",
                        label: "Copy before load",
                        description: "Keeps the original file unlocked for rebuilding.",
                        checked: true,
                        enabled: true,
                    }],
                }],
                selected_mode: 0,
                split_ratio: DEFAULT_SPLIT_RATIO,
                prefs: UiPrefs::default(),
                commands: Vec::new(),
            }
        }

        fn apply(&mut self, cmd: UiCommand) {
            match &cmd {
                UiCommand::SelectProcess { pid, .. } => self.selected_pid = Some(*pid),
                UiCommand::ToggleFavorite(name) => {
                    for p in &mut self.processes {
                        if p.name.eq_ignore_ascii_case(name) {
                            p.is_favorite = !p.is_favorite;
                        }
                    }
                }
                UiCommand::BlockProcess(name) => {
                    self.processes.retain(|p| !p.name.eq_ignore_ascii_case(name));
                    self.blocked.push(name.clone());
                }
                UiCommand::ToggleModule { index, selected } => {
                    if let Some(m) = self.modules.get_mut(*index) {
                        m.selected = *selected;
                    }
                }
                UiCommand::SetAllModulesSelected(selected) => {
                    for m in &mut self.modules {
                        m.selected = *selected;
                    }
                }
                UiCommand::SetSplitRatio(r) => self.split_ratio = *r,
                UiCommand::UpdatePrefs(p) => self.prefs = p.clone(),
                _ => {}
            }
            self.commands.push(cmd);
        }
    }

    fn trial() -> Trial<Harness> {
        Trial::new(Harness::new(), |h, ui| {
            let no_icon = |_: &str| None;
            let view = UiView {
                app_title: "Fluffy",
                processes: &h.processes,
                blocked_processes: &h.blocked,
                selected_pid: h.selected_pid,
                remembered_process: None,
                multiple_matches: false,
                is_loading_processes: false,
                scan_failed: false,
                modules: &h.modules,
                modes: &h.modes,
                selected_mode: h.selected_mode,
                is_busy: false,
                can_run: h.selected_pid.is_some(),
                primary_action_label: "Load",
                primary_busy_label: "Loading…",
                last_run_summary: None,
                notices: &[],
                split_ratio: h.split_ratio,
                prefs: &h.prefs,
                process_icon: &no_icon,
                module_icon: None,
                app_icon: None,
                live_backdrop: false,
                now: Instant::now(),
            };
            let cmds = show(ui, &mut h.state, &view);
            for cmd in cmds {
                h.apply(cmd);
            }
        })
    }

    #[test]
    fn process_browser_search_filters_and_attaches_cleanly() {
        let mut window = trial();
        window.press(Role::Tab, "Processes");
        window.fill("Filter processes…", "bEtA");
        assert!(window.has(Role::ListItem, "Beta.exe (2)"));
        assert!(!window.has(Role::ListItem, "Alpha.exe (1)"));
        window.press(Role::ListItem, "Beta.exe (2)");
        assert_eq!(window.app.selected_pid, Some(2));
        assert_eq!(window.app.state.active_tab, ActiveTab::Inject);
    }

    #[test]
    fn context_menu_emits_favorite_and_block_commands() {
        let mut window = trial();
        window.press(Role::Tab, "Processes");
        let beta = window.center_of(Role::ListItem, "Beta.exe (2)");
        window.right_click(beta);
        window.press(Role::MenuItem, "Pin to top");
        assert!(window.app.processes[1].is_favorite);

        let beta = window.center_of(Role::ListItem, "Beta.exe (2)");
        window.right_click(beta);
        window.press(Role::MenuItem, "Block from list");
        assert!(!window.has(Role::ListItem, "Beta.exe (2)"));
    }

    #[test]
    fn frameless_close_button_emits_request_close_instead_of_quitting() {
        let mut window = trial();
        window.press(Role::Button, "Close");
        assert!(window.app.commands.contains(&UiCommand::RequestClose));
    }

    #[test]
    fn appearance_popover_opens_from_titlebar_button_and_resets_cleanly() {
        let mut window = trial();
        assert_eq!(window.app.prefs.preset(), StylePreset::Dusk);
        assert_eq!(
            window.app.prefs.effective_material(),
            GlassMaterial::Frosted
        );
        assert!(!window.app.state.appearance_open);
        // Appearance is a dedicated button, not a workspace tab.
        assert!(!window.has(Role::Tab, "Appearance"));
        window.press(Role::Button, "Appearance");
        assert!(window.app.state.appearance_open);
        window.press(Role::RadioButton, "Daylight");
        assert_eq!(window.app.prefs.preset(), StylePreset::Daylight);
        window.press(Role::RadioButton, "Clear");
        assert_eq!(window.app.prefs.effective_material(), GlassMaterial::Clear);
        window.press(Role::RadioButton, "Solid");
        assert_eq!(window.app.prefs.effective_material(), GlassMaterial::Solid);
        assert_eq!(window.app.prefs.effective_opacity(), 1.0);
        window.press(Role::RadioButton, "Compact");
        assert_eq!(window.app.prefs.effective_density(), Density::Compact);
        window.press(Role::Button, "Reset");
        assert!(window.app.prefs.is_recommended());
    }

    #[test]
    fn ctrl_enter_triggers_primary_run_when_ready() {
        let mut window = trial();
        window.app.selected_pid = Some(1);
        window.key("Ctrl+Enter");
        assert!(window
            .app
            .commands
            .iter()
            .any(|c| matches!(c, UiCommand::RunModules(v) if v.len() == 1)));
    }

    #[test]
    fn primary_cta_and_selected_secondary_text_clear_wcag_aa_in_every_theme() {
        for preset in StylePreset::ALL {
            let mut prefs = UiPrefs::recommended();
            prefs.set_preset(preset);
            let p = palette(&prefs);
            let cta_contrast = p.on_accent.contrast(p.accent);
            assert!(
                cta_contrast >= 4.5,
                "{preset:?} primary CTA contrast {cta_contrast:.2} < 4.5"
            );
            let sel_bg = p
                .ground
                .lerp(p.row_selected, p.row_selected.a() as f32 / 255.0);
            let sub_ink = sel_bg.lerp(p.ink_selected_dim, p.ink_selected_dim.a() as f32 / 255.0);
            let sub_contrast = sub_ink.contrast(sel_bg);
            assert!(
                sub_contrast >= 4.5,
                "{preset:?} selected secondary text contrast {sub_contrast:.2} < 4.5"
            );
        }
    }
}
