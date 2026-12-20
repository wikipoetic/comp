//! comp's look: palette, fonts and layout units, matching
//! Themes/comp/Scripts/36 comp_ui.lua. Layout numbers are in comp's 1080p
//! units (`px(v) = v * SCREEN_HEIGHT / 1080`), so values copied from the
//! theme files work unchanged at any window size.
//!
//! Text sizes are comp's nominal sizes: `U.text{zoom = z(s)}` is size s,
//! `large = true` doubles it (the 48px font with the same z()). Fonts are
//! Inter Medium / SemiBold, the TTFs comp's bitmap fonts are made from.

use crate::look::Look;
use macroquad::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

pub const BASE: Color = hex(0x0b0b0c);
pub const SURFACE: Color = hex(0x141416);
pub const SURFACE2: Color = hex(0x1c1c1f);
pub const LINE: Color = hex(0x26262b);
pub const TEXT: Color = hex(0xececef);
pub const DIM: Color = hex(0x8d8d96);
pub const FAINT: Color = hex(0x55555c);
pub const GOOD: Color = hex(0x9be3a6);
pub const BAD: Color = hex(0xf39a9a);
/// comp's default accent (pastel pink); the player's own is read from compConfig.
pub const DEFAULT_ACCENT: u32 = 0xF4B6C8;

pub const fn hex(c: u32) -> Color {
    Color { r: ((c >> 16) & 0xff) as f32 / 255.0, g: ((c >> 8) & 0xff) as f32 / 255.0, b: (c & 0xff) as f32 / 255.0, a: 1.0 }
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// Difficulty colours (Rebirth's defaults, which comp keeps).
pub fn diff_color(d: &str) -> Color {
    let (key, own) = match d {
        "Beginner" => ("difficulty.Beginner", 0x66ccff),
        "Easy" => ("difficulty.Easy", 0x099948),
        "Medium" => ("difficulty.Medium", 0xddaa00),
        "Hard" => ("difficulty.Hard", 0xff6666),
        "Challenge" => ("difficulty.Challenge", 0xc97bff),
        _ => ("difficulty.Edit", 0x666666),
    };
    crate::palette::get(key, hex(own))
}

pub fn diff_short(d: &str) -> &'static str {
    match d {
        "Beginner" => "BG",
        "Easy" => "EZ",
        "Medium" => "NM",
        "Hard" => "HD",
        "Challenge" => "IN",
        _ => "ED",
    }
}

/// comp's eval judgment colours.
pub fn judge_color(i: usize) -> Color {
    const KEYS: [&str; 6] = ["judgment.0", "judgment.1", "judgment.2", "judgment.3", "judgment.4", "judgment.5"];
    let i = i.min(5);
    crate::palette::get(KEYS[i], hex([0x9ad8ff, 0xf4e28c, 0x8ee39a, 0x6fb3f2, 0xd58cf2, 0xf38b8b][i]))
}

/// U.spaced: "MSD" -> "M S D".
pub fn spaced(s: &str) -> String {
    s.to_uppercase().chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" ")
}

/// comp's rate text: "%.2f" with one trailing zero dropped, then "x".
pub fn rate_text(r: f32) -> String {
    let s = format!("{r:.2}");
    let s = if s.ends_with('0') { &s[..s.len() - 1] } else { &s[..] };
    format!("{s}x")
}

const INTER: &[u8] = include_bytes!("../../tools/fonts/inter/Inter-Medium.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../../tools/fonts/inter/Inter-SemiBold.ttf");

/// One of comp's fonts (compConfig Font): text and bold faces, and the
/// factor that makes their lowercase letters as wide as Inter's. The faces
/// are fixed weights cut from the families' variable fonts.
struct Family {
    key: &'static str,
    regular: &'static [u8],
    bold: &'static [u8],
    scale: (f32, f32),
}

