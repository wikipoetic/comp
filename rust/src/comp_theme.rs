//! comp themes and skins (Themes/comp/Scripts/37 comp_theme.lua,
//! 07 comp_skin.lua) and the Theme screen (ScreenCompTheme overlay.lua).
//!
//! A theme is one to four accent colours and how they move:
//!   solid     the first colour everywhere
//!   gradient  the colours spread across the screen, still
//!   flow      the gradient slides across the screen
//!   pulse     every accent cycles through the colours together
//! `Ui` paints anything drawn in the accent colour with it (see ui.rs).
//! The Christmas skin swaps the accent for white and adds snow.

use crate::config::GameConfig;
use crate::ui::{alpha, hex, Align, Ui, DIM, SURFACE, SURFACE2, TEXT};
use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Solid,
    Gradient,
    Flow,
    Pulse,
}

pub const MODES: [Mode; 4] = [Mode::Solid, Mode::Gradient, Mode::Flow, Mode::Pulse];

impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Mode::Solid => "solid",
            Mode::Gradient => "gradient",
            Mode::Flow => "flow",
            Mode::Pulse => "pulse",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Mode::Solid => "Solid",
            Mode::Gradient => "Gradient",
            Mode::Flow => "Flowing gradient",
            Mode::Pulse => "Pulse",
        }
    }
    fn parse(s: &str) -> Mode {
        MODES.into_iter().find(|m| m.key() == s).unwrap_or(Mode::Solid)
    }
}

pub struct Preset {
    pub name: &'static str,
    pub colors: &'static [&'static str],
    pub mode: Mode,
    pub speed: f32,
}

pub const PRESETS: &[Preset] = &[
    Preset { name: "Sakura", colors: &["#F4B6C8"], mode: Mode::Solid, speed: 1.0 },
    Preset { name: "Sunset", colors: &["#FF7EB3", "#FF9F6E", "#FFD27E"], mode: Mode::Flow, speed: 1.0 },
    Preset { name: "Aurora", colors: &["#7CF5C5", "#5AA9FF", "#B388FF"], mode: Mode::Flow, speed: 0.8 },
    Preset { name: "Ocean", colors: &["#5AC8FA", "#3A7BFF"], mode: Mode::Gradient, speed: 1.0 },
    Preset { name: "Vapor", colors: &["#FF71CE", "#01CDFE", "#B967FF"], mode: Mode::Flow, speed: 1.4 },
    Preset { name: "Ember", colors: &["#FF5E5E", "#FFB347"], mode: Mode::Pulse, speed: 0.7 },
    Preset { name: "Mint", colors: &["#9BE3C8"], mode: Mode::Solid, speed: 1.0 },
    Preset { name: "Lavender", colors: &["#C9B6F4", "#F4B6E6"], mode: Mode::Gradient, speed: 1.0 },
    Preset { name: "Prism", colors: &["#FF6B6B", "#FFD93D", "#6BCB77", "#4D96FF"], mode: Mode::Flow, speed: 1.2 },
    Preset { name: "Mono", colors: &["#E6E6EA", "#8D8D96"], mode: Mode::Gradient, speed: 1.0 },
];

const DEFAULT_ACCENT: &str = "#F4B6C8";

pub fn parse_hex(s: &str) -> Option<Color> {
    let h = s.trim().trim_start_matches('#');
    let h = h.get(..6)?;
    u32::from_str_radix(h, 16).ok().map(hex)
}

pub fn to_hex(c: Color) -> String {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", b(c.r), b(c.g), b(c.b))
}

/// Every `#RRGGBB` in a `;`-joined list, like comp's gmatch.
fn hexes_in(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i + 7 <= b.len() {
        if b[i] == b'#' && b[i + 1..i + 7].iter().all(|c| c.is_ascii_hexdigit()) {
            out.push(s[i..i + 7].to_uppercase());
            i += 7;
        } else {
            i += 1;
        }
    }
    out
}

