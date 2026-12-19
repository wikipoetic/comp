//! ReplaysV2: Etterna's per-score replay files (Replay::WriteReplayData).
//! Each judged tap is `row offset column [type]` with the offset in real
//! seconds (negative = early, 1.0 = miss) and the type only when it isn't a
//! plain tap; then one `H row column [subtype]` per hold that wasn't held.
//! We write ours to %LOCALAPPDATA%\etterna-rs\ReplaysV2 and read Etterna's
//! from the install's Save folder.
//!
//! InputData (Replay::WriteInputData) sits next to it: every press and lift,
//! gzipped, in Save/InputData/<scorekey>z.

use crate::config::GameConfig;
use crate::judge;
use crate::play::{tap_note_types, InputEvent, PlayState, ReplayHold, ReplayTap, Stats};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MINE: u8 = 4;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Replay {
    pub taps: Vec<ReplayTap>,
    pub holds: Vec<ReplayHold>,
}

impl Replay {
    pub fn from_stats(s: &Stats) -> Self {
        Replay { taps: s.replay_taps.clone(), holds: s.replay_holds.clone() }
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for t in &self.taps {
            out += &format!("{} {:.6} {}", t.row, t.offset, t.col);
            if t.tap_type != 1 {
                out += &format!(" {}", t.tap_type);
            }
            out.push('\n');
        }
        for h in &self.holds {
            out += &format!("H {} {}", h.row, h.col);
            if h.roll {
                out += " 1";
            }
            out.push('\n');
        }
        out
    }

    pub fn parse(text: &str) -> Self {
        let mut r = Replay::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.first() == Some(&"H") {
                if let (Some(row), Some(col)) = (f.get(1).and_then(|v| v.parse().ok()), f.get(2).and_then(|v| v.parse().ok())) {
                    r.holds.push(ReplayHold { row, col, roll: f.get(3) == Some(&"1") });
                }
                continue;
            }
            let (Some(row), Some(offset), Some(col)) = (
                f.first().and_then(|v| v.parse().ok()),
                f.get(1).and_then(|v| v.parse::<f32>().ok()),
                f.get(2).and_then(|v| v.parse::<i64>().ok()),
            ) else {
                continue;
            };
            // col -1 = "CountNotesSeparately" off; keep it as column 0
            let tap_type = f.get(3).and_then(|v| v.parse().ok()).unwrap_or(1);
            r.taps.push(ReplayTap { row, offset, col: col.max(0) as usize, tap_type });
        }
        r
    }

    /// Judged taps, without hit mines.
    pub fn notes(&self) -> impl Iterator<Item = &ReplayTap> {
        self.taps.iter().filter(|t| t.tap_type != MINE)
    }

    pub fn misses(&self) -> usize {
        self.notes().filter(|t| t.offset >= 1.0).count()
    }

    pub fn mines_hit(&self) -> usize {
        self.taps.iter().filter(|t| t.tap_type == MINE).count()
    }

    /// Wife3 points at a judge scale (1.0 = J4).
    pub fn points_at(&self, scale: f32) -> f32 {
        let taps: f32 = self.notes().map(|t| if t.offset >= 1.0 { judge::WIFE3_MISS_WEIGHT } else { judge::wife3(t.offset, scale) }).sum();
        taps + self.mines_hit() as f32 * judge::WIFE3_MINE_HIT_WEIGHT + self.holds.len() as f32 * judge::WIFE3_HOLD_DROP_WEIGHT
    }

    /// Wife3 percent at a judge scale. `total_notes` is the chart's tap
    /// count; a play quit early only judged part of it.
    pub fn wife_at(&self, scale: f32, total_notes: Option<usize>) -> f32 {
        let max = 2.0 * total_notes.unwrap_or_else(|| self.notes().count()) as f32;
        if max <= 0.0 {
            return 0.0;
        }
        self.points_at(scale) / max
    }

    /// Replay::GenerateJudgeInfoAndReplaySnapshots, the wife part: points
    /// and max points so far after each judged row, rows ascending. Hold
    /// drops count on their head's row.
    pub fn snapshots(&self, scale: f32) -> Vec<(i32, f32, f32)> {
        let mut ev: Vec<(i32, f32, f32)> = self
            .taps
            .iter()
            .map(|t| {
                if t.tap_type == MINE {
                    (t.row, judge::WIFE3_MINE_HIT_WEIGHT, 0.0)
                } else if t.offset >= 1.0 {
                    (t.row, judge::WIFE3_MISS_WEIGHT, 2.0)
                } else {
                    (t.row, judge::wife3(t.offset, scale), 2.0)
                }
            })
            .chain(self.holds.iter().map(|h| (h.row, judge::WIFE3_HOLD_DROP_WEIGHT, 0.0)))
            .collect();
        ev.sort_by_key(|e| e.0);
        let mut out: Vec<(i32, f32, f32)> = Vec::new();
        let (mut cur, mut max) = (0.0, 0.0);
        for (row, p, m) in ev {
            cur += p;
            max += m;
            match out.last_mut() {
                Some(l) if l.0 == row => *l = (row, cur, max),
                _ => out.push((row, cur, max)),
            }
        }
        out
    }

    /// Judgment counts (W1..W5, Miss) at a judge scale.
    pub fn judgments_at(&self, scale: f32) -> [u32; 6] {
        let w = judge::Windows::at_scale(scale);
        let mut out = [0u32; 6];
        for t in self.notes() {
            let i = if t.offset >= 1.0 { 5 } else { w.judge(t.offset).map(|j| j.index().min(5)).unwrap_or(5) };
            out[i] += 1;
        }
        out
    }
}

