//! Rebirth gameplay elements with their own state: the measure counter
//! (measurecounter.lua), EWMA and standard deviation displays
//! (displayewma.lua, displaystddev.lua), the leaderboard (leaderboard.lua),
//! and InputFilter's debounce.

use crate::chart::timing::TimingData;
use crate::chart::{Note, NoteKind};
use crate::config::profile::ThemePlayerConfig;
use crate::play::JudgeEvent;
use crate::ui::Ui;
use macroquad::prelude::*;

fn hexc(v: u32, a: f32) -> Color {
    let c = Color::from_hex(v);
    Color::new(c.r, c.g, c.b, a)
}

/// Steps::GetNPSPerMeasure at 1x: taps and hold heads per 4-beat measure
/// over its length in seconds; rows on a measure's start count for the
/// measure before.
pub fn nps_per_measure(notes: &[Note], td: &TimingData) -> Vec<f32> {
    let mut rows: Vec<(f32, u32)> = Vec::new();
    let mut last_row = 0;
    let mut cur = i32::MIN;
    for n in notes {
        last_row = last_row.max(match n.kind {
            NoteKind::Hold { end_row, .. } => end_row,
            _ => n.row,
        });
        if n.row != cur {
            cur = n.row;
            rows.push((td.time_at_row(n.row), 0));
        }
        if matches!(n.kind, NoteKind::Tap | NoteKind::Hold { .. }) {
            rows.last_mut().unwrap().1 += 1;
        }
    }
    if rows.is_empty() {
        return Vec::new();
    }
    let last_second = td.time_at_row(last_row);
    let last_beat = td.beat_at_time(last_second).0;
    let last_measure = (last_beat / 4.0).ceil() as i32;
    (0..last_measure.max(0))
        .map(|i| {
            let start = td.time_at_beat(i as f32 * 4.0);
            let end = td.time_at_beat((i + 1) as f32 * 4.0);
            let count: u32 = rows.iter().filter(|r| r.0 <= end && r.0 > start).map(|r| r.1).sum();
            count as f32 / (end - start)
        })
        .collect()
}

/// measurecounter.lua: runs of similar, fast measures, shown as
/// "measures in / run length" while one is under way.
#[derive(Debug, Clone, Default)]
pub struct MeasureCounter {
    /// (first measure, 1-based; length; speed)
    runs: Vec<(i32, i32, f32)>,
    measure: i32,
    thingy: usize,
    active: bool,
}

impl MeasureCounter {
    pub fn new(loot: &[f32]) -> Self {
        // a burst over 62.5% of the peak ends a run; so does a change of 2 NPS
        const PEAK_THRESHOLD: f32 = 0.625;
        const LOSS_THRESHOLD: f32 = 2.0;
        let peak = loot.iter().copied().fold(0.0f32, f32::max);
        let mut runs = Vec::new();
        let (mut len, mut spd, mut start) = (0, 0.0f32, 0);
        for (i, &v) in loot.iter().enumerate() {
            let i = i as i32 + 1;
            if len == 0 {
                spd = v;
                start = i;
            }
            if (spd - v).abs() < LOSS_THRESHOLD {
                len += 1;
                spd = (spd + v) / 2.0;
            } else if len > 1 && spd > peak * PEAK_THRESHOLD {
                runs.push((start, len, spd));
                len = 0;
            } else {
                len = 0;
            }
        }
        let mut mc = MeasureCounter { runs, measure: 1, thingy: 0, active: false };
        if mc.runs.first().is_some_and(|r| r.0 == 1) {
            mc.active = true;
        }
        mc
    }

    /// Follow BeatCrossed up to the song's beat: every 4th beat is a measure.
    pub fn update(&mut self, beat: f32) {
        let target = (beat.max(0.0) / 4.0).floor() as i32 + 1;
        while self.measure < target && self.thingy < self.runs.len() {
            self.measure += 1;
            let (start, len, _) = self.runs[self.thingy];
            if self.measure == start {
                self.active = true;
            }
            if self.measure > start + len {
                self.active = false;
                self.thingy += 1;
            }
        }
    }

