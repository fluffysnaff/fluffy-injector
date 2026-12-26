use taut::Icon;

/// Crisp vector brand emblem matching Fluffy's orchid-violet & cyan identity.
pub const BRAND_EMBLEM_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#3b188a"/>
      <stop offset="55%" stop-color="#1e0d47"/>
      <stop offset="100%" stop-color="#0d061f"/>
    </linearGradient>
    <linearGradient id="orb" x1="0.2" y1="0.1" x2="0.85" y2="0.9">
      <stop offset="0%" stop-color="#ff8dd4"/>
      <stop offset="52%" stop-color="#c054f5"/>
      <stop offset="100%" stop-color="#6b21e8"/>
    </linearGradient>
    <linearGradient id="tip" x1="0" y1="1" x2="1" y2="0">
      <stop offset="0%" stop-color="#38bdf8"/>
      <stop offset="100%" stop-color="#b8fff9"/>
    </linearGradient>
  </defs>
  <rect x="1.5" y="1.5" width="29" height="29" rx="8" fill="url(#bg)" stroke="#c084fc" stroke-opacity="0.45" stroke-width="1.2"/>
  <circle cx="13.5" cy="18.5" r="7.5" fill="url(#orb)"/>
  <path d="M16.5 15.5 L24.5 7.5" stroke="url(#tip)" stroke-width="2.4" stroke-linecap="round"/>
  <path d="M20.5 7.5 L24.5 7.5 L24.5 11.5" fill="none" stroke="url(#tip)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
  <circle cx="11.4" cy="16.2" r="1.9" fill="#ffffff" fill-opacity="0.55"/>
</svg>"##;

// Unified 16x16 geometric icon family (1.5px stroke, rounded caps/joins).
pub const STAR_SOLID: Icon =
    Icon::solid("M8 1.6l1.95 4.02 4.42.62-3.2 3.1.76 4.4L8 11.65 4.07 13.74l.76-4.4-3.2-3.1 4.42-.62z");
pub const STAR_OUTLINE: Icon =
    Icon::line("M8 2.2l1.75 3.6 3.95.56-2.86 2.78.68 3.94L8 11.22l-3.52 1.86.68-3.94-2.86-2.78 3.95-.56z");
pub const PROCESS_WINDOW: Icon =
    Icon::line("M2.5 3.5h11a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1zM2.5 6.5h11");
pub const MODULE_CUBE: Icon =
    Icon::line("M8 2L13.2 5v6L8 14 2.8 11V5L8 2zM8 8v6M8 8l5.2-3M8 8L2.8 5");
pub const PLUS: Icon = Icon::line("M8 3.2v9.6M3.2 8h9.6");
pub const PLAY: Icon = Icon::solid("M5 3.2L13 8 5 12.8z");
pub const FOLDER: Icon =
    Icon::line("M2.2 4.2h4.2l1.4 1.6h6v6.8a1 1 0 0 1-1 1H3.2a1 1 0 0 1-1-1V4.2z");
pub const TRASH: Icon =
    Icon::line("M3.2 4.6h9.6M6 4.6V3.2h4v1.4M4.6 4.6l.6 8.2h5.6l.6-8.2");
pub const CHECK: Icon = Icon::line("M3.5 8.4l3 3 6-6.4");
pub const ALERT: Icon =
    Icon::line("M8 2.4L13.8 13H2.2L8 2.4zM8 6.4v3.2M8 11.3v.3");
pub const UPLOAD: Icon =
    Icon::line("M8 11V3.5M4.8 6.5L8 3.3l3.2 3.2M2.8 11.2v1.6a1 1 0 0 0 1 1h8.4a1 1 0 0 0 1-1v-1.6");
pub const CLOSE_SM: Icon = Icon::line("M4.5 4.5l7 7M11.5 4.5l-7 7");
pub const RESET: Icon =
    Icon::line("M3.2 7.5A4.8 4.8 0 1 1 4.6 11.2M3.2 4.2v3.3h3.3");
pub const APPEARANCE: Icon =
    Icon::line("M2.5 5h11M2.5 11h11M6 3.2v3.6M10 9.2v3.6");
