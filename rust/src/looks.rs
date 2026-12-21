//! What the 'Til Death and Rebirth looks draw their own way: the title
//! screen, the top bar and the wheel's rows. Sizes follow the themes'
//! screens, in 1080p units.

use crate::look::Kind;
use crate::menu::WheelBox;
use crate::palette::get;
use crate::ui::{alpha, gradient_rect, hex, Align, Ui, DIM, FAINT, TEXT};
use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;

/// 'Til Death's "main" colours.
pub fn frames() -> Color {
    get("main.frames", hex(0x000111))
}
pub fn highlight() -> Color {
    get("main.highlight", hex(0x614080))
}
pub fn tab_back() -> Color {
    get("main.tabs", hex(0x2e2e2e))
}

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
    let (light, dark) = (get("title.Line_Left", hex(0xb87cf0)), get("title.Line_Right", hex(0x59307f)));
    let w = ui.w();
    let split = w * 0.293;
    let line = w * 0.0117;
    ui.rect(0.0, 0.0, split, 1080.0, get("title.BG_Left", hex(0x161515)));
    ui.rect(split, 0.0, w - split, 1080.0, get("title.BG_Right", hex(0x222222)));
    ui.rect(split, 0.0, line, 1080.0, light);
    ui.rect(split + line, 0.0, line, 1080.0, dark);
    let title = hex(0x7a38d8);
    for (text, y, size) in [("Etterna", 477.0, 84.0), ("'Til Death", 558.0, 40.0), (crate::online::CLIENT_VERSION, 599.0, 28.0), (version, 1050.0, 20.0)] {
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
    arrows(ui, w * 0.43, hex(0x262626));
    // the slanted purple side, its white edge and the shadow beside it
    let (x0, x1, edge) = (w * 0.4245, w * 0.567, w * 0.0125);
    let (shade, clear) = (alpha(BLACK, 0.45), alpha(BLACK, 0.0));
    quad(ui, [(x0 + edge, 0.0), (x0 + edge + 36.0, 0.0), (x1 + edge + 36.0, 1080.0), (x1 + edge, 1080.0)], [shade, clear, clear, shade]);
    quad(ui, [(0.0, 0.0), (x0, 0.0), (x1, 1080.0), (0.0, 1080.0)], [top, top, bottom, bottom]);
    quad(ui, [(x0, 0.0), (x0 + edge, 0.0), (x1 + edge, 1080.0), (x1, 1080.0)], [WHITE; 4]);
    let logo = ui.pic("Rebirth/Logo-E.png");
    ui.image(logo.as_ref().unwrap_or(&ui.logo), 62.0, 36.0, 106.0, 140.0, WHITE);
    ui.menu_text("ETTERNA", 203.0, 65.0, 78.0, WHITE, Align::Left, None, true);
    ui.menu_text("Rebirth", 203.0, 126.0, 60.0, WHITE, Align::Left, None, false);
    // the choice's dark bar, fading out to the right, and its corner
    let (x, y, s) = (b.x - 37.0, b.y + selected as f32 * b.step - 18.0, ui.s);
    let dark = alpha(hex(0x1b0f26), 0.9);
    ui.rect(x, y, 330.0, 36.0, dark);
    gradient_rect((x + 330.0) * s, y * s, 240.0 * s, 36.0 * s, dark, alpha(dark, 0.0));
    draw_triangle(vec2(x * s, y * s), vec2((x + 34.0) * s, y * s), vec2(x * s, (y + 36.0) * s), hex(0x805faf));
    for (i, item) in items.iter().enumerate() {
        ui.menu_text(item, b.x, b.y + i as f32 * b.step, 40.0, WHITE, Align::Left, None, true);
    }
    ui.menu_text(&format!("V {}", crate::online::CLIENT_VERSION), 66.0, 1023.0, 38.0, WHITE, Align::Left, None, false);
    ui.text_ex(&format!("({version})"), 66.0, 1052.0, 19.0, WHITE, Align::Left, Some(850.0), false);
}