// ---------------------------------------------------------------- skins

/// COMP.activeSkinName: the chosen skin, or Christmas from 1 Dec to 6 Jan
/// with "Auto Christmas" on.
pub fn active_skin(cfg: &GameConfig) -> &'static str {
    let chosen = cfg.comp_str("Skin").unwrap_or_default();
    if chosen == "Christmas" {
        return "Christmas";
    }
    if cfg.comp_on("ChristmasInDecember", false) {
        use chrono::Datelike;
        let d = chrono::Local::now();
        if d.month() == 12 || (d.month() == 1 && d.day() <= 6) {
            return "Christmas";
        }
    }
    "Default"
}

/// COMP.skinAccent: the skin's accent (Christmas: white) only stands in for
/// the theme until the player picks a theme of their own.
fn skin_accent(cfg: &GameConfig) -> Option<&'static str> {
    (active_skin(cfg) == "Christmas" && !cfg.comp_on("Theme.Chosen", false)).then_some("#FFFFFF")
}

// ---------------------------------------------------------------- theme

#[derive(Clone, Debug)]
pub struct Theme {
    pub colors: Vec<Color>,
    pub mode: Mode,
    pub speed: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Theme { colors: vec![parse_hex(DEFAULT_ACCENT).unwrap()], mode: Mode::Solid, speed: 1.0 }
    }
}

impl Theme {
    pub fn from_cfg(cfg: &GameConfig) -> Theme {
        if let Some(h) = skin_accent(cfg) {
            return Theme { colors: vec![parse_hex(h).unwrap()], mode: Mode::Solid, speed: 1.0 };
        }
        let colors: Vec<Color> = hexes(cfg).iter().filter_map(|h| parse_hex(h)).collect();
        Theme {
            colors: if colors.is_empty() { vec![parse_hex(DEFAULT_ACCENT).unwrap()] } else { colors },
            mode: Mode::parse(&cfg.comp_str("Theme.Mode").unwrap_or_default()),
            speed: speed(cfg),
        }
    }

    /// The classic accent: the first colour.
    pub fn accent(&self) -> Color {
        self.colors[0]
    }

    /// T.colorAt: the colour at a point of the cycle (0..1 wraps), smooth between stops.
    pub fn color_at(&self, p: f32) -> Color {
        let n = self.colors.len();
        if n == 1 {
            return self.colors[0];
        }
        let p = p - p.floor();
        let f = p * n as f32;
        let i = (f.floor() as usize).min(n - 1);
        let (a, b) = (self.colors[i], self.colors[(i + 1) % n]);
        let mut u = f - i as f32;
        u = u * u * (3.0 - 2.0 * u);
        Color::new(a.r + (b.r - a.r) * u, a.g + (b.g - a.g) * u, a.b + (b.b - a.b) * u, 1.0)
    }

    /// T.colorFor: the colour at screen position `xf` (0..1 of the width) now.
    pub fn color_for(&self, xf: f32, now: f64) -> Color {
        match self.mode {
            Mode::Solid => self.colors[0],
            Mode::Pulse => self.color_at((now * 0.12 * self.speed as f64) as f32),
            Mode::Gradient => self.color_at(xf * 0.9),
            Mode::Flow => self.color_at(xf * 0.9 - (now * 0.08 * self.speed as f64).fract() as f32),
        }
    }
}

/// T.hexes: the player's own theme colours as hex strings (what the theme
/// editor shows and changes, even while a skin's accent stands in).
pub fn hexes(cfg: &GameConfig) -> Vec<String> {
    let accent = cfg.comp_str("AccentColor").filter(|h| parse_hex(h).is_some()).unwrap_or_else(|| DEFAULT_ACCENT.into()).to_uppercase();
    let colors = cfg.comp_str("Theme.Colors").unwrap_or_default();
    let preset = cfg.comp_str("Theme.Preset").unwrap_or_default();
    // first run after comp added themes: keep a custom accent
    if preset == "Sakura" && colors == "#F4B6C8" && accent != "#F4B6C8" {
        return vec![accent[..7.min(accent.len())].to_string()];
    }
    let v = hexes_in(&colors);
    if v.is_empty() {
        vec![accent[..7.min(accent.len())].to_string()]
    } else {
        v
    }
}

