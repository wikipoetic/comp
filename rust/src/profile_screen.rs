//! comp's Profile screen (BGAnimations/ScreenCompProfile overlay.lua) and
//! its achievements, badges and profile card (Scripts/35 comp_profile.lua).
//!
//! Achievements are worked out from every play the stats store has. comp
//! remembers when a tier was first seen in the profile's compProfile.lua;
//! the port reads that (never writes it) and keeps its own first-seen times
//! and featured badges in %LOCALAPPDATA%\etterna-rs\profile_<id>.ini.
//!
//! Up/Down pick a group, Enter shows/hides its badge on your card,
//! F5 stats, Esc back.

use crate::config::GameConfig;
use crate::stats::{self, Data, Estimate};
use crate::stats_screen::{bar, panel, Ctx, Out};
use crate::ui::{alpha, hex, Align, Ui, DIM, GOOD, SURFACE, SURFACE2, TEXT};
use macroquad::prelude::*;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

/// bronze, silver, gold, platinum, diamond, then pink and white
const TIER_COLORS: [u32; 7] = [0xC98A5A, 0xC8CDD6, 0xE8C35A, 0x8EE3D8, 0xB9A6FF, 0xFF8FB1, 0xFFFFFF];
const DAN_SHORT: [&str; 15] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "Al", "Be", "Ga", "De", "Ep"];
const DAN_LONG: [&str; 15] = ["1st", "2nd", "3rd", "4th", "5th", "6th", "7th", "8th", "9th", "10th", "Alpha", "Beta", "Gamma", "Delta", "Epsilon"];

#[derive(Clone, Copy)]
enum Label {
    Count,
    Plain,
    Dan,
    Hours,
    Rate,
    Minutes,
}

pub struct Group {
    pub key: &'static str,
    pub name: &'static str,
    desc: &'static str,
    tiers: &'static [f64],
    label: Label,
}

/// P.GROUPS
pub const GROUPS: [Group; 14] = [
    Group { key: "notes", name: "Arrow Smasher", desc: "Hit %s notes", tiers: &[1000.0, 10000.0, 50000.0, 100000.0, 250000.0, 500000.0, 1000000.0, 2500000.0, 5000000.0, 10000000.0], label: Label::Count },
    Group { key: "skill", name: "Skilled", desc: "Score a %s on any chart (score rating)", tiers: &[5.0, 10.0, 15.0, 20.0, 25.0, 28.0, 30.0, 32.0, 35.0, 38.0, 40.0], label: Label::Plain },
    Group { key: "rating", name: "Rated", desc: "Reach %s total rating", tiers: &[5.0, 10.0, 15.0, 20.0, 25.0, 28.0, 30.0, 32.0, 35.0, 38.0], label: Label::Plain },
    Group { key: "dan", name: "Dan", desc: "Reach %s dan (4K estimate)", tiers: &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0], label: Label::Dan },
    Group { key: "plays", name: "Regular", desc: "Play %s times", tiers: &[10.0, 100.0, 500.0, 1000.0, 2500.0, 5000.0, 10000.0], label: Label::Count },
    Group { key: "hours", name: "Dedicated", desc: "Play for %s hours", tiers: &[1.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0], label: Label::Hours },
    Group { key: "aa", name: "Clean", desc: "Get %s AA grades (93%+)", tiers: &[1.0, 10.0, 50.0, 100.0, 250.0, 500.0], label: Label::Count },
    Group { key: "aaa", name: "Precise", desc: "Get %s AAA grades (99.75%+)", tiers: &[1.0, 5.0, 25.0, 100.0, 250.0], label: Label::Count },
    Group { key: "aaaa", name: "Flawless", desc: "Get %s AAAA grades (99.955%+)", tiers: &[1.0, 5.0, 25.0], label: Label::Count },
    Group { key: "fc", name: "Full Combo", desc: "Full combo %s charts (no Good, Bad or Miss)", tiers: &[1.0, 10.0, 50.0, 100.0, 250.0, 500.0], label: Label::Count },
    Group { key: "combo", name: "Combo", desc: "Reach a %s combo", tiers: &[100.0, 250.0, 500.0, 1000.0, 2000.0, 3000.0, 5000.0], label: Label::Count },
    Group { key: "rate", name: "Rate Pusher", desc: "Clear a chart at %s", tiers: &[1.2, 1.5, 1.8, 2.0, 2.5], label: Label::Rate },
    Group { key: "marathon", name: "Marathon", desc: "Clear a chart lasting %s minutes", tiers: &[3.0, 5.0, 8.0, 12.0], label: Label::Minutes },
    Group { key: "daily", name: "Grinder", desc: "Play %s charts in one day", tiers: &[25.0, 50.0, 100.0, 200.0], label: Label::Count },
];

