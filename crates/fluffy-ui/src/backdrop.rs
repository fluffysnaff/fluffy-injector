//! Procedural cached frosted atmospheric glass backdrop for `fluffy-ui`.
//!
//! Renders a silky multi-orb organic studio mesh + optional frosted-glass micro-grain
//! (`Clear` / `Smoked` / `Frosted` / `Solid`) with exact per-pixel alpha support when
//! hosted inside a real transparent desktop window (`live_backdrop = true`).

use crate::model::{GlassMaterial, StylePreset};
use crate::theme::Palette;
use taut::{Color, Picture, Ui};

#[derive(Clone, Copy, PartialEq, Eq)]
struct CacheKey {
    preset: StylePreset,
    material: GlassMaterial,
    accent_rgb: u32,
    opacity_bucket: u8,
    frost_bucket: u8,
    live_backdrop: bool,
}

pub struct BackdropCache {
    key: Option<CacheKey>,
    picture: Option<Picture>,
}

impl Default for BackdropCache {
    fn default() -> Self {
        Self {
            key: None,
            picture: None,
        }
    }
}

impl BackdropCache {
    pub fn ensure(
        &mut self,
        ui: &mut Ui,
        p: Palette,
        material: GlassMaterial,
        opacity: f32,
        frost: f32,
        live_backdrop: bool,
    ) -> Picture {
        let opacity_bucket = (opacity.clamp(0.42, 1.0) * 100.0).round() as u8;
        let frost_bucket = (frost.clamp(0.0, 24.0) * 2.0).round() as u8;
        let key = CacheKey {
            preset: p.preset,
            material,
            accent_rgb: p.accent.0 & 0x00ff_ffff,
            opacity_bucket,
            frost_bucket,
            live_backdrop,
        };
        if self.key == Some(key) {
            if let Some(pic) = self.picture {
                return pic;
            }
        }

        // 160x104 preserves both silky atmospheric orbs and subtle frosted micro-grain.
        const W: usize = 160;
        const H: usize = 104;
        let pixels = render_field(W, H, p, material, opacity, frost / 24.0, live_backdrop);
        let pic = if let Some(existing) = self.picture {
            ui.set_picture(existing, W, pixels);
            existing
        } else {
            let created = ui.add_picture(W, pixels);
            self.picture = Some(created);
            created
        };
        self.key = Some(key);
        pic
    }
}

struct Orb {
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    color: Color,
    strength: f32,
}