    pub fn text(&self) -> Option<String> {
        let (start, len, _) = *self.runs.get(self.thingy)?;
        self.active.then(|| format!("{} / {}", self.measure - start, len))
    }

    pub fn draw(&self, ui: &Ui, th: &ThemePlayerConfig, tu: f32, ox: f32) {
        let Some(txt) = self.text() else { return };
        let (x, y) = (ox + th.xy("MeasureCounterX") * tu, th.xy("MeasureCounterY") * tu);
        let px = 24.0 * th.size("MeasureCounterZoom") * tu;
        let w = ui.measure_px(&txt, px);
        draw_rectangle(x - w / 2.0, y - px / 2.0, w, px, hexc(0x111111, 0.6));
        ui.text_px(&txt, x, y, px, WHITE, 0.5, 0.5, None, false);
    }
}

/// The running EWMA and standard deviation of judged taps (offsets in ms),
/// as displayewma.lua and displaystddev.lua (Welford) keep them.
#[derive(Debug, Clone, Default)]
pub struct OffsetStats {
    seen: usize,
    pub ewma: f32,
    count: u32,
    mean: f32,
    var: f32,
}

impl OffsetStats {
    pub fn update(&mut self, events: &[JudgeEvent]) {
        for ev in &events[self.seen.min(events.len())..] {
            if matches!(ev.tns, crate::judge::Tns::Miss | crate::judge::Tns::HitMine) {
                continue;
            }
            let o = ev.offset * 1000.0;
            self.ewma = 0.07 * o + 0.93 * self.ewma;
            self.count += 1;
            let d = o - self.mean;
            self.mean += d / self.count as f32;
            self.var += d * (o - self.mean);
        }
        self.seen = events.len();
    }

    pub fn stddev(&self) -> f32 {
        if self.count < 2 {
            0.0
        } else {
            (self.var / (self.count - 1) as f32).sqrt()
        }
    }

    /// Both displays: right/top aligned text over a 0.4 backing.
    pub fn draw(&self, ui: &Ui, th: &ThemePlayerConfig, tu: f32, ox: f32) {
        for (on, key, v) in [("DisplayEWMA", "DisplayEWMA", self.ewma), ("DisplayStdDev", "DisplayStdDev", self.stddev())] {
            if !th.on(on) {
                continue;
            }
            let (x, y) = (ox + th.xy(&format!("{key}X")) * tu, th.xy(&format!("{key}Y")) * tu);
            let px = 48.0 * 0.45 * th.size(&format!("{key}Zoom")) * tu;
            let txt = format!("{v:5.2}ms");
            let w = ui.measure_px(&txt, px);
            draw_rectangle(x + 2.0 * tu - w - 4.0 * tu, y - 2.0 * tu, w + 4.0 * tu, px * 0.85 + 4.0 * tu, hexc(0x111111, 0.4));
            ui.text_px(&txt, x, y, px, WHITE, 1.0, 0.0, None, false);
        }
    }
}

/// One leaderboard row.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    /// 0..1 at the judge it was played on
    pub wife: f32,
    /// overall SSR; None leaves it blank
    pub ssr: Option<f32>,
    pub tns: [u32; 6],
    pub combo: u32,
    pub me: bool,
}

/// leaderboard.lua: up to 32 scores (local ones on this rate, or the
/// chart's online board) with the current play sorted in by wife%.
#[derive(Debug, Clone, Default)]
pub struct Leaderboard {
    pub entries: Vec<Entry>,
}

const NUM_ENTRIES: usize = 32;
const VISIBLE_ENTRIES: usize = 5;

impl Leaderboard {
    pub fn new(mut scores: Vec<Entry>, me: &str) -> Self {
        scores.truncate(NUM_ENTRIES - 1);
        scores.push(Entry { name: me.to_string(), wife: 0.0, ssr: None, tns: [0; 6], combo: 0, me: true });
        let mut lb = Leaderboard { entries: scores };
        lb.sort();
        lb
    }

