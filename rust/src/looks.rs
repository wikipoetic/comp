//! What the 'Til Death and Rebirth looks draw their own way: the title
//! screen, the top bar and the wheel's rows. Sizes follow the themes'
//! screens, in 1080p units.

use crate::look::Kind;
use crate::ui::{alpha, gradient_rect, hex, Align, Ui, DIM, FAINT, SURFACE, TEXT};
use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;

/// Where the title's choices go: left edge, first line, distance, right edge.
pub struct TitleBox {
    pub x: f32,
    pub y: f32,
    pub step: f32,
    pub right: f32,
}

pub fn title_box(ui: &Ui) -> TitleBox {
    let w = ui.w();
    match ui.look.kind {
        Kind::Comp => {
            let margin = 1080.0 * 0.06;
            TitleBox { x: margin + 14.0, y: 1080.0 * 0.40, step: 60.0, right: (w * 0.34).max(360.0) - margin * 0.5 }
        }
        Kind::TilDeath => TitleBox { x: w * 0.34, y: 380.0, step: 45.0, right: w * 0.34 + 390.0 },
        Kind::Rebirth => TitleBox { x: 99.0, y: 247.0, step: 60.0, right: 630.0 },
    }
}

/// A four-cornered shape: top left, top right, bottom right, bottom left.
fn quad(ui: &Ui, p: [(f32, f32); 4], c: [Color; 4]) {
    let v = |i: usize| Vertex::new(p[i].0 * ui.s, p[i].1 * ui.s, 0.0, 0.0, 0.0, c[i]);
    draw_mesh(&Mesh { vertices: vec![v(0), v(1), v(2), v(3)], indices: vec![0, 1, 2, 0, 2, 3], texture: None });
}

/// The title screen, all but the profiles.
pub fn title(ui: &Ui, selected: usize, items: &[&str], version: &str) {
    if ui.look.kind == Kind::TilDeath {
        til_death_title(ui, selected, items, version);
    } else {
        rebirth_title(ui, selected, items, version);
    }
}

fn til_death_title(ui: &Ui, selected: usize, items: &[&str], version: &str) {
    let b = title_box(ui);
    let (light, dark) = (hex(0xb87cf0), hex(0x59307f));
    let w = ui.w();
    let split = w * 0.293;
    let line = w * 0.0117;
    ui.rect(0.0, 0.0, split, 1080.0, hex(0x161515));
    ui.rect(split, 0.0, w - split, 1080.0, hex(0x222222));
    ui.rect(split, 0.0, line, 1080.0, light);
    ui.rect(split + line, 0.0, line, 1080.0, dark);
    let title = hex(0x7a38d8);
    for (text, y, size) in [("comp", 480.0, 104.0), ("'Til Death", 567.0, 40.0), (version, 608.0, 20.0)] {
        ui.text_ex(text, split / 2.0, y, size, title, Align::Center, Some(split - 40.0), false);
    }
    for (i, item) in items.iter().enumerate() {
        let on = i == selected;
        ui.text_ex(item, b.x, b.y + i as f32 * b.step, if on { 36.0 } else { 32.0 }, if on { ui.accent } else { light }, Align::Left, None, false);
    }
}