/// The arrows drifting down behind the menus, right of `from`, every second
/// row up and shifted.
pub fn arrows(ui: &Ui, from: f32, c: Color) {
    let (cell, drift) = (100.0, (get_time() * 18.0) as f32 % 200.0);
    for row in -2..12 {
        let (y, up) = (row as f32 * cell + drift, row % 2 == 0);
        let mut x = from + if up { 10.0 } else { 10.0 + cell };
        while x < ui.w() + 60.0 {
            arrow(ui, x, y, up, c);
            x += 2.0 * cell;
        }
    }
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
    pub online: bool,
    /// the player's dan ("7th+ (7.23)") and its badge
    pub dan: Option<(&'a str, Option<&'a Texture2D>)>,
}

/// A dan badge, then `name` beside it, centred on `y`; from `x` rightwards,
/// or leftwards with `Align::Right`. Returns the width used.
#[allow(clippy::too_many_arguments)]
pub fn dan_mark(ui: &Ui, name: &str, badge: Option<&Texture2D>, x: f32, y: f32, h: f32, size: f32, c: Color, align: Align, max: f32) -> f32 {
    let bw = badge.map_or(0.0, |t| h * t.width() / t.height().max(1.0));
    let gap = if badge.is_some() { 8.0 } else { 0.0 };
    let tw = ui.measure(name, size, false).min((max - bw - gap).max(0.0));
    let left = if align == Align::Right { x - bw - gap - tw } else { x };
    if let Some(t) = badge {
        ui.image(t, left, y - h / 2.0, bw, h, WHITE);
    }
    ui.text_ex(name, left + bw + gap, y, size, c, Align::Left, Some(tw.max(1.0)), false);
    bw + gap + tw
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
        ui.rect(0.0, 0.0, w, h, frames());
        ui.rect(0.0, h - 6.0, w, 6.0, alpha(highlight(), 0.6));
        ui.rect(0.0, h, w, STRIP, hex(0x1d1d20));
        ui.text_ex(&format!("{title}:"), 14.0, h / 2.0 - 2.0, 46.0, ui.accent, Align::Left, Some(w * 0.35), false);
        ui.text_ex(p.status, w * 0.5, h / 2.0 - 2.0, 17.0, ui.accent, Align::Center, Some(260.0), false);
        picture(w - h + 6.0, h - 6.0);
        let x = w - h - 6.0;
        let (l1, l2) = (format!("{}:  {}", p.name, p.rating), format!("{plays} Plays  ·  {arrows} Arrows Smashed"));
        ui.text_ex(&l1, x, 18.0, 21.0, ui.accent, Align::Right, Some(460.0), false);
        ui.text_ex(&l2, x, 46.0, 15.0, ui.accent, Align::Right, Some(460.0), false);
        if let Some((name, badge)) = p.dan {
            let used = ui.measure(&l1, 21.0, false).max(ui.measure(&l2, 15.0, false)).min(460.0);
            dan_mark(ui, name, badge, x - used - 24.0, h / 2.0 - 2.0, h - 16.0, 21.0, ui.accent, Align::Right, 300.0);
        }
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
        if let Some((name, badge)) = p.dan {
            ui.text_ex("Player Dan:", x + 430.0, 22.0, 18.0, TEXT, Align::Left, None, false);
            dan_mark(ui, name, badge, x + 430.0, 62.0, 44.0, 18.0, TEXT, Align::Left, 200.0);
        }
        ui.rect(0.0, top - 2.0, w, 2.0, alpha(WHITE, 0.35));
    }
}

