//! The results screens of the Rebirth and 'Til Death looks (comp's own is
//! `game::draw_results`). Both show the same play: `Results` works out what
//! the two share and each look lays it out as its theme does.
use crate::chart::{Chart, NoteKind, Song};
use crate::config::GameConfig;
use crate::game::color_by_msd;
use crate::judge::{self, Tns, Windows};
use crate::look::Kind;
use crate::looks::{self, grade_color};
use crate::play::{HoldResult, PlayState};
use crate::scores::Score;
use crate::ui::{self, alpha, diff_color, diff_short, hex, judge_color, rate_text, Align, Ui, BAD, DIM, TEXT};
use macroquad::prelude::*;

const JUDGMENTS: [&str; 6] = ["Marvelous", "Perfect", "Great", "Good", "Bad", "Miss"];

/// What the screen remembers between frames.
#[derive(Default)]
pub struct View {
    /// the entry of `highlights` lit in the plot
    lit: usize,
    all_rates: bool,
    /// first score listed
    from: usize,
    /// Exit was clicked
    pub leave: bool,
    tip: Option<String>,
    /// the play in numbers, and the judge scale that's for
    sums: Option<(f32, Sums)>,
}

/// The column groups the plot can light: all, the left hand, the right hand,
/// then each column.
fn highlights(columns: usize) -> Vec<Vec<usize>> {
    let mut v: Vec<Vec<usize>> = vec![(0..columns).collect(), (0..columns / 2).collect(), (columns.div_ceil(2)..columns).collect()];
    v.extend((0..columns).map(|c| vec![c]));
    v
}

impl View {
    pub fn highlight(&mut self, by: i32, columns: usize) {
        self.lit = (self.lit as i32 + by).rem_euclid(highlights(columns).len() as i32) as usize;
    }
}

pub struct Results<'a> {
    pub song: &'a Song,
    pub chart: &'a Chart,
    pub rate: f32,
    pub st: &'a PlayState,
    pub cfg: &'a GameConfig,
    /// "Replay" or "Practice"
    pub mode: Option<&'a str>,
    /// what became of the score, and whether that's bad news
    pub status: &'a (String, bool),
    pub scores: &'a [Score],
    /// this play's score, once saved
    pub key: Option<&'a str>,
    pub msd: Option<f32>,
    /// (real seconds since the start, life) at each change
    pub life: &'a [(f32, f32)],
    /// music time those seconds count from
    pub music_t0: f32,
    /// judge scale to show the play at
    pub view_scale: f32,
}

/// The play in numbers, at the judge shown.
struct Sums {
    win: Windows,
    pct: f32,
    grade: &'static str,
    counts: [u32; 6],
    /// (held or avoided, all) of holds, mines, rolls, lifts, fakes
    others: [(u32, u32); 5],
    largest: f32,
    /// combo breaks of the left and the right hand
    breaks: [u32; 2],
    /// longest runs of marvelous, and of perfect or better
    runs: [u32; 2],
    /// hits within half the marvelous window
    ridiculous: u32,
    /// (first second, last second, length) of each combo
    combos: Vec<(f32, f32, u32)>,
}

struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// Cut, not rounded, as Etterna shows it.
fn percent(wife: f32) -> String {
    format!("{:.2}%", (wife * 10000.0).floor() / 100.0)
}

fn ratio(a: u32, b: u32) -> String {
    if b == 0 { format!("{a}:0") } else { format!("{:.1}:1", a as f32 / b as f32) }
}

/// Both themes' clear types with their colours.
fn clear_type(tns: &[u32; 7]) -> (&'static str, Color) {
    let breaks = tns[3] + tns[4] + tns[5];
    let (name, c) = match (breaks, tns[2], tns[1]) {
        (0, 0, 0) => ("MFC", 0x66ccff),
        (0, 0, 1) => ("WF", 0xdddddd),
        (0, 0, 2..=9) => ("SDP", 0xcc8800),
        (0, 0, _) => ("PFC", 0xeeaa00),
        (0, 1, _) => ("BF", 0x999999),
        (0, 2..=9, _) => ("SDG", 0x448844),
        (0, _, _) => ("FC", 0x66cc66),
        (1, _, _) => ("MF", 0xcc6666),
        (2..=9, _, _) => ("SDCB", 0x33bbff),
        _ => ("Clear", 0x33aaff),
    };
    (name, hex(c))
}

