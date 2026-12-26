//! Bundled Figtree + JetBrains Mono text system for taut 1.0.
//!
//! Renders variable WOFF2 outlines with quarter-pixel subpixel placement and Chromium-matched
//! gamma 2.2 contrast compensation (SkMaskGamma) so light ink on dark glass and dark ink on
//! light surfaces both look crisp and well-balanced at 100% and 125% DPI.

use std::collections::HashMap;
use taut::geom::pt;
use taut::text::Metrics;
use taut::{AppFonts, Canvas, Color, Face, Font, FontFile, TextSystem, Ui};

const FIGTREE_WOFF2: &[u8] = include_bytes!("../assets/fonts/Figtree-wght.woff2");
const JETBRAINS_MONO_WOFF2: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-wght.woff2");

/// Chromium's text gamma and contrast on Windows.
const GAMMA: f32 = 2.2;
const CONTRAST: f32 = 1.0;
/// Quarter-pixel subpixel glyph positioning.
const STEPS: f32 = 4.0;

/// Figtree 500 (regular body copy).
pub const fn body(size: f32) -> Font {
    Font::new(size)
}

/// Figtree 600 (medium emphasis — mapped to Face::Italic).
pub const fn medium(size: f32) -> Font {
    Font::new(size).italic()
}

/// Figtree 680 (semibold/bold headings & primary labels).
pub const fn strong(size: f32) -> Font {
    Font::new(size).bold()
}

/// JetBrains Mono 500 (tabular PIDs, file paths, keyboard hints).
pub const fn mono(size: f32) -> Font {
    Font::new(size).mono()
}

/// Installs the bundled studio typography onto `ui`. Falls back gracefully to system text if
/// font loading ever fails.
pub fn install(ui: &mut Ui) {
    if let Some(text) = StudioText::load() {
        ui.set_text_system(Box::new(text));
    }
}

struct StudioText {
    own: AppFonts,
    system: Box<dyn TextSystem>,
    glyphs: HashMap<GlyphKey, Glyph>,
    strengths: HashMap<u8, [u8; 256]>,
    cover: Vec<u8>,
}

type GlyphKey = (u8, char, u32, u8);

struct Glyph {
    left: i32,
    top: i32,
    width: usize,
    cover: Vec<u8>,
}

fn luminance(color: Color) -> u8 {
    let part = |shift: u32| (((color.0 >> shift) & 255) as f32 / 255.0).powf(GAMMA);
    let light = (0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)).powf(1.0 / GAMMA);
    (light * 255.0).round() as u8 >> 5
}

fn strength(luminance: u8) -> [u8; 256] {
    let ink = f32::from(luminance << 5 | luminance << 2 | luminance >> 1) / 255.0;
    let ground = 1.0 - ink;
    let (ink_light, ground_light) = (ink.powf(GAMMA), ground.powf(GAMMA));
    std::array::from_fn(|part| {
        let bare = part as f32 / 255.0;
        let part = bare + (1.0 - bare) * CONTRAST * ground_light * bare;
        let mixed = (ink_light * part + ground_light * (1.0 - part)).powf(1.0 / GAMMA);
        (((mixed - ground) / (ink - ground)).clamp(0.0, 1.0) * 255.0).round() as u8
    })
}

struct Lacking;

impl TextSystem for Lacking {
    fn metrics(&mut self, _: Font, _: f32) -> Metrics {
        Metrics::default()
    }
    fn measure(&mut self, _: &str, _: Font, _: f32, _: Option<&mut Vec<f32>>) -> f32 {
        0.0
    }
    fn draw(&mut self, _: &mut Canvas, _: &str, _: f32, _: f32, _: Font, _: Color) {}
    fn file(&mut self, _: Face, _: char) -> Option<&FontFile> {
        None
    }
}

impl StudioText {
    fn load() -> Option<Self> {
        let figtree = |weight: f32| {
            Some(FontFile::read(FIGTREE_WOFF2.to_vec())?.with_variation(b"wght", weight))
        };
        let mono_font =
            FontFile::read(JETBRAINS_MONO_WOFF2.to_vec())?.with_variation(b"wght", 500.0);
        let own = AppFonts::new(figtree(480.0)?)
            .italic(figtree(580.0)?)
            .bold(figtree(660.0)?)
            .mono(mono_font)
            .fallback(Box::new(Lacking));
        Some(Self {
            own,
            system: taut::platform::system_text(),
            glyphs: HashMap::new(),
            strengths: HashMap::new(),
            cover: Vec::new(),
        })
    }

