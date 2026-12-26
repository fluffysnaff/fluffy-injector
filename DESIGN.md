---
name: Fluffy Studio UI
version: 2.0.0
toolkit: taut 1.0.0
colors:
  dusk:
    ground: "#130D24"
    ink: "#F4EEFF"
    accent: "#D6B8FF"
    on_accent: "#170B2B"
    ok: "#8CE4C4"
    heat: "#FFB480"
    danger: "#FF7894"
  tide:
    ground: "#080D1C"
    ink: "#ECF1FF"
    accent: "#B0C4FF"
    on_accent: "#080D20"
    ok: "#84E2C0"
    heat: "#FFB078"
    danger: "#FF7682"
  obsidian:
    ground: "#09090C"
    ink: "#F3F1EC"
    accent: "#EEE8DC"
    on_accent: "#0D0D10"
    ok: "#98DFB8"
    heat: "#FFA46E"
    danger: "#FF7474"
  daylight:
    ground: "#F4F7FC"
    ink: "#0E1426"
    accent: "#3456D6"
    on_accent: "#FFFFFF"
    ok: "#0F8A66"
    heat: "#C75D18"
    danger: "#CC2C40"
typography:
  ui: "Figtree (variable WOFF2: 480 Regular, 580 Medium, 660 SemiBold)"
  mono: "JetBrains Mono (variable WOFF2: 500)"
  rendering: "Quarter-pixel subpixel glyph placement + Chromium gamma 2.2 SkMaskGamma"
rounded:
  sheet: 14px
  card: 12px
  cta: 10px
  row: 8px
  control: 7px
spacing:
  unit: 4px
  pad_x: 24px
  titlebar_h: 48px
motion:
  hover_settle: "Spring::SNAPPY (stiffness 320, damping 28)"
  selection_settle: "Spring::SMOOTH (stiffness 180, damping 27)"
---

## Overview

Fluffy Studio is a calm, single-window Apple-instrument hot-reload workbench built in pure Rust with `taut 1.0.0` (`crates/fluffy-ui/`), informed by Lull's typography, atmospheric glass materials, and low-cognitive-load workspace flow.

## Typography

Bundled open-source variable WOFF2 fonts (`crates/fluffy-ui/assets/fonts/`, SIL OFL 1.1) rendered through `crates/fluffy-ui/src/text.rs`:
- **Figtree** (480 / 580 / 660 weights) for display target names, UI headings, and controls.
- **JetBrains Mono** (500) for tabular PIDs, file paths, and shortcut hints.
- Quarter-pixel subpixel positioning (`STEPS = 4.0`) + gamma 2.2 contrast compensation (`SkMaskGamma`) for sharp rendering across 100% and 125% DPI in both dark and light themes.

## Materials & Themes

Full-window cached procedural atmospheric glass backdrop (`crates/fluffy-ui/src/backdrop.rs`) behind translucent cards (`1px` whisper hairlines at `8-11%` alpha, concentric `12px` card / `4px` inset / `8px` row radii).
- **4 curated themes:** `Dusk` (Recommended — twilight plum with luminous Orchid Mist accent), `Tide` (deep slate-navy with Periwinkle accent), `Obsidian` (low-chroma studio charcoal with warm Alabaster accent), `Daylight` (airy frosted alabaster with Cobalt-Iris accent).
- **7 live studio accent swatches** + Atmosphere intensity slider + Comfortable/Compact density + one-click `Reset to recommended`.

## Layout & UX

- **48px Frameless Title Bar:** Brand emblem + wordmark + live target switcher chip (`Ctrl+K`), centered 3-tab segmented nav (`Inject` | `Processes` | `Appearance`, `Ctrl+1..3`), and native-behavior Windows 11 caption controls (`.intercept_close(true)` wired to host save-before-close protection).
- **`Inject` (Home):** Display target hero + live attachment status + 1-click pinned target quick-switch pills, fixed-width luminous primary CTA (`Ctrl+Enter`) with zero loading layout shift, full-width frosted Staged DLLs card (drag-and-drop anywhere on the window), in-flow non-overlapping notice rail, and one-click Method pills + contextual Apple option switches in the bottom instrument dock.
- **`Processes`:** Full-width breathable process browser with instant search (`Ctrl+F`), All/Pinned filter, Blocked manager, live `"Attached"` pill, and 1-click attach returning cleanly to `Inject`.
- **`Appearance`:** Floating right-hand frosted Studio sheet overlaid directly on the live workspace.

## Signature

1. **Bundled Figtree + JetBrains Mono subpixel gamma-corrected typography** in zero-dependency `taut 1.0`.
2. **Hero Target + Pinned Quick-Switch + One-Click Method Instrument Dock** replacing the cramped 2015 split-screen form.
3. **Live Appearance Studio Sheet** with 4 miniature theme previews, 7 accent swatches, Atmosphere slider, and `Reset to recommended`.

## Owner's choices

- Clean architectural split isolating pure UI crate `crates/fluffy-ui` from host/core code (2026-12-26).
- Bundled modern typography (`Figtree` + `JetBrains Mono`) and calm, breathable Lull-grade atmospheric UX over cramped utility split panes (2026-12-26).
