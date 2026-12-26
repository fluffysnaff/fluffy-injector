//! Cached studio glass veil & frost micro-grain backdrop for `fluffy-ui`.
//!
//! When `live_backdrop == true` (Windows 11 WinRT `HostBackdropBrush` DirectComposition host),
//! outputs a clean premultiplied-alpha tinted glass veil + subtle overhead sheen + tactile frost
//! grain (on `Frosted`) so the real GPU-blurred desktop shows vividly through the window.
//! When `live_backdrop == false` (headless snapshots / fallback), composites an opaque studio mesh.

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

#[derive(Default)]
pub struct BackdropCache {
    key: Option<CacheKey>,
    picture: Option<Picture>,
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
        let opacity_bucket = (opacity.clamp(0.45, 1.0) * 100.0).round() as u8;
        let frost_bucket = (frost.clamp(0.0, 36.0)).round() as u8;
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

        const W: usize = 160;
        const H: usize = 104;
        let pixels = render_field(W, H, p, material, opacity, frost / 36.0, live_backdrop);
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
    let base_r = ((p.ground.0 >> 16) & 255) as f32;
    let base_g = ((p.ground.0 >> 8) & 255) as f32;
    let base_b = (p.ground.0 & 255) as f32;

    if material == GlassMaterial::Solid {
        let solid = 0xff00_0000 | (p.ground.0 & 0x00ff_ffff);
        return vec![solid; w * h];
    }

    let effective_alpha = opacity.clamp(0.45, 1.0);
    let out_alpha = if live_backdrop {
        (effective_alpha * 255.0).round().clamp(0.0, 255.0) as u32
    } else {
        255
    };

    // Over live WinRT HostBackdropBrush, never paint fake color orbs or stretched low-res
    // noise grain — let the real hardware D2D1GaussianBlur desktop backdrop shine through cleanly.
    if live_backdrop {
        let mut out = Vec::with_capacity(w * h);
        let sheen_amp = match material {
            GlassMaterial::Clear => if p.is_light { 18.0 } else { 14.0 },
            GlassMaterial::Frosted => if p.is_light { 14.0 } else { 11.0 },
            GlassMaterial::Smoked => if p.is_light { 9.0 } else { 7.0 },
            GlassMaterial::Solid => 0.0,
        };
        for py in 0..h {
            let ny = (py as f32 + 0.5) / h as f32;
            let top_sheen = (1.0 - (ny * 2.4).min(1.0)).powi(2) * sheen_amp;
            let ri = (base_r + top_sheen).clamp(0.0, 255.0) as u32;
            let gi = (base_g + top_sheen).clamp(0.0, 255.0) as u32;
            let bi = (base_b + top_sheen).clamp(0.0, 255.0) as u32;
            let px = (out_alpha << 24) | (ri << 16) | (gi << 8) | bi;
            for _ in 0..w {
                out.push(px);
            }
        }
        return out;
    }

    let orb_scale = {
        let veil = (1.45 - effective_alpha * 0.65).clamp(0.65, 1.2);
        match material {
            GlassMaterial::Clear => 1.05 * veil,
            GlassMaterial::Smoked => 0.72 * veil,
            GlassMaterial::Frosted => 0.92 * veil,
            GlassMaterial::Solid => 0.0,
        }
    };

    let orbs: [Orb; 4] = match p.preset {
        StylePreset::Dusk => [
            Orb { cx: 0.14, cy: 0.12, rx: 0.56, ry: 0.52, color: p.accent, strength: 0.24 * orb_scale },
            Orb { cx: 0.86, cy: 0.22, rx: 0.52, ry: 0.54, color: Color::rgb(0x6c63ff), strength: 0.20 * orb_scale },
            Orb { cx: 0.62, cy: 0.90, rx: 0.58, ry: 0.52, color: Color::rgb(0x38bdf8), strength: 0.14 * orb_scale },
            Orb { cx: 0.16, cy: 0.88, rx: 0.46, ry: 0.44, color: Color::rgb(0xc026d3), strength: 0.12 * orb_scale },
        ],
        StylePreset::Tide => [
            Orb { cx: 0.18, cy: 0.16, rx: 0.56, ry: 0.50, color: Color::rgb(0x3b82f6), strength: 0.26 * orb_scale },
            Orb { cx: 0.80, cy: 0.32, rx: 0.54, ry: 0.54, color: p.accent, strength: 0.20 * orb_scale },
            Orb { cx: 0.46, cy: 0.90, rx: 0.62, ry: 0.50, color: Color::rgb(0x2dd4bf), strength: 0.16 * orb_scale },
            Orb { cx: 0.88, cy: 0.86, rx: 0.46, ry: 0.44, color: Color::rgb(0x6366f1), strength: 0.14 * orb_scale },
        ],
        StylePreset::Obsidian => [
            Orb { cx: 0.26, cy: 0.08, rx: 0.62, ry: 0.48, color: Color::rgb(0xd4d0c8), strength: 0.09 * orb_scale },
            Orb { cx: 0.78, cy: 0.24, rx: 0.50, ry: 0.48, color: p.accent, strength: 0.07 * orb_scale },
            Orb { cx: 0.52, cy: 0.90, rx: 0.60, ry: 0.44, color: Color::rgb(0x7c8496), strength: 0.07 * orb_scale },
            Orb { cx: 0.12, cy: 0.78, rx: 0.45, ry: 0.45, color: Color::rgb(0x4a4d57), strength: 0.05 * orb_scale },
        ],
        StylePreset::Daylight => [
            Orb { cx: 0.18, cy: 0.12, rx: 0.58, ry: 0.54, color: Color::rgb(0xdbeafe), strength: 0.56 * orb_scale },
            Orb { cx: 0.82, cy: 0.22, rx: 0.52, ry: 0.52, color: Color::rgb(0xe9d5ff), strength: 0.44 * orb_scale },
            Orb { cx: 0.58, cy: 0.88, rx: 0.62, ry: 0.52, color: Color::rgb(0xcffafe), strength: 0.38 * orb_scale },
            Orb { cx: 0.12, cy: 0.82, rx: 0.48, ry: 0.48, color: Color::rgb(0xffffff), strength: 0.48 * orb_scale },
        ],
    };

    let sheen_amp = match material {
        GlassMaterial::Clear => if p.is_light { 22.0 } else { 18.0 },
        GlassMaterial::Frosted => if p.is_light { 18.0 } else { 14.0 },
        GlassMaterial::Smoked => if p.is_light { 12.0 } else { 9.0 },
        GlassMaterial::Solid => 0.0,
    };
    let grain_amp = if material == GlassMaterial::Frosted {
        (0.35 + 0.65 * frost_norm.clamp(0.0, 1.0)) * if p.is_light { 5.0 } else { 6.5 }
    } else {
        0.0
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

            if grain_amp > 0.0 {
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