fn rebirth_title(ui: &Ui, selected: usize, items: &[&str], version: &str) {
    let b = title_box(ui);
    let (top, bottom) = (hex(0x59307f), hex(0xb87cf0));
    let w = ui.w();
    ui.rect(0.0, 0.0, w, 1080.0, hex(0x333333));
    // arrows drifting down the backdrop, every second row up and shifted
    let (cell, drift) = (100.0, (get_time() * 18.0) as f32 % 200.0);
    for row in -2..12 {
        let (y, up) = (row as f32 * cell + drift, row % 2 == 0);
        let mut x = w * 0.456 + if up { 0.0 } else { cell };
        while x < w + 60.0 {
            arrow(ui, x, y, up, hex(0x262626));
            x += 2.0 * cell;
        }
    }
    // the slanted purple side, its white edge and the shadow beside it
    let (x0, x1, edge) = (w * 0.4245, w * 0.567, w * 0.0125);
    let (shade, clear) = (alpha(BLACK, 0.45), alpha(BLACK, 0.0));
    quad(ui, [(x0 + edge, 0.0), (x0 + edge + 36.0, 0.0), (x1 + edge + 36.0, 1080.0), (x1 + edge, 1080.0)], [shade, clear, clear, shade]);
    quad(ui, [(0.0, 0.0), (x0, 0.0), (x1, 1080.0), (0.0, 1080.0)], [top, top, bottom, bottom]);
    quad(ui, [(x0, 0.0), (x0 + edge, 0.0), (x1 + edge, 1080.0), (x1, 1080.0)], [WHITE; 4]);
    ui.image(&ui.logo, 48.0, 32.0, 150.0, 150.0, WHITE);
    ui.text_ex("comp", 212.0, 72.0, 78.0, WHITE, Align::Left, None, true);
    ui.text_ex("Rebirth", 212.0, 134.0, 50.0, WHITE, Align::Left, None, false);
    // the choice's dark bar, fading out to the right, and its corner
    let (x, y, s) = (b.x - 37.0, b.y + selected as f32 * b.step - 18.0, ui.s);
    let dark = alpha(hex(0x1b0f26), 0.9);
    ui.rect(x, y, 330.0, 36.0, dark);
    gradient_rect((x + 330.0) * s, y * s, 240.0 * s, 36.0 * s, dark, alpha(dark, 0.0));
    draw_triangle(vec2(x * s, y * s), vec2((x + 34.0) * s, y * s), vec2(x * s, (y + 36.0) * s), hex(0x805faf));
    for (i, item) in items.iter().enumerate() {
        ui.text_ex(item, b.x, b.y + i as f32 * b.step, 34.0, WHITE, Align::Left, None, true);
    }
    ui.text_ex(version, 66.0, 1010.0, 20.0, WHITE, Align::Left, Some(700.0), false);
}

fn arrow(ui: &Ui, x: f32, y: f32, up: bool, c: Color) {
    let s = ui.s;
    let d = if up { -1.0 } else { 1.0 };
    for (x0, y0, x1, y1) in [(0.0, -25.0, 0.0, 20.0), (-23.0, -2.0, 4.0, 25.0), (23.0, -2.0, -4.0, 25.0)] {
        draw_line((x + x0) * s, (y + y0 * d) * s, (x + x1) * s, (y + y1 * d) * s, 15.0 * s, c);
    }
}

/// Where the top bar's tabs go: the first one's left edge, their width, top
/// and height.
pub struct NavBox {
    pub x: f32,
    pub w: f32,
    pub y: f32,
    pub h: f32,
}

/// Height of 'Til Death's strip of tabs, under the title.
const STRIP: f32 = 34.0;

pub fn nav_box(ui: &Ui, n: usize, top: f32) -> NavBox {
    let (w, n) = (ui.w(), n as f32);
    match ui.look.kind {
        // keeps to the room left of the profile card
        Kind::Comp => NavBox { x: 258.0, w: 118.0f32.min((w - 28.0 - 430.0 - 12.0 - 258.0) / n), y: 0.0, h: top },
        Kind::TilDeath => NavBox { x: 0.0, w: w / n, y: top - STRIP, h: STRIP },
        Kind::Rebirth => {
            let tab = 138.0f32.min((w - 620.0) / n);
            NavBox { x: w - tab * n - 8.0, w: tab, y: 0.0, h: top }
        }
    }
}

/// The player as the top bar shows them.
pub struct Player<'a> {
    pub name: &'a str,
    pub rating: &'a str,
    pub status: &'a str,
    pub profile: &'a crate::config::Profile,
    pub avatar: Option<&'a Texture2D>,
}