/// Replay::INPUT_DATA_VERSION
const INPUT_DATA_VERSION: u32 = 3;

/// `X col row type subtype`: a missed note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputMiss {
    pub row: i32,
    pub col: usize,
    pub note_type: u8,
    pub note_subtype: u8,
}

/// An InputData file: header, presses and lifts, then dropped holds (H),
/// hit mines (M) and misses (X).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputData {
    pub chart_key: String,
    pub score_key: String,
    pub rate: f32,
    /// the song's #OFFSET
    pub song_offset: f32,
    pub global_offset: f32,
    /// the score's modifiers without spaces ("none" if empty)
    pub mods: String,
    pub rng_seed: i64,
    pub events: Vec<InputEvent>,
    pub holds: Vec<ReplayHold>,
    pub mines: Vec<(i32, usize)>,
    pub misses: Vec<InputMiss>,
}

impl InputData {
    /// From a finished play.
    pub fn from_play(st: &PlayState, chart_key: &str, score_key: &str, song_offset: f32, global_offset: f32, mods: &str) -> Self {
        let s = &st.stats;
        let kind_at = |row: i32, col: usize| st.notes.iter().find(|n| n.row == row && n.col == col).map(|n| n.kind);
        let mut mines = Vec::new();
        let mut misses = Vec::new();
        for t in &s.replay_taps {
            if t.tap_type == MINE {
                mines.push((t.row, t.col));
            } else if t.offset >= 1.0 {
                let (note_type, note_subtype) = kind_at(t.row, t.col).map(tap_note_types).unwrap_or((t.tap_type, crate::play::TNST_INVALID));
                misses.push(InputMiss { row: t.row, col: t.col, note_type, note_subtype });
            }
        }
        let mods: String = mods.chars().filter(|c| !c.is_whitespace()).collect();
        InputData {
            chart_key: chart_key.to_string(),
            score_key: score_key.to_string(),
            rate: st.rate,
            song_offset,
            global_offset,
            mods: if mods.is_empty() { "none".into() } else { mods },
            rng_seed: 0,
            events: s.input_data.clone(),
            holds: s.replay_holds.clone(),
            mines,
            misses,
        }
    }

    pub fn to_text(&self) -> String {
        let mut out = format!(
            "{} {} {:.6} {:.6} {:.6} {} {} {}\n",
            self.chart_key, self.score_key, self.rate, self.song_offset, self.global_offset, self.mods, self.rng_seed, INPUT_DATA_VERSION
        );
        for e in &self.events {
            out += &format!("{} {} {:.6} {} {:.6} {} {}\n", e.col, e.press as u8, e.time, e.row, e.offset, e.note_type, e.note_subtype);
        }
        for h in &self.holds {
            out += &format!("H {} {}{}\n", h.row, h.col, if h.roll { " 1" } else { "" });
        }
        for (row, col) in &self.mines {
            out += &format!("M {row} {col}\n");
        }
        // column first: Etterna wrote these backwards and kept it
        for m in &self.misses {
            out += &format!("X {} {} {} {}\n", m.col, m.row, m.note_type, m.note_subtype);
        }
        out
    }