/// Every font but Inter, the default.
const FAMILIES: &[Family] = &[
    Family {
        key: "manrope",
        regular: include_bytes!("../../tools/fonts/manrope/Manrope-500.ttf"),
        bold: include_bytes!("../../tools/fonts/manrope/Manrope-700.ttf"),
        scale: (1.0236, 1.0026),
    },
    Family {
        key: "montserrat",
        regular: include_bytes!("../../tools/fonts/montserrat/Montserrat-700.ttf"),
        bold: include_bytes!("../../tools/fonts/montserrat/Montserrat-800.ttf"),
        scale: (0.9034, 0.9008),
    },
    Family {
        key: "jakarta",
        regular: include_bytes!("../../tools/fonts/plusjakartasans/PlusJakartaSans-600.ttf"),
        bold: include_bytes!("../../tools/fonts/plusjakartasans/PlusJakartaSans-800.ttf"),
        scale: (0.9828, 0.9741),
    },
];

/// Characters every family draws; text with others is set in Inter.
fn in_all_families(t: &str) -> bool {
    t.chars().all(|c| matches!(c as u32, 0x20..=0x17E | 0x2013 | 0x2014 | 0x2018..=0x201A | 0x201C..=0x201E | 0x2022 | 0x2026))
}

const LOGO: &[u8] = include_bytes!("../../Themes/comp/Graphics/comp logo.png");

