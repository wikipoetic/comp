//! comp's Dans tab: the dan search (Scripts/41 comp_dansearch.lua and the
//! DanSearchPanel in BGAnimations/ScreenSelectMusic decorations/default.lua).
//!
//! The panel sits where the song panel is, like comp's. comp filters the
//! wheel with the result; here the charts found are listed on the left
//! instead, and picking one jumps to it on song select (at the rate it
//! was found at, for an any-rate search). Dans come from the dan index
//! (dans.rs): comp's Cache/comp_dan_index.db plus what the port rates in
//! the background.

use crate::config::GameConfig;
use crate::dans::{self, Dans};
use crate::library::Library;
use crate::ui::{self, alpha, diff_color, spaced, Align, Ui, DIM, FAINT, LINE, SURFACE, SURFACE2, TEXT};
use macroquad::prelude::*;
use std::collections::HashMap;
use std::path::PathBuf;

const TOP: f32 = 110.0;
const PAD: f32 = 28.0;
const ITEM_H: f32 = 84.0;

/// DS.VARIANTS: name, dan range around the level
const VARIANTS: [(&str, f32, f32); 6] = [("Any", -0.5, 0.5), ("--", -0.5, -0.3), ("-", -0.3, -0.1), ("=", -0.1, 0.1), ("+", 0.1, 0.3), ("++", 0.3, 0.5)];
/// DS.SKILLS: name, tile, LN family
const SKILLS: [(&str, Option<&str>, bool); 6] = [("Any", None, false), ("Speed", Some("speed"), false), ("Stamina", Some("stamina"), false), ("Tech", Some("tech"), false), ("Jack", Some("jack"), false), ("LN", None, true)];
/// DS.ANY_RATE
const ANY_RATE: (f32, f32, f32) = (0.7, 2.0, 0.05);
const LEVEL_LABELS: [&str; 20] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "Alpha", "Beta", "Gamma", "Delta", "Eps", "Zeta", "Eta", "Theta", "Iota", "Kappa"];

/// What a Dans/Lookup frame asks of the menu.
#[derive(Default)]
pub struct ViewOut {
    pub back: bool,
    pub pick: Option<Pick>,
    pub toast: Option<(String, bool)>,
    /// stop or resume rating the library
    pub index_toggle: bool,
}

/// Go to this chart on song select.
pub struct Pick {
    pub song: usize,
    pub difficulty: String,
    pub rate: Option<f32>,
}

/// A chart the search found.
struct Found {
    song: usize,
    difficulty: String,
    rate: f32,
    dan: f32,
    ln: bool,
    tile: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq)]
struct Query {
    level: usize,
    variant: usize,
    skill: usize,
    any_rate: bool,
    rate_bits: u32,
}

pub struct DanView {
    /// 1-based dan level
    level: usize,
    variant: usize,
    skill: usize,
    any_rate: bool,
    results: Option<Vec<Found>>,
    songs: usize,
    searched: Option<Query>,
    cursor: usize,
    /// library 4K charts / of them in comp's index, when last counted
    progress: (usize, usize, usize),
}

impl Default for DanView {
    fn default() -> Self {
        Self::new()
    }
}

/// Pressed, or held past the repeat delay (one step every 40 ms).
pub(crate) fn repeat(keys: &[KeyCode]) -> bool {
    use std::cell::RefCell;
    thread_local!(static HELD: RefCell<HashMap<KeyCode, (f64, f64)>> = RefCell::new(HashMap::new()));
    let now = get_time();
    HELD.with(|h| {
        let mut h = h.borrow_mut();
        let mut fire = false;
        for &k in keys {
            if is_key_pressed(k) {
                h.insert(k, (now, now));
                fire = true;
            } else if is_key_down(k) {
                if let Some((since, last)) = h.get_mut(&k) {
                    if now - *since > 0.35 && now - *last > 0.04 {
                        *last = now;
                        fire = true;
                    }
                }
            } else {
                h.remove(&k);
            }
        }
        fire
    })
}

pub(crate) fn pressed(keys: &[KeyCode]) -> bool {
    keys.iter().any(|k| is_key_pressed(*k))
}

