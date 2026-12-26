//! Procedural cached studio surface backdrop for `fluffy-ui`.
//!
//! Renders an opaque, silky atmospheric studio field (`Ambient` / `Quiet` / `Solid`) so the
//! window keeps full Direct3D 11/12 GPU acceleration, native Windows 11 rounded corners and
//! drop shadow, and GPU-accelerated `backdrop_blur` on floating overlays with zero fake
//! unblurred wallpaper bleed-through.

use crate::model::{StylePreset, SurfaceStyle};
use crate::theme::Palette;
use taut::{Color, Picture, Ui};

#[derive(Clone, Copy, PartialEq, Eq)]
struct CacheKey {
    preset: StylePreset,
    surface: SurfaceStyle,
    accent_rgb: u32,
}

#[derive(Default)]
pub struct BackdropCache {
    key: Option<CacheKey>,
    picture: Option<Picture>,
}

impl BackdropCache {
    pub fn ensure(&mut self, ui: &mut Ui, p: Palette, surface: SurfaceStyle) -> Picture {
        let key = CacheKey {
            preset: p.preset,
            surface,
            accent_rgb: p.accent.0 & 0x00ff_ffff,
        };
        if self.key == Some(key) {
            if let Some(pic) = self.picture {
                return pic;
            }
        }

        const W: usize = 128;
        const H: usize = 84;
        let pixels = render_field(W, H, p, surface);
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

fn render_field(w: usize, h: usize, p: Palette, surface: SurfaceStyle) -> Vec<u32> {
    let base_r = ((p.ground.0 >> 16) & 255) as f32;
    let base_g = ((p.ground.0 >> 8) & 255) as f32;
    let base_b = (p.ground.0 & 255) as f32;

    if surface == SurfaceStyle::Solid {
        let solid = 0xff00_0000 | (p.ground.0 & 0x00ff_ffff);
        return vec![solid; w * h];
    }

    let f = match surface {
        SurfaceStyle::Ambient => 1.0,
        SurfaceStyle::Quiet => 0.42,
        SurfaceStyle::Solid => 0.0,
    };
    let sheen_amp = match surface {
        SurfaceStyle::Ambient => if p.is_light { 16.0 } else { 11.0 },
        SurfaceStyle::Quiet => if p.is_light { 8.0 } else { 5.0 },
        SurfaceStyle::Solid => 0.0,
    };

    let orbs: [Orb; 4] = match p.preset {
        StylePreset::Dusk => [
            Orb {
                cx: 0.14,
                cy: 0.12,
                rx: 0.56,
                ry: 0.52,
                color: p.accent,
                strength: 0.22 * f,
            },
            Orb {
                cx: 0.86,
                cy: 0.22,
                rx: 0.52,
                ry: 0.54,
                color: Color::rgb(0x6c63ff),
                strength: 0.19 * f,
            },
            Orb {
                cx: 0.62,
                cy: 0.90,
                rx: 0.58,
                ry: 0.52,
                color: Color::rgb(0x38bdf8),
                strength: 0.13 * f,
            },
            Orb {
                cx: 0.16,
                cy: 0.88,
                rx: 0.46,
                ry: 0.44,
                color: Color::rgb(0xc026d3),
                strength: 0.11 * f,
            },
        ],
        StylePreset::Tide => [
            Orb {
                cx: 0.18,
                cy: 0.16,
                rx: 0.56,
                ry: 0.50,
                color: Color::rgb(0x3b82f6),
                strength: 0.25 * f,
            },
            Orb {
                cx: 0.80,
                cy: 0.32,
                rx: 0.54,
                ry: 0.54,
                color: p.accent,
                strength: 0.19 * f,
            },
            Orb {
                cx: 0.46,
                cy: 0.90,
                rx: 0.62,
                ry: 0.50,
                color: Color::rgb(0x2dd4bf),
                strength: 0.15 * f,
            },
            Orb {
                cx: 0.88,
                cy: 0.86,
                rx: 0.46,
                ry: 0.44,
                color: Color::rgb(0x6366f1),
                strength: 0.13 * f,
            },
        ],
        StylePreset::Obsidian => [
            Orb {
                cx: 0.26,
                cy: 0.08,
                rx: 0.62,
                ry: 0.48,
                color: Color::rgb(0xd4d0c8),
                strength: 0.08 * f,
            },
            Orb {
                cx: 0.78,
                cy: 0.24,
                rx: 0.50,
                ry: 0.48,
                color: p.accent,
                strength: 0.06 * f,
            },
            Orb {
                cx: 0.52,
                cy: 0.90,
                rx: 0.60,
                ry: 0.44,
                color: Color::rgb(0x7c8496),
                strength: 0.06 * f,
            },
            Orb {
                cx: 0.12,
                cy: 0.78,
                rx: 0.45,
                ry: 0.45,
                color: Color::rgb(0x4a4d57),
                strength: 0.05 * f,
            },
        ],
        StylePreset::Daylight => [
            Orb {
                cx: 0.18,
                cy: 0.12,
                rx: 0.58,
                ry: 0.54,
                color: Color::rgb(0xdbeafe),
                strength: 0.58 * f,
            },
            Orb {
                cx: 0.82,
                cy: 0.22,
                rx: 0.52,
                ry: 0.52,
                color: Color::rgb(0xe9d5ff),
                strength: 0.44 * f,
            },
            Orb {
                cx: 0.58,
                cy: 0.88,
                rx: 0.62,
                ry: 0.52,
                color: Color::rgb(0xcffafe),
                strength: 0.38 * f,
            },
            Orb {
                cx: 0.12,
                cy: 0.82,
                rx: 0.48,
                ry: 0.48,
                color: Color::rgb(0xffffff),
                strength: 0.48 * f,
            },
        ],
    };

    let mut out = Vec::with_capacity(w * h);
    for py in 0..h {
        let ny = (py as f32 + 0.5) / h as f32;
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
                    let t = (1.0 - d2).powi(2) * orb.strength.min(0.8);
                    let or = ((orb.color.0 >> 16) & 255) as f32;
                    let og = ((orb.color.0 >> 8) & 255) as f32;
                    let ob = (orb.color.0 & 255) as f32;
                    r = r * (1.0 - t) + or * t;
                    g = g * (1.0 - t) + og * t;
                    b = b * (1.0 - t) + ob * t;
                }
            }

            let ri = r.clamp(0.0, 255.0) as u32;
            let gi = g.clamp(0.0, 255.0) as u32;
            let bi = b.clamp(0.0, 255.0) as u32;
            out.push(0xff00_0000 | (ri << 16) | (gi << 8) | bi);
        }
    }
    out
}