pub fn tab(ui: &Ui, label: &str, b: &NavBox, i: usize, on: bool) {
    let x = b.x + i as f32 * b.w;
    let a = if on || ui.hover(x, b.y, b.w, b.h) { 1.0 } else { 0.75 };
    let (cx, cy) = (x + b.w / 2.0, b.y + b.h / 2.0);
    if ui.look.kind == Kind::TilDeath {
        if on {
            ui.rect(x, b.y, b.w, b.h, frames());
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
    pub subtitle: &'a str,
    pub artist: &'a str,
    /// how many songs the pack holds, how much of it is played, 0..1
    pub count: usize,
    pub progress: f32,
    /// the pack's average
    pub msd: Option<f32>,
    pub grade: Option<&'a str>,
    pub favorite: bool,
    pub mirrored: bool,
    pub goal: bool,
    pub pack: bool,
    pub current: bool,
    pub banner: Option<&'a Texture2D>,
}

/// Behind the wheel's rows.
pub fn wheel_back(ui: &Ui, b: &WheelBox) {
    if ui.look.kind == Kind::Rebirth {
        ui.rect(b.x, b.top, b.w, b.bottom - b.top, alpha(hex(0x111111), 0.75));
    } else if ui.look.kind == Kind::TilDeath {
        // the dim behind the song list's text
        ui.rect(ui.w() - 787.5, 0.0, 787.5, 1080.0, alpha(hex(0x1a1a1a), 0.4));
    }
}

/// Over the rows: the scroll thumb, and 'Til Death's divider.
pub fn wheel_front(ui: &Ui, b: &WheelBox, at: f32) {
    let h = b.bottom - b.top;
    if ui.look.kind == Kind::TilDeath {
        ui.rect(b.x - 11.0, b.top, 11.0, h, highlight());
        ui.rect(b.x + b.w - 27.0, b.top + at.clamp(0.0, 1.0) * (h - 56.0), 20.0, 56.0, alpha(hex(0x9654fd), 0.6));
    } else if let Some(t) = ui.pic("Rebirth/Marker.png") {
        ui.image(&t, b.x + 1.0, 109.0 + at.clamp(0.0, 1.0) * (1080.0 - 109.0 - 16.0), 14.0, 16.0, WHITE);
    }
}

/// Where a wheel row goes: the wheel's left edge and width, the row's middle
/// and height.
#[derive(Clone, Copy)]
pub struct RowBox {
    pub x: f32,
    pub w: f32,
    pub y: f32,
    pub h: f32,
}

pub fn row(ui: &Ui, it: &Item, b: RowBox) {
    if ui.look.kind == Kind::TilDeath {
        til_death_row(ui, it, b);
    } else {
        rebirth_row(ui, it, b);
    }
}

fn til_death_row(ui: &Ui, it: &Item, b: RowBox) {
    let RowBox { x, w, y, .. } = b;
    if it.current {
        ui.rect(x, y - 38.0, w, 76.0, alpha(WHITE, 0.2));
    }
    let right = x + w - 45.0;
    if it.pack {
        ui.text_ex(it.title, x + 14.0, y, 47.2, ui.accent, Align::Left, Some(w - 120.0), false);
        ui.text_ex(&it.count.to_string(), right, y + 3.0, 27.0, hex(0xffd7cc), Align::Right, None, false);
        return;
    }
    if let Some(g) = it.grade {
        ui.text_ex(g, x + 31.0, y, 24.0, grade_color(g), Align::Center, Some(50.0), false);
    }
    let tx = x + 58.0;
    let marks = [(it.favorite, "Til Death/favorite.png"), (it.mirrored, "Til Death/mirror.png")];
    for (k, (_, pic)) in marks.iter().filter(|m| m.0).enumerate() {
        if let Some(t) = ui.pic(pic) {
            ui.image(&t, x + 2.0 + k as f32 * 24.0, y - 36.0, 24.0, 24.0, WHITE);
        }
    }
    // a song with a goal left to reach shows in gold
    let c = if it.goal { hex(0xfce94f) } else { ui.accent };
    ui.text_ex(it.title, tx, y - 16.0, 29.7, c, Align::Left, Some(right + 18.0 - tx), false);
    ui.text_ex(it.subtitle, tx, y + 10.0, 18.9, ui.accent, Align::Left, Some(right - tx), false);
    ui.text_ex(&format!("~{}", it.artist), right + 13.0, y + 29.0, 18.9, ui.accent, Align::Right, Some(w * 0.8), false);
}

/// A picture column, then up to three lines under a divider.
fn rebirth_row(ui: &Ui, it: &Item, b: RowBox) {
    let RowBox { x, w, y, h } = b;
    let k = w / 883.0;
    let (tx, top) = (x + 297.0 * k, y - h / 2.0);
    let right = x + w - 14.0;
    if it.current {
        ui.rect(x + 280.0 * k, top, w - 280.0 * k, h, alpha(WHITE, 0.18));
    }
    ui.rect(tx, top, x + w - tx, 2.0, alpha(hex(0x999999), 0.9));
    if let Some(t) = it.banner {
        ui.image_cover(t, x + 15.0 * k, top + 1.0, 265.0 * k, h - 2.0, WHITE);
    }
    if it.pack {
        ui.text_ex(it.title, tx, top + 18.0, 27.0, TEXT, Align::Left, Some(right - tx), false);
        if it.progress > 0.0 {
            let (bx, by, bw) = (tx, top + 39.0, 435.0 * k);
            ui.rect(bx, by, bw, 10.0, WHITE);
            ui.rect(bx + 2.0, by + 2.0, bw - 4.0, 6.0, BLACK);
            ui.rect(bx + 2.0, by + 2.0, (bw - 4.0) * it.progress, 6.0, hex(0x66cc66));
        }
        let avg = it.msd.map(|m| format!(" (Avg {m:.2})")).unwrap_or_default();
        ui.text_ex(&format!("{} Songs{avg}", it.count), tx, top + 67.0, 23.0, TEXT, Align::Left, Some(right - tx), false);
        return;
    }
    let max = right - tx - if it.grade.is_some() { 130.0 * k } else { 40.0 };
    ui.text_ex(it.title, tx, top + 18.0, 29.0, if it.goal { hex(0xfce94f) } else { TEXT }, Align::Left, Some(max), true);
    ui.text_ex(it.subtitle, tx, top + 44.0, 22.6, TEXT, Align::Left, Some(max), false);
    ui.text_ex(&format!("~{}", it.artist), tx, top + 67.0, 22.6, TEXT, Align::Left, Some(max), false);
    if let Some(g) = it.grade {
        ui.text_ex(g, right, y + 6.0, 43.0, grade_color(g), Align::Right, Some(120.0 * k), true);
    }
    let marks = [(it.favorite, "Rebirth/round_star.png"), (it.mirrored, "Rebirth/mirror.png")];
    for (k, (_, pic)) in marks.iter().filter(|m| m.0).enumerate() {
        if let Some(t) = ui.pic(pic) {
            ui.image(&t, right - 24.0 - k as f32 * 28.0, top + 6.0, 22.0, 22.0, WHITE);
        }
    }
}

// ------------------------------------------------------------ around song select

/// What the frames around song select show.
pub struct Frame<'a> {
    /// what the cursor is on: the open pack, or the page's title
    pub section: &'a str,
    pub player: Player<'a>,
    pub judge: &'a str,
    pub songs: usize,
    /// what the header says on the results; None in the song select
    pub results: Option<&'a str>,
    /// seconds since the game started
    pub session: f64,
}

/// 'Til Death's header and footer. True: the song list is to be read again.
pub fn til_death_frame(ui: &Ui, f: &Frame) -> bool {
    let (w, c) = (ui.w(), ui.accent);
    ui.rect(0.0, 0.0, w, 70.0, frames());
    ui.rect(0.0, 70.0, w, 8.0, highlight());
    ui.text_ex(f.results.unwrap_or("Select Music:"), 11.0, 50.0, 59.0, c, Align::Left, None, false);
    ui.text_ex(f.section, w - 15.0, 50.0, 59.0, c, Align::Right, Some(w * 0.55), false);
    ui.rect(0.0, 960.0, w, 8.0, highlight());
    ui.rect(0.0, 968.0, w, 112.0, frames());
    match f.player.avatar {
        Some(t) => ui.image_cover(t, 0.0, 968.0, 112.0, 112.0, WHITE),
        None => ui.rect(0.0, 968.0, 112.0, 112.0, hex(0x444444)),
    }
    let p = f.player.profile;
    let hms = |t: u64| format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60);
    ui.text_ex(&format!("{}: {}", f.player.name, f.player.rating), 121.0, 978.0, 30.0, c, Align::Left, Some(400.0), false);
    for (i, l) in [format!("{} Plays", p.plays), format!("{} PlayTime", hms(p.gameplay_seconds)), format!("{} Arrows Smashed", p.taps)].iter().enumerate() {
        ui.text_ex(l, 121.0, 1007.0 + i as f32 * 23.5, 19.0, c, Align::Left, Some(380.0), false);
    }
    ui.text_ex(f.judge, 520.0, 1051.0, 22.0, c, Align::Left, None, false);
    if let Some((name, badge)) = f.player.dan {
        dan_mark(ui, name, badge, 520.0, 1002.0, 58.0, 24.0, c, Align::Left, 330.0);
    }
    ui.text_ex(f.player.status, 955.0, 978.0, 24.0, c, Align::Center, Some(460.0), false);
    ui.text_ex(&format!("Wasted Human Cycles: {}", hms(f.session as u64)), 955.0, 1050.0, 24.0, c, Align::Center, None, false);
    let right = w - 8.0;
    ui.text_ex(crate::online::CLIENT_VERSION, right, 978.0, 21.0, c, Align::Right, None, false);
    let refresh = ui.link("Refresh Songs", right, 1002.0, 19.0, c, Align::Right, None, false);
    ui.text_ex(&format!("Songs Loaded: {}", f.songs), right, 1026.0, 19.0, c, Align::Right, None, false);
    ui.text_ex(&chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), right, 1052.0, 24.0, c, Align::Right, None, false);
    refresh
}