pub(crate) fn with(base: KeyCode, extra: &[KeyCode]) -> Vec<KeyCode> {
    let mut v = vec![base];
    v.extend_from_slice(extra);
    v
}

/// comp's buttons: SURFACE2, accent tint under the mouse. True when clicked.
pub(crate) fn button(ui: &Ui, x: f32, y: f32, w: f32, h: f32, label: &str) -> bool {
    let hot = ui.hover(x, y, w, h);
    ui.rect(x, y, w, h, if hot { alpha(ui.accent, 0.3) } else { SURFACE2 });
    ui.text_ex(label, x + w / 2.0, y + h / 2.0 + 1.0, 17.0, TEXT, Align::Center, Some(w - 8.0), false);
    hot && is_mouse_button_pressed(MouseButton::Left)
}

impl DanView {
    pub fn new() -> Self {
        DanView { level: 7, variant: 0, skill: 0, any_rate: true, results: None, songs: 0, searched: None, cursor: 0, progress: (usize::MAX, 0, 0) }
    }

    /// A search filters what Dans lists ("Dans •" in comp's nav).
    pub fn active(&self) -> bool {
        self.results.is_some()
    }

    fn ln(&self) -> bool {
        SKILLS[self.skill].2
    }

    fn max_level(&self) -> usize {
        if self.ln() {
            17
        } else {
            20
        }
    }

    /// DS.range
    fn range(&self) -> (f32, f32) {
        let v = VARIANTS[self.variant];
        let level = self.level.clamp(1, self.max_level()) as f32;
        (level + v.1, level + v.2)
    }

    /// DS.danText: "7th+", "LN 12"
    fn dan_text(&self) -> String {
        let level = self.level.clamp(1, self.max_level());
        let mut name = dans::name_at(level as f32, self.ln());
        let v = VARIANTS[self.variant].0;
        if v != "Any" && v != "=" {
            name.push_str(v);
        }
        name
    }

    /// DS.label
    fn label(&self, rate: f32) -> String {
        let sk = SKILLS[self.skill];
        let skill = if sk.1.is_some() { format!(" {}", sk.0) } else { String::new() };
        format!("{}{skill} · {}", self.dan_text(), if self.any_rate { "any rate".to_string() } else { ui::rate_text(rate) })
    }

    fn query(&self, rate: f32) -> Query {
        Query { level: self.level, variant: self.variant, skill: self.skill, any_rate: self.any_rate, rate_bits: if self.any_rate { 0 } else { rate.to_bits() } }
    }

