use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Instant;
use taut::Picture;

pub const DEFAULT_WINDOW_SIZE: [f32; 2] = [920.0, 600.0];
pub const MIN_WINDOW_SIZE: [f32; 2] = [620.0, 460.0];
pub const DEFAULT_SPLIT_RATIO: f32 = 0.38;
pub const DEFAULT_GLASS_BLUR: f32 = 24.0;
pub const DEFAULT_GLASS_OPACITY: f32 = 0.78;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub exe_path: String,
    pub is_favorite: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleEntry {
    pub path: String,
    pub selected: bool,
    pub exists: bool,
}

impl ModuleEntry {
    pub fn file_name(&self) -> &str {
        std::path::Path::new(&self.path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&self.path)
    }

    pub fn parent_dir(&self) -> &str {
        std::path::Path::new(&self.path)
            .parent()
            .and_then(|p| p.to_str())
            .unwrap_or("")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeOptionSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub checked: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub short_label: &'static str,
    pub description: &'static str,
    pub options: Vec<ModeOptionSpec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeLevel {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub id: u64,
    pub level: NoticeLevel,
    pub message: String,
    pub expires: Instant,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StylePreset {
    #[default]
    Dusk,
    Tide,
    Obsidian,
    Daylight,
}

impl StylePreset {
    pub const ALL: [Self; 4] = [Self::Dusk, Self::Tide, Self::Obsidian, Self::Daylight];

    pub fn id(self) -> &'static str {
        match self {
            Self::Dusk => "dusk",
            Self::Tide => "tide",
            Self::Obsidian => "obsidian",
            Self::Daylight => "daylight",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "dusk" => Self::Dusk,
            "tide" | "midnight_glass" => Self::Tide,
            "obsidian" => Self::Obsidian,
            "daylight" | "porcelain" => Self::Daylight,
            _ => Self::Dusk,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dusk => "Dusk",
            Self::Tide => "Tide",
            Self::Obsidian => "Obsidian",
            Self::Daylight => "Daylight",
        }
    }

    pub fn is_light(self) -> bool {
        matches!(self, Self::Daylight)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

impl Density {
    pub fn id(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "compact" => Self::Compact,
            _ => Self::Comfortable,
        }
    }
}

/// Curated studio accent swatches (dark RGB, light RGB, label).
pub const ACCENT_SWATCHES: [(u32, u32, &str); 7] = [
    (0xd6b8ff, 0x6d3be8, "Orchid"),
    (0xb0c4ff, 0x3456d6, "Periwinkle"),
    (0x88d4ff, 0x0284c7, "Sky"),
    (0xf9a8d4, 0xc0267a, "Rose"),
    (0x8ce4c4, 0x0f8a66, "Mint"),
    (0xffca8a, 0xc26a19, "Amber"),
    (0xeee8dc, 0x3f4350, "Silver"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GlassMaterial {
    Clear,
    Smoked,
    #[default]
    Frosted,
    Solid,
}

impl GlassMaterial {
    pub const ALL: [Self; 4] = [Self::Clear, Self::Smoked, Self::Frosted, Self::Solid];

    pub fn id(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Smoked => "smoked",
            Self::Frosted => "frosted",
            Self::Solid => "solid",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "clear" => Self::Clear,
            "smoked" | "quiet" => Self::Smoked,
            "frosted" | "ambient" => Self::Frosted,
            "solid" => Self::Solid,
            _ => Self::Frosted,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Smoked => "Smoked",
            Self::Frosted => "Frosted",
            Self::Solid => "Solid",
        }
    }

    pub fn default_opacity(self) -> f32 {
        match self {
            Self::Clear => 0.62,
            Self::Smoked => 0.76,
            Self::Frosted => DEFAULT_GLASS_OPACITY,
            Self::Solid => 1.0,
        }
    }

    pub fn default_blur(self) -> f32 {
        match self {
            Self::Clear => 16.0,
            Self::Smoked => 22.0,
            Self::Frosted => DEFAULT_GLASS_BLUR,
            Self::Solid => 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiPrefs {
    #[serde(default)]
    pub theme_mode: ThemeMode,
    #[serde(default)]
    pub style_preset: String,
    #[serde(default)]
    pub glass_intensity: Option<f32>,
    #[serde(default)]
    pub glass_material: Option<String>,
    #[serde(default)]
    pub glass_opacity: Option<f32>,
    #[serde(default)]
    pub density: Option<String>,
    #[serde(default)]
    pub accent_index: Option<usize>,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self::recommended()
    }
}

impl UiPrefs {
    pub fn recommended() -> Self {
        Self {
            theme_mode: ThemeMode::Dark,
            style_preset: StylePreset::Dusk.id().into(),
            glass_intensity: Some(DEFAULT_GLASS_BLUR),
            glass_material: Some(GlassMaterial::Frosted.id().into()),
            glass_opacity: Some(DEFAULT_GLASS_OPACITY),
            density: Some(Density::Comfortable.id().into()),
            accent_index: None,
        }
    }

    pub fn preset(&self) -> StylePreset {
        if self.style_preset.is_empty() {
            match self.theme_mode {
                ThemeMode::Dark => StylePreset::Dusk,
                ThemeMode::Light => StylePreset::Daylight,
            }
        } else {
            StylePreset::from_id(&self.style_preset)
        }
    }

    pub fn set_preset(&mut self, preset: StylePreset) {
        self.style_preset = preset.id().into();
        self.theme_mode = if preset.is_light() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
    }

    pub fn effective_density(&self) -> Density {
        self.density
            .as_deref()
            .map(Density::from_id)
            .unwrap_or(Density::Comfortable)
    }

    pub fn set_density(&mut self, density: Density) {
        self.density = Some(density.id().into());
    }

    pub fn effective_material(&self) -> GlassMaterial {
        self.glass_material
            .as_deref()
            .map(GlassMaterial::from_id)
            .unwrap_or(GlassMaterial::Frosted)
    }

    pub fn set_material(&mut self, material: GlassMaterial) {
        self.glass_material = Some(material.id().into());
        self.glass_opacity = Some(material.default_opacity());
        self.glass_intensity = Some(material.default_blur());
    }

    pub fn effective_opacity(&self) -> f32 {
        let material = self.effective_material();
        if material == GlassMaterial::Solid {
            return 1.0;
        }
        match self.glass_opacity {
            Some(v) if v.is_finite() => v.clamp(0.45, 1.0),
            _ => material.default_opacity(),
        }
    }

    pub fn set_opacity(&mut self, opacity: f32) {
        let clamped = if opacity.is_finite() {
            opacity.clamp(0.45, 1.0)
        } else {
            self.effective_material().default_opacity()
        };
        if self.effective_material() == GlassMaterial::Solid && clamped < 0.99 {
            self.glass_material = Some(GlassMaterial::Frosted.id().into());
        }
        self.glass_opacity = Some(clamped);
    }

    pub fn effective_blur(&self) -> f32 {
        let material = self.effective_material();
        if material == GlassMaterial::Solid {
            return 0.0;
        }
        match self.glass_intensity {
            Some(v) if v.is_finite() => v.clamp(0.0, 36.0),
            _ => material.default_blur(),
        }
    }

    pub fn set_blur(&mut self, blur: f32) {
        let clamped = if blur.is_finite() {
            blur.clamp(0.0, 36.0)
        } else {
            self.effective_material().default_blur()
        };
        if self.effective_material() == GlassMaterial::Solid && clamped > 0.5 {
            self.glass_material = Some(GlassMaterial::Frosted.id().into());
            if self.glass_opacity.is_none_or(|o| o >= 0.99) {
                self.glass_opacity = Some(DEFAULT_GLASS_OPACITY);
            }
        }
        self.glass_intensity = Some(clamped);
    }

    pub fn effective_accent_index(&self) -> usize {
        if let Some(idx) = self.accent_index.filter(|&i| i < ACCENT_SWATCHES.len()) {
            return idx;
        }
        match self.preset() {
            StylePreset::Dusk => 0,
            StylePreset::Tide => 1,
            StylePreset::Obsidian => 6,
            StylePreset::Daylight => 1,
        }
    }

    pub fn is_recommended(&self) -> bool {
        self.preset() == StylePreset::Dusk
            && self.effective_material() == GlassMaterial::Frosted
            && (self.effective_opacity() - DEFAULT_GLASS_OPACITY).abs() < 0.015
            && self.effective_density() == Density::Comfortable
            && (self.effective_blur() - DEFAULT_GLASS_BLUR).abs() < 0.25
            && self.accent_index.is_none()
    }
}

pub struct UiView<'a> {
    pub app_title: &'a str,
    pub processes: &'a [ProcessEntry],
    pub blocked_processes: &'a [String],
    pub selected_pid: Option<u32>,
    pub remembered_process: Option<&'a str>,
    pub multiple_matches: bool,
    pub is_loading_processes: bool,
    pub scan_failed: bool,
    pub modules: &'a [ModuleEntry],
    pub modes: &'a [ModeSpec],
    pub selected_mode: usize,
    pub is_busy: bool,
    pub can_run: bool,
    pub primary_action_label: &'a str,
    pub primary_busy_label: &'a str,
    pub last_run_summary: Option<&'a str>,
    pub notices: &'a [Notice],
    pub split_ratio: f32,
    pub prefs: &'a UiPrefs,
    pub process_icon: &'a dyn Fn(&str) -> Option<Picture>,
    pub module_icon: Option<Picture>,
    pub app_icon: Option<Picture>,
    /// True when hosted inside the Windows 11 WinRT HostBackdropBrush DirectComposition host.
    pub live_backdrop: bool,
    pub now: Instant,
}

#[derive(Clone, Debug, PartialEq)]
pub enum UiCommand {
    RequestClose,
    SelectProcess { pid: u32, name: String },
    ToggleFavorite(String),
    BlockProcess(String),
    UnblockProcess(usize),
    PickModule,
    DropModules(Vec<PathBuf>),
    ToggleModule { index: usize, selected: bool },
    SetAllModulesSelected(bool),
    RemoveModule(usize),
    RemoveSelectedModules,
    OpenModuleLocation(usize),
    SelectMode(usize),
    ToggleModeOption {
        mode_id: &'static str,
        option_id: &'static str,
        checked: bool,
    },
    RunModules(Vec<String>),
    SetSplitRatio(f32),
    UpdatePrefs(UiPrefs),
    DismissNotice(u64),
}