fn speed(cfg: &GameConfig) -> f32 {
    cfg.comp_str("Theme.Speed").and_then(|s| s.trim().parse::<f32>().ok()).unwrap_or(1.0)
}

pub fn preset_name(cfg: &GameConfig) -> String {
    let colors = cfg.comp_str("Theme.Colors").unwrap_or_default();
    let preset = cfg.comp_str("Theme.Preset").unwrap_or_default();
    let accent = cfg.comp_str("AccentColor").unwrap_or_default().to_uppercase();
    if preset == "Sakura" && colors == "#F4B6C8" && !accent.is_empty() && !accent.starts_with("#F4B6C8") {
        return String::new();
    }
    preset
}

/// The first colour is also the classic accent (save() in comp_theme.lua).
/// The player chose a theme: it now wins over a skin's accent.
fn saved(cfg: &mut GameConfig) {
    cfg.set_comp("Theme.Chosen", "true");
    cfg.set_comp(crate::look::OWN_COLORS, "false");
    if let Some(first) = hexes(cfg).into_iter().next() {
        cfg.set_comp("AccentColor", first);
    }
}

pub fn apply(cfg: &mut GameConfig, p: &Preset) {
    cfg.set_comp("Theme.Colors", p.colors.join(";"));
    cfg.set_comp("Theme.Mode", p.mode.key());
    cfg.set_comp("Theme.Speed", format!("{}", p.speed));
    cfg.set_comp("Theme.Preset", p.name);
    saved(cfg);
}

pub fn set_colors(cfg: &mut GameConfig, hx: &[String]) {
    cfg.set_comp("Theme.Colors", hx.join(";"));
    cfg.set_comp("Theme.Preset", "");
    saved(cfg);
}

pub fn set_mode(cfg: &mut GameConfig, m: Mode) {
    // keep the colours shown now (a migrated accent becomes explicit)
    let hx = hexes(cfg);
    cfg.set_comp("Theme.Colors", hx.join(";"));
    cfg.set_comp("Theme.Mode", m.key());
    cfg.set_comp("Theme.Preset", "");
    saved(cfg);
}

pub fn set_speed(cfg: &mut GameConfig, s: f32) {
    cfg.set_comp("Theme.Speed", format!("{}", (s.clamp(0.1, 4.0) * 10.0).round() / 10.0));
    saved(cfg);
}

/// COMP.setAccentHex: an accent picked the classic way is a solid theme.
pub fn set_accent(cfg: &mut GameConfig, h: &str) {
    let h = h.to_uppercase();
    cfg.set_comp("AccentColor", h.clone());
    cfg.set_comp(crate::look::OWN_COLORS, "false");
    cfg.set_comp("Theme.Colors", h[..7.min(h.len())].to_string());
    cfg.set_comp("Theme.Mode", "solid");
    cfg.set_comp("Theme.Preset", "");
}

// ---------------------------------------------------------------- snow

struct Flake {
    size: f32,
    speed: f32,
    alpha: f32,
    drift: f32,
    phase: f32,
    wobble: f32,
    base_x: f32,
    y: f32,
    t: f32,
}

/// COMP.snowLayer, in comp's 720p theme units scaled to the window.
pub struct Snow {
    flakes: Vec<Flake>,
    tex: Texture2D,
    seed: u64,
    area: (f32, f32),
}

const SNOWFLAKE: &[u8] = include_bytes!("../../Themes/comp/Graphics/comp snowflake.png");

