//! comp's Stats screen (BGAnimations/ScreenCompStats overlay.lua and
//! _comp stats insights.lua): an overview page (profile card, dan estimate,
//! totals, rating over time, skillsets, activity, sessions, column timing)
//! and "Top plays & tips". Drawn under the port's top bar instead of comp's
//! own header; layout numbers are comp's, in 1080p units.
//!
//! Tab page   Left/Right period or category   Up/Down skillset
//! 1 CSV  2 JSON  3 HTML   F6 profile   Esc back

use crate::config::GameConfig;
use crate::dans::Dans;
use crate::stats::{self, Data, Estimate, SKILL_NAMES};
use crate::ui::{alpha, spaced, Align, Ui, BAD, DIM, FAINT, GOOD, LINE, SURFACE, SURFACE2, TEXT};
use macroquad::prelude::*;
use std::sync::Arc;

/// what menu.rs passes in each frame
pub struct Ctx<'a> {
    pub cfg: &'a GameConfig,
    pub dans: &'a Dans,
    pub store: &'a stats::Store,
    /// card name and rating line ("#12   24.31" online)
    pub name: String,
    pub online_rating: Option<String>,
    /// top of the content (under the port's top bar)
    pub top: f32,
}

pub enum Out {
    Stay,
    Back,
    Stats,
    Profile,
    Toast(String, bool),
}

const PAD: f32 = 28.0;
const GAP: f32 = 20.0;
const TAB_H: f32 = 48.0;

// ---------------------------------------------------------------- comp_ui bits

/// U.panel: a surface with the accent tick and a spaced label
pub fn panel(ui: &Ui, x: f32, y: f32, w: f32, h: f32, label: Option<&str>) {
    ui.rect(x, y, w, h, SURFACE);
    ui.rect(x, y, 48f32.min(w * 0.2), 3.0, ui.accent);
    if let Some(l) = label {
        ui.text(&spaced(l), x + 18.0, y + 26.0, 14.0, DIM);
    }
}

/// U.bar
/// U.radar: one axis per label, the first pointing up, clockwise; values
/// as a fraction of the biggest * 1.1, the weakest in BAD.
#[allow(clippy::too_many_arguments)]
pub fn radar(ui: &Ui, cx: f32, cy: f32, r: f32, labels: &[&str], values: &[Option<f32>], weakest: Option<usize>, zoom: f32) {
    let n = labels.len();
    if n < 3 {
        return;
    }
    let s = ui.s;
    let at = |i: usize, f: f32| {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / n as f32;
        ((cx + a.cos() * r * f) * s, (cy + a.sin() * r * f) * s)
    };
    let line = 1.5f32.max(1.0) * s;
    for k in 1..=4 {
        let f = k as f32 / 4.0;
        let c = alpha(ui.color(LINE), if k == 4 { 1.0 } else { 0.7 });
        for i in 0..n {
            let (a, b) = (at(i, f), at((i + 1) % n, f));
            draw_line(a.0, a.1, b.0, b.1, line, c);
        }
    }
    for i in 0..n {
        let p = at(i, 1.0);
        draw_line(cx * s, cy * s, p.0, p.1, line, alpha(ui.color(LINE), 0.7));
    }
    let max = (values.iter().flatten().fold(0.0f32, |a, &b| a.max(b)) * 1.1).max(1e-9);
    let pts: Vec<(f32, f32)> = (0..n).map(|i| at(i, (values.get(i).copied().flatten().unwrap_or(0.0) / max).clamp(0.0, 1.0))).collect();
    let fill = alpha(ui.accent, 0.28);
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        draw_triangle(vec2(cx * s, cy * s), vec2(a.0, a.1), vec2(b.0, b.1), fill);
    }
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        draw_line(a.0, a.1, b.0, b.1, line * 1.5, ui.accent);
    }
    let d = 3.0 * s;
    for (i, p) in pts.iter().enumerate() {
        draw_rectangle(p.0 - d, p.1 - d, d * 2.0, d * 2.0, if weakest == Some(i) { ui.color(BAD) } else { ui.accent });
    }
    // labels just outside the web, aligned away from the centre
    for (i, label) in labels.iter().enumerate() {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / n as f32;
        let (dx, dy) = (a.cos(), a.sin());
        let (x, y) = (cx + dx * (r + 10.0), cy + dy * (r + 10.0));
        let align = if dx.abs() < 0.3 { Align::Center } else if dx > 0.0 { Align::Left } else { Align::Right };
        let lh = zoom * 1.3;
        let oy = if dy.abs() < 0.3 { -lh / 2.0 } else if dy < 0.0 { -lh * 2.0 } else { 0.0 };
        let v = values.get(i).copied().flatten().map(|v| format!("{v:.2}")).unwrap_or_else(|| "-".into());
        ui.text_ex(label, x, y + oy + lh * 0.5, zoom, if weakest == Some(i) { BAD } else { DIM }, align, None, false);
        ui.text_ex(&v, x, y + oy + lh * 1.5, zoom, TEXT, align, None, false);
    }
}