    fn walk(
        &mut self,
        text: &str,
        font: Font,
        scale: f32,
        mut each: impl FnMut(&mut Self, Piece<'_>, f32) -> f32,
    ) -> f32 {
        let size = font.size * scale;
        let (mut pen, mut before, mut lacking) = (0.0, None, 0..0);
        for (at, letter) in text.char_indices() {
            let Some(file) = self.own.file(font.face, letter) else {
                let start = if lacking.is_empty() {
                    at
                } else {
                    lacking.start
                };
                lacking = start..at + letter.len_utf8();
                before = None;
                continue;
            };
            let kern = before.map_or(0.0, |prev| file.kerning(prev, letter, size));
            let wide = file.advance(letter, size);
            if !lacking.is_empty() {
                let run = std::mem::take(&mut lacking);
                pen += each(self, Piece::System(&text[run]), pen);
            }
            pen += kern;
            each(self, Piece::Letter(letter, wide), pen);
            pen += wide;
            before = Some(letter);
        }
        if !lacking.is_empty() {
            pen += each(self, Piece::System(&text[lacking]), pen);
        }
        pen
    }

    fn glyph(&mut self, face: Face, letter: char, size: f32, step: u8) -> Option<GlyphKey> {
        let key = (face_number(face), letter, size.to_bits(), step);
        if self.glyphs.len() > 4096 {
            self.glyphs.clear();
        }
        if !self.glyphs.contains_key(&key) {
            let file = self.own.file(face, letter)?;
            let path = file.outline(letter, size);
            let baseline = file.metrics(size).ascent;
            let bounds = path.bounds().moved(f32::from(step) / STEPS, -baseline);
            let (left, top) = (bounds.x.floor(), bounds.y.floor());
            let width = (bounds.right().ceil() - left).max(0.0) as usize;
            let height = (bounds.bottom().ceil() - top).max(0.0) as usize;
            let mut pixels = vec![0u32; width * height];
            if !pixels.is_empty() {
                Canvas::new(&mut pixels, width, height, (0, 0), 1.0).fill(
                    &path,
                    pt(f32::from(step) / STEPS - left, -baseline - top),
                    1.0,
                    Color::WHITE,
                );
            }
            let cover = pixels
                .into_iter()
                .map(|pixel| (pixel >> 24) as u8)
                .collect();
            self.glyphs.insert(
                key,
                Glyph {
                    left: left as i32,
                    top: top as i32,
                    width,
                    cover,
                },
            );
        }
        Some(key)
    }
}

enum Piece<'a> {
    Letter(char, f32),
    System(&'a str),
}

fn face_number(face: Face) -> u8 {
    match face {
        Face::Bold => 1,
        Face::Mono => 2,
        Face::Italic => 3,
        _ => 0,
    }
}

impl TextSystem for StudioText {
    fn metrics(&mut self, font: Font, scale: f32) -> Metrics {
        let exact = match self.own.file(font.face, 'x') {
            Some(file) => file.metrics(font.size * scale),
            None => return self.system.metrics(font, scale),
        };
        Metrics {
            ascent: exact.ascent.round() / scale,
            descent: exact.descent.round() / scale,
            ..Metrics::default()
        }
    }

    fn measure(
        &mut self,
        text: &str,
        font: Font,
        scale: f32,
        mut stops: Option<&mut Vec<f32>>,
    ) -> f32 {
        let end = self.walk(text, font, scale, |text, piece, pen| match piece {
            Piece::Letter(_, wide) => {
                if let Some(stops) = stops.as_deref_mut() {
                    stops.push((pen + wide) / scale);
                }
                wide
            }
            Piece::System(run) => {
                let from = stops.as_ref().map_or(0, |stops| stops.len());
                let wide = text.system.measure(run, font, scale, stops.as_deref_mut());
                if let Some(stops) = stops.as_deref_mut() {
                    stops[from..]
                        .iter_mut()
                        .for_each(|stop| *stop += pen / scale);
                }
                wide * scale
            }
        });
        end / scale
    }

    fn draw(&mut self, canvas: &mut Canvas, text: &str, x: f32, y: f32, font: Font, color: Color) {
        let (scale, size) = (canvas.scale(), font.size * canvas.scale());
        let ascent = self.metrics(font, scale).ascent;
        let baseline = (y * scale).round() + (ascent * scale).round();
        let ink = luminance(color);
        let strength = *self.strengths.entry(ink).or_insert_with(|| strength(ink));
        self.walk(text, font, scale, |text, piece, pen| {
            let at = x * scale + pen;
            match piece {
                Piece::Letter(letter, wide) => {
                    let (whole, step) = (at.floor(), ((at - at.floor()) * STEPS) as u8);
                    if let Some(key) = text.glyph(font.face, letter, size, step) {
                        let glyph = &text.glyphs[&key];
                        let (left, top) = (whole as i32 + glyph.left, baseline as i32 + glyph.top);
                        let mut cover = std::mem::take(&mut text.cover);
                        cover.clear();
                        cover.extend(glyph.cover.iter().map(|part| strength[usize::from(*part)]));
                        canvas.cover(left, top, glyph.width, &cover, color);
                        text.cover = cover;
                    }
                    wide
                }
                Piece::System(run) => {
                    let lower = ascent - text.system.metrics(font, scale).ascent;
                    text.system
                        .draw(canvas, run, at / scale, y + lower, font, color);
                    text.system.measure(run, font, scale, None) * scale
                }
            }
        });
    }
}