impl Snow {
    pub fn new() -> Snow {
        let tex = Texture2D::from_file_with_format(SNOWFLAKE, Some(ImageFormat::Png));
        tex.set_filter(FilterMode::Linear);
        Snow { flakes: Vec::new(), tex, seed: (get_time() * 1e6) as u64 ^ 0x9E37_79B9_7F4A_7C15, area: (0.0, 0.0) }
    }

    fn rand(&mut self) -> f32 {
        // xorshift: the look only needs it to be uneven
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 40) as f32 / (1u64 << 24) as f32
    }

    fn reset(&mut self, i: usize, anywhere: bool, sw: f32, sh: f32) {
        let depth = 0.35 + self.rand() * 0.65;
        let size = 2.0 + 5.0 * depth;
        let drift = 6.0 + self.rand() * 22.0;
        let phase = self.rand() * std::f32::consts::TAU;
        let wobble = 0.3 + self.rand() * 0.7;
        let base_x = self.rand() * sw;
        let y = if anywhere { self.rand() * sh } else { -size - self.rand() * 40.0 };
        self.flakes[i] = Flake { size, speed: 18.0 + 46.0 * depth, alpha: 0.18 + 0.6 * depth, drift, phase, wobble, base_x, y, t: 0.0 };
    }

    /// Update and draw. `dim` is 1 in menus, BGBrightness in gameplay.
    pub fn draw(&mut self, dim: f32) {
        // theme units: 720 high
        let k = screen_height() / 720.0;
        let (sw, sh) = (screen_width() / k, 720.0);
        if (sw, sh) != self.area {
            self.area = (sw, sh);
            let n = ((sw * sh / 6500.0).floor() as usize).clamp(40, 180);
            self.flakes = (0..n).map(|_| Flake { size: 0.0, speed: 0.0, alpha: 0.0, drift: 0.0, phase: 0.0, wobble: 0.0, base_x: 0.0, y: 0.0, t: 0.0 }).collect();
            for i in 0..n {
                self.reset(i, true, sw, sh);
            }
        }
        let dt = get_frame_time().min(0.1);
        for i in 0..self.flakes.len() {
            let f = &mut self.flakes[i];
            f.t += dt;
            f.y += f.speed * dt;
            if f.y > sh + f.size {
                self.reset(i, false, sw, sh);
            }
            let f = &self.flakes[i];
            let x = f.base_x + (f.phase + f.t * f.wobble).sin() * f.drift;
            let s = f.size * k;
            draw_texture_ex(&self.tex, x * k - s / 2.0, f.y * k - s / 2.0, Color::new(1.0, 1.0, 1.0, f.alpha * dim), DrawTextureParams { dest_size: Some(vec2(s, s)), ..Default::default() });
        }
    }
}

/// Snow behind menus (or gameplay with SnowInGameplay), when the skin has it.
pub fn snow_on(cfg: &GameConfig, gameplay: bool) -> bool {
    active_skin(cfg) == "Christmas" && (!gameplay || cfg.comp_on("SnowInGameplay", false))
}

// ---------------------------------------------------------------- the screen

#[derive(Clone, Copy, PartialEq)]
enum RowKind {
    Preset,
    Mode,
    Speed,
    Color(usize),
    Add,
    Remove,
}

const ROWS: [(RowKind, &str); 9] = [
    (RowKind::Preset, "Preset"),
    (RowKind::Mode, "Style"),
    (RowKind::Speed, "Speed"),
    (RowKind::Color(0), "Colour 1"),
    (RowKind::Color(1), "Colour 2"),
    (RowKind::Color(2), "Colour 3"),
    (RowKind::Color(3), "Colour 4"),
    (RowKind::Add, "Add a colour"),
    (RowKind::Remove, "Remove the last colour"),
];

pub enum Out {
    Stay,
    Back,
    /// the theme changed: repaint
    Changed,
    Toast(String, bool),
}

#[derive(Default)]
pub struct ThemeView {
    row: usize,
    slot: usize,
    picker: Picker,
}