pub fn bar(ui: &Ui, x: f32, y: f32, w: f32, h: f32, frac: f32, color: Color) {
    ui.rect(x, y, w, h, SURFACE2);
    ui.rect(x, y, frac.clamp(0.0, 1.0) * w, h, color);
}

/// Text wrapped to `w`, top at `y`. Returns the lines drawn.
pub fn wrapped(ui: &Ui, t: &str, x: f32, y: f32, w: f32, size: f32, color: Color, max_lines: usize) -> usize {
    let lh = size * 1.4;
    let mut line = String::new();
    let mut n = 0;
    let flush = |line: &mut String, n: &mut usize| {
        if *n < max_lines && !line.is_empty() {
            ui.text(line, x, y + size * 0.6 + *n as f32 * lh, size, color);
        }
        *n += 1;
        line.clear();
    };
    for word in t.split(' ') {
        let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && ui.measure(&candidate, size, false) > w {
            flush(&mut line, &mut n);
            line = word.to_string();
        } else {
            line = candidate;
        }
    }
    flush(&mut line, &mut n);
    n.min(max_lines)
}

fn pressed(keys: &[KeyCode]) -> bool {
    keys.iter().any(|k| is_key_pressed(*k))
}

pub fn ctrl() -> bool {
    is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl)
}

/// "Loading" while the store builds (and rates scores with MinaCalc).
pub fn draw_loading(ui: &Ui, store: &stats::Store, x: f32, y: f32) {
    let (done, total) = store.progress();
    let msg = if total > 0 { format!("Rating your scores with MinaCalc ({done} of {total})...") } else { "Reading your scores...".to_string() };
    ui.text(&msg, x, y, 18.0, DIM);
}

// ---------------------------------------------------------------- screen

pub struct StatsScreen {
    pub page: usize,
    period: usize,
    skill: usize,
    category: usize,
    /// worked out once per data build
    derived: Option<(Arc<Data>, Estimate, crate::profile_screen::Achievements)>,
    pick_gen: usize,
}

impl Default for StatsScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl StatsScreen {
    pub fn new() -> Self {
        StatsScreen { page: 0, period: 0, skill: 0, category: 0, derived: None, pick_gen: 0 }
    }

    fn refresh(&mut self, ctx: &Ctx) {
        let Some(d) = ctx.store.data() else { return };
        let pick = crate::profile_screen::PICK_GEN.load(std::sync::atomic::Ordering::Relaxed);
        if self.pick_gen == pick && self.derived.as_ref().is_some_and(|(old, _, _)| Arc::ptr_eq(old, &d)) {
            return;
        }
        self.pick_gen = pick;
        let est = stats::estimate(&d.plays, ctx.dans, None);
        let ach = crate::profile_screen::Achievements::evaluate(ctx.cfg, &d, &est);
        self.derived = Some((d, est, ach));
    }