    fn sort(&mut self) {
        // ties: the current play goes below
        self.entries.sort_by(|a, b| b.wife.total_cmp(&a.wife).then(a.me.cmp(&b.me)));
    }

    /// The current play: wife% floored to 0.01%, judgments, combo.
    pub fn update(&mut self, wife: f32, tns: [u32; 6], combo: u32) {
        let w = (wife * 10000.0).floor() / 10000.0;
        if let Some(e) = self.entries.iter_mut().find(|e| e.me) {
            e.tns = tns;
            e.combo = combo;
            if e.wife != w {
                e.wife = w;
                self.sort();
            }
        }
    }

    pub fn draw(&self, ui: &Ui, th: &ThemePlayerConfig, tu: f32, ox: f32, mid_grades: bool) {
        let (x0, y0) = (ox + th.xy("LeaderboardX") * tu, th.xy("LeaderboardY") * tu);
        let (zx, zy) = (th.size("LeaderboardWidth"), th.size("LeaderboardHeight"));
        let spacing = th.size("LeaderboardSpacing");
        let width = th.theme_width * 0.3;
        let eh = 35.0 / 480.0 * th.theme_height;
        let text = hexc(0x9654fd, 1.0);
        let me_at = self.entries.iter().position(|e| e.me).unwrap_or(0);
        let mut shown: Vec<(usize, usize)> = (0..self.entries.len().min(VISIBLE_ENTRIES)).map(|i| (i, i)).collect();
        if me_at >= VISIBLE_ENTRIES {
            shown.push((VISIBLE_ENTRIES, me_at));
        }
        for (slot, i) in shown {
            let e = &self.entries[i];
            let ex = x0 + width / 5.0 * zx * tu;
            let ey = y0 + (slot as f32 * eh * 1.3 + slot as f32 * spacing) * zy * tu;
            let at = |dx: f32, dy: f32| (ex + dx * zx * tu, ey + (10.0 + dy) * zy * tu);
            draw_rectangle(ex, ey, width * zx * tu, eh * zy * tu, hexc(0x111111, 1.0));
            let px = 24.0 * 0.6 * zy * tu;
            let label = |t: &str, (x, y): (f32, f32), c: Color, ha: f32| {
                ui.text_px(t, x, y, px, c, ha, 0.5, None, false);
            };
            let rank = i + 1;
            let rank = if rank >= NUM_ENTRIES { format!("{rank}+") } else { rank.to_string() };
            label(&rank, at(5.0, eh / 4.0), text, 0.0);
            if let Some(s) = e.ssr.filter(|s| *s >= 0.0) {
                label(&format!("{s:.2}"), at(width / 15.0, eh / 4.0), color_by_msd(s), 0.0);
            }
            label(&e.name, at(width / 5.0, 0.0), text, 0.0);
            let (tier, grade) = crate::judge::grade(e.wife, mid_grades);
            let gc = grade_color(tier);
            label(&format!("{:05.2}%", e.wife * 100.0), at(width / 1.3, 0.0), gc, 0.0);
            label(grade, at(width / 1.2, eh / 2.0), gc, 0.5);
            let t = &e.tns;
            label(&format!("{} | {} | {} | {} | {} | {}  x{}", t[0], t[1], t[2], t[3], t[4], t[5], e.combo), at(width / 5.0, eh / 2.0), text, 0.0);
        }
    }
}

/// Rebirth color_config grades.
pub fn grade_color(tier: &str) -> Color {
    Color::from_hex(match tier {
        "Tier01" => 0xffffff,
        "Tier02" | "Tier03" | "Tier04" => 0x66ccff,
        "Tier05" | "Tier06" | "Tier07" => 0xeebb00,
        "Tier08" | "Tier09" | "Tier10" => 0x66cc66,
        "Tier11" | "Tier12" | "Tier13" => 0xda5757,
        "Tier14" => 0x5b78bb,
        "Tier15" => 0xc97bff,
        _ => 0x8c6239,
    })
}

