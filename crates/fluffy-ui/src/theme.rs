use crate::model::{Density, StylePreset, UiPrefs, ACCENT_SWATCHES};
use taut::{Color, Theme};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub preset: StylePreset,
    pub is_light: bool,
    pub ground: Color,
    pub ink: Color,
    pub ink_dim: Color,
    pub ink_faint: Color,
    pub ink_selected_dim: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub accent_soft: Color,
    pub accent_border: Color,
    pub card_bg: Color,
    pub card_border: Color,
    pub dock_bg: Color,
    pub dock_border: Color,
    pub titlebar_bg: Color,
    pub titlebar_border: Color,
    pub sheet_bg: Color,
    pub sheet_border: Color,
    pub window_border: Color,
    pub control_bg: Color,
    pub control_hover: Color,
    pub control_active: Color,
    pub row_hover: Color,
    pub row_selected: Color,
    pub hairline: Color,
    pub ok: Color,
    pub ok_soft: Color,
    pub heat: Color,
    pub heat_soft: Color,
    pub danger: Color,
    pub danger_soft: Color,
    pub shadow: Color,
    pub drop_bg: Color,
}

#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    pub pad_x: f32,
    pub hero_top: f32,
    pub row_h: f32,
    pub proc_row_h: f32,
    pub dock_pad_x: f32,
    pub dock_pad_y: f32,
}

impl Metrics {
    pub fn for_density(density: Density) -> Self {
        match density {
            Density::Comfortable => Self {
                pad_x: 24.0,
                hero_top: 20.0,
                row_h: 54.0,
                proc_row_h: 42.0,
                dock_pad_x: 16.0,
                dock_pad_y: 12.0,
            },
            Density::Compact => Self {
                pad_x: 18.0,
                hero_top: 14.0,
                row_h: 46.0,
                proc_row_h: 34.0,
                dock_pad_x: 14.0,
                dock_pad_y: 10.0,
            },
        }
    }
}