    pub fn frame(&mut self, ui: &mut Ui, ctx: &Ctx) -> Out {
        self.refresh(ctx);
        let km = &ctx.cfg.keymap;
        let left = is_key_pressed(KeyCode::Left) || pressed(&km.menu_left);
        let right = is_key_pressed(KeyCode::Right) || pressed(&km.menu_right);
        let up = is_key_pressed(KeyCode::Up) || pressed(&km.menu_up);
        let down = is_key_pressed(KeyCode::Down) || pressed(&km.menu_down);
        let mut out = Out::Stay;
        if is_key_pressed(KeyCode::Escape) || pressed(&km.back) {
            return Out::Back;
        }
        if is_key_pressed(KeyCode::Tab) {
            self.page = 1 - self.page;
        }
        let n_cat = stats::CATEGORIES.len();
        if self.page == 1 {
            if left {
                self.category = (self.category + n_cat - 1) % n_cat;
            }
            if right {
                self.category = (self.category + 1) % n_cat;
            }
        } else {
            if left {
                self.period = (self.period + 2) % 3;
            }
            if right {
                self.period = (self.period + 1) % 3;
            }
            if up {
                self.skill = (self.skill + 7) % 8;
            }
            if down {
                self.skill = (self.skill + 1) % 8;
            }
        }
        if is_key_pressed(KeyCode::F6) {
            return Out::Profile;
        }
        if !ctrl() {
            for (k, which) in [(KeyCode::Key1, 0), (KeyCode::Key2, 1), (KeyCode::Key3, 2)] {
                if is_key_pressed(k) {
                    out = self.export(ctx, ui, which);
                }
            }
        }

        let w = ui.w();
        let top = ctx.top;
        // page tabs (comp draws them in its header)
        for (i, name) in ["Overview", "Top plays & tips"].iter().enumerate() {
            let tw = 210.0;
            let x = PAD + i as f32 * (tw + 8.0);
            let on = self.page == i;
            let hot = on || ui.hover(x, top, tw, TAB_H);
            ui.text_ex(name, x + tw / 2.0, top + TAB_H / 2.0, 17.0, if hot { TEXT } else { DIM }, Align::Center, None, false);
            if on {
                ui.rect(x + tw * 0.15, top + TAB_H - 6.0, tw * 0.7, 3.0, ui.accent);
            }
            if ui.clicked(x, top, tw, TAB_H) {
                self.page = i;
            }
        }
        ui.text_ex(
            "Tab page   Left/Right period or category   Up/Down skillset   1 CSV  2 JSON  3 HTML   F6 profile   Esc back",
            w - PAD,
            top + TAB_H / 2.0,
            14.0,
            FAINT,
            Align::Right,
            Some(w - PAD * 2.0 - 2.0 * 218.0 - 20.0),
            false,
        );
        let body = top + TAB_H + GAP;
        let Some((d, est, ach)) = self.derived.take() else {
            draw_loading(ui, ctx.store, PAD, body + 40.0);
            return out;
        };
        if self.page == 0 {
            if let Some(o) = self.overview(ui, ctx, &d, &est, &ach, body) {
                out = o;
            }
        } else {
            self.insights(ui, &d, &est, body);
        }
        if ctx.store.loading() {
            ui.text_ex("updating...", w - PAD, body - GAP / 2.0, 12.0, FAINT, Align::Right, None, false);
        }
        self.derived = Some((d, est, ach));
        out
    }