/// The top bar, all but its tabs.
pub fn bar(ui: &Ui, title: &str, p: &Player, top: f32) {
    let w = ui.w();
    let picture = |x: f32, size: f32| match p.avatar {
        Some(t) => ui.image_cover(t, x, 0.0, size, size, WHITE),
        None => ui.rect(x, 0.0, size, size, hex(0x444444)),
    };
    let (plays, arrows, t) = (p.profile.plays, p.profile.taps, p.profile.gameplay_seconds);
    if ui.look.kind == Kind::TilDeath {
        let h = top - STRIP;
        ui.rect(0.0, 0.0, w, h, hex(0x000111));
        ui.rect(0.0, h - 6.0, w, 6.0, alpha(hex(0x614080), 0.6));
        ui.rect(0.0, h, w, STRIP, hex(0x1d1d20));
        ui.text_ex(&format!("{title}:"), 14.0, h / 2.0 - 2.0, 46.0, ui.accent, Align::Left, Some(w * 0.35), false);
        ui.text_ex(p.status, w * 0.5, h / 2.0 - 2.0, 17.0, ui.accent, Align::Center, Some(260.0), false);
        picture(w - h + 6.0, h - 6.0);
        let x = w - h - 6.0;
        ui.text_ex(&format!("{}:  {}", p.name, p.rating), x, 18.0, 21.0, ui.accent, Align::Right, Some(460.0), false);
        ui.text_ex(&format!("{plays} Plays  ·  {arrows} Arrows Smashed"), x, 46.0, 15.0, ui.accent, Align::Right, Some(460.0), false);
    } else {
        ui.rect(0.0, 0.0, w, top, alpha(hex(0x111111), 0.97));
        picture(0.0, top);
        let x = top + 8.0;
        ui.text_ex(p.name, x, 22.0, 20.0, TEXT, Align::Left, Some(230.0), true);
        let lines = [format!("{plays} plays"), format!("{arrows} arrows smashed"), format!("{:02}:{:02}:{:02} playtime", t / 3600, t / 60 % 60, t % 60)];
        for (i, l) in lines.iter().enumerate() {
            ui.text_ex(l, x, 48.0 + i as f32 * 23.0, 16.0, TEXT, Align::Left, Some(230.0), false);
        }
        ui.text_ex("Player Rating:", x + 245.0, 22.0, 18.0, TEXT, Align::Left, None, false);
        ui.text_ex(p.rating, x + 245.0, 54.0, 20.0, TEXT, Align::Left, Some(170.0), false);
        ui.text_ex(p.status, x + 245.0, 84.0, 14.0, DIM, Align::Left, Some(170.0), false);
        ui.rect(0.0, top - 2.0, w, 2.0, alpha(WHITE, 0.35));
    }
}

pub fn tab(ui: &Ui, label: &str, b: &NavBox, i: usize, on: bool) {
    let x = b.x + i as f32 * b.w;
    let a = if on || ui.hover(x, b.y, b.w, b.h) { 1.0 } else { 0.75 };
    let (cx, cy) = (x + b.w / 2.0, b.y + b.h / 2.0);
    if ui.look.kind == Kind::TilDeath {
        if on {
            ui.rect(x, b.y, b.w, b.h, hex(0x000111));
        }
        ui.text_ex(label, cx, cy, 18.0, alpha(ui.accent, a), Align::Center, Some(b.w - 8.0), false);
    } else {
        ui.text_ex(label, cx, cy, 20.0, alpha(WHITE, a), Align::Center, Some(b.w - 10.0), on);
    }
}

/// One wheel row's facts.
#[derive(Default)]
pub struct Item<'a> {
    pub title: &'a str,
    /// the artist, or how many songs the pack holds
    pub sub: String,
    /// the chart's dan or difficulty, and its colour
    pub chart: Option<(String, Color)>,
    /// MSD of the chart, or the pack's average
    pub msd: Option<f32>,
    pub grade: Option<&'a str>,
    pub pack: bool,
    pub current: bool,
    pub banner: Option<&'a Texture2D>,
    pub badge: Option<&'a Texture2D>,
}

/// The wheel's backdrop.
pub fn wheel_back(ui: &Ui, x: f32, w: f32, top: f32) {
    ui.rect(x, top, w, 1080.0 - top, alpha(SURFACE, ui.look.panel));
    if ui.look.kind == Kind::TilDeath {
        ui.rect(x - 8.0, top, 8.0, 1080.0 - top, hex(0x614080));
    }
}

/// Where a wheel row goes: the wheel's left edge and width, the row's middle
/// and height, and its opacity.
#[derive(Clone, Copy)]
pub struct RowBox {
    pub x: f32,
    pub w: f32,
    pub y: f32,
    pub h: f32,
    pub a: f32,
}

pub fn row(ui: &Ui, it: &Item, b: RowBox) {
    if ui.look.kind == Kind::TilDeath {
        til_death_row(ui, it, b);
    } else {
        rebirth_row(ui, it, b);
    }
}

/// The chart's dan (or difficulty) and MSD on one line; where it ends.
fn chart_line(ui: &Ui, it: &Item, mut x: f32, y: f32, size: f32, a: f32) -> f32 {
    if let Some((c, color)) = &it.chart {
        ui.text_ex(c, x, y, size, alpha(*color, a), Align::Left, Some(150.0), false);
        x += ui.measure(c, size, false).min(150.0) + 14.0;
    }
    if let Some(m) = it.msd {
        let m_text = format!("{m:.2}");
        ui.text_ex(&m_text, x, y, size, alpha(ui.msd_color(m), a), Align::Left, None, false);
        x += ui.measure(&m_text, size, false) + 14.0;
    }
    x
}