pub fn palette(prefs: &UiPrefs) -> Palette {
    let preset = prefs.preset();
    let (ground, ink, default_accent, on_accent, ok, heat, danger, surface_tint) = match preset {
        StylePreset::Dusk => (
            Color::rgb(0x130d24),
            Color::rgb(0xf4eeff),
            Color::rgb(0xd6b8ff),
            Color::rgb(0x170b2b),
            Color::rgb(0x8ce4c4),
            Color::rgb(0xffb480),
            Color::rgb(0xff7894),
            Color::rgb(0xe2ccff),
        ),
        StylePreset::Tide => (
            Color::rgb(0x080d1c),
            Color::rgb(0xecf1ff),
            Color::rgb(0xb0c4ff),
            Color::rgb(0x080d20),
            Color::rgb(0x84e2c0),
            Color::rgb(0xffb078),
            Color::rgb(0xff7682),
            Color::rgb(0xc4d4ff),
        ),
        StylePreset::Obsidian => (
            Color::rgb(0x09090c),
            Color::rgb(0xf3f1ec),
            Color::rgb(0xeee8dc),
            Color::rgb(0x0d0d10),
            Color::rgb(0x98dfb8),
            Color::rgb(0xffa46e),
            Color::rgb(0xff7474),
            Color::rgb(0xffffff),
        ),
        StylePreset::Daylight => (
            Color::rgb(0xf4f7fc),
            Color::rgb(0x0e1426),
            Color::rgb(0x3456d6),
            Color::WHITE,
            Color::rgb(0x0f8a66),
            Color::rgb(0xc75d18),
            Color::rgb(0xcc2c40),
            Color::WHITE,
        ),
    };

    let is_light = preset.is_light();
    let material = prefs.effective_material();
    let accent = if let Some(idx) = prefs.accent_index.filter(|&i| i < ACCENT_SWATCHES.len()) {
        let (dark_hex, light_hex, _) = ACCENT_SWATCHES[idx];
        Color::rgb(if is_light { light_hex } else { dark_hex })
    } else {
        default_accent
    };

    // High-readability inner surfaces over the live GPU-blurred backdrop (Lull's "never glass on glass" rule).
    let (card_a, dock_a, title_a) = if is_light {
        match material {
            crate::model::GlassMaterial::Clear => (182, 198, 126),
            crate::model::GlassMaterial::Smoked => (208, 224, 152),
            crate::model::GlassMaterial::Frosted => (214, 230, 158),
            crate::model::GlassMaterial::Solid => (248, 252, 240),
        }
    } else {
        match material {
            crate::model::GlassMaterial::Clear => (156, 178, 112),
            crate::model::GlassMaterial::Smoked => (184, 204, 138),
            crate::model::GlassMaterial::Frosted => (190, 212, 144),
            crate::model::GlassMaterial::Solid => (232, 242, 224),
        }
    };

    if is_light {
        Palette {
            preset,
            is_light: true,
            ground,
            ink,
            ink_dim: ink.with_alpha(0.72),
            ink_faint: ink.with_alpha(0.56),
            ink_selected_dim: ink.with_alpha(0.78),
            accent,
            on_accent,
            accent_soft: accent.with_alpha(0.11),
            accent_border: accent.with_alpha(0.32),
            card_bg: Color::rgba(255, 255, 255, card_a),
            card_border: ink.with_alpha(0.10),
            dock_bg: Color::rgba(255, 255, 255, dock_a),
            dock_border: ink.with_alpha(0.11),
            titlebar_bg: Color::rgba(255, 255, 255, title_a),
            titlebar_border: ink.with_alpha(0.08),
            sheet_bg: Color::rgba(250, 252, 255, 240),
            sheet_border: ink.with_alpha(0.13),
            window_border: ink.with_alpha(0.18),
            control_bg: Color::rgba(255, 255, 255, 168),
            control_hover: Color::rgba(255, 255, 255, 224),
            control_active: Color::WHITE,
            row_hover: ink.with_alpha(0.04),
            row_selected: accent.with_alpha(0.10),
            hairline: ink.with_alpha(0.08),
            ok,
            ok_soft: ok.with_alpha(0.13),
            heat,
            heat_soft: heat.with_alpha(0.13),
            danger,
            danger_soft: danger.with_alpha(0.12),
            shadow: Color::rgba(20, 28, 60, 34),
            drop_bg: Color::rgba(244, 247, 255, 224),
        }
    } else {
        Palette {
            preset,
            is_light: false,
            ground,
            ink,
            ink_dim: ink.with_alpha(0.76),
            ink_faint: ink.with_alpha(0.58),
            ink_selected_dim: ink.with_alpha(0.84),
            accent,
            on_accent,
            accent_soft: accent.with_alpha(0.14),
            accent_border: accent.with_alpha(0.38),
            card_bg: ground.lerp(surface_tint, 0.06).with_alpha(card_a as f32 / 255.0),
            card_border: ink.with_alpha(0.11),
            dock_bg: ground.lerp(surface_tint, 0.05).with_alpha(dock_a as f32 / 255.0),
            dock_border: ink.with_alpha(0.12),
            titlebar_bg: ground.with_alpha(title_a as f32 / 255.0),
            titlebar_border: ink.with_alpha(0.08),
            sheet_bg: ground.lerp(surface_tint, 0.05).with_alpha(0.92),
            sheet_border: ink.with_alpha(0.14),
            window_border: ink.with_alpha(0.16),
            control_bg: surface_tint.with_alpha(0.07),
            control_hover: surface_tint.with_alpha(0.13),
            control_active: surface_tint.with_alpha(0.17),
            row_hover: surface_tint.with_alpha(0.06),
            row_selected: accent.with_alpha(0.13),
            hairline: ink.with_alpha(0.08),
            ok,
            ok_soft: ok.with_alpha(0.15),
            heat,
            heat_soft: heat.with_alpha(0.15),
            danger,
            danger_soft: danger.with_alpha(0.15),
            shadow: Color::rgba(0, 0, 0, 128),
            drop_bg: ground.with_alpha(0.86),
        }
    }
}

pub fn theme(prefs: &UiPrefs) -> Theme {
    let p = palette(prefs);
    let base = if p.is_light {
        Theme::light()
    } else {
        Theme::dark()
    };
    Theme {
        bg: p.ground,
        panel: p.card_bg,
        raised: p.control_bg,
        hover: p.control_hover,
        selected: p.row_selected,
        line: p.card_border,
        line_strong: p.accent_border,
        text: p.ink,
        text_dim: p.ink_dim,
        text_faint: p.ink_faint,
        accent: p.accent,
        on_accent: p.on_accent,
        red: p.danger,
        amber: p.heat,
        green: p.ok,
        blue: p.accent,
        radius: 8.0,
        gap: 8.0,
        ..base
    }
}