/// Lua's tostring of a number: integers without ".0"
fn num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn label(l: Label, v: f64, long: bool) -> String {
    match l {
        Label::Count => stats::fmt_count(v),
        Label::Plain => num(v),
        Label::Dan => {
            let i = (v as usize).clamp(1, 15) - 1;
            if long { DAN_LONG[i] } else { DAN_SHORT[i] }.to_string()
        }
        Label::Hours => format!("{}h", num(v)),
        Label::Rate => format!("{}x", num(v)),
        Label::Minutes => format!("{}m", num(v)),
    }
}

#[derive(Debug, Clone)]
pub struct Ach {
    pub group: usize,
    /// 1-based
    pub tier: usize,
    pub threshold: f64,
    pub value: f64,
    pub unlocked: bool,
    pub when: Option<i64>,
    pub label: String,
    pub desc: String,
}

impl Ach {
    /// P.tierColor: a group's tiers spread over the colours, the top tier gets the last
    pub fn color(&self) -> Color {
        let n = GROUPS[self.group].tiers.len();
        let idx = (((self.tier - 1) as f32 / (n.max(2) - 1) as f32 * (TIER_COLORS.len() - 1) as f32 + 0.5).floor() as usize).min(TIER_COLORS.len() - 1);
        hex(TIER_COLORS[idx])
    }
}

/// The port's own per-profile file (comp's compProfile.lua stays untouched).
fn own_path(cfg: &GameConfig) -> PathBuf {
    crate::config::overrides::data_dir().join(format!("profile_{}.ini", cfg.profile.id))
}