fn badge(ui: &Ui, it: &Item, cx: f32, b: RowBox) {
    if let Some(t) = it.badge {
        let h = b.h * 0.5;
        let w = h * t.width() / t.height().max(1.0);
        ui.image(t, cx - w / 2.0, b.y - h / 2.0, w, h, alpha(WHITE, b.a));
    }
}

fn til_death_row(ui: &Ui, it: &Item, b: RowBox) {
    let RowBox { x, w, y, h, a } = b;
    if it.current {
        ui.rect(x, y - h / 2.0 + 4.0, w, h - 8.0, alpha(WHITE, 0.2 * a));
    }
    let right = x + w - 34.0;
    if it.pack {
        ui.text_ex(it.title, x + 16.0, y, 33.0, alpha(ui.accent, a), Align::Left, Some(w * 0.72), false);
        ui.text_ex(&it.sub, right, y - 13.0, 19.0, alpha(hex(0xffd7cc), a), Align::Right, None, false);
        if let Some(m) = it.msd {
            ui.text_ex(&format!("{m:.2}"), right, y + 15.0, 17.0, alpha(ui.msd_color(m), a), Align::Right, None, false);
        }
        return;
    }
    let tx = x + 66.0;
    if let Some(g) = it.grade {
        ui.text_ex(g, x + 33.0, y, 19.0, alpha(grade_color(g), a), Align::Center, Some(56.0), false);
    }
    let room = if it.badge.is_some() { 90.0 } else { 0.0 };
    ui.text_ex(it.title, tx, y - 14.0, 25.0, alpha(ui.accent, a), Align::Left, Some(right - room - tx), false);
    badge(ui, it, right - 34.0, b);
    let end = chart_line(ui, it, tx, y + 17.0, 17.0, a);
    ui.text_ex(&format!("~{}", it.sub), right - room, y + 18.0, 17.0, alpha(ui.accent, 0.85 * a), Align::Right, Some((right - room - end).max(40.0)), false);
}

/// A picture column, then up to three lines under a divider.
fn rebirth_row(ui: &Ui, it: &Item, b: RowBox) {
    let RowBox { x, w, y, h, a } = b;
    let (tx, top, right) = (x + 0.3 * w, y - h / 2.0, x + w - 24.0);
    if it.current {
        ui.rect(x, top, w, h, alpha(WHITE, 0.2 * a));
    } else if it.pack {
        ui.rect(x, top, w, h, alpha(BLACK, 0.45 * a));
    }
    ui.rect(tx, top, x + w - tx, 2.0, alpha(hex(0x999999), a));
    let max = right - tx - if it.grade.is_some() || it.badge.is_some() { 170.0 } else { 0.0 };
    ui.text_ex(it.title, tx, y - 21.0, 21.0, alpha(TEXT, a), Align::Left, Some(max), true);
    if it.pack {
        let avg = it.msd.map(|m| format!(" (Avg {m:.2})")).unwrap_or_default();
        ui.text_ex(&format!("{}{avg}", it.sub), tx, y + 22.0, 17.0, alpha(TEXT, a), Align::Left, Some(max), false);
        return;
    }
    if let Some(t) = it.banner {
        ui.image_cover(t, x + 8.0, top + 8.0, 0.3 * w - 24.0, h - 16.0, alpha(WHITE, 0.9 * a));
    }
    chart_line(ui, it, tx, y + 4.0, 16.0, a);
    ui.text_ex(&format!("~{}", it.sub), tx, y + 27.0, 15.0, alpha(TEXT, 0.9 * a), Align::Left, Some(max), false);
    badge(ui, it, right - 120.0, b);
    if let Some(g) = it.grade {
        ui.text_ex(g, right, y + 2.0, 27.0, alpha(grade_color(g), a), Align::Right, Some(90.0), true);
    }
}

/// Both themes' grade colours.
fn grade_color(g: &str) -> Color {
    hex(match g.trim_end_matches([':', '.']) {
        "AAAAA" => 0xffffff,
        "AAAA" => 0x66ccff,
        "AAA" => 0xeebb00,
        "AA" => 0x66cc66,
        "A" => 0xda5757,
        "B" => 0x5b78bb,
        "C" => 0xc97bff,
        "D" => 0x8c6239,
        _ => return FAINT,
    })
}