fn render_field(
    w: usize,
    h: usize,
    p: Palette,
    material: GlassMaterial,
    opacity: f32,
    frost_norm: f32,
    live_backdrop: bool,
) -> Vec<u32> {
    let effective_alpha = if material == GlassMaterial::Solid {
        1.0
    } else {
        opacity.clamp(0.42, 1.0)
    };
    let out_alpha = if live_backdrop {
        (effective_alpha * 255.0).round().clamp(0.0, 255.0) as u32
    } else {
        255
    };

    // In Solid mode, keep a calm, crisp studio surface with no translucent orb wash.
    let orb_scale = match material {
        GlassMaterial::Solid => 0.14,
        GlassMaterial::Clear => 0.55 + 0.45 * frost_norm.clamp(0.0, 1.0),
        GlassMaterial::Smoked => 0.42 + 0.40 * frost_norm.clamp(0.0, 1.0),
        GlassMaterial::Frosted => 0.50 + 0.55 * frost_norm.clamp(0.0, 1.0),
    };
    // Preview / non-live mode simulates real glass opacity by scaling atmospheric depth behind the veil.
    let veil = if live_backdrop {
        1.0
    } else {
        match material {
            GlassMaterial::Solid => 1.0,
            _ => (1.55 - effective_alpha * 0.72).clamp(0.65, 1.35),
        }
    };
    let f = orb_scale * veil;

    let orbs: [Orb; 4] = match p.preset {
        StylePreset::Dusk => [
            Orb {
                cx: 0.16,
                cy: 0.14,
                rx: 0.55,
                ry: 0.52,
                color: p.accent,
                strength: 0.28 * f,
            },
            Orb {
                cx: 0.84,
                cy: 0.26,
                rx: 0.52,
                ry: 0.54,
                color: Color::rgb(0x6c63ff),
                strength: 0.24 * f,
            },
            Orb {
                cx: 0.62,
                cy: 0.88,
                rx: 0.58,
                ry: 0.52,
                color: Color::rgb(0x38bdf8),
                strength: 0.18 * f,
            },
            Orb {
                cx: 0.18,
                cy: 0.86,
                rx: 0.45,
                ry: 0.45,
                color: Color::rgb(0xd946ef),
                strength: 0.16 * f,
            },
        ],
        StylePreset::Tide => [
            Orb {
                cx: 0.20,
                cy: 0.18,
                rx: 0.56,
                ry: 0.50,
                color: Color::rgb(0x3b82f6),
                strength: 0.30 * f,
            },
            Orb {
                cx: 0.78,
                cy: 0.34,
                rx: 0.54,
                ry: 0.54,
                color: p.accent,
                strength: 0.24 * f,
            },
            Orb {
                cx: 0.45,
                cy: 0.88,
                rx: 0.62,
                ry: 0.50,
                color: Color::rgb(0x2dd4bf),
                strength: 0.20 * f,
            },
            Orb {
                cx: 0.88,
                cy: 0.86,
                rx: 0.46,
                ry: 0.44,
                color: Color::rgb(0x6366f1),
                strength: 0.18 * f,
            },
        ],
        StylePreset::Obsidian => [
            Orb {
                cx: 0.28,
                cy: 0.08,
                rx: 0.62,
                ry: 0.48,
                color: Color::rgb(0xd4d0c8),
                strength: 0.11 * f,
            },
            Orb {
                cx: 0.78,
                cy: 0.24,
                rx: 0.50,
                ry: 0.48,
                color: p.accent,
                strength: 0.08 * f,
            },
            Orb {
                cx: 0.52,
                cy: 0.90,
                rx: 0.60,
                ry: 0.44,
                color: Color::rgb(0x7c8496),
                strength: 0.09 * f,
            },
            Orb {
                cx: 0.12,
                cy: 0.78,
                rx: 0.45,
                ry: 0.45,
                color: Color::rgb(0x4a4d57),
                strength: 0.07 * f,
            },
        ],
        StylePreset::Daylight => [
            Orb {
                cx: 0.18,
                cy: 0.12,
                rx: 0.58,
                ry: 0.54,
                color: Color::rgb(0xdbeafe),
                strength: 0.66 * f,
            },
            Orb {
                cx: 0.82,
                cy: 0.22,
                rx: 0.52,
                ry: 0.52,
                color: Color::rgb(0xe9d5ff),
                strength: 0.52 * f,
            },
            Orb {
                cx: 0.58,
                cy: 0.88,
                rx: 0.62,
                ry: 0.52,
                color: Color::rgb(0xcffafe),
                strength: 0.48 * f,
            },
            Orb {
                cx: 0.12,
                cy: 0.82,
                rx: 0.48,
                ry: 0.48,
                color: Color::rgb(0xffffff),
                strength: 0.54 * f,
            },
        ],
    };

    let base_r = ((p.ground.0 >> 16) & 255) as f32;
    let base_g = ((p.ground.0 >> 8) & 255) as f32;
    let base_b = (p.ground.0 & 255) as f32;

    // Fine satin frosted-glass micro-grain (inspired by Lull's frost.png) when Frosted is selected.
    let grain_amp = if material == GlassMaterial::Frosted {
        (0.35 + 0.65 * frost_norm.clamp(0.0, 1.0)) * if p.is_light { 5.5 } else { 7.0 }
    } else {
        0.0
    };
    let sheen_amp = match material {
        GlassMaterial::Clear => if p.is_light { 24.0 } else { 18.0 },
        GlassMaterial::Frosted => if p.is_light { 20.0 } else { 14.0 },
        GlassMaterial::Smoked => if p.is_light { 14.0 } else { 10.0 },
        GlassMaterial::Solid => if p.is_light { 8.0 } else { 5.0 },
    };

    let mut out = Vec::with_capacity(w * h);
    for py in 0..h {
        let ny = (py as f32 + 0.5) / h as f32;
        // Studio overhead sheen (light enters from top edge, like Lull's win-sheen).
        let top_sheen = (1.0 - (ny * 2.2).min(1.0)).powi(2) * sheen_amp;
        for px in 0..w {
            let nx = (px as f32 + 0.5) / w as f32;
            let mut r = base_r + top_sheen;
            let mut g = base_g + top_sheen;
            let mut b = base_b + top_sheen;

            for orb in &orbs {
                let dx = (nx - orb.cx) / orb.rx;
                let dy = (ny - orb.cy) / orb.ry;
                let d2 = dx * dx + dy * dy;
                if d2 < 1.0 {
                    let t = (1.0 - d2).powi(2) * orb.strength.min(0.85);
                    let or = ((orb.color.0 >> 16) & 255) as f32;
                    let og = ((orb.color.0 >> 8) & 255) as f32;
                    let ob = (orb.color.0 & 255) as f32;
                    r = r * (1.0 - t) + or * t;
                    g = g * (1.0 - t) + og * t;
                    b = b * (1.0 - t) + ob * t;
                }
            }

            if grain_amp > 0.0 {
                // Deterministic high-frequency blue-ish hash grain for tactile frosted glass.
                let mut hval = (px as u32).wrapping_mul(374_761_393)
                    ^ (py as u32).wrapping_mul(668_265_263);
                hval = (hval ^ (hval >> 13)).wrapping_mul(1_274_126_177);
                let n = ((hval >> 24) as f32 / 255.0) - 0.5;
                let delta = n * grain_amp;
                r += delta;
                g += delta;
                b += delta;
            }

            let ri = r.clamp(0.0, 255.0) as u32;
            let gi = g.clamp(0.0, 255.0) as u32;
            let bi = b.clamp(0.0, 255.0) as u32;
            out.push((out_alpha << 24) | (ri << 16) | (gi << 8) | bi);
        }
    }
    out
}