    /// Replay::LoadInputData; None for a bad header or another version.
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let h: Vec<&str> = lines.next()?.split_whitespace().collect();
        if h.len() != 8 || h[7].parse::<u32>().ok()? != INPUT_DATA_VERSION {
            return None;
        }
        let mut d = InputData {
            chart_key: h[0].into(),
            score_key: h[1].into(),
            rate: h[2].parse().ok()?,
            song_offset: h[3].parse().ok()?,
            global_offset: h[4].parse().ok()?,
            mods: h[5].into(),
            rng_seed: h[6].parse().unwrap_or(0),
            ..Default::default()
        };
        for line in lines {
            let f: Vec<&str> = line.split_whitespace().collect();
            let num = |i: usize| f.get(i).and_then(|v| v.parse::<i64>().ok());
            match f.first().copied() {
                None => {}
                Some("H") => {
                    if let (Some(row), Some(col)) = (num(1), num(2)) {
                        d.holds.push(ReplayHold { row: row as i32, col: col as usize, roll: num(3) == Some(1) });
                    }
                }
                Some("M") => {
                    if let (Some(row), Some(col)) = (num(1), num(2)) {
                        d.mines.push((row as i32, col as usize));
                    }
                }
                Some("X") => {
                    if let (Some(col), Some(row), Some(t), Some(st)) = (num(1), num(2), num(3), num(4)) {
                        d.misses.push(InputMiss { row: row as i32, col: col as usize, note_type: t as u8, note_subtype: st as u8 });
                    }
                }
                Some(_) => {
                    if f.len() != 7 {
                        return None;
                    }
                    let (Some(col), Some(press), Some(time), Some(row), Some(offset), Some(t), Some(st)) =
                        (num(0), num(1), f[2].parse::<f32>().ok(), num(3), f[4].parse::<f32>().ok(), num(5), num(6))
                    else {
                        return None;
                    };
                    d.events.push(InputEvent { col: col.max(0) as usize, press: press != 0, time, row: row as i32, offset, note_type: t as u8, note_subtype: st as u8 });
                }
            }
        }
        Some(d)
    }
}

/// Presses and lifts that drive gameplay while watching a replay
/// (PlayerReplay's playback events), in our music seconds.
#[derive(Debug, Clone, Default)]
pub struct Playback {
    events: Vec<(f32, usize, bool)>,
    next: usize,
}

impl Playback {
    /// From InputData; `shift` is the watching play's rate * global offset.
    pub fn from_input(d: &InputData, shift: f32) -> Self {
        let mut events: Vec<(f32, usize, bool)> = d.events.iter().map(|e| (e.time - shift, e.col, e.press)).collect();
        events.sort_by(|a, b| a.0.total_cmp(&b.0));
        Playback { events, next: 0 }
    }

    /// From ReplaysV2 alone (Replay::GenerateInputData): each judged tap is
    /// a press at its offset and a lift 1 ms later. Holds that weren't
    /// dropped stay down to their end, as PlayerReplay holds them; rolls get
    /// pressed again on the way.
    pub fn from_v2(r: &Replay, st: &PlayState) -> Self {
        let mut events = Vec::new();
        for t in &r.taps {
            if t.offset >= 1.0 {
                continue;
            }
            let Some(n) = st.notes.iter().find(|n| n.row == t.row && n.col == t.col) else { continue };
            let at = n.time + t.offset * st.rate;
            if t.tap_type == 5 {
                events.push((at - 0.001, t.col, true));
                events.push((at, t.col, false));
                continue;
            }
            events.push((at, t.col, true));
            let Some(h) = &n.hold else {
                events.push((at + 0.001, t.col, false));
                continue;
            };
            // a dropped hold's H row is where its life ran out: let go
            // that long before
            let drop = r.holds.iter().find(|d| d.col == t.col && d.row >= n.row && d.row <= h.end_row);
            let until = match drop {
                Some(d) => {
                    let life = if h.roll { judge::ROLL_DROP_SEC } else { judge::HOLD_DROP_SEC };
                    let row_time = n.time + (st.time_at_row(d.row) - st.time_at_row(n.row));
                    (row_time - life * st.rate).max(at + 0.001)
                }
                None => h.end_time + 0.001,
            };
            if h.roll {
                let mut k = at + 0.1 * st.rate;
                while k + 0.001 < until {
                    events.push((k, t.col, false));
                    events.push((k + 0.001, t.col, true));
                    k += 0.1 * st.rate;
                }
            }
            events.push((until, t.col, false));
        }
        events.sort_by(|a, b| a.0.total_cmp(&b.0));
        Playback { events, next: 0 }
    }