/// Rebirth colorByMSD: hue 95 - x/40*150 degrees, s 0.9, v 0.9.
fn color_by_msd(x: f32) -> Color {
    let h = (95.0 - x / 40.0 * 150.0).max(-50.0).rem_euclid(360.0) / 60.0;
    let (s, v) = (0.9, 0.9);
    let c = v * s;
    let xx = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r, g, b) = match h as i32 {
        0 => (c, xx, 0.0),
        1 => (xx, c, 0.0),
        2 => (0.0, c, xx),
        3 => (0.0, xx, c),
        4 => (xx, 0.0, c),
        _ => (c, 0.0, xx),
    };
    Color::new(r + v - c, g + v - c, b + v - c, 1.0)
}

/// InputFilter's debounce for one button: a change is reported at once
/// unless the last report was under `secs` ago; then it waits, keeping the
/// time it happened. A press-release-press inside the window is one press.
#[derive(Debug, Clone, Copy)]
pub struct Debounce {
    pub reported: bool,
    last_report: f32,
    /// real time the raw state last changed
    changed_at: f32,
    raw: bool,
}

impl Default for Debounce {
    fn default() -> Self {
        Debounce { reported: false, last_report: f32::MIN, changed_at: 0.0, raw: false }
    }
}

impl Debounce {
    /// Feed the raw state at real time `now`; a reported change comes back
    /// with the real time it happened.
    pub fn feed(&mut self, raw: bool, now: f32, secs: f32) -> Option<(bool, f32)> {
        if raw != self.raw {
            self.raw = raw;
            self.changed_at = now;
        }
        if self.raw == self.reported || now - self.last_report < secs {
            return None;
        }
        self.last_report = now;
        self.reported = self.raw;
        Some((self.raw, self.changed_at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measure_runs() {
        // 8 fast measures between slow ones, then a burst ends the run. The
        // run must be over 62.5% of the peak (15 NPS) to count, as in
        // measurecounter.lua: a 20 NPS burst would drop it
        let mut loot = vec![2.0; 4];
        loot.extend([10.0; 8]);
        loot.push(15.0);
        loot.extend([2.0; 4]);
        let mut mc = MeasureCounter::new(&loot);
        assert_eq!(mc.runs.len(), 1);
        // the measure that breaks the slow run doesn't start the next one
        // (Rebirth's loop moves on), so the run is measures 6..12
        assert_eq!((mc.runs[0].0, mc.runs[0].1), (6, 7));
        mc.update(4.0 * 4.0);
        assert_eq!(mc.text(), None);
        mc.update(4.0 * 5.0);
        assert_eq!(mc.text().as_deref(), Some("0 / 7"));
        mc.update(4.0 * 8.0 + 1.0);
        assert_eq!(mc.text().as_deref(), Some("3 / 7"));
        mc.update(4.0 * 13.0);
        assert_eq!(mc.text(), None);
    }

    #[test]
    fn debounce_drops_quick_repress() {
        let mut d = Debounce::default();
        assert_eq!(d.feed(true, 0.0, 0.05), Some((true, 0.0)));
        assert_eq!(d.feed(false, 0.01, 0.05), None);
        assert_eq!(d.feed(true, 0.02, 0.05), None);
        assert_eq!(d.feed(true, 0.06, 0.05), None);
        assert_eq!(d.feed(false, 0.07, 0.05), Some((false, 0.07)));
        let mut d = Debounce::default();
        assert_eq!(d.feed(true, 0.0, 0.0), Some((true, 0.0)));
        assert_eq!(d.feed(false, 0.0, 0.0), Some((false, 0.0)));
    }

    #[test]
    fn leaderboard_places_the_play() {
        let e = |w: f32| Entry { name: "a".into(), wife: w, ssr: None, tns: [0; 6], combo: 0, me: false };
        let mut lb = Leaderboard::new(vec![e(0.95), e(0.9)], "me");
        assert!(lb.entries[2].me);
        lb.update(0.93, [1, 0, 0, 0, 0, 0], 1);
        assert!(lb.entries[1].me);
    }
}