fn rgb_to_hsv(c: Color) -> (f32, f32, f32) {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    let d = max - min;
    let h = if d <= 0.0 {
        0.0
    } else if max == c.r {
        60.0 * ((c.g - c.b) / d).rem_euclid(6.0)
    } else if max == c.g {
        60.0 * ((c.b - c.r) / d + 2.0)
    } else {
        60.0 * ((c.r - c.g) / d + 4.0)
    };
    (h, if max <= 0.0 { 0.0 } else { d / max }, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color {
    let c = v * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    Color::new(r + m, g + m, b + m, 1.0)
}

impl ThemeView {
    pub fn new() -> Self {
        Self::default()
    }

    fn visible(hx: &[String], k: RowKind) -> bool {
        !matches!(k, RowKind::Color(s) if s >= hx.len())
    }

    fn change(cfg: &mut GameConfig, k: RowKind, dir: i32) -> bool {
        match k {
            RowKind::Preset => {
                let cur = preset_name(cfg);
                let n = PRESETS.len() as i32;
                let i = PRESETS.iter().position(|p| p.name == cur).map(|i| i as i32 + 1).unwrap_or(0) + dir;
                let i = if i < 1 { n } else if i > n { 1 } else { i };
                apply(cfg, &PRESETS[(i - 1) as usize]);
            }
            RowKind::Mode => {
                let cur = Mode::parse(&cfg.comp_str("Theme.Mode").unwrap_or_default());
                let i = MODES.iter().position(|m| *m == cur).unwrap_or(0) as i32;
                set_mode(cfg, MODES[(i + dir).rem_euclid(4) as usize]);
            }
            RowKind::Speed => set_speed(cfg, ((speed(cfg) + dir as f32 * 0.1) * 10.0).round() / 10.0),
            _ => return false,
        }
        true
    }

    fn activate(&mut self, cfg: &mut GameConfig, k: RowKind) -> bool {
        let mut hx = hexes(cfg);
        match k {
            RowKind::Color(s) => {
                if s < hx.len() {
                    self.slot = s;
                    return false;
                }
                hx.push(hx.last().cloned().unwrap_or_else(|| DEFAULT_ACCENT.into()));
                self.slot = hx.len() - 1;
                set_colors(cfg, &hx);
            }
            RowKind::Add => {
                if hx.len() >= 4 {
                    return false;
                }
                hx.push(hx.last().cloned().unwrap_or_else(|| DEFAULT_ACCENT.into()));
                self.slot = hx.len() - 1;
                set_colors(cfg, &hx);
            }
            RowKind::Remove => {
                if hx.len() <= 1 {
                    return false;
                }
                hx.pop();
                self.slot = self.slot.min(hx.len() - 1);
                set_colors(cfg, &hx);
            }
            other => return Self::change(cfg, other, 1),
        }
        true
    }

    fn set_slot(&mut self, cfg: &mut GameConfig, h: String) {
        let mut hx = hexes(cfg);
        if self.slot < hx.len() {
            hx[self.slot] = h;
            set_colors(cfg, &hx);
        }
    }

    pub fn frame(&mut self, ui: &Ui, cfg: &mut GameConfig, top: f32) -> Out {
        let mut out = Out::Stay;
        let skin = skin_accent(cfg).is_some();
        let hx = hexes(cfg);
        self.slot = self.slot.min(hx.len().saturating_sub(1));
        let rows: Vec<(RowKind, &str)> = ROWS.iter().copied().filter(|r| Self::visible(&hx, r.0)).collect();
        self.row = self.row.min(rows.len() - 1);

        // layout (comp's px() units)
        let w = ui.w();
        let pad = 28.0;
        let y0 = top + pad;
        let list_w = w * 0.4;
        let row_h = 56.0;
        let px0 = pad * 2.0 + list_w;
        let pw = w - px0 - pad;
        let boxs = 420f32.min(1080.0 - top - 330.0).max(120.0);
        let (bx, by) = (px0 + 24.0, y0 + 40.0);
        let cur_hex = hx.get(self.slot).cloned().unwrap_or_else(|| "#FFFFFF".into());

        // ---- input
        if !self.picker.typing() {
            while get_char_pressed().is_some() {}
            if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Backspace) {
                return Out::Back;
            }
            if is_key_pressed(KeyCode::Up) {
                self.row = if self.row == 0 { rows.len() - 1 } else { self.row - 1 };
            }
            if is_key_pressed(KeyCode::Down) {
                self.row = (self.row + 1) % rows.len();
            }
            for (key, d) in [(KeyCode::Left, -1), (KeyCode::Right, 1)] {
                if is_key_pressed(key) && Self::change(cfg, rows[self.row].0, d) {
                    out = Out::Changed;
                }
            }
            if (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)) && self.activate(cfg, rows[self.row].0) {
                out = Out::Changed;
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                for (i, r) in rows.iter().enumerate() {
                    if ui.hover(pad, y0 + i as f32 * row_h, list_w, row_h - 6.0) {
                        self.row = i;
                        if self.activate(cfg, r.0) {
                            out = Out::Changed;
                        }
                    }
                }
            }
        }

        // ---- draw
        let hx = hexes(cfg);
        let pname = preset_name(cfg);
        let mode = Mode::parse(&cfg.comp_str("Theme.Mode").unwrap_or_default());
        let hint = if self.picker.typing() { "Type a hex code   Enter OK   Esc cancel" } else { "Up/Down row   Left/Right change   Enter edit   click the box to pick   Esc back" };
        ui.text_ex(hint, w - pad, top - 18.0, 15.0, DIM, Align::Right, None, false);
        for (i, (k, label)) in rows.iter().enumerate() {
            let y = y0 + i as f32 * row_h;
            let sel = i == self.row;
            let rh = row_h - 6.0;
            ui.rect(pad, y, list_w, rh, if sel { alpha(ui.accent, 0.14) } else { SURFACE });
            if sel {
                ui.rect(pad, y, 3.0, rh, ui.accent);
            }
            let value = match k {
                RowKind::Preset => format!("< {} >", PRESETS.iter().find(|p| p.name == pname).map(|p| p.name).unwrap_or("Custom")),
                RowKind::Mode => format!("< {} >", mode.name()),
                RowKind::Speed => format!("< {:.1}x >", speed(cfg)),
                RowKind::Color(s) => hx.get(*s).cloned().unwrap_or_else(|| "-".into()),
                _ => String::new(),
            };
            let vx = pad + list_w * 0.46;
            let mut label = label.to_string();
            let mut lc = if sel { TEXT } else { DIM };
            if let RowKind::Color(s) = k {
                if let Some(c) = hx.get(*s).and_then(|h| parse_hex(h)) {
                    ui.rect(vx, y + 12.0, 26.0, rh - 24.0, c);
                }
                if *s == self.slot {
                    label.push_str("  (editing)");
                    lc = TEXT;
                } else {
                    lc = DIM;
                }
            }
            ui.text(&label, pad + 18.0, y + rh / 2.0, 17.0, lc);
            let vx = if matches!(k, RowKind::Color(_)) { vx + 40.0 } else { vx };
            ui.text(&value, vx, y + rh / 2.0, 17.0, TEXT);
        }

        // picker
        crate::stats_screen::panel(ui, px0, y0, pw, boxs + 70.0, Some("Colour picker"));
        match self.picker.frame(ui, bx, by, boxs, self.slot, &cur_hex) {
            PickOut::Set(h) => {
                self.set_slot(cfg, h);
                out = Out::Changed;
            }
            PickOut::Toast(m) => out = Out::Toast(m, true),
            PickOut::Stay => {}
        }
        if skin {
            ui.text_ex("The Christmas skin's white accent stands in until you change your theme here.", px0 + 24.0, y0 + boxs + 52.0, 14.0, DIM, Align::Left, Some(pw - 48.0), false);
        }

        // live preview
        let pv_y = y0 + boxs + 90.0;
        let pv_h = 1080.0 - pv_y - pad;
        crate::stats_screen::panel(ui, px0, pv_y, pw, pv_h, Some("Preview"));
        ui.rect(px0 + 24.0, pv_y + 56.0, pw - 48.0, 10.0, ui.accent);
        ui.large("comp  9th dan  25.16", px0 + 24.0, pv_y + 110.0, 44.0, ui.accent, Align::Left, Some(pw - 48.0));
        for i in 1..=3 {
            let bw = (pw - 48.0) * (1.0 - i as f32 * 0.18);
            crate::stats_screen::bar(ui, px0 + 24.0, pv_y + 150.0 + (i - 1) as f32 * 26.0, bw, 6.0, 1.0, ui.accent);
        }
        out
    }
}