/// Rebirth's buttons, top right, and what each is called.
pub const ICONS: [(&str, &str); 6] = [
    ("Rebirth/searchIcon.png", "Search"),
    ("Rebirth/random.png", "Random Song"),
    ("Rebirth/packdownloads.png", "Packs"),
    ("Rebirth/gameinfoandhelp.png", "Help"),
    ("Rebirth/settings.png", "Settings"),
    ("Rebirth/exit.png", "Exit"),
];

/// Rebirth's player info bar. Returns the button clicked, or
/// `ICONS.len()` for the avatar.
pub fn rebirth_frame(ui: &Ui, f: &Frame, on: Option<usize>) -> Option<usize> {
    let w = ui.w();
    let mut hit = None;
    ui.rect(0.0, 0.0, w, 109.0, hex(0x111111));
    match f.player.avatar {
        Some(t) => ui.image_cover(t, 0.0, 0.0, 109.0, 109.0, WHITE),
        None => ui.rect(0.0, 0.0, 109.0, 109.0, hex(0x444444)),
    }
    if ui.clicked(0.0, 0.0, 109.0, 109.0) {
        hit = Some(ICONS.len());
    }
    if let Some(t) = ui.pic(if f.player.online { "Rebirth/loggedin.png" } else { "Rebirth/loggedout.png" }) {
        ui.image(&t, 76.0, 76.0, 32.0, 32.0, WHITE);
    }
    let p = f.player.profile;
    let t = p.gameplay_seconds;
    ui.text_ex(f.player.name, 117.0, 24.0, 23.0, TEXT, Align::Left, Some(230.0), false);
    for (i, l) in [format!("{} plays", p.plays), format!("{} arrows smashed", p.taps), format!("{:02}:{:02}:{:02} playtime", t / 3600, t / 60 % 60, t % 60)].iter().enumerate() {
        ui.text_ex(l, 117.0, 48.0 + i as f32 * 23.0, 23.0, TEXT, Align::Left, Some(230.0), false);
    }
    ui.text_ex("Player Rating:", 360.0, 21.0, 25.0, TEXT, Align::Left, None, false);
    ui.text_ex(f.player.rating, 363.0, 53.0, 25.0, TEXT, Align::Left, Some(220.0), false);
    if let Some((name, badge)) = f.player.dan {
        ui.text_ex("Player Dan:", 600.0, 21.0, 25.0, TEXT, Align::Left, None, false);
        dan_mark(ui, name, badge, 600.0, 62.0, 50.0, 25.0, TEXT, Align::Left, 320.0);
    }
    ui.text_ex(crate::online::CLIENT_VERSION, w - 6.0, 10.0, 14.0, TEXT, Align::Right, None, false);
    for (i, ((pic, name), from_right)) in ICONS.iter().zip([465.0, 389.0, 305.0, 224.0, 146.0, 63.0]).enumerate() {
        let (cx, size) = (w - from_right, 38.0);
        let (x, y) = (cx - 28.0, 26.0);
        // only Exit works on the results
        let dead = f.results.is_some() && i + 1 < ICONS.len();
        let hot = !dead && ui.hover(x, y, 56.0, 56.0);
        if let Some(t) = ui.pic(pic) {
            let h = size * t.height() / t.width().max(1.0);
            ui.image(&t, cx - size / 2.0, 54.0 - h / 2.0, size, h, alpha(WHITE, if dead { 0.4 } else if hot { 0.6 } else { 1.0 }));
        }
        if on == Some(i) {
            ui.rect(cx - 22.0, 92.0, 44.0, 3.0, WHITE);
        }
        if hot {
            ui.text_ex(name, cx, 98.0, 18.0, TEXT, Align::Center, None, false);
        }
        if !dead && ui.clicked(x, y, 56.0, 56.0) {
            hit = Some(i);
        }
    }
    hit
}