/// "2026-12-13 20:01:02" as "December 13th, 2026".
fn long_date(text: &str) -> String {
    use chrono::Datelike;
    let Ok(d) = chrono::NaiveDate::parse_from_str(text.get(..10).unwrap_or(""), "%Y-%m-%d") else { return text.to_string() };
    let n = d.day();
    let th = match (n % 10, n / 10) {
        (_, 1) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{} {n}{th}, {}", d.format("%B"), d.year())
}

/// One of the tips in Rebirth's Scripts/Quotes.lua.
fn random_tip(cfg: &GameConfig) -> String {
    let file = std::fs::read_to_string(cfg.game_dir.join("Themes/Rebirth/Scripts/Quotes.lua")).unwrap_or_default();
    let tips: Vec<&str> = file
        .lines()
        .skip_while(|l| !l.contains("local Tips = {"))
        .skip(1)
        .take_while(|l| l.trim() != "}")
        .filter_map(|l| l.trim().strip_prefix('"')?.rsplit_once('"').map(|t| t.0))
        .collect();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as usize);
    tips.get(now % tips.len().max(1)).map(|t| format!("TIP: {t}")).unwrap_or_default()
}

impl Results<'_> {
    fn sums(&self) -> Sums {
        let s = &self.st.stats;
        let rejudged = (self.view_scale - self.st.windows.scale).abs() > 0.005;
        let win = if rejudged { Windows::at_scale(self.view_scale) } else { self.st.windows };
        let pct = if rejudged { s.wife_at(self.view_scale) } else { s.wife_percent() };
        let counts = if rejudged { crate::replay::Replay::from_stats(s).judgments_at(self.view_scale) } else { s.tns[..6].try_into().unwrap() };
        let grade = judge::grade(pct, self.cfg.prefs.use_mid_grades).1;
        let mut out = Sums { win, pct, grade, counts, others: [(0, 0); 5], largest: 0.0, breaks: [0; 2], runs: [0; 2], ridiculous: 0, combos: Vec::new() };
        let (mut marv, mut perf) = (0, 0);
        let mut combo: Option<(f32, f32, u32)> = None;
        // notes are in time order, whatever order they were hit in
        for n in &self.st.notes {
            let other = match n.kind {
                NoteKind::Hold { roll, .. } => Some((if roll { 2 } else { 0 }, n.hold.as_ref().is_some_and(|h| matches!(h.result, Some(HoldResult::Held))))),
                NoteKind::Mine => Some((1, n.tns != Some(Tns::HitMine))),
                NoteKind::Lift => Some((3, n.tns.is_some_and(|t| t != Tns::Miss))),
                NoteKind::Fake => Some((4, false)),
                _ => None,
            };
            if let Some((i, good)) = other {
                out.others[i].1 += 1;
                out.others[i].0 += good as u32;
            }
            let Some(tns) = n.tns.filter(|_| n.judgable && n.kind.is_scored_tap()) else { continue };
            let off = n.offset.unwrap_or(1.0);
            let miss = tns == Tns::Miss || off.abs() >= 1.0;
            let j = if miss { 5 } else { win.judge(off).map_or(5, |j| j.index().min(5)) };
            if !miss {
                if off.abs() > out.largest.abs() {
                    out.largest = off;
                }
                out.ridiculous += (off.abs() <= win.w[0] / 2.0) as u32;
            }
            marv = if j == 0 { marv + 1 } else { 0 };
            perf = if j <= 1 { perf + 1 } else { 0 };
            out.runs = [out.runs[0].max(marv), out.runs[1].max(perf)];
            if j >= 3 {
                // an odd style's middle column belongs to neither hand
                match (2 * n.col + 1).cmp(&self.st.columns) {
                    std::cmp::Ordering::Less => out.breaks[0] += 1,
                    std::cmp::Ordering::Greater => out.breaks[1] += 1,
                    std::cmp::Ordering::Equal => {}
                }
                out.combos.extend(combo.take());
            } else {
                let c = combo.get_or_insert((n.time, n.time, 0));
                c.1 = n.time;
                c.2 += 1;
            }
        }
        out.combos.extend(combo);
        out
    }

    /// The saved play's SSR.
    fn ssr(&self) -> Option<f32> {
        let key = self.key?;
        self.scores.iter().find(|s| s.key == key)?.overall
    }

    /// A listed score's grade; its file only has the tier's number.
    fn grade(&self, s: &Score) -> &'static str {
        judge::grade(s.wife, self.cfg.prefs.use_mid_grades).1
    }

    fn pack(&self) -> String {
        self.song.dir.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// "Results" or "Replay Results".
    fn title(&self) -> String {
        format!("{}Results", self.mode.map(|m| format!("{m} ")).unwrap_or_default())
    }

    fn mods(&self) -> String {
        let m = self.cfg.modifiers.to_mod_string();
        if crate::scores::same_rate(self.rate, 1.0) { m } else { format!("{m}, {}Music", rate_text(self.rate)) }
    }

    /// Where a music second falls across `a`.
    fn at(&self, a: &Area, time: f32) -> f32 {
        let span = (self.st.last_time - self.st.first_time).max(1.0);
        a.x + ((time - self.st.first_time) / span).clamp(0.0, 1.0) * a.w
    }

    /// The life over the song, and under it the combos with the longest one's
    /// length.
    fn graphs(&self, ui: &Ui, life: &Area, combo: &Area, s: &Sums, (back, fill): (Color, Color), (dim, lit): (Color, Color)) {
        ui.rect(life.x, life.y, life.w, life.h, back);
        let end = life.x + life.w;
        // one bar per two units is as fine as it shows
        let (mut i, mut x) = (0, life.x);
        while x < end {
            while i + 1 < self.life.len() && self.at(life, self.music_t0 + self.life[i + 1].0 * self.rate) <= x {
                i += 1;
            }
            let h = life.h * self.life.get(i).map_or(0.0, |l| l.1);
            ui.rect(x, life.y + life.h - h, 2.0f32.min(end - x), h, fill);
            x += 2.0;
        }
        ui.rect(combo.x, combo.y, combo.w, combo.h, BLACK);
        let best = s.combos.iter().map(|c| c.2).max().unwrap_or(0);
        let mut named = false;
        for &(from, to, n) in &s.combos {
            let (a, b) = (self.at(combo, from), self.at(combo, to));
            let top = n == best && !named;
            ui.rect(a, combo.y, (b - a).max(1.0), combo.h, if top { lit } else { dim });
            if top {
                named = true;
                ui.text_ex(&n.to_string(), (a + b) / 2.0, combo.y + combo.h / 2.0, combo.h * 1.1, TEXT, Align::Center, None, false);
            }
        }
    }

    /// The judgment bars; `a` is the first one.
    fn bars(&self, ui: &Ui, s: &Sums, a: &Area, step: f32, size: f32) {
        let total = s.counts.iter().sum::<u32>().max(1) as f32;
        for (i, (name, n)) in JUDGMENTS.iter().zip(s.counts).enumerate() {
            let (y, c) = (a.y + i as f32 * step, judge_color(i));
            let mid = y + a.h / 2.0;
            let part = n as f32 / total;
            ui.rect(a.x, y, a.w, a.h, alpha(c, 0.5));
            ui.rect(a.x, y, a.w * part, a.h, alpha(c, 0.5));
            ui.text_ex(name, a.x + 25.0, mid, size, TEXT, Align::Left, None, false);
            ui.text_ex(&n.to_string(), a.x + a.w - 93.0, mid, size, TEXT, Align::Right, None, false);
            ui.text_ex(&format!("({:.2}%)", part * 100.0), a.x + a.w - 88.0, mid, size * 0.66, TEXT, Align::Left, Some(82.0), false);
        }
    }

    /// Every tap's offset, late at the top, with the judge's windows as lines.
    fn plot(&self, ui: &Ui, s: &Sums, a: &Area, back: Color, help: &str, lit: &[usize]) {
        ui.rect(a.x, a.y, a.w, a.h, back);
        let (mid, max) = (a.y + a.h / 2.0, s.win.w[4].max(judge::MISS_WINDOW_BEGIN_SEC));
        let y_of = |off: f32| mid - (off / max).clamp(-1.0, 1.0) * a.h / 2.0;
        ui.rect(a.x, mid, a.w, 1.0, alpha(judge_color(0), 0.3));
        for (i, w) in s.win.w.iter().enumerate().take(4) {
            for off in [*w, -w] {
                ui.rect(a.x, y_of(off), a.w, 1.0, alpha(judge_color(i + 1), 0.4));
            }
        }
        let inner = Area { x: a.x + 14.0, y: a.y, w: a.w - 50.0, h: a.h };
        for n in self.st.notes.iter().filter(|n| n.judgable && n.kind.is_scored_tap() && n.tns.is_some()) {
            let off = n.offset.unwrap_or(1.0);
            let x = self.at(&inner, n.time);
            let fade = if lit.contains(&n.col) { 1.0 } else { 0.2 };
            if n.tns == Some(Tns::Miss) || off.abs() >= 1.0 {
                ui.rect(x - 1.5, a.y, 3.0, 3.0, alpha(judge_color(5), fade));
                continue;
            }
            let c = judge_color(s.win.judge(off).map_or(5, |j| j.index().min(5)));
            ui.rect(x - 1.5, y_of(off) - 1.5, 3.0, 3.0, alpha(c, fade));
        }
        let ms = (max * 1000.0).round();
        ui.text_ex(&format!("Late (+{ms}ms)"), a.x + 6.0, a.y + 15.0, 20.0, TEXT, Align::Left, None, false);
        ui.text_ex(&format!("Early (-{ms}ms)"), a.x + 6.0, a.y + a.h - 14.0, 20.0, TEXT, Align::Left, None, false);
        ui.text_ex(help, a.x + a.w / 2.0, a.y + a.h - 14.0, 19.0, TEXT, Align::Center, Some(a.w * 0.6), false);
    }

    /// Names on the left, their numbers on the right.
    fn lines(&self, ui: &Ui, rows: &[(&str, String)], (x, right): (f32, f32), (y, step): (f32, f32), size: f32) {
        for (i, (name, v)) in rows.iter().enumerate() {
            let y = y + i as f32 * step;
            ui.text_ex(name, x, y, size, TEXT, Align::Left, None, false);
            ui.text_ex(v, right, y, size, TEXT, Align::Right, None, false);
        }
    }

    fn other_rows(&self, s: &Sums) -> Vec<(&'static str, String)> {
        ["Holds", "Mines", "Rolls", "Lifts", "Fakes"].into_iter().zip(s.others).map(|(n, (a, b))| (n, format!("{a:03}/{b:03}"))).collect()
    }

    fn timing_rows(&self, s: &Sums, sd: &'static str) -> Vec<(&'static str, String)> {
        let st = &self.st.stats;
        vec![
            ("Mean", format!("{:.2}ms", st.mean_ms())),
            (sd, format!("{:.2}ms", st.sd_ms())),
            ("Largest", format!("{:.2}ms", s.largest * 1000.0)),
            ("Left CBs", s.breaks[0].to_string()),
            ("Right CBs", s.breaks[1].to_string()),
        ]
    }

    /// The scores to list, best first; the wheel over `a` moves through them.
    fn listed(&self, ui: &Ui, view: &mut View, a: &Area, rows: usize) -> Vec<&Score> {
        let mut v: Vec<&Score> = self.scores.iter().filter(|s| view.all_rates || crate::scores::same_rate(s.rate, self.rate)).collect();
        v.sort_by(|a, b| b.rate.total_cmp(&a.rate).then(b.wife.total_cmp(&a.wife)));
        if ui.hover(a.x, a.y, a.w, a.h) {
            let turn = mouse_wheel().1;
            if turn < 0.0 {
                view.from += 1;
            } else if turn > 0.0 {
                view.from = view.from.saturating_sub(1);
            }
        }
        view.from = view.from.min(v.len().saturating_sub(rows));
        v
    }

    pub fn draw(&self, ui: &mut Ui, view: &mut View) {
        let s = match view.sums.take() {
            Some((scale, s)) if scale == self.view_scale => s,
            _ => self.sums(),
        };
        let p = &self.cfg.profile;
        let avatar = p.avatar.as_ref().and_then(|a| ui.images.get(a));
        let banner = self.song.banner.as_ref().and_then(|b| ui.images.get(b));
        let rating = format!("{:.2}", p.player_rating.unwrap_or(0.0));
        let judge = format!("Judge: {}", s.win.judge_name().trim_start_matches('J'));
        let (pack, title) = (self.pack(), format!("{}:", self.title()));
        let dan = crate::dans::player_mark(&crate::dans::badge_dir(self.cfg));
        let dan_badge = dan.as_ref().and_then(|(_, b)| ui.images.get(b));
        let player = looks::Player { name: &p.display_name, rating: &rating, status: "", profile: p, avatar: avatar.as_ref(), online: false, dan: dan.as_ref().map(|(d, _)| (d.as_str(), dan_badge.as_ref())) };
        let f = looks::Frame { section: &pack, player, judge: &judge, songs: crate::library::Library::song_count(), results: Some(&title), session: get_time() };
        if ui.look.kind == Kind::TilDeath {
            looks::til_death_frame(ui, &f);
            self.til_death(ui, &s, view, banner.as_ref());
        } else {
            view.leave = looks::rebirth_frame(ui, &f, None) == Some(looks::ICONS.len() - 1);
            self.rebirth(ui, &s, view, banner.as_ref());
        }
        view.sums = Some((self.view_scale, s));
    }

    fn status_line(&self, ui: &Ui, x: f32, y: f32, align: Align) {
        ui.text_ex(&self.status.0, x, y, 18.0, if self.status.1 { BAD } else { DIM }, align, Some(600.0), false);
    }

    fn rebirth(&self, ui: &Ui, s: &Sums, view: &mut View, banner: Option<&Texture2D>) {
        // the theme is laid out for 16:9; wider windows centre it
        let ox = (ui.w() - 1920.0) / 2.0;
        let (l, r) = (ox + 868.0, ox + 1800.0);
        let dark = alpha(hex(0x111111), 0.75);
        ui.rect(ox + 94.0, 127.0, 1728.0, 879.0, dark);
        ui.rect(ox + 94.0, 127.0, 1728.0, 68.0, dark);
        if let Some(t) = banner {
            ui.image_cover(t, ox + 112.0, 138.0, 736.0, 230.0, WHITE);
        }
        let (life, combo) = (Area { x: ox + 112.0, y: 380.0, w: 736.0, h: 80.0 }, Area { x: ox + 112.0, y: 460.0, w: 736.0, h: 16.0 });
        self.graphs(ui, &life, &combo, s, (hex(0x5a5a5a), hex(0xb0b0b0)), (hex(0x5a5a5a), hex(0x8c8c8c)));
        ui.rect(ox + 112.0, 483.0, 736.0, 2.0, TEXT);
        ui.text_ex(&self.mods(), ox + 480.0, 516.0, 34.0, TEXT, Align::Center, Some(734.0), false);
        ui.rect(ox + 112.0, 544.0, 736.0, 2.0, TEXT);
        self.bars(ui, s, &Area { x: ox + 112.0, y: 553.0, w: 736.0, h: 43.0 }, 50.8, 36.0);
        self.lines(ui, &self.other_rows(s), (ox + 112.0, ox + 332.0), (876.0, 26.0), 23.0);
        self.lines(ui, &self.timing_rows(s, "Sd"), (ox + 624.0, ox + 848.0), (876.0, 26.0), 23.0);
        let c = &s.counts;
        let ratios = [
            format!("RA: {}", ratio(s.ridiculous, c[0].saturating_sub(s.ridiculous))),
            format!("MA: {}", ratio(c[0], c[1])),
            format!("PA: {}", ratio(c[1], c[2])),
            format!("Longest MFC: {}", s.runs[0]),
            format!("Longest PFC: {}", s.runs[1]),
        ];
        for (i, t) in ratios.iter().enumerate() {
            ui.text_ex(t, ox + 480.0, 876.0 + i as f32 * 26.0, 23.0, TEXT, Align::Center, None, false);
        }

        // the song and the score
        ui.text_ex(&format!("{}K {}", self.chart.columns(), self.title()), l + 2.0, 161.0, 46.0, TEXT, Align::Left, None, false);
        self.status_line(ui, r, 161.0, Align::Right);
        ui.text_ex(&self.song.display_title(), l, 221.0, 36.0, TEXT, Align::Left, Some(760.0), false);
        ui.text_ex(&self.song.artist, l, 263.0, 36.0, TEXT, Align::Left, Some(480.0), false);
        ui.text_ex(&self.pack(), l, 305.0, 36.0, TEXT, Align::Left, Some(480.0), false);
        ui.text_ex(&rate_text(self.rate), l + 5.0, 352.0, 36.0, TEXT, Align::Left, None, false);
        let gc = grade_color(s.grade);
        ui.text_ex(s.grade, r, 223.0, 46.0, gc, Align::Right, None, false);
        ui.text_ex(&format!("{}[W3 {}]", percent(s.pct), s.win.judge_name()), r, 287.0, 46.0, gc, Align::Right, Some(440.0), false);
        // "MSD ~ SSR difficulty", from the right
        let mut x = r;
        let mut put = |t: &str, c: Color| {
            ui.text_ex(t, x, 347.0, 46.0, c, Align::Right, None, false);
            x -= ui.measure(t, 46.0, false) + 14.0;
        };
        put(diff_short(&self.chart.difficulty), diff_color(&self.chart.difficulty));
        if let Some(v) = self.ssr() {
            put(&format!("{v:.2}"), color_by_msd(v));
            if self.msd.is_some() {
                put("~", TEXT);
            }
        }
        if let Some(v) = self.msd {
            put(&format!("{v:.2}"), color_by_msd(v));
        }
        ui.rect(l, 380.0, r - l, 2.0, TEXT);

        // the scores on this chart
        const ROWS: usize = 4;
        let list = Area { x: ox + 1022.0, y: 400.0, w: 782.0, h: 226.0 };
        ui.text_ex("Local", l + 4.0, 421.0, 28.0, TEXT, Align::Left, None, true);
        ui.rect(ox + 997.0, 410.0, 2.0, 250.0, TEXT);
        for (i, (t, all)) in [("Current Rate", false), ("All Rates", true)].into_iter().enumerate() {
            if ui.link(t, l + 3.0, 619.0 + i as f32 * 32.0, 22.0, TEXT, Align::Left, Some(122.0), view.all_rates == all) {
                (view.all_rates, view.from) = (all, 0);
            }
        }
        let shown = self.listed(ui, view, &list, ROWS);
        let run = |mut x: f32, y: f32, parts: &[(String, Color)]| {
            for (t, c) in parts {
                ui.text_ex(t, x, y, 20.0, *c, Align::Left, None, false);
                x += ui.measure(t, 20.0, false) + 6.0;
            }
        };
        for (i, sc) in shown.iter().skip(view.from).take(ROWS).enumerate() {
            let y = 404.0 + i as f32 * 56.0;
            if Some(sc.key.as_str()) == self.key {
                ui.rect_lines(list.x, y, list.w, 50.0, 3.0, TEXT);
            }
            let (ct, cc) = clear_type(&sc.tns);
            let grade = self.grade(sc);
            ui.text_ex(grade, ox + 1078.0, y + 14.0, 23.0, grade_color(grade), Align::Center, None, false);
            ui.text_ex(ct, ox + 1078.0, y + 36.0, 20.0, cc, Align::Center, None, false);
            let mut top = vec![(percent(sc.wife), TEXT)];
            for (k, n) in sc.tns[..6].iter().enumerate() {
                top.push((if k == 0 { "|" } else { "-" }.to_string(), TEXT));
                top.push((n.to_string(), judge_color(k)));
            }
            run(ox + 1134.0, y + 14.0, &top);
            let mut low = Vec::new();
            if let Some(v) = sc.overall {
                low.extend([(format!("{v:.2}"), color_by_msd(v)), ("|".to_string(), TEXT)]);
            }
            low.push((long_date(&sc.datetime), TEXT));
            run(ox + 1134.0, y + 36.0, &low);
            ui.text_ex("You", ox + 1746.0, y + 14.0, 20.0, TEXT, Align::Center, None, false);
            ui.text_ex(&rate_text(sc.rate), ox + 1746.0, y + 36.0, 20.0, TEXT, Align::Center, None, false);
        }
        let to = (view.from + ROWS).min(shown.len());
        let count = if shown.is_empty() { "No local scores recorded.".to_string() } else { format!("Showing {}-{to} of {} scores", view.from + 1, shown.len()) };
        ui.text_ex(&count, ox + 1412.0, 647.0, 24.0, TEXT, Align::Center, None, false);
        ui.rect(l, 668.0, r - l, 2.0, TEXT);

        let lit = &highlights(self.st.columns)[view.lit];
        let cols: Vec<String> = lit.iter().map(|c| (c + 1).to_string()).collect();
        let help = format!("Up/Down for column highlights (Now: {})", cols.join(" "));
        self.plot(ui, s, &Area { x: l, y: 688.0, w: r - l, h: 302.0 }, BLACK, &help, lit);

        ui.rect(0.0, 1024.0, ui.w(), 56.0, dark);
        let tip = view.tip.get_or_insert_with(|| random_tip(self.cfg));
        ui.text_ex(tip, 16.0, 1050.0, 27.0, TEXT, Align::Left, Some(ui.w() - 360.0), false);
        ui.text_ex(&chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), ui.w() - 17.0, 1050.0, 27.0, TEXT, Align::Right, None, false);
    }

    fn til_death(&self, ui: &Ui, s: &Sums, view: &mut View, banner: Option<&Texture2D>) {
        let w = ui.w();
        let panel = alpha(looks::tab_back(), 0.7);
        let (life, combo) = (Area { x: 35.0, y: 126.0, w: 503.0, h: 140.0 }, Area { x: 35.0, y: 267.0, w: 503.0, h: 20.0 });
        self.graphs(ui, &life, &combo, s, (hex(0x444444), hex(0xa9a9ac)), (hex(0x4d3366), hex(0xc878e0)));
        ui.rect(life.x, life.y + life.h * 0.7, life.w, life.h * 0.3, alpha(hex(0xd98a8a), 0.6));

        // banner, title, artist, rate
        let cx = w / 2.0 - 2.0;
        match banner {
            Some(t) => ui.image_cover(t, cx - 376.0, 86.0, 752.0, 233.0, WHITE),
            None => {
                ui.rect(cx - 376.0, 86.0, 752.0, 233.0, alpha(hex(0x8c8c99), 0.6));
                ui.text_ex("No Banner", cx, 202.0, 30.0, hex(0x444444), Align::Center, None, false);
            }
        }
        for (i, t) in [self.song.display_title(), self.song.artist.clone(), rate_text(self.rate)].iter().enumerate() {
            ui.text_ex(t, cx, 337.0 + i as f32 * 34.0, 27.0, TEXT, Align::Center, Some(400.0), false);
        }
        self.status_line(ui, cx, 441.0, Align::Center);

        // the score
        let line = alpha(looks::highlight(), 0.5);
        ui.rect(34.0, 325.0, 710.0, 491.0, panel);
        let gc = grade_color(s.grade);
        ui.text_ex(&format!("{} (Wife3 {})", percent(s.pct), s.win.judge_name()), 52.0, 356.0, 49.0, gc, Align::Left, Some(560.0), false);
        ui.text_ex(diff_short(&self.chart.difficulty), 725.0, 356.0, 49.0, diff_color(&self.chart.difficulty), Align::Right, None, false);
        ui.rect(44.0, 379.0, 689.0, 4.0, line);
        if let Some(v) = self.msd {
            ui.text_ex(&format!("{v:.2}"), 52.0, 412.0, 49.0, color_by_msd(v), Align::Left, None, false);
        }
        if let Some(v) = self.ssr() {
            ui.text_ex(&format!("{v:.2}"), 725.0, 412.0, 49.0, color_by_msd(v), Align::Right, None, false);
        }
        ui.rect(44.0, 435.0, 689.0, 4.0, line);
        ui.text_ex(&self.mods(), 50.0, 456.0, 23.0, TEXT, Align::Left, Some(680.0), false);
        self.bars(ui, s, &Area { x: 44.0, y: 474.0, w: 689.0, h: 39.0 }, 49.4, 27.0);
        let c = &s.counts;
        ui.text_ex("MA/PA ratio:", 564.0, 786.0, 27.0, TEXT, Align::Right, None, false);
        ui.text_ex(&ratio(c[0], c[1]), 649.0, 786.0, 27.0, judge_color(0), Align::Right, None, false);
        ui.text_ex(&ratio(c[1], c[2]), 733.0, 786.0, 27.0, judge_color(1), Align::Right, None, false);
        ui.rect(34.0, 820.0, 321.0, 126.0, panel);
        ui.rect(379.0, 820.0, 365.0, 126.0, panel);
        self.lines(ui, &self.other_rows(s), (44.0, 345.0), (839.0, 22.4), 21.6);
        self.lines(ui, &self.timing_rows(s, "St. Dev."), (388.0, 733.0), (839.0, 22.4), 21.6);

        // the scores at this rate
        const ROWS: usize = 5;
        let list = Area { x: w - 521.0, y: 126.0, w: 495.0, h: ROWS as f32 * 76.5 };
        let x = list.x;
        let shown = self.listed(ui, view, &list, ROWS);
        for (i, sc) in shown.iter().enumerate().skip(view.from).take(ROWS) {
            let y = list.y + (i - view.from) as f32 * 76.5;
            let own = Some(sc.key.as_str()) == self.key;
            let c = hex(0x333333);
            ui::gradient_rect(x * ui.s, y * ui.s, list.w * ui.s, 67.0 * ui.s, alpha(c, if own { 1.0 } else { 0.7 }), alpha(c, 0.2));
            let (ct, cc) = clear_type(&sc.tns);
            ui.rect(x, y, 18.0, 67.0, cc);
            ui.text_ex(&(i + 1).to_string(), x - 18.0, y + 36.0, 19.0, if own { hex(0xffcccc) } else { TEXT }, Align::Center, None, false);
            ui.text_ex(&format!("{} (Wife3)", percent(sc.wife)), x + 23.0, y + 35.0, 19.0, TEXT, Align::Left, None, false);
            let counts: Vec<String> = sc.tns[..6].iter().map(|n| n.to_string()).collect();
            ui.text_ex(&counts.join(" | "), x + 23.0, y + 55.0, 19.0, TEXT, Align::Left, Some(330.0), false);
            let grade = self.grade(sc);
            ui.text_ex(grade, x + 403.0, y + 15.0, 19.0, grade_color(grade), Align::Center, None, false);
            ui.text_ex(ct, x + 403.0, y + 37.0, 19.0, cc, Align::Center, None, false);
            ui.text_ex(&format!("{}x", sc.max_combo), x + 403.0, y + 60.0, 19.0, TEXT, Align::Center, None, false);
        }

        let lit = &highlights(self.st.columns)[view.lit];
        let cols: Vec<String> = lit.iter().map(|c| (c + 1).to_string()).collect();
        let help = if view.lit == 0 { "Down toggles highlights".to_string() } else { format!("Down toggles highlights ({})", cols.join(" ")) };
        self.plot(ui, s, &Area { x: w - 918.0, y: 670.0, w: 906.0, h: 276.0 }, alpha(hex(0x101010), 0.7), &help, lit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_plays() {
        assert_eq!(clear_type(&[900, 0, 0, 0, 0, 0, 0]).0, "MFC");
        assert_eq!(clear_type(&[900, 5, 0, 0, 0, 0, 0]).0, "SDP");
        assert_eq!(clear_type(&[900, 50, 3, 0, 0, 1, 0]).0, "MF");
        assert_eq!(clear_type(&[1487, 479, 166, 16, 4, 10, 0]).0, "Clear");
        assert_eq!(long_date("2026-12-13 20:01:02"), "December 13th, 2026");
        assert_eq!(long_date("2026-12-22 20:01:02"), "December 22nd, 2026");
        assert_eq!(ratio(1487, 479), "3.1:1");
    }

    #[test]
    fn plot_highlights_go_round() {
        let mut v = View::default();
        v.highlight(-1, 4);
        assert_eq!(highlights(4)[v.lit], [3]);
        v.highlight(1, 4);
        v.highlight(1, 4);
        assert_eq!(highlights(4)[v.lit], [0, 1]);
        // the middle of seven belongs to neither hand
        assert_eq!(highlights(7)[2], [4, 5, 6]);
    }
}