    /// Feed everything up to music time `t`.
    pub fn drive(&mut self, st: &mut PlayState, t: f32) {
        while let Some(&(at, col, press)) = self.events.get(self.next) {
            if at > t {
                break;
            }
            // judge what the music passed before this press, as the frame
            // it came in on would have
            st.update(at, 0.0);
            st.step(col, at, press);
            self.next += 1;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

/// Plays InputData back through the gameplay rules with no window, at the
/// offset it was recorded with. Returns the play and how many of the
/// presses we matched to the same note within 2 ms of the file's offset.
pub fn simulate(d: &InputData, notes: &[crate::chart::Note], td: &crate::chart::timing::TimingData, columns: usize, scale: f32, mirror: bool) -> (PlayState, usize) {
    let mut st = PlayState::new(notes, td, columns, d.rate, judge::Windows::at_scale(scale), d.global_offset, mirror);
    let pb = Playback::from_input(d, st.shift);
    run_headless(&mut st, pb, d.misses.len());
    let same = st.stats.input_data.iter().zip(&d.events).filter(|(a, b)| a.row == b.row && (a.offset - b.offset).abs() < 0.002).count();
    (st, same)
}

/// Runs a playback to the end of the chart in 2 ms steps. A play quit
/// early (fewer misses saved than notes after its last press) stops a miss
/// window after that press.
fn run_headless(st: &mut PlayState, mut pb: Playback, saved_misses: usize) {
    let dt = 0.002;
    let mut t = pb.events.first().map(|e| e.0).unwrap_or(0.0).min(st.first_time) - 1.0;
    let last_press = pb.events.last().map(|e| e.0).unwrap_or(0.0);
    let after = last_press + st.windows.miss_after() * st.rate;
    let quit = saved_misses < st.notes.iter().filter(|n| n.time > after && n.kind.is_scored_tap()).count();
    let end = if quit { after } else { st.last_time + 5.0 };
    while !st.finished(t) && t < end {
        t += dt * st.rate;
        pb.drive(st, t);
        st.update(t, dt);
    }
}

/// `replay sim`: every score with Etterna InputData, played back and
/// compared with its saved percent. Charts are found in the score's pack.
pub fn sim_check(cfg: &GameConfig, db: &crate::scores::ScoreDb) {
    let mut packs: std::collections::HashMap<String, Vec<(String, std::rc::Rc<crate::chart::Song>, usize)>> = Default::default();
    let (mut n, mut close, mut events, mut same) = (0, 0, 0, 0);
    let (mut v2_n, mut v2_close) = (0, 0);
    let mut worst = (0.0f32, String::new());
    for sc in db.all() {
        let d = load_input(cfg, &sc.key);
        let v2 = load(cfg, &sc.key);
        if d.is_none() && v2.is_none() {
            continue;
        }
        let charts = packs.entry(sc.pack.clone()).or_insert_with(|| {
            let mut v = Vec::new();
            for root in cfg.song_dirs() {
                for sd in crate::config::list_dirs(&root.join(&sc.pack)) {
                    if let Ok(song) = crate::chart::Song::load(&root.join(&sc.pack).join(sd)) {
                        let song = std::rc::Rc::new(song);
                        for i in 0..song.charts.len() {
                            v.push((song.charts[i].chart_key(&song), song.clone(), i));
                        }
                    }
                }
            }
            v
        });
        let Some((_, song, ci)) = charts.iter().find(|c| c.0 == sc.chartkey) else { continue };
        let chart = &song.charts[*ci];
        let mirror = sc.modifiers.contains("Mirror");
        if let Some(r) = &v2 {
            // ReplaysV2 alone: presses at each tap's saved offset
            let mut st = PlayState::new(&chart.notes(), chart.timing(song), chart.columns(), sc.rate, judge::Windows::at_scale(sc.judge_scale), 0.0, mirror);
            let pb = Playback::from_v2(r, &st);
            run_headless(&mut st, pb, r.misses());

            v2_n += 1;
            if (st.stats.wife_percent() - sc.wife).abs() < 0.0005 {
                v2_close += 1;
            } else if std::env::var_os("REPLAY_DEBUG").is_some() {
                let s = &st.stats;
                println!("  v2 {} {:.3}% vs {:.3}%  tns {:?} vs {:?}  holds {}/{}/{} vs {}/{}/{}", sc.key, s.wife_percent() * 100.0, sc.wife * 100.0, &s.tns, sc.tns, s.held, s.let_go, s.missed_hold, sc.held, sc.let_go, sc.missed_hold);
            }
        }
        let Some(d) = d else { continue };
        let (st, ok) = simulate(&d, &chart.notes(), chart.timing(song), chart.columns(), sc.judge_scale, mirror);
        let diff = (st.stats.wife_percent() - sc.wife).abs();
        n += 1;
        events += d.events.len();
        same += ok;
        if diff < 0.0005 {
            close += 1;
        } else if std::env::var_os("REPLAY_DEBUG").is_some() {
            let s = &st.stats;
            println!(
                "  {} {:.3}% vs {:.3}%  events {} matched {}  tns {:?} vs {:?}  holds {}/{}/{} vs {}/{}/{}",
                sc.key, s.wife_percent() * 100.0, sc.wife * 100.0, d.events.len(), ok, &s.tns, sc.tns, s.held, s.let_go, s.missed_hold, sc.held, sc.let_go, sc.missed_hold
            );
        }
        if diff > worst.0 {
            worst = (diff, sc.key.clone());
        }
    }
    println!("{n} InputData replays played back, {close} within 0.05% of their saved percent; worst {:.3}% ({})", worst.0 * 100.0, worst.1);
    println!("{same} of {events} presses/lifts matched the file's note and offset");
    println!("{v2_n} ReplaysV2 played back, {v2_close} within 0.05% of their saved percent");
}

/// Our InputData folder.
pub fn own_input_dir() -> PathBuf {
    crate::config::overrides::data_dir().join("InputData")
}

/// InputData folders, in the same order as `dirs`.
pub fn input_dirs(cfg: &GameConfig) -> Vec<PathBuf> {
    dirs(cfg).iter().filter_map(|d| d.parent().map(|p| p.join("InputData"))).collect()
}

fn valid_key(k: &str) -> bool {
    !k.is_empty() && !k.contains(['/', '\\', '.'])
}

pub fn load_input(cfg: &GameConfig, score_key: &str) -> Option<InputData> {
    if !valid_key(score_key) {
        return None;
    }
    input_dirs(cfg).iter().find_map(|d| read_input(&d.join(format!("{score_key}z"))))
}

pub fn read_input(path: &Path) -> Option<InputData> {
    let f = std::fs::File::open(path).ok()?;
    let mut text = String::new();
    flate2::read::GzDecoder::new(f).read_to_string(&mut text).ok()?;
    InputData::parse(&text)
}

/// Writes `<dir>/<scorekey>z`, gzipped like Etterna's.
pub fn save_input_to(dir: &Path, d: &InputData) -> std::io::Result<()> {
    if d.events.is_empty() || !valid_key(&d.score_key) {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{}z.tmp", d.score_key));
    let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(&tmp)?, flate2::Compression::default());
    gz.write_all(d.to_text().as_bytes())?;
    gz.finish()?;
    std::fs::rename(&tmp, dir.join(format!("{}z", d.score_key)))
}

/// Our replay folder.
pub fn own_dir() -> PathBuf {
    crate::config::overrides::data_dir().join("ReplaysV2")
}

/// Every folder a replay for this profile may be in: ours, comp's Save,
/// and the Etterna install next to comp.
pub fn dirs(cfg: &GameConfig) -> Vec<PathBuf> {
    let mut v = vec![own_dir(), cfg.game_dir.join("Save").join("ReplaysV2")];
    if let Some(parent) = cfg.game_dir.parent() {
        let e = parent.join("Etterna").join("Save").join("ReplaysV2");
        if !v.contains(&e) {
            v.push(e);
        }
    }
    v
}

pub fn load(cfg: &GameConfig, score_key: &str) -> Option<Replay> {
    if !valid_key(score_key) {
        return None;
    }
    dirs(cfg).iter().find_map(|d| std::fs::read(d.join(score_key)).ok()).map(|b| Replay::parse(&String::from_utf8_lossy(&b)))
}

pub fn save_to(dir: &Path, score_key: &str, r: &Replay) -> std::io::Result<()> {
    if r.taps.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{score_key}.tmp"));
    std::fs::write(&tmp, r.to_text())?;
    std::fs::rename(&tmp, dir.join(score_key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_etterna_lines() {
        let text = "0 -0.011451 3\n4308 1.000000 0 2\n12 0.029531 2\nH 4332 0\nH 48 1 1\n";
        let r = Replay::parse(text);
        assert_eq!(r.taps.len(), 3);
        assert_eq!(r.taps[1], ReplayTap { row: 4308, offset: 1.0, col: 0, tap_type: 2 });
        assert_eq!(r.holds, vec![ReplayHold { row: 4332, col: 0, roll: false }, ReplayHold { row: 48, col: 1, roll: true }]);
        assert_eq!(r.to_text(), text);
        assert_eq!(r.misses(), 1);
    }

    #[test]
    fn rescoring_gets_harder_at_higher_judges() {
        let r = Replay::parse("0 0.030000 0\n12 -0.040000 1\n24 0.010000 2\n");
        let j4 = r.wife_at(1.0, None);
        let j7 = r.wife_at(0.66, None);
        assert!(j4 > j7 && j4 <= 1.0, "{j4} {j7}");
        assert_eq!(r.judgments_at(1.0).iter().sum::<u32>(), 3);
        assert!((r.wife_at(1.0, Some(6)) - j4 / 2.0).abs() < 1e-6);
    }

    #[test]
    fn input_data_round_trips_etterna_text() {
        let text = "X64328e2acca3c0654e7f4d4c464fbbbe4982bb12 S01dc7aa9fe158c33df07aae1545e7d985a033a6f 1.000000 -0.635000 0.000000 C900,Overhead 1796724568 3\n\
3 1 0.623549 0 -0.011451 1 3\n\
3 0 0.783605 72 -0.597664 1 3\n\
0 0 1.086587 -1 0.000000 9 3\n\
H 4332 0\n\
H 48 1 1\n\
M 3180 1\n\
X 0 4308 2 0\n";
        let d = InputData::parse(text).unwrap();
        assert_eq!(d.events.len(), 3);
        assert_eq!(d.events[0], InputEvent { col: 3, press: true, time: 0.623549, row: 0, offset: -0.011451, note_type: 1, note_subtype: 3 });
        assert!(!d.events[2].press && d.events[2].row == -1);
        assert_eq!(d.misses, vec![InputMiss { row: 4308, col: 0, note_type: 2, note_subtype: 0 }]);
        assert_eq!(d.mines, vec![(3180, 1)]);
        assert_eq!(d.rng_seed, 1796724568);
        assert_eq!(d.to_text(), text);
        // other versions are refused, as Etterna does
        assert!(InputData::parse(&text.replace(" 1796724568 3", " 1796724568 2")).is_none());
    }

    #[test]
    fn input_data_gzip_round_trip() {
        let dir = std::env::temp_dir().join(format!("etterna-rs-input-{}", std::process::id()));
        let d = InputData {
            chart_key: "Xabc".into(),
            score_key: "Sdef".into(),
            rate: 1.1,
            mods: "none".into(),
            events: vec![InputEvent { col: 1, press: true, time: 2.5, row: 48, offset: 0.01, note_type: 1, note_subtype: 3 }],
            ..Default::default()
        };
        save_input_to(&dir, &d).unwrap();
        let back = read_input(&dir.join("Sdefz")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(back.events, d.events);
        assert_eq!(back.to_text(), d.to_text());
    }

    #[test]
    fn v2_playback_drops_the_dropped_hold() {
        use crate::chart::{timing::{Segment, TimingData}, Note, NoteKind};
        let mut td = TimingData { bpms: vec![Segment { row: 0, value: 60.0 }], ..Default::default() };
        td.normalize();
        let notes = [Note { row: 48, col: 0, kind: NoteKind::Hold { end_row: 480, roll: false } }, Note { row: 96, col: 1, kind: NoteKind::Hold { end_row: 192, roll: false } }];
        let mut st = PlayState::new(&notes, &td, 4, 1.0, judge::Windows::at_scale(1.0), 0.0, false);
        // both heads hit; the first hold dropped at row 240 (5 s)
        let r = Replay::parse("48 0.010000 0 2\n96 -0.005000 1 2\nH 240 0\n");
        let pb = Playback::from_v2(&r, &st);
        run_headless(&mut st, pb, 0);
        assert_eq!((st.stats.held, st.stats.let_go), (1, 1));
        let h = st.stats.replay_holds[0];
        assert!(h.col == 0 && (h.row - 240).abs() <= 2, "{h:?}");
    }

    #[test]
    fn recorded_input_plays_back_the_same() {
        use crate::chart::{timing::{Segment, TimingData}, Note, NoteKind};
        let mut td = TimingData { bpms: vec![Segment { row: 0, value: 150.0 }], ..Default::default() };
        td.normalize();
        let notes = [
            Note { row: 48, col: 0, kind: NoteKind::Tap },
            Note { row: 60, col: 1, kind: NoteKind::Tap },
            Note { row: 72, col: 2, kind: NoteKind::Hold { end_row: 168, roll: false } },
            Note { row: 96, col: 3, kind: NoteKind::Mine },
            Note { row: 120, col: 0, kind: NoteKind::Tap },
            Note { row: 192, col: 1, kind: NoteKind::Tap },
        ];
        let w = judge::Windows::at_scale(1.0);
        let mut st = PlayState::new(&notes, &td, 4, 1.0, w, 0.01, false);
        // a sloppy player: early, late, a held hold, a mine stepped on, a miss
        let presses = [(0, 0.0, 0.012), (1, 0.0, -0.03), (2, 0.0, 0.05), (3, 0.0, 0.01), (0, 0.0, 0.1)];
        let mut t = -1.0;
        while t < 4.0 {
            t += 0.001;
            for &(col, _, off) in &presses {
                let n = st.notes.iter().find(|n| n.col == col && n.tns.is_none()).map(|n| n.time);
                if let Some(nt) = n {
                    if (t - (nt + off)).abs() < 0.0005 {
                        st.step(col, t, true);
                        let hold = st.notes.iter().any(|m| m.col == col && m.hold.as_ref().map(|h| h.active).unwrap_or(false));
                        if !hold {
                            st.step(col, t + 0.0005, false);
                        }
                    }
                }
            }
            if t > 2.6 && st.held[2] {
                st.step(2, t, false);
            }
            st.update(t, 0.001);
        }
        let d = InputData::from_play(&st, "Xc", "Ss", td.offset, 0.01, "C500, Overhead");
        assert_eq!(d.mods, "C500,Overhead");
        let back = InputData::parse(&d.to_text()).unwrap();
        let (again, matched) = simulate(&back, &notes, &td, 4, 1.0, false);
        assert_eq!(again.stats.tns, st.stats.tns);
        assert_eq!((again.stats.held, again.stats.let_go), (st.stats.held, st.stats.let_go));
        assert!((again.stats.wife_percent() - st.stats.wife_percent()).abs() < 1e-4);
        // every press it replayed went to the same note (the last lift came
        // after the chart had ended)
        assert!(matched == again.stats.input_data.len() && matched + 1 >= back.events.len(), "{matched} of {}", back.events.len());
    }

    #[test]
    fn hit_mines_are_not_notes() {
        let r = Replay::parse("0 0.000000 0\n3180 -0.000000 1 4\n");
        assert_eq!(r.notes().count(), 1);
        assert_eq!(r.mines_hit(), 1);
        assert!((r.wife_at(1.0, None) - (2.0 - 7.0) / 2.0).abs() < 1e-6);
    }
}