/// The colour picker (comp's U.colorPicker): a hue x value box, a
/// saturation bar, the colour and a hex field. Used by the theme and skin
/// editors.
#[derive(Default)]
pub struct Picker {
    /// typing a hex code
    typing: Option<String>,
    /// state for the colour being edited (its id and hex): hue 0..360, sat/val 0 (full) .. 1
    hsv: Option<(usize, String, f32, f32, f32)>,
    tex: Option<(Texture2D, u32)>,
    drag: Option<bool>,
}

pub enum PickOut {
    Stay,
    Set(String),
    Toast(String),
}

impl Picker {
    pub fn typing(&self) -> bool {
        self.typing.is_some()
    }

    /// Input and drawing for colour `id` (`cur_hex`), the box at (bx, by),
    /// `boxs` square. While typing it takes the keyboard.
    pub fn frame(&mut self, ui: &Ui, bx: f32, by: f32, boxs: f32, id: usize, cur_hex: &str) -> PickOut {
        let mut out = PickOut::Stay;
        let sat_x = bx + boxs + 20.0;
        let cur_x = bx + boxs + 72.0;
        // the colour as hue/sat/val, kept while dragging so hue survives a grey
        if self.hsv.as_ref().map(|h| (h.0, h.1.as_str())) != Some((id, cur_hex)) {
            let (h, s, v) = rgb_to_hsv(parse_hex(cur_hex).unwrap_or(WHITE));
            let keep_h = self.hsv.as_ref().filter(|o| o.0 == id && s == 0.0).map(|o| o.2).unwrap_or(h);
            self.hsv = Some((id, cur_hex.to_string(), keep_h, 1.0 - s, 1.0 - v));
        }
        let (_, _, mut hue, mut sat, mut val) = self.hsv.clone().unwrap();

        if let Some(t) = self.typing.as_mut() {
            while let Some(c) = get_char_pressed() {
                if c.is_ascii_hexdigit() && t.len() < 6 {
                    t.push(c.to_ascii_uppercase());
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                t.pop();
            }
            if is_key_pressed(KeyCode::Escape) {
                self.typing = None;
            } else if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
                let t = self.typing.take().unwrap();
                out = if t.len() == 6 { PickOut::Set(format!("#{t}")) } else { PickOut::Toast("Use six hex digits, like F4B6C8.".into()) };
            }
        } else {
            if is_mouse_button_pressed(MouseButton::Left) {
                if ui.hover(bx, by, boxs, boxs) {
                    self.drag = Some(true);
                } else if ui.hover(sat_x, by, 28.0, boxs) {
                    self.drag = Some(false);
                } else if ui.hover(cur_x, by + 170.0, 120.0, 32.0) {
                    self.typing = Some(String::new());
                }
            }
            if !is_mouse_button_down(MouseButton::Left) {
                self.drag = None;
            }
            if let Some(on_box) = self.drag {
                let (mx, my) = mouse_position();
                let (mx, my) = (mx / ui.s, my / ui.s);
                if on_box {
                    hue = (359.99 * (mx - bx) / boxs).clamp(0.0, 359.99);
                    val = ((my - by) / boxs).clamp(0.0, 1.0);
                } else {
                    sat = ((my - by) / boxs).clamp(0.0, 1.0);
                }
                let h = to_hex(hsv_to_rgb(hue, 1.0 - sat, 1.0 - val));
                if h != cur_hex {
                    out = PickOut::Set(h.clone());
                }
                self.hsv = Some((id, h, hue, sat, val));
            }
        }

        let key = (sat * 255.0) as u32;
        if self.tex.as_ref().map(|p| p.1) != Some(key) {
            let n = 96u16;
            let mut img = Image::gen_image_color(n, n, WHITE);
            for yy in 0..n {
                for xx in 0..n {
                    let c = hsv_to_rgb(359.99 * xx as f32 / (n - 1) as f32, 1.0 - sat, 1.0 - yy as f32 / (n - 1) as f32);
                    img.set_pixel(xx as u32, yy as u32, c);
                }
            }
            let t = Texture2D::from_image(&img);
            t.set_filter(FilterMode::Linear);
            self.tex = Some((t, key));
        }
        if let Some((t, _)) = &self.tex {
            ui.image(t, bx, by, boxs, boxs, WHITE);
        }
        ui.rect(bx + boxs * hue / 360.0 - 6.0, by + boxs * val - 6.0, 12.0, 12.0, WHITE);
        ui.rect(bx + boxs * hue / 360.0 - 4.0, by + boxs * val - 4.0, 8.0, 8.0, hsv_to_rgb(hue, 1.0 - sat, 1.0 - val));
        // saturation bar: full colour at the top, grey at the bottom
        let steps = 24;
        for i in 0..steps {
            let f = i as f32 / steps as f32;
            ui.rect(sat_x, by + f * boxs, 28.0, boxs / steps as f32 + 0.5, hsv_to_rgb(hue, 1.0 - f, 1.0 - val));
        }
        ui.rect(sat_x - 4.0, by + boxs * sat - 2.0, 36.0, 4.0, WHITE);
        ui.rect(cur_x, by, 120.0, 120.0, parse_hex(cur_hex).unwrap_or(WHITE));
        ui.text(cur_hex, cur_x, by + 142.0, 20.0, TEXT);
        let hot = ui.hover(cur_x, by + 170.0, 120.0, 32.0);
        ui.rect(cur_x, by + 170.0, 120.0, 32.0, if hot || self.typing.is_some() { alpha(ui.accent, 0.3) } else { SURFACE2 });
        let t = match &self.typing {
            Some(t) => format!("#{t}_"),
            None => "Type a hex code".into(),
        };
        ui.text_ex(&t, cur_x + 60.0, by + 186.0, 15.0, if self.typing.is_some() { TEXT } else { DIM }, Align::Center, Some(112.0), false);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_list() {
        assert_eq!(hexes_in("#ff7eb3;#FF9F6E; #FFD27E"), vec!["#FF7EB3", "#FF9F6E", "#FFD27E"]);
        assert!(hexes_in("").is_empty());
    }

    #[test]
    fn hsv_round_trip() {
        for h in ["#F4B6C8", "#3A7BFF", "#000000", "#FFFFFF", "#6BCB77"] {
            let (hh, s, v) = rgb_to_hsv(parse_hex(h).unwrap());
            assert_eq!(to_hex(hsv_to_rgb(hh, s, v)), h);
        }
    }

    #[test]
    fn gradient_stops() {
        let t = Theme { colors: vec![hex(0xff0000), hex(0x0000ff)], mode: Mode::Gradient, speed: 1.0 };
        assert_eq!(to_hex(t.color_at(0.0)), "#FF0000");
        assert_eq!(to_hex(t.color_at(0.5)), "#0000FF");
        assert_eq!(to_hex(t.color_at(1.0)), "#FF0000");
    }
}