    fn export(&self, ctx: &Ctx, ui: &Ui, which: usize) -> Out {
        let Some((d, est, _)) = &self.derived else { return Out::Toast("Stats are still loading".into(), true) };
        let name = &ctx.cfg.profile.display_name;
        let c = ui.accent;
        let accent = format!("#{:02x}{:02x}{:02x}", (c.r * 255.0) as u8, (c.g * 255.0) as u8, (c.b * 255.0) as u8);
        let r = match which {
            0 => stats::export_csv(d, name),
            1 => stats::export_json(d, name),
            _ => stats::export_html(d, name, &accent, est),
        };
        match r {
            Ok(p) => Out::Toast(format!("Saved {}", p.display()), false),
            Err(e) => Out::Toast(format!("Export failed: {e:#}"), true),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn overview(&mut self, ui: &mut Ui, ctx: &Ctx, d: &Data, est: &Estimate, ach: &crate::profile_screen::Achievements, y1: f32) -> Option<Out> {
        let mut out = None;
        let w = ui.w();
        let h1 = 200.0;
        let card_w = w * 0.42;
        crate::profile_screen::draw_card(ui, ctx, d, est, ach, PAD, y1, card_w, h1);

        // the dan panel
        let dan_x = PAD + card_w + GAP;
        let dan_w = w * 0.33;
        panel(ui, dan_x, y1, dan_w, h1, Some("Dan estimate · 4K"));
        let badge_h = h1 * 0.56;
        let text_x = dan_x + 24.0 + badge_h * 1.15;
        match est.dan {
            Some(dan) => {
                let fam = est.family.clone().unwrap_or_else(|| "rice".into());
                if let Some(t) = ui.images.get(&stats::dan_badge(ctx.dans, dan, &fam)) {
                    let bw = badge_h * t.width() / t.height().max(1.0);
                    ui.image(&t, dan_x + 18.0 + badge_h * 0.55 - bw / 2.0, y1 + h1 * 0.58 - badge_h / 2.0, bw, badge_h, WHITE);
                }
                ui.large(&stats::dan_name(dan, &fam), text_x, y1 + h1 * 0.5, 36.0, ui.accent, Align::Left, Some(dan_w * 0.3));
                ui.text_ex(&format!("{dan:.2} · {} clears", est.clears), text_x, y1 + h1 * 0.72, 13.0, DIM, Align::Left, Some(dan_w * 0.3), false);
            }
            None => {
                ui.large("No dan yet", text_x, y1 + h1 * 0.5, 36.0, ui.accent, Align::Left, Some(dan_w * 0.3));
                ui.text_ex(&format!("{} clears counted, 4 needed", est.clears), text_x, y1 + h1 * 0.72, 13.0, DIM, Align::Left, Some(dan_w * 0.3), false);
            }
        }
        // the four tiles as a web
        let values: Vec<Option<f32>> = est.tiles.iter().map(|t| t.value).collect();
        radar(ui, dan_x + dan_w * 0.8, y1 + h1 * 0.56, h1 * 0.25, &stats::TILE_NAMES, &values, est.weakest, 12.0);

        // totals
        let num_x = dan_x + dan_w + GAP;
        let num_w = w - num_x - PAD;
        panel(ui, num_x, y1, num_w, h1, Some("Totals"));
        let s = &d.summary;
        let totals = [
            ("Plays", stats::fmt_count(s.plays as f64)),
            ("Time in songs", stats::format_duration(s.seconds)),
            ("Time in game", stats::format_duration(stats::total_runtime())),
            ("Mean Wife3", stats::format_percent(s.mean_wife)),
            ("Charts", stats::fmt_count(s.charts as f64)),
        ];
        const COLS: usize = 3;
        for (i, (label, value)) in totals.iter().enumerate() {
            let x = num_x + 18.0 + (i % COLS) as f32 * (num_w / COLS as f32);
            let y = y1 + 72.0 + (i / COLS) as f32 * 66.0;
            ui.large(value, x, y, 26.0, TEXT, Align::Left, Some(num_w / COLS as f32 - 24.0));
            ui.text(label, x, y + 28.0, 13.0, DIM);
        }

        // row 2: rating graph and skillsets
        let h3 = 250.0;
        let y2 = y1 + h1 + GAP;
        let h2 = (1080.0 - PAD - h3 - GAP - y2).max(200.0);
        let graph_w = w * 0.64;
        panel(ui, PAD, y2, graph_w, h2, None);
        let (gx, gy) = (PAD + 70.0, y2 + 90.0);
        let (gw, gh) = (graph_w - 100.0, h2 - 140.0);
        let series = d.rating_series(self.period, self.skill);
        ui.text(&format!("{} rating", SKILL_NAMES[self.skill]), PAD + 18.0, y2 + 36.0, 22.0, TEXT);
        let period_label = format!("by {}   (Left/Right)", stats::PERIODS[self.period].0.to_lowercase());
        ui.text(&period_label, PAD + 18.0, y2 + 64.0, 14.0, DIM);
        if ui.clicked(PAD + 18.0, y2 + 54.0, ui.measure(&period_label, 14.0, false), 20.0) {
            self.period = (self.period + 1) % 3;
        }
        for i in 0..=4 {
            ui.rect(gx, gy + gh * i as f32 / 4.0, gw, 1.0, LINE);
        }
        if series.is_empty() {
            ui.text_ex("Play a few charts to see your rating over time", gx + gw / 2.0, gy + gh / 2.0, 16.0, DIM, Align::Center, None, false);
        } else {
            let lo0 = series.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            let hi0 = series.iter().map(|p| p.1).fold(f32::MIN, f32::max);
            let span = (hi0 - lo0).max(1.0);
            let (lo, hi) = ((lo0 - span * 0.1).max(0.0), hi0 + span * 0.1);
            let n = series.len();
            let pt = |i: usize, v: f32| {
                let x = gx + if n == 1 { gw / 2.0 } else { i as f32 / (n - 1) as f32 * gw };
                (x, gy + gh - (v - lo) / (hi - lo) * gh)
            };
            let acc = ui.accent;
            let s = ui.s;
            if n > 1 {
                let mut verts = Vec::with_capacity(n * 2);
                let mut idx: Vec<u16> = Vec::new();
                for (i, p) in series.iter().enumerate() {
                    let (x, y) = pt(i, p.1);
                    verts.push(macroquad::models::Vertex::new(x * s, y * s, 0.0, 0.0, 0.0, alpha(acc, 0.25)));
                    verts.push(macroquad::models::Vertex::new(x * s, (gy + gh) * s, 0.0, 0.0, 0.0, alpha(acc, 0.02)));
                    if i > 0 && verts.len() < 60000 {
                        let b = (i * 2) as u16;
                        idx.extend_from_slice(&[b - 2, b - 1, b, b - 1, b + 1, b]);
                    }
                }
                if verts.len() < 60000 {
                    macroquad::models::draw_mesh(&macroquad::models::Mesh { vertices: verts, indices: idx, texture: None });
                }
                for i in 1..n {
                    let (x0, y0) = pt(i - 1, series[i - 1].1);
                    let (x1, y1) = pt(i, series[i].1);
                    draw_line(x0 * s, y0 * s, x1 * s, y1 * s, 2.0, acc);
                }
            } else {
                let (x, y) = pt(0, series[0].1);
                draw_circle(x * s, y * s, 3.0, acc);
            }
            for i in 0..=4 {
                let v = lo + (hi - lo) * (4 - i) as f32 / 4.0;
                ui.text_ex(&format!("{v:.1}"), gx - 10.0, gy + gh * i as f32 / 4.0, 12.0, FAINT, Align::Right, None, false);
            }
            ui.text(&series[0].0, gx, gy + gh + 20.0, 12.0, FAINT);
            ui.text_ex(&series[n - 1].0, gx + gw, gy + gh + 20.0, 12.0, FAINT, Align::Right, None, false);
            let (first, last) = (series[0].1, series[n - 1].1);
            ui.large(&format!("{last:.2}"), PAD + graph_w - 18.0, y2 + 38.0, 34.0, acc, Align::Right, None);
            let dv = last - first;
            ui.text_ex(&format!("{}{dv:.2} since {}", if dv >= 0.0 { "+" } else { "" }, series[0].0), PAD + graph_w - 18.0, y2 + 68.0, 14.0, if dv >= 0.0 { GOOD } else { BAD }, Align::Right, None, false);
        }

        let sk_x = PAD + graph_w + GAP;
        let sk_w = w - sk_x - PAD;
        panel(ui, sk_x, y2, sk_w, h2, Some("Skillsets"));
        let latest = d.rating;
        let top_skill = latest.iter().cloned().fold(0.0, f32::max);
        let step = (h2 - 80.0) / 8.0;
        for (i, name) in SKILL_NAMES.iter().enumerate() {
            let y = y2 + 66.0 + i as f32 * step;
            let x = sk_x + 18.0;
            ui.text(name, x, y, 16.0, TEXT);
            ui.text_ex(&if d.ratings.is_empty() { "-".into() } else { format!("{:.2}", latest[i]) }, x + sk_w - 36.0, y, 16.0, TEXT, Align::Right, None, false);
            bar(ui, x, y + 14.0, sk_w - 36.0, 6.0, latest[i] / (top_skill * 1.05).max(1.0), if i == 0 { TEXT } else { ui.accent });
            if ui.clicked(sk_x, y - step / 2.0 + 6.0, sk_w, step) {
                self.skill = i;
            }
        }
        ui.rect(sk_x, y2 + 72.0 + self.skill as f32 * step - 17.0, 3.0, 34.0, ui.accent);

        // row 3: activity, sessions, column timing
        let y3 = y2 + h2 + GAP;
        let heat_w = w * 0.34;
        panel(ui, PAD, y3, heat_w, h3, Some("Activity · 26 weeks"));
        {
            let today = stats::day_number(chrono::Local::now().timestamp());
            let wd = chrono::Datelike::weekday(&chrono::Local::now()).num_days_from_sunday() as i32;
            let (cols, rows) = (26, 7);
            let step = ((heat_w - 36.0) / cols as f32).min((h3 - 64.0) / rows as f32);
            let cell = step * 0.84;
            let start = today - wd - (cols - 1) * 7;
            let maxn = (start..=today).filter_map(|k| d.days.get(&k)).copied().max().unwrap_or(1).max(1);
            for c in 0..cols {
                for r in 0..rows {
                    let day = start + c * 7 + r;
                    if day > today {
                        continue;
                    }
                    let n = d.days.get(&day).copied().unwrap_or(0);
                    let col = if n == 0 { SURFACE2 } else { alpha(ui.accent, 0.25 + 0.75 * (n as f32 / maxn as f32).min(1.0)) };
                    let (x, y) = (PAD + 18.0 + c as f32 * step, y3 + 50.0 + r as f32 * step);
                    ui.rect(x, y, cell, cell, col);
                    if n > 0 && ui.hover(x, y, cell, cell) {
                        let date = chrono::NaiveDate::from_num_days_from_ce_opt(day).map(|d| d.to_string()).unwrap_or_default();
                        ui.text_ex(&format!("{date}: {n} plays"), PAD + heat_w - 18.0, y3 + 26.0, 12.0, TEXT, Align::Right, None, false);
                    }
                }
            }
        }
        let ses_x = PAD + heat_w + GAP;
        let ses_w = w * 0.34;
        panel(ui, ses_x, y3, ses_w, h3, Some("Sessions"));
        let row_h = (h3 - 56.0) / 6.0;
        for (i, s) in d.sessions.iter().take(6).enumerate() {
            let y = y3 + 48.0 + i as f32 * row_h + row_h / 2.0;
            ui.text(&stats::format_date(s.start), ses_x + 18.0, y, 14.0, TEXT);
            ui.text_ex(&format!("{} plays · {}", s.plays, stats::format_duration(s.seconds as f64)), ses_x + ses_w * 0.45, y, 14.0, DIM, Align::Left, Some(ses_w * 0.4), false);
            let g = s.gain.unwrap_or(0.0);
            ui.text_ex(&format!("{g:+.2}"), ses_x + ses_w - 18.0, y, 15.0, if g > 0.004 { GOOD } else { DIM }, Align::Right, None, false);
        }
        if d.sessions.is_empty() {
            ui.text("No sessions yet", ses_x + 18.0, y3 + 70.0, 14.0, DIM);
        }
        let col_x = ses_x + ses_w + GAP;
        let col_w = w - col_x - PAD;
        panel(ui, col_x, y3, col_w, h3, Some("Timing · 4K columns"));
        if d.columns.is_empty() {
            ui.text_ex("Recorded from your next 4K plays", col_x + 18.0, y3 + 70.0, 14.0, DIM, Align::Left, Some(col_w - 36.0), false);
        } else {
            let slot = (col_w - 36.0) / 4.0;
            let range = (h3 - 100.0) / 2.0;
            let mid = y3 + 52.0 + range;
            ui.rect(col_x + 18.0, mid, col_w - 36.0, 1.0, LINE);
            for c in &d.columns {
                let m = c.mean;
                let hgt = range.min(m.abs() / 15.0 * range);
                let x = col_x + 18.0 + c.col as f32 * slot + slot * 0.25;
                ui.rect(x, if m >= 0.0 { mid - hgt } else { mid }, slot * 0.5, hgt.max(1.0), if m >= 0.0 { ui.accent } else { DIM });
                ui.text_ex(&format!("{m:+.1}"), x + slot * 0.25, y3 + h3 - 30.0, 13.0, TEXT, Align::Center, None, false);
            }
            ui.text_ex("ms · up = late", col_x + col_w - 18.0, y3 + 26.0, 12.0, FAINT, Align::Right, None, false);
        }
        if ui.clicked(PAD, y1, card_w, h1) {
            out = Some(Out::Profile);
        }
        out
    }

    fn insights(&mut self, ui: &Ui, d: &Data, est: &Estimate, top: f32) {
        let w = ui.w();
        let ph = 1080.0 - top - PAD;
        let list_w = w * 0.56;
        let tip_x = PAD + list_w + GAP;
        let tip_w = w - tip_x - PAD;
        let cats = &stats::CATEGORIES;

        panel(ui, PAD, top, list_w, ph, Some("Top plays"));
        let per_row = 7;
        let chip_gap = 6.0;
        let chip_w = (list_w - 36.0 - chip_gap * (per_row - 1) as f32) / per_row as f32;
        let chip_h = 36.0;
        for (i, (_, name)) in cats.iter().enumerate() {
            let x = PAD + 18.0 + (i % per_row) as f32 * (chip_w + chip_gap);
            let y = top + 48.0 + (i / per_row) as f32 * (chip_h + chip_gap);
            let on = self.category == i;
            let hot = ui.hover(x, y, chip_w, chip_h);
            ui.rect(x, y, chip_w, chip_h, if on { alpha(ui.accent, 0.28) } else if hot { alpha(ui.accent, 0.12) } else { SURFACE2 });
            ui.text_ex(name, x + chip_w / 2.0, y + chip_h / 2.0 + 1.0, 14.0, if on { TEXT } else { DIM }, Align::Center, Some(chip_w - 8.0), false);
            if ui.clicked(x, y, chip_w, chip_h) {
                self.category = i;
            }
        }
        let rows_top = top + 48.0 + 2.0 * (chip_h + chip_gap) + 26.0;
        let row_h = 40.0;
        let n_rows = (((top + ph - rows_top - 20.0) / row_h).floor() as i32 - 1).clamp(1, 20) as usize;
        let (c_rank, c_title, c_rate, c_wife, c_value, c_date) = (18.0, 64.0, list_w * 0.62, list_w * 0.72, list_w * 0.86, list_w - 18.0);
        let kind = stats::category_kind(self.category);
        let value_head = match kind {
            stats::Kind::Dan(_) => "Credit",
            stats::Kind::Msd => "MSD",
            stats::Kind::Ssr(_) => "SSR",
        };
        for (x, t, a) in [(c_rank, "#", Align::Left), (c_title, "Chart", Align::Left), (c_rate, "Rate", Align::Left), (c_wife, "Wife3", Align::Left), (c_value, value_head, Align::Left), (c_date, "Date", Align::Right)] {
            ui.text_ex(&spaced(t), PAD + x, rows_top, 12.0, DIM, a, None, false);
        }
        ui.rect(PAD + 18.0, rows_top + 14.0, list_w - 36.0, 1.0, LINE);
        let rows = stats::top_plays(d, self.category, n_rows, est);
        for (i, r) in rows.iter().enumerate() {
            let i1 = i + 1;
            let y = rows_top + 14.0 + i1 as f32 * row_h - row_h / 2.0 + 4.0;
            if i1 % 2 == 0 {
                ui.rect(PAD + 18.0, y - row_h / 2.0 + 2.0, list_w - 36.0, row_h - 4.0, alpha(SURFACE2, 0.5));
            }
            let p = &d.plays[r.play];
            ui.text(&i1.to_string(), PAD + c_rank + 8.0, y, 15.0, FAINT);
            let title = if p.difficulty.is_empty() { p.title.clone() } else { format!("{}  ·  {}", p.title, p.difficulty) };
            ui.text_ex(&title, PAD + c_title, y, 16.0, TEXT, Align::Left, Some(c_rate - c_title - 16.0), false);
            ui.text(&crate::ui::rate_text(p.rate), PAD + c_rate, y, 15.0, DIM);
            ui.text(&stats::format_percent(Some(p.wife_j4)), PAD + c_wife, y, 15.0, TEXT);
            let v = match kind {
                stats::Kind::Dan(_) => format!("{}  {:.2}", stats::dan_name(r.value, "rice"), r.value),
                _ => format!("{:.2}", r.value),
            };
            ui.text_ex(&v, PAD + c_value, y, 16.0, ui.accent, Align::Left, Some((c_date - c_value - 70.0).max(40.0)), false);
            ui.text_ex(&stats::format_date(p.unix)[..10.min(stats::format_date(p.unix).len())], PAD + c_date, y, 13.0, FAINT, Align::Right, None, false);
        }
        if rows.is_empty() {
            let msg = if matches!(kind, stats::Kind::Dan(_)) { "No clears count toward this tile yet: 96% (osu!) on a chart with this skill counts" } else { "No plays yet" };
            ui.text_ex(msg, PAD + 18.0, rows_top + 50.0, 15.0, DIM, Align::Left, Some(list_w - 36.0), false);
        }

        // tips
        panel(ui, tip_x, top, tip_w, ph, Some("Where to improve"));
        let card_gap = 12.0;
        let card_h = 150.0;
        let n_cards = (((ph - 60.0) / (card_h + card_gap)).floor() as usize).max(1);
        let text_w = tip_w - 60.0;
        let tips = stats::tips(d, est);
        for (i, t) in tips.iter().take(n_cards).enumerate() {
            let (x, y) = (tip_x + 18.0, top + 48.0 + i as f32 * (card_h + card_gap));
            ui.rect(x, y, tip_w - 36.0, card_h, SURFACE2);
            ui.rect(x, y, 3.0, card_h, ui.accent);
            ui.text_ex(&t.title, x + 18.0, y + 24.0, 18.0, TEXT, Align::Left, Some(text_w - 20.0), false);
            wrapped(ui, &t.text, x + 18.0, y + 44.0, text_w, 14.0, DIM, 5);
        }
        if tips.is_empty() {
            ui.text_ex("Nothing stands out: keep playing and check back", tip_x + 18.0, top + 70.0, 15.0, DIM, Align::Left, Some(tip_w - 36.0), false);
        }
    }
}