/// The open (or current) pack over Rebirth's wheel. True: clicked.
pub fn rebirth_header(ui: &Ui, b: &WheelBox, name: &str, count: usize, average: Option<f32>, banner: Option<&Texture2D>) -> bool {
    let k = b.w / 883.0;
    ui.rect(b.x, 109.0, b.w, 111.0, hex(0x111111));
    if let Some(t) = banner {
        ui.image_cover(t, b.x, 109.0, 352.0 * k, 110.0, WHITE);
    }
    let (x, max) = (b.x + 371.0 * k, b.w - 381.0 * k);
    ui.text_ex(name, x, 143.0, 43.0, TEXT, Align::Left, Some(max), false);
    let avg = average.map(|a| format!(" (Average MSD: {a:.2})")).unwrap_or_default();
    ui.text_ex(&format!("{count} Songs{avg}"), x, 189.0, 38.0, TEXT, Align::Left, Some(max), false);
    ui.clicked(b.x, 109.0, b.w, 110.0)
}

/// Both themes' grade colours.
pub fn grade_color(g: &str) -> Color {
    let (key, own) = match g.trim_end_matches([':', '.']) {
        "AAAAA" => ("grades.AAAAA", 0xffffff),
        "AAAA" => ("grades.AAAA", 0x66ccff),
        "AAA" => ("grades.AAA", 0xeebb00),
        "AA" => ("grades.AA", 0x66cc66),
        "A" => ("grades.A", 0xda5757),
        "B" => ("grades.B", 0x5b78bb),
        "C" => ("grades.C", 0xc97bff),
        "D" => ("grades.D", 0x8c6239),
        _ => return FAINT,
    };
    get(key, hex(own))
}