    /// The library's 4K charts: (song, chartkey, difficulty, MSD table), wheel order.
    fn charts(lib: &Library) -> Vec<(usize, &str, &str, &[[f32; 8]])> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for songs in &lib.by_pack {
            for &si in songs {
                if let Some(Ok(m)) = &lib.songs[si].meta {
                    for c in m.charts.iter().filter(|c| c.steps_type.eq_ignore_ascii_case("dance-single")) {
                        if !c.key.is_empty() && seen.insert(c.key.as_str()) {
                            out.push((si, c.key.as_str(), c.difficulty.as_str(), c.msd.as_slice()));
                        }
                    }
                }
            }
        }
        out
    }

    /// DS.apply: run the search
    fn apply(&mut self, lib: &Library, d: &Dans, rate: f32) -> (String, bool) {
        let idx = d.index();
        if idx.len() == 0 {
            self.results = None;
            return ("The dan index is still empty: it fills in the background".into(), true);
        }
        let (lo, hi) = self.range();
        let sk = SKILLS[self.skill];
        let want = sk.1.map(dans::tile_bit).unwrap_or(0);
        let (rmin, rmax) = if self.any_rate { (ANY_RATE.0, ANY_RATE.1) } else { (rate, rate) };
        let mut found = Vec::new();
        for (si, key, diff, msd) in Self::charts(lib) {
            if let Some((r, dan, tile)) = idx.search_chart(key, msd, sk.2, lo, hi, want, rmin, rmax, ANY_RATE.2) {
                found.push(Found { song: si, difficulty: diff.to_string(), rate: r, dan, ln: sk.2, tile });
            }
        }
        let mut songs: Vec<usize> = found.iter().map(|f| f.song).collect();
        songs.dedup();
        self.songs = songs.len();
        let n = found.len();
        self.results = Some(found);
        self.searched = Some(self.query(rate));
        self.cursor = 0;
        if n > 0 {
            (format!("{n} charts in {} songs", self.songs), false)
        } else {
            let filling = self.progress.1 < self.progress.0 && self.progress.0 != usize::MAX;
            (format!("No charts found{}", if filling { " yet (the index is still filling)" } else { "" }), false)
        }
    }

    fn clear(&mut self) {
        self.results = None;
        self.searched = None;
        self.songs = 0;
        self.cursor = 0;
    }

    fn pick(&self) -> Option<Pick> {
        let f = self.results.as_ref()?.get(self.cursor)?;
        let any = self.searched.map_or(self.any_rate, |q| q.any_rate);
        Some(Pick { song: f.song, difficulty: f.difficulty.clone(), rate: any.then_some(f.rate) })
    }

    pub fn frame(&mut self, ui: &mut Ui, cfg: &GameConfig, lib: &Library, d: &Dans, rate: f32) -> ViewOut {
        let mut out = ViewOut::default();
        let km = &cfg.keymap;
        // the index count (CompDanIndexStep's)
        let p = d.index_progress();
        self.progress = (p.total, p.indexed, lib.loaded);

        // ---- input
        let n = self.results.as_ref().map_or(0, |r| r.len());
        let w = ui.w();
        let list_w = 0.43 * w;
        let list_top = TOP + 64.0;
        let rows_fit = ((1080.0 - list_top - PAD - 40.0) / ITEM_H).floor().max(1.0) as usize;
        let first = self.cursor.saturating_sub(rows_fit / 2).min(n.saturating_sub(rows_fit));
        if repeat(&with(KeyCode::Left, &km.menu_left)) {
            self.level = self.level.saturating_sub(1).max(1);
        }
        if repeat(&with(KeyCode::Right, &km.menu_right)) {
            self.level = (self.level + 1).min(self.max_level());
        }
        let wheel = mouse_wheel().1;
        let over_list = ui.hover(PAD, list_top, list_w, 1080.0 - list_top);
        if n > 0 {
            if repeat(&with(KeyCode::Up, &km.menu_up)) || (wheel > 0.0 && over_list) {
                self.cursor = self.cursor.saturating_sub(1);
            }
            if repeat(&with(KeyCode::Down, &km.menu_down)) || (wheel < 0.0 && over_list) {
                self.cursor = (self.cursor + 1).min(n - 1);
            }
            if repeat(&[KeyCode::PageUp]) {
                self.cursor = self.cursor.saturating_sub(rows_fit);
            }
            if repeat(&[KeyCode::PageDown]) {
                self.cursor = (self.cursor + rows_fit).min(n - 1);
            }
            if is_key_pressed(KeyCode::Home) {
                self.cursor = 0;
            }
            if is_key_pressed(KeyCode::End) {
                self.cursor = n - 1;
            }
        }
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        if is_key_pressed(KeyCode::V) {
            self.variant = (self.variant + if shift { VARIANTS.len() - 1 } else { 1 }) % VARIANTS.len();
        }
        if is_key_pressed(KeyCode::S) {
            self.skill = (self.skill + if shift { SKILLS.len() - 1 } else { 1 }) % SKILLS.len();
            self.level = self.level.min(self.max_level());
        }
        if is_key_pressed(KeyCode::R) {
            self.any_rate = !self.any_rate;
        }
        if is_key_pressed(KeyCode::Delete) || is_key_pressed(KeyCode::Backspace) {
            self.clear();
        }
        let mut search = false;
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) || pressed(&km.start) {
            // the same search again picks the chart under the cursor
            if n > 0 && self.searched == Some(self.query(rate)) {
                out.pick = self.pick();
            } else {
                search = true;
            }
        }
        if is_key_pressed(KeyCode::Escape) || pressed(&km.back) {
            out.back = true;
        }
        // a click on the list: select, a second one picks
        if is_mouse_button_pressed(MouseButton::Left) && over_list && n > 0 {
            let (_, my) = mouse_position();
            let k = ((my / ui.s - list_top) / ITEM_H).floor() as usize + first;
            if k < n {
                if k == self.cursor {
                    out.pick = self.pick();
                }
                self.cursor = k;
            }
        }

        // textures: banners of the rows shown, the choice's and rows' badges
        let (lo, hi) = self.range();
        let choice_badge = d.badge_at((lo + hi) / 2.0, self.ln());
        let mut tex: HashMap<PathBuf, Texture2D> = HashMap::new();
        let mut want = vec![choice_badge.clone()];
        if let Some(r) = &self.results {
            for f in r.iter().skip(first).take(rows_fit) {
                want.push(d.badge_at(f.dan, f.ln));
                if let Some(Ok(m)) = &lib.songs[f.song].meta {
                    want.extend(m.banner.clone());
                }
            }
        }
        for p in want {
            if let Some(t) = ui.images.get(&p) {
                tex.insert(p, t);
            }
        }
        let ui = &*ui;

        // ---- the list (where comp's filtered wheel is)
        ui.rect(PAD, TOP + 12.0, list_w, 40.0, alpha(SURFACE2, 0.97));
        ui.rect(PAD, TOP + 12.0, 4.0, 40.0, ui.accent);
        let head = match &self.results {
            Some(r) => format!("dans  ·  {}", self.searched.map(|_| self.label(rate)).unwrap_or_default() + &format!("  ·  {} charts", r.len())),
            None => "dans  ·  pick a dan on the right and search".to_string(),
        };
        ui.text_ex(&head, PAD + 18.0, TOP + 32.0, 16.0, TEXT, Align::Left, Some(list_w - 36.0), false);
        match &self.results {
            None => {
                ui.text_ex("Charts of the dan you search for show here; Enter or a click on one goes to it.", PAD + 18.0, list_top + 40.0, 15.0, DIM, Align::Left, Some(list_w - 36.0), false);
            }
            Some(r) if r.is_empty() => {
                ui.text_ex("No charts found.", PAD + 18.0, list_top + 40.0, 15.0, DIM, Align::Left, None, false);
            }
            Some(r) => {
                for (k, f) in r.iter().enumerate().skip(first).take(rows_fit) {
                    let y = list_top + (k - first) as f32 * ITEM_H;
                    let cur = k == self.cursor;
                    let hot = ui.hover(PAD, y, list_w, ITEM_H - 6.0);
                    let e = &lib.songs[f.song];
                    ui.rect(PAD, y, list_w, ITEM_H - 6.0, if cur { alpha(ui.accent, 0.14) } else if hot { alpha(SURFACE2, 0.95) } else { alpha(SURFACE, 0.92) });
                    ui.rect(PAD, y, 4.0, ITEM_H - 6.0, if cur { ui.accent } else { diff_color(&f.difficulty) });
                    let bx = PAD + 14.0;
                    let by = y + (ITEM_H - 6.0) / 2.0 - 22.0;
                    match e.meta.as_ref().and_then(|m| m.as_ref().ok()).and_then(|m| m.banner.as_ref()).and_then(|b| tex.get(b)) {
                        Some(t) => ui.image_cover(t, bx, by, 140.0, 44.0, WHITE),
                        None => ui.rect(bx, by, 140.0, 44.0, SURFACE2),
                    }
                    let tx = PAD + 170.0;
                    let tmax = list_w - 170.0 - 230.0;
                    let mid = y + (ITEM_H - 6.0) / 2.0;
                    ui.text_ex(e.title(), tx, mid - 13.0, 19.0, TEXT, Align::Left, Some(tmax), false);
                    ui.text_ex(&format!("{}  ·  {}", e.artist(), f.difficulty), tx, mid + 15.0, 14.0, DIM, Align::Left, Some(tmax), false);
                    let rx = PAD + list_w - 120.0;
                    if let Some(t) = tex.get(&d.badge_at(f.dan, f.ln)) {
                        let bh = ITEM_H * 0.5;
                        let bw = bh * t.width() / t.height().max(1.0);
                        ui.image(t, rx - 40.0 - bw / 2.0, mid - bh / 2.0, bw, bh, WHITE);
                    }
                    ui.text_ex(&dans::name_at(f.dan, f.ln), rx, mid - 12.0, 17.0, TEXT, Align::Left, Some(104.0), false);
                    let tile = f.tile.map(|t| dans::TILE_NAMES.iter().zip(dans::TILES).chain(dans::LN_TILE_NAMES.iter().zip(dans::LN_TILES)).find(|(_, id)| *id == t).map(|(n, _)| *n).unwrap_or(t));
                    let sub = format!("{}{:.2}  ·  {}", tile.map(|t| format!("{t}  ·  ")).unwrap_or_default(), f.dan, ui::rate_text(f.rate));
                    ui.text_ex(&sub, rx, mid + 14.0, 13.0, DIM, Align::Left, Some(108.0), false);
                }
            }
        }
        ui.text_ex("←/→ dan   ·   V variant   ·   S skillset   ·   R rate   ·   Enter search, again: go to the chart   ·   Del clear   ·   Esc back", PAD, 1080.0 - PAD, 13.0, FAINT, Align::Left, Some(list_w), false);

        // ---- the panel
        let px = PAD + list_w + 24.0;
        let pw = w - px - PAD;
        let py = TOP + PAD;
        let ph = 1080.0 - TOP - 2.0 * PAD;
        let inner = pw - 48.0;
        let x = px + 24.0;
        ui.rect(px, py, pw, ph, alpha(SURFACE, 0.96));
        ui.rect(px, py, 48.0, 3.0, ui.accent);
        ui.large("Dan search", x, py + 36.0, 28.0, TEXT, Align::Left, Some(inner));
        ui.text_ex("Charts of a dan, at your rate or at any rate from 0.7x to 2.0x, for one skill or all.", x, py + 70.0, 14.0, DIM, Align::Left, Some(inner), false);

        // a row of chips: returns the one clicked
        let chip_row = |y: f32, title: &str, labels: &[String], on: &dyn Fn(usize) -> bool, cw: f32| -> Option<usize> {
            let mut hit = None;
            if !title.is_empty() {
                ui.text_ex(&spaced(title), x, py + y, 12.0, DIM, Align::Left, None, false);
            }
            let (gap, ch) = (6.0, 40.0);
            for (i, label) in labels.iter().enumerate() {
                let cx = x + i as f32 * (cw + gap);
                let cy = py + y + 18.0;
                let is_on = on(i);
                let hot = ui.hover(cx, cy, cw, ch);
                ui.rect(cx, cy, cw, ch, if is_on { alpha(ui.accent, 0.28) } else if hot { alpha(SURFACE2, 0.7) } else { SURFACE2 });
                ui.rect(cx, cy, cw, 3.0, if is_on { ui.accent } else { SURFACE2 });
                ui.text_ex(label, cx + cw / 2.0, cy + ch / 2.0 + 1.0, 15.0, if is_on { TEXT } else { DIM }, Align::Center, Some(cw - 8.0), false);
                if hot && is_mouse_button_pressed(MouseButton::Left) {
                    hit = Some(i);
                }
            }
            hit
        };
        let level_w = (inner - 6.0 * 9.0) / 10.0;
        let ln = self.ln();
        for row in 0..2 {
            let labels: Vec<String> = (1..=10)
                .map(|i| {
                    let level = row * 10 + i;
                    if ln {
                        if level <= 17 { format!("LN {level}") } else { String::new() }
                    } else {
                        LEVEL_LABELS[level - 1].to_string()
                    }
                })
                .collect();
            let lv = self.level;
            if let Some(i) = chip_row(112.0 + row as f32 * 64.0, if row == 0 { "Dan" } else { "" }, &labels, &|i| lv == row * 10 + i + 1, level_w) {
                if row * 10 + i < self.max_level() {
                    self.level = row * 10 + i + 1;
                }
            }
        }
        let six_w = (inner - 6.0 * 5.0) / 6.0;
        let v_labels: Vec<String> = VARIANTS.iter().map(|v| match v.0 {
            "=" => "Exact".to_string(),
            "Any" => "Any variant".to_string(),
            s => s.to_string(),
        }).collect();
        let var = self.variant;
        if let Some(i) = chip_row(240.0, "Variant", &v_labels, &|i| var == i, six_w) {
            self.variant = i;
        }
        let s_labels: Vec<String> = SKILLS.iter().map(|s| s.0.to_string()).collect();
        let sk = self.skill;
        if let Some(i) = chip_row(324.0, "Skillset", &s_labels, &|i| sk == i, six_w) {
            self.skill = i;
            self.level = self.level.min(self.max_level());
        }
        let r_labels = [format!("Any rate ({}-{})", ui::rate_text(ANY_RATE.0), ui::rate_text(ANY_RATE.1)), format!("Current rate ({})", ui::rate_text(rate))];
        let any = self.any_rate;
        if let Some(i) = chip_row(408.0, "Rate", &r_labels, &|i| (i == 0) == any, (inner - 6.0) / 2.0) {
            self.any_rate = i == 0;
        }

        // what will be searched, and the buttons
        let sum_y = py + 500.0;
        ui.rect(x, sum_y - 8.0, inner, 1.0, LINE);
        let (lo, hi) = self.range();
        let mut tx = x;
        if let Some(t) = tex.get(&choice_badge) {
            let bh = 80.0;
            let bw = bh * t.width() / t.height().max(1.0);
            ui.image(t, x, sum_y + 56.0 - bh / 2.0, bw, bh, WHITE);
            tx = x + 96.0;
        }
        let sk = SKILLS[self.skill];
        let choice = format!("{}{}", self.dan_text(), if sk.1.is_some() { format!("  ·  {}", sk.0) } else { String::new() });
        ui.large(&choice, tx, sum_y + 40.0, 26.0, ui.accent, Align::Left, Some(inner * 0.5));
        let at = if self.any_rate { "any rate".to_string() } else { format!("at {}", ui::rate_text(rate)) };
        ui.text_ex(&format!("dan {lo:.1} to {hi:.1}  ·  {at}"), tx, sum_y + 74.0, 14.0, DIM, Align::Left, Some(inner * 0.5), false);
        if button(ui, x + inner - 330.0, sum_y + 32.0, 180.0, 48.0, "Search") {
            search = true;
        }
        if button(ui, x + inner - 140.0, sum_y + 32.0, 164.0, 48.0, "Clear") {
            self.clear();
        }
        let status = match &self.results {
            Some(r) => format!("Showing {} charts in {} songs: {}", r.len(), self.songs, self.label(rate)),
            None => "No dan search on: pick a dan and press Search".to_string(),
        };
        ui.text_ex(&status, x, sum_y + 130.0, 16.0, TEXT, Align::Left, Some(inner), false);
        let (total, indexed, _) = self.progress;
        let p = d.index_progress();
        // DS.progressText
        let index_text = if total == 0 {
            "Starting the dan index…".to_string()
        } else if indexed >= total {
            format!("Dan index complete · {total} charts")
        } else if !p.enabled {
            format!("Dan index {indexed} / {total} charts ({}%) · stopped", indexed * 100 / total.max(1))
        } else {
            format!("Dan index {indexed} / {total} charts ({}%) · results grow while it fills ({} workers)", indexed * 100 / total.max(1), p.workers)
        };
        if indexed < total && button(ui, x + inner - 140.0, sum_y + 150.0, 140.0, 34.0, if p.enabled { "Stop index" } else { "Resume index" }) {
            out.index_toggle = true;
        }
        ui.text_ex(&index_text, x, sum_y + 172.0, 14.0, DIM, Align::Left, Some(inner - 160.0), false);
        ui.rect(x, sum_y + 190.0, inner, 4.0, SURFACE2);
        ui.rect(x, sum_y + 190.0, inner * (indexed as f32 / total.max(1) as f32).min(1.0), 4.0, ui.accent);
        ui.text_ex("A chart found at another rate switches to it when you pick it; the song panel then shows its exact dan.", x, py + ph - 60.0, 13.0, FAINT, Align::Left, Some(inner), false);
        ui.text_ex("Dans between 0.7x, 1.0x, 1.3x, 1.6x and 2.0x are estimated from the chart's MSD.", x, py + ph - 34.0, 13.0, FAINT, Align::Left, Some(inner), false);

        if search {
            out.toast = Some(self.apply(lib, d, rate));
        }
        out
    }
}