/// Inter's cap height / em; comp's 24px font has a 14px cap height.
const EM_PER_NOMINAL: f32 = (14.0 / 24.0) / 0.727;

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Ui {
    regular: Font,
    bold: Font,
    /// the player's font when it isn't Inter, with its text and bold faces
    chosen: Option<(&'static Family, Font, Font)>,
    pub logo: Texture2D,
    pub accent: Color,
    /// comp's theme: accent-coloured things follow its gradient or pulse
    pub theme: crate::comp_theme::Theme,
    /// what comp's colours and layout turn into
    pub look: &'static Look,
    /// px per 1080p unit
    pub s: f32,
    pub images: ImageCache,
    pub media: crate::media::MediaCache,
    /// System font for text Inter has no glyphs for (Japanese titles, ★),
    /// loaded the first time such text is drawn.
    fallback: std::cell::OnceCell<Option<Font>>,
    /// the look's own bitmap fonts and the theme they're from
    faces: Option<(&'static str, crate::sm_font::Faces)>,
    /// the install's Themes folder, for the pictures the looks use
    themes: PathBuf,
    pics: std::cell::RefCell<HashMap<String, Option<Texture2D>>>,
}

/// Text Inter can't draw: CJK, kana, hangul, fullwidth forms, most symbols.
fn needs_fallback(t: &str) -> bool {
    t.chars().any(|c| matches!(c as u32, 0x2190..=0x2BFF | 0x2E80..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x1F000..))
}

/// A font whose glyph texture already has room for a full screen of text.
/// macroquad doubles that texture when it runs full, and the text drawn
/// earlier in that frame then points at the old one and comes out garbled.
/// A dash this wide can't fit a smaller texture, and takes little of it.
fn load_font(bytes: &[u8]) -> Result<Font, macroquad::Error> {
    let font = load_ttf_font_from_bytes(bytes)?;
    font.populate_font_cache(&['\u{2014}'], 1500);
    Ok(font)
}

impl Ui {
    pub fn new(accent: Color) -> Ui {
        let regular = load_font(INTER).expect("embedded Inter");
        let bold = load_font(INTER_BOLD).expect("embedded Inter SemiBold");
        let logo = Texture2D::from_file_with_format(LOGO, Some(ImageFormat::Png));
        logo.set_filter(FilterMode::Linear);
        let theme = crate::comp_theme::Theme { colors: vec![accent], ..Default::default() };
        Ui { regular, bold, chosen: None, logo, accent, theme, look: &crate::look::LOOKS[0], s: 1.0, images: ImageCache::new(), media: crate::media::MediaCache::new(), fallback: std::cell::OnceCell::new(), faces: None, themes: PathBuf::new(), pics: Default::default() }
    }

    /// Use comp's theme (and skin) from the settings.
    pub fn set_theme(&mut self, cfg: &crate::config::GameConfig) {
        self.look = Look::from_cfg(cfg);
        crate::palette::load(cfg);
        self.themes = cfg.game_dir.join("Themes");
        if self.faces.as_ref().map(|f| f.0) != Some(self.look.name) {
            let own = self.look.kind != crate::look::Kind::Comp;
            self.faces = own.then(|| crate::sm_font::Faces::load(&self.themes.join(self.look.name))).flatten().map(|f| (self.look.name, f));
        }
        self.theme = match self.look.accent_for(cfg) {
            Some(c) => crate::comp_theme::Theme { colors: vec![crate::palette::get("main.positive", c)], ..Default::default() },
            None => crate::comp_theme::Theme::from_cfg(cfg),
        };
        self.accent = self.theme.accent();
        let key = cfg.comp_str("Font").unwrap_or_default();
        if self.chosen.as_ref().map(|c| c.0.key) != Some(key.as_str()) {
            self.chosen = FAMILIES.iter().find(|f| f.key == key).and_then(|f| Some((f, load_font(f.regular).ok()?, load_font(f.bold).ok()?)));
        }
    }

    /// The theme's colour for an accent-coloured thing at screen x (pixels);
    /// None for any other colour or a solid theme.
    fn painted(&self, c: Color, x_px: f32) -> Option<Color> {
        if self.theme.mode == crate::comp_theme::Mode::Solid || (c.r, c.g, c.b) != (self.accent.r, self.accent.g, self.accent.b) {
            return None;
        }
        let k = self.theme.color_for(x_px / screen_width().max(1.0), get_time());
        Some(Color { a: c.a, ..k })
    }

    /// What one of comp's colours is in the player's look. Only needed for
    /// drawing that doesn't go through this struct.
    pub fn color(&self, c: Color) -> Color {
        self.look.color(c)
    }

    /// A difficulty number's colour: by how hard it is, in looks that do that.
    pub fn msd_color(&self, msd: f32) -> Color {
        if self.look.msd_colors {
            crate::game::color_by_msd(msd)
        } else {
            TEXT
        }
    }

    /// Call once per frame.
    pub fn begin(&mut self) {
        self.s = screen_height() / 1080.0;
        self.images.poll();
        self.media.poll();
    }

    /// Screen width in 1080p units.
    pub fn w(&self) -> f32 {
        screen_width() / self.s
    }
    pub fn h(&self) -> f32 {
        1080.0
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        let (x, y, w, h) = (x * self.s, y * self.s, w * self.s, h * self.s);
        match (self.painted(c, x), self.painted(c, x + w)) {
            (Some(c0), Some(c1)) => gradient_rect(x, y, w, h, c0, c1),
            _ => draw_rectangle(x, y, w, h, self.color(c)),
        }
    }

    pub fn rect_lines(&self, x: f32, y: f32, w: f32, h: f32, t: f32, c: Color) {
        draw_rectangle_lines(x * self.s, y * self.s, w * self.s, h * self.s, t * self.s, self.color(c));
    }

    /// The font to draw `t` with and its size factor: the player's, Inter,
    /// or a Windows CJK font when Inter lacks its characters.
    fn font_for(&self, t: &str, bold: bool) -> (&Font, f32) {
        if needs_fallback(t) {
            let f = self.fallback.get_or_init(|| {
                let dir = std::path::Path::new(r"C:\Windows\Fonts");
                ["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc", "msyh.ttc", "malgun.ttf"]
                    .iter()
                    .filter_map(|n| std::fs::read(dir.join(n)).ok())
                    .find_map(|b| load_font(&b).ok())
            });
            if let Some(f) = f {
                return (f, 1.0);
            }
        }
        match &self.chosen {
            Some((f, _, b)) if bold && in_all_families(t) => (b, f.scale.1),
            Some((f, r, _)) if in_all_families(t) => (r, f.scale.0),
            _ => (if bold { &self.bold } else { &self.regular }, 1.0),
        }
    }

    fn params(&self, t: &str, size: f32, bold: bool, color: Color) -> TextParams<'_> {
        let (font, scale) = self.font_for(t, bold);
        let em = (size * EM_PER_NOMINAL * scale * self.s).round().max(5.0);
        TextParams { font: Some(font), font_size: em as u16, color, ..Default::default() }
    }

    /// The look's bitmap font for text of this size, if it has every letter.
    fn face(&self, t: &str, size_px: f32) -> Option<&crate::sm_font::SmFont> {
        let f = &self.faces.as_ref()?.1;
        Some(if size_px > 34.0 { &f.large } else { &f.normal }).filter(|f| f.has(t))
    }

    /// A picture from a theme's Graphics folder, read the first time it's
    /// asked for. `name`: "Rebirth/exit.png".
    pub fn pic(&self, name: &str) -> Option<Texture2D> {
        if let Some(p) = self.pics.borrow().get(name) {
            return p.clone();
        }
        let (theme, file) = name.split_once('/')?;
        let img = std::fs::read(self.themes.join(theme).join("Graphics").join(file)).ok().and_then(|b| Image::from_file_with_format(&b, None).ok());
        let tex = img.map(|i| {
            let t = Texture2D::from_image(&i);
            t.set_filter(FilterMode::Linear);
            t
        });
        self.pics.borrow_mut().insert(name.to_string(), tex.clone());
        tex
    }

    /// Width of `t` in units.
    pub fn measure(&self, t: &str, size: f32, bold: bool) -> f32 {
        if let Some(f) = self.face(t, size * self.s) {
            return f.measure(t) * size / f.size;
        }
        let p = self.params(t, size, bold, WHITE);
        measure_text(t, p.font, p.font_size, 1.0).width / self.s
    }

    /// Text vertically centred on y (comp's valign 0.5), squeezed
    /// horizontally to `max` units like SM's maxwidth.
    #[allow(clippy::too_many_arguments)]
    pub fn text_ex(&self, t: &str, x: f32, y: f32, size: f32, color: Color, align: Align, max: Option<f32>, bold: bool) {
        if t.is_empty() {
            return;
        }
        let color = self.painted(color, x * self.s).unwrap_or_else(|| self.color(color));
        if let Some(f) = self.face(t, size * self.s) {
            return self.face_text(f, t, (x * self.s, y * self.s), size * self.s, color, align, max.map(|m| m * self.s));
        }
        let mut p = self.params(t, size, bold, color);
        let mut w = self.measure(t, size, bold);
        if let Some(m) = max {
            if w > m && w > 0.0 {
                p.font_scale_aspect = m / w;
                w = m;
            }
        }
        let x0 = match align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        let cap = p.font_size as f32 * 0.727;
        draw_text_ex(t, x0 * self.s, y * self.s + cap / 2.0, p);
    }

    /// Bitmap text in pixels, centred on y.
    #[allow(clippy::too_many_arguments)]
    fn face_text(&self, f: &crate::sm_font::SmFont, t: &str, (x, y): (f32, f32), size: f32, color: Color, align: Align, max: Option<f32>) {
        let k = size / f.size;
        let w = f.measure(t) * k;
        let squeeze = max.filter(|&m| w > m && w > 0.0).map_or(1.0, |m| m / w);
        let left = match align {
            Align::Left => 0.0,
            Align::Center => w * squeeze / 2.0,
            Align::Right => w * squeeze,
        };
        f.draw(t, x - left, y, k * squeeze, k, color);
    }

    /// Text in Rebirth's menu font (its title and help screens); the normal
    /// font elsewhere.
    #[allow(clippy::too_many_arguments)]
    pub fn menu_text(&self, t: &str, x: f32, y: f32, size: f32, color: Color, align: Align, max: Option<f32>, bold: bool) {
        match self.faces.as_ref().and_then(|f| f.1.menu.as_ref()).map(|m| if bold { &m.1 } else { &m.0 }).filter(|f| f.has(t)) {
            Some(f) => self.face_text(f, t, (x * self.s, y * self.s), size * self.s, self.color(color), align, max.map(|m| m * self.s)),
            None => self.text_ex(t, x, y, size, color, align, max, bold),
        }
    }

    /// Text that is a button: it dims under the mouse. True when clicked.
    #[allow(clippy::too_many_arguments)]
    pub fn link(&self, t: &str, x: f32, y: f32, size: f32, color: Color, align: Align, max: Option<f32>, bold: bool) -> bool {
        let w = self.measure(t, size, bold).min(max.unwrap_or(f32::MAX));
        let left = match align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        let area = (left - 4.0, y - size * 0.5, w + 8.0, size);
        let hot = self.hover(area.0, area.1, area.2, area.3);
        self.text_ex(t, x, y, size, if hot { alpha(color, color.a * 0.6) } else { color }, align, max, bold);
        self.clicked(area.0, area.1, area.2, area.3)
    }

    /// U.text: normal font, left aligned.
    pub fn text(&self, t: &str, x: f32, y: f32, size: f32, color: Color) {
        self.text_ex(t, x, y, size, color, Align::Left, None, false);
    }
    /// The 48px font at z(size): twice the size.
    pub fn large(&self, t: &str, x: f32, y: f32, size: f32, color: Color, align: Align, max: Option<f32>) {
        self.text_ex(t, x, y, size * 2.0, color, align, max, false);
    }

    /// Screen-pixel text anchored like an SM BitmapText: `ha`/`va` 0 = left/top,
    /// 0.5 = centre, 1 = right/bottom. `max` squashes it to fit, like maxwidth.
    /// `size` is the font's nominal pixel height. Returns the drawn width.
    #[allow(clippy::too_many_arguments)]
    pub fn text_px(&self, t: &str, x: f32, y: f32, size: f32, color: Color, ha: f32, va: f32, max: Option<f32>, bold: bool) -> f32 {
        if t.is_empty() || size < 1.0 {
            return 0.0;
        }
        let color = self.painted(color, x).unwrap_or_else(|| self.color(color));
        if let Some(f) = self.face(t, size) {
            let k = size / f.size;
            let w = f.measure(t) * k;
            let sx = max.filter(|&m| w > m && m > 0.0).map_or(1.0, |m| m / w);
            let cap = size * 0.72;
            f.draw(t, x - ha * w * sx, y - va * cap + cap / 2.0, k * sx, k, color);
            return w * sx;
        }
        let (font, scale) = self.font_for(t, bold);
        let fs = (size * scale).round().clamp(4.0, 400.0) as u16;
        let d = measure_text(t, Some(font), fs, 1.0);
        let sx = match max {
            Some(m) if d.width > m && m > 0.0 => m / d.width,
            _ => 1.0,
        };
        let w = d.width * sx;
        // centre on the cap height so valign matches SM's text box
        let cap = size * 0.72;
        let top = y - va * cap;
        draw_text_ex(t, x - ha * w, top + cap, TextParams { font: Some(font), font_size: fs, font_scale: 1.0, font_scale_aspect: sx, color, ..Default::default() });
        w
    }

    pub fn measure_px(&self, t: &str, size: f32) -> f32 {
        if let Some(f) = self.face(t, size) {
            return f.measure(t) * size / f.size;
        }
        let (font, scale) = self.font_for(t, false);
        measure_text(t, Some(font), (size * scale).round().max(5.0) as u16, 1.0).width
    }

    /// Draw an image covering (x,y,w,h), cropping what overflows.
    pub fn image_cover(&self, tex: &Texture2D, x: f32, y: f32, w: f32, h: f32, tint: Color) {
        let (tw, th) = (tex.width(), tex.height());
        if tw <= 0.0 || th <= 0.0 {
            return;
        }
        let box_ratio = w / h;
        let (sw, sh) = if tw / th > box_ratio { (th * box_ratio, th) } else { (tw, tw / box_ratio) };
        draw_texture_ex(tex, x * self.s, y * self.s, tint, DrawTextureParams {
            dest_size: Some(vec2(w * self.s, h * self.s)),
            source: Some(Rect::new((tw - sw) / 2.0, (th - sh) / 2.0, sw, sh)),
            ..Default::default()
        });
    }

    pub fn image(&self, tex: &Texture2D, x: f32, y: f32, w: f32, h: f32, tint: Color) {
        draw_texture_ex(tex, x * self.s, y * self.s, tint, DrawTextureParams { dest_size: Some(vec2(w * self.s, h * self.s)), ..Default::default() });
    }

    /// Is the mouse inside (x,y,w,h)?
    pub fn hover(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let (mx, my) = mouse_position();
        let (mx, my) = (mx / self.s, my / self.s);
        mx >= x && mx < x + w && my >= y && my < y + h
    }

    pub fn clicked(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        is_mouse_button_pressed(MouseButton::Left) && self.hover(x, y, w, h)
    }
}

/// For checks: with ETTERNA_RS_SHOTS=<folder>, a file "take" there holding a
/// name saves this frame as <name>.png beside it. Call before next_frame.
pub fn check_shot() {
    thread_local!(static DIR: Option<PathBuf> = std::env::var_os("ETTERNA_RS_SHOTS").map(PathBuf::from));
    DIR.with(|d| {
        let Some(d) = d else { return };
        let take = d.join("take");
        if let Ok(name) = std::fs::read_to_string(&take) {
            let _ = std::fs::remove_file(&take);
            get_screen_data().export_png(&d.join(format!("{}.png", name.trim())).to_string_lossy());
        }
    });
}

/// A rectangle in screen pixels, `c0` on the left edge fading to `c1` on the right.
pub fn gradient_rect(x: f32, y: f32, w: f32, h: f32, c0: Color, c1: Color) {
    let v = |px: f32, py: f32, c: Color| macroquad::models::Vertex::new(px, py, 0.0, 0.0, 0.0, c);
    draw_mesh(&Mesh {
        vertices: vec![v(x, y, c0), v(x + w, y, c1), v(x + w, y + h, c1), v(x, y + h, c0)],
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: None,
    });
}

/// Read the player's accent from Save/comp_settings/compConfig.lua.
pub fn accent_from_save(save_dir: &Path) -> Color {
    let p = save_dir.join("comp_settings").join("compConfig.lua");
    let Ok(text) = crate::config::read_text(p) else { return hex(DEFAULT_ACCENT) };
    let Some(crate::lua::LuaValue::Table(t)) = crate::lua::parse_return(&text) else { return hex(DEFAULT_ACCENT) };
    t.get("AccentColor")
        .and_then(|v| v.as_str())
        .and_then(|s| u32::from_str_radix(s.trim_start_matches('#').get(..6)?, 16).ok())
        .map(hex)
        .unwrap_or(hex(DEFAULT_ACCENT))
}

// ---------------------------------------------------------------- images

enum Slot {
    Loading,
    Ready(Texture2D),
    Failed,
}

/// Pictures decode on a worker thread; only the texture upload happens in
/// the frame. Least recently used ones are dropped past `CAP`.
pub struct ImageCache {
    slots: HashMap<PathBuf, (Slot, u64)>,
    tx: Sender<PathBuf>,
    rx: Receiver<(PathBuf, Option<Image>)>,
    tick: u64,
}

const CAP: usize = 96;

impl ImageCache {
    fn new() -> Self {
        let (tx, worker_rx) = channel::<PathBuf>();
        let (worker_tx, rx) = channel();
        std::thread::Builder::new()
            .name("image-decode".into())
            .spawn(move || {
                while let Ok(p) = worker_rx.recv() {
                    let img = std::fs::read(&p).ok().and_then(|b| Image::from_file_with_format(&b, None).ok());
                    if worker_tx.send((p, img)).is_err() {
                        break;
                    }
                }
            })
            .expect("spawn image thread");
        ImageCache { slots: HashMap::new(), tx, rx, tick: 0 }
    }

    fn poll(&mut self) {
        self.tick += 1;
        // upload at most a few per frame to keep frames even
        for _ in 0..4 {
            let Ok((p, img)) = self.rx.try_recv() else { break };
            let slot = match img {
                Some(i) => {
                    let t = Texture2D::from_image(&i);
                    t.set_filter(FilterMode::Linear);
                    Slot::Ready(t)
                }
                None => Slot::Failed,
            };
            self.slots.insert(p, (slot, self.tick));
        }
        if self.slots.len() > CAP {
            let mut v: Vec<(PathBuf, u64)> = self.slots.iter().filter(|(_, (s, _))| !matches!(s, Slot::Loading)).map(|(k, (_, t))| (k.clone(), *t)).collect();
            v.sort_by_key(|(_, t)| *t);
            for (k, _) in v.into_iter().take(self.slots.len() - CAP) {
                self.slots.remove(&k);
            }
        }
    }

    /// The texture if it's ready; otherwise starts loading it.
    pub fn get(&mut self, p: &Path) -> Option<Texture2D> {
        let tick = self.tick;
        match self.slots.get_mut(p) {
            Some((Slot::Ready(t), used)) => {
                *used = tick;
                Some(t.clone())
            }
            Some(_) => None,
            None => {
                self.slots.insert(p.to_path_buf(), (Slot::Loading, tick));
                let _ = self.tx.send(p.to_path_buf());
                None
            }
        }
    }
}