fn read_own(cfg: &GameConfig) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    if let Ok(t) = std::fs::read_to_string(own_path(cfg)) {
        for line in t.lines() {
            if let Some((k, v)) = line.split_once('=') {
                m.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    m
}

fn write_own(cfg: &GameConfig, m: &BTreeMap<String, String>) {
    let path = own_path(cfg);
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let body: String = m.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    let tmp = path.with_extension("ini.tmp");
    if std::fs::write(&tmp, body).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

/// comp's compProfile.lua value for a key (read-only)
fn comp_setting(cfg: &GameConfig, key: &str) -> Option<String> {
    let p = cfg.profile.dir.join("comp_settings").join("compProfile.lua");
    let text = crate::config::read_text(p).ok()?;
    match crate::lua::parse_return(&text)? {
        crate::lua::LuaValue::Table(t) => t.get(key).and_then(|v| v.as_str()).map(str::to_string),
        _ => None,
    }
}

fn parse_times(s: &str) -> BTreeMap<String, i64> {
    s.split(';').filter_map(|p| p.split_once('=')).filter_map(|(k, v)| Some((k.to_string(), v.trim().parse().ok()?))).collect()
}

/// bumped when the featured badges change, so other cards redraw them
pub static PICK_GEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub struct Achievements {
    pub list: Vec<Ach>,
    /// group key -> value
    pub values: [f64; 14],
    /// group keys picked for the card
    pub featured_pick: Vec<String>,
}

impl Achievements {
    /// P.values for every group
    fn values(d: &Data, e: &Estimate) -> [f64; 14] {
        let ok = |p: &&stats::Play| !p.failed;
        let plays = &d.plays;
        let count = |f: &dyn Fn(&stats::Play) -> bool| plays.iter().filter(ok).filter(|p| f(p)).count() as f64;
        let mut daily: std::collections::HashMap<i32, u32> = Default::default();
        for p in plays {
            *daily.entry(stats::day_number(p.unix)).or_default() += 1;
        }
        [
            plays.iter().map(|p| p.judgments[..5].iter().sum::<u32>() as f64).sum(),
            plays.iter().filter(|p| p.valid && !p.failed).filter_map(|p| p.ssr.map(|s| s[0] as f64)).fold(0.0, f64::max),
            d.rating[0] as f64,
            e.dan.map(|v| (v + 0.5).floor() as f64).unwrap_or(0.0),
            plays.len() as f64,
            d.summary.seconds / 3600.0,
            count(&|p| p.wife_j4 >= 0.93),
            count(&|p| p.wife_j4 >= 0.9975),
            count(&|p| p.wife_j4 >= 0.99955),
            count(&|p| p.judgments[3] == 0 && p.judgments[4] == 0 && p.judgments[5] == 0 && p.judgments[..3].iter().sum::<u32>() > 0),
            plays.iter().map(|p| p.max_combo as f64).fold(0.0, f64::max),
            plays.iter().filter(ok).filter(|p| p.rate >= 0.5).map(|p| p.rate as f64).fold(0.0, f64::max),
            plays.iter().filter(ok).map(|p| p.seconds as f64).fold(0.0, f64::max) / 60.0,
            daily.values().copied().max().unwrap_or(0) as f64,
        ]
    }

    /// when an old tier was reached, the first time it's seen (else now)
    fn backfill(d: &Data, key: &str, t: f64) -> i64 {
        let first = |f: &dyn Fn(&stats::Play) -> bool| d.plays.iter().filter(|p| f(p)).map(|p| p.unix).min();
        let r = match key {
            "skill" => first(&|p| p.valid && !p.failed && p.ssr.is_some_and(|s| s[0] as f64 >= t)),
            "rating" => d.ratings.iter().find(|r| r.1[0] as f64 >= t).map(|r| r.0),
            "combo" => first(&|p| p.max_combo as f64 >= t),
            "rate" => first(&|p| !p.failed && p.rate as f64 >= t - 0.0001),
            "marathon" => first(&|p| !p.failed && p.seconds as f64 >= t * 60.0),
            _ => None,
        };
        r.unwrap_or_else(|| chrono::Local::now().timestamp())
    }

    /// P.evaluate: every tier with its state; remembers new unlocks.
    pub fn evaluate(cfg: &GameConfig, d: &Data, e: &Estimate) -> Achievements {
        let values = Self::values(d, e);
        let mut own = read_own(cfg);
        let mut times = parse_times(&comp_setting(cfg, "Achievements").unwrap_or_default());
        times.extend(parse_times(own.get("Achievements").map(String::as_str).unwrap_or("")));
        let mut changed = false;
        let mut list = Vec::new();
        for (gi, g) in GROUPS.iter().enumerate() {
            let value = values[gi];
            for (ti, &t) in g.tiers.iter().enumerate() {
                let id = format!("{}:{}", g.key, num(t));
                let done = value + 1e-9 >= t;
                if done && !times.contains_key(&id) {
                    times.insert(id.clone(), Self::backfill(d, g.key, t));
                    changed = true;
                }
                list.push(Ach {
                    group: gi,
                    tier: ti + 1,
                    threshold: t,
                    value,
                    unlocked: times.contains_key(&id),
                    when: times.get(&id).copied(),
                    label: label(g.label, t, false),
                    desc: g.desc.replace("%s", &label(g.label, t, true)),
                });
            }
        }
        if changed && !d.plays.is_empty() {
            own.insert("Achievements".into(), times.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(";"));
            write_own(cfg, &own);
        }
        let pick = own.get("FeaturedBadges").cloned().or_else(|| comp_setting(cfg, "FeaturedBadges")).unwrap_or_default();
        Achievements { list, values, featured_pick: pick.split(';').filter(|s| !s.is_empty()).map(str::to_string).collect() }
    }

    /// P.badges: the best unlocked tier of each group
    pub fn badges(&self) -> Vec<&Ach> {
        (0..GROUPS.len()).filter_map(|g| self.list.iter().filter(|a| a.group == g && a.unlocked).last()).collect()
    }

    /// P.featured: the player's pick, else the rarest
    pub fn featured(&self, count: usize) -> Vec<&Ach> {
        let badges = self.badges();
        let mut out: Vec<&Ach> = self.featured_pick.iter().filter_map(|k| badges.iter().find(|b| GROUPS[b.group].key == k).copied()).collect();
        if out.is_empty() {
            out = badges;
            out.sort_by(|a, b| {
                let ra = a.tier as f32 / GROUPS[a.group].tiers.len() as f32;
                let rb = b.tier as f32 / GROUPS[b.group].tiers.len() as f32;
                rb.total_cmp(&ra).then(b.tier.cmp(&a.tier))
            });
        }
        out.truncate(count);
        out
    }

    /// P.toggleFeatured (into the port's own file)
    pub fn toggle_featured(&mut self, cfg: &GameConfig, key: &str) {
        let had = self.featured_pick.iter().any(|k| k == key);
        self.featured_pick.retain(|k| k != key);
        if !had {
            self.featured_pick.push(key.to_string());
        }
        while self.featured_pick.len() > 5 {
            self.featured_pick.remove(0);
        }
        let mut own = read_own(cfg);
        own.insert("FeaturedBadges".into(), self.featured_pick.join(";"));
        write_own(cfg, &own);
        PICK_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------- drawing

/// P.badgeActor: a tinted medal with the tier label; locked ones are outlines.
pub fn draw_badge(ui: &mut Ui, cfg: &GameConfig, a: &Ach, cx: f32, cy: f32, size: f32) {
    let g = cfg.game_dir.join("Themes").join("comp").join("Graphics");
    let file = if a.unlocked { "comp badge.png" } else { "comp badge locked.png" };
    let tint = if a.unlocked { a.color() } else { hex(0x3a3a40) };
    match ui.images.get(&g.join(file)) {
        Some(t) => ui.image(&t, cx - size / 2.0, cy - size / 2.0, size, size, tint),
        None => {
            if a.unlocked {
                draw_circle(cx * ui.s, cy * ui.s, size * 0.42 * ui.s, tint);
            } else {
                draw_circle_lines(cx * ui.s, cy * ui.s, size * 0.42 * ui.s, 2.0, tint);
            }
        }
    }
    let c = if a.unlocked { hex(0x141416) } else { hex(0x5a5a62) };
    ui.text_ex(&a.label, cx, cy + size * 0.02, 48.0 * size / 90.0, c, Align::Center, Some(size * 0.6), false);
}

/// P.cardActor (the large form): avatar, name and rating, the dan badge,
/// a stats line and the featured badges. (x, y) is its top left.
#[allow(clippy::too_many_arguments)]
pub fn draw_card(ui: &mut Ui, ctx: &Ctx, d: &Data, e: &Estimate, ach: &Achievements, x: f32, y: f32, w: f32, h: f32) {
    let hp = h;
    let small = hp < 140.0;
    let pad = h * 0.09;
    let av = h - pad * 2.0;
    let badge_count = 5;
    let badge_size = if small { h * 0.42 } else { (h * 0.34).min((w * 0.45) / badge_count as f32) };
    let text_x = pad * 2.0 + av;
    let dan_h = if small { h * 0.46 } else { h * 0.42 };
    let avatar = ctx.cfg.profile.avatar.clone().and_then(|p| ui.images.get(&p));
    let dan_tex = e.dan.and_then(|dan| ui.images.get(&stats::dan_badge(ctx.dans, dan, e.family.as_deref().unwrap_or("rice"))));
    ui.rect(x, y, w, h, SURFACE);
    ui.rect(x, y, 3.0, h, ui.accent);
    match &avatar {
        Some(t) => ui.image_cover(t, x + pad, y + pad, av, av, WHITE),
        None => ui.rect(x + pad, y + pad, av, av, SURFACE2),
    }
    let ty = y + pad + hp * 0.09;
    let size = hp * if small { 0.2 } else { 0.15 };
    let rating = ctx.online_rating.clone().unwrap_or_else(|| {
        if d.ratings.is_empty() {
            format!("{:.2}", ctx.cfg.profile.player_rating.unwrap_or(0.0))
        } else {
            format!("{:.2}", d.rating[0])
        }
    });
    ui.text_ex(&rating, x + w - pad, ty, size, ui.accent, Align::Right, None, false);
    let name = if ctx.name.is_empty() { "Player" } else { &ctx.name };
    ui.text_ex(name, x + text_x, ty, size, TEXT, Align::Left, Some(w - text_x - pad - hp * 0.8), false);
    let dy = y + h * if small { 0.68 } else { 0.52 };
    let dsize = hp * if small { 0.17 } else { 0.13 };
    match (e.dan, dan_tex) {
        (Some(dan), tex) => {
            let mut tx = x + text_x;
            if let Some(t) = tex {
                let dw = dan_h * t.width() / t.height().max(1.0);
                ui.image(&t, tx, dy - dan_h / 2.0, dw, dan_h, WHITE);
                tx += dw + pad * 0.6;
            }
            ui.text(&format!("{} dan", stats::dan_name(dan, e.family.as_deref().unwrap_or("rice"))), tx, dy, dsize, TEXT);
        }
        (None, _) => ui.text("no dan yet", x + text_x, dy, dsize, TEXT),
    }
    let v = &ach.values;
    if !small {
        let line = format!("{} plays   ·   {} notes   ·   {}", stats::fmt_count(v[4]), stats::fmt_count(v[0]), stats::format_duration(v[5] * 3600.0));
        ui.text_ex(&line, x + text_x, y + h - pad - hp * 0.05, hp * 0.085, DIM, Align::Left, Some((w - text_x - pad - badge_count as f32 * badge_size * 1.05).max(40.0)), false);
    }
    let featured: Vec<Ach> = ach.featured(badge_count).into_iter().cloned().collect();
    for (i, a) in featured.iter().enumerate() {
        let by = if small { y + h * 0.68 } else { y + h - pad - badge_size * 0.5 };
        let bx = x + w - pad - badge_size * 0.5 - (badge_count - 1 - i) as f32 * badge_size * 1.04;
        draw_badge(ui, ctx.cfg, a, bx, by, badge_size);
    }
}

pub struct ProfileScreen {
    cursor: usize,
    top: usize,
    derived: Option<(Arc<Data>, Estimate, Achievements)>,
}

impl Default for ProfileScreen {
    fn default() -> Self {
        Self::new()
    }
}

fn pressed(keys: &[KeyCode]) -> bool {
    keys.iter().any(|k| is_key_pressed(*k))
}

impl ProfileScreen {
    pub fn new() -> Self {
        ProfileScreen { cursor: 0, top: 0, derived: None }
    }

    fn refresh(&mut self, ctx: &Ctx) {
        let Some(d) = ctx.store.data() else { return };
        if self.derived.as_ref().is_some_and(|(old, _, _)| Arc::ptr_eq(old, &d)) {
            return;
        }
        let est = stats::estimate(&d.plays, ctx.dans, None);
        let ach = Achievements::evaluate(ctx.cfg, &d, &est);
        self.derived = Some((d, est, ach));
    }

    pub fn frame(&mut self, ui: &mut Ui, ctx: &Ctx) -> Out {
        self.refresh(ctx);
        let km = &ctx.cfg.keymap;
        if is_key_pressed(KeyCode::Escape) || pressed(&km.back) {
            return Out::Back;
        }
        if is_key_pressed(KeyCode::F5) {
            return Out::Stats;
        }
        let n = GROUPS.len();
        let wheel = mouse_wheel().1;
        if is_key_pressed(KeyCode::Up) || pressed(&km.menu_up) || wheel > 0.0 {
            self.cursor = self.cursor.saturating_sub(1);
        }
        if is_key_pressed(KeyCode::Down) || pressed(&km.menu_down) || wheel < 0.0 {
            self.cursor = (self.cursor + 1).min(n - 1);
        }
        let mut toggle = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) || pressed(&km.start);

        let w = ui.w();
        let pad = 28.0;
        let card_h = 200.0;
        let card_y = ctx.top + pad;
        let list_y = card_y + card_h + pad;
        let row_h = 62.0;
        let visible = (((1080.0 - list_y - pad) / row_h).floor() as usize).max(1);
        // mouse: a click picks a row, a click on the picked row features it
        for r in 0..visible.min(n) {
            let gi = self.top + r;
            if gi < n && ui.clicked(pad, list_y + r as f32 * row_h, w - pad * 2.0, row_h - 6.0) {
                if self.cursor == gi {
                    toggle = true;
                } else {
                    self.cursor = gi;
                }
            }
        }
        if self.cursor < self.top {
            self.top = self.cursor;
        }
        if self.cursor >= self.top + visible {
            self.top = self.cursor + 1 - visible;
        }
        let Some((d, est, mut ach)) = self.derived.take() else {
            crate::stats_screen::draw_loading(ui, ctx.store, pad, card_y + 40.0);
            return Out::Stay;
        };
        if toggle {
            ach.toggle_featured(ctx.cfg, GROUPS[self.cursor].key);
        }

        let card_w = w * 0.5;
        draw_card(ui, ctx, &d, &est, &ach, pad, card_y, card_w, card_h);
        let sum_x = pad * 2.0 + card_w;
        let sum_w = w - sum_x - pad;
        panel(ui, sum_x, card_y, sum_w, card_h, Some("Achievements"));
        let unlocked = ach.list.iter().filter(|a| a.unlocked).count();
        ui.large(&unlocked.to_string(), sum_x + 18.0, card_y + 92.0, 64.0, ui.accent, Align::Left, None);
        ui.text(&format!("of {} unlocked   ·   {} badges", ach.list.len(), ach.badges().len()), sum_x + 18.0, card_y + 150.0, 17.0, DIM);
        bar(ui, sum_x + 18.0, card_y + card_h - 28.0, sum_w - 36.0, 6.0, unlocked as f32 / ach.list.len().max(1) as f32, ui.accent);

        let badge_size = 46.0;
        for r in 0..visible {
            let gi = self.top + r;
            if gi >= n {
                break;
            }
            let g = &GROUPS[gi];
            let (x, y) = (pad, list_y + r as f32 * row_h);
            let selected = gi == self.cursor;
            ui.rect(x, y, w - pad * 2.0, row_h - 6.0, if selected { alpha(ui.accent, 0.12) } else { SURFACE });
            if selected {
                ui.rect(x, y, 3.0, row_h - 6.0, ui.accent);
            }
            ui.text(g.name, x + 18.0, y + 18.0, 20.0, TEXT);
            let tiers: Vec<Ach> = ach.list.iter().filter(|a| a.group == gi).cloned().collect();
            let next = tiers.iter().find(|a| !a.unlocked);
            let best = tiers.iter().filter(|a| a.unlocked).last();
            if ach.featured_pick.iter().any(|k| k == g.key) {
                ui.text("on card", x + w * 0.25, y + 18.0, 13.0, ui.accent);
            }
            match next {
                Some(a) => {
                    ui.text_ex(&a.desc, x + 18.0, y + 42.0, 14.0, DIM, Align::Left, Some(w * 0.22), false);
                    let v = a.value;
                    let shown = match g.key {
                        "hours" => format!("{v:.1}"),
                        "rate" => format!("{v:.2}x"),
                        "marathon" => format!("{v:.1}m"),
                        "skill" | "rating" => format!("{v:.2}"),
                        _ => stats::fmt_count(v),
                    };
                    ui.text(&format!("{shown} / {}", a.label), x + w * 0.25, y + 42.0, 14.0, DIM);
                    let prev = best.map(|b| b.threshold).unwrap_or(0.0);
                    bar(ui, x + w * 0.25 + 110.0, y + 38.0, 140.0, 5.0, ((v - prev) / (a.threshold - prev).max(1e-9)) as f32, ui.accent);
                }
                None => {
                    ui.text_ex("Every tier unlocked", x + 18.0, y + 42.0, 14.0, DIM, Align::Left, Some(w * 0.22), false);
                    ui.text("done", x + w * 0.25, y + 42.0, 14.0, DIM);
                    bar(ui, x + w * 0.25 + 110.0, y + 38.0, 140.0, 5.0, 1.0, GOOD);
                }
            }
            for (i, a) in tiers.iter().enumerate().take(15) {
                let bx = x + w * 0.25 + 300.0 + (i as f32 + 0.5) * badge_size * 1.12;
                draw_badge(ui, ctx.cfg, a, bx, y + (row_h - 6.0) / 2.0, badge_size);
                if ui.hover(bx - badge_size / 2.0, y, badge_size, row_h - 6.0) {
                    let when = a.when.map(|t| format!("   ·   {}", stats::format_date(t))).unwrap_or_default();
                    ui.text_ex(&format!("{}{when}", a.desc), w - pad - 18.0, y + 14.0, 12.0, TEXT, Align::Right, None, false);
                }
            }
        }
        ui.text_ex("Up/Down pick   Enter feature badge   F5 stats   Esc back", w - pad, ctx.top + pad / 2.0, 13.0, crate::ui::FAINT, Align::Right, None, false);
        self.derived = Some((d, est, ach));
        Out::Stay
    }
}
