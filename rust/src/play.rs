//! Gameplay rules with no rendering: note state, judging, holds, mines and
//! Wife3 totals. Times are music seconds unless named `real`.

use crate::chart::timing::{row_to_beat, TimingData};
use crate::chart::{Note, NoteKind};
use crate::judge::{self, Tns, Windows};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldResult {
    Held,
    LetGo,
    Missed,
}

#[derive(Debug, Clone)]
pub struct HoldState {
    pub end_row: i32,
    pub end_time: f32,
    pub end_beat: f32,
    pub roll: bool,
    pub life: f32,
    pub active: bool,
    pub result: Option<HoldResult>,
}

#[derive(Debug, Clone)]
pub struct PlayNote {
    pub row: i32,
    pub beat: f32,
    pub time: f32,
    pub col: usize,
    pub kind: NoteKind,
    pub judgable: bool,
    pub tns: Option<Tns>,
    /// Real seconds, negative = early (Etterna's replay offset sign).
    pub offset: Option<f32>,
    pub hold: Option<HoldState>,
}

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub tns: [u32; 7],
    pub held: u32,
    pub let_go: u32,
    pub missed_hold: u32,
    pub combo: u32,
    pub max_combo: u32,
    pub wife_points: f32,
    pub wife_max_so_far: f32,
    pub total_taps: u32,
    pub offsets: Vec<(f32, f32)>,
    /// What Etterna writes to ReplaysV2: one line per judged tap, then the
    /// holds that weren't held.
    pub replay_taps: Vec<ReplayTap>,
    pub replay_holds: Vec<ReplayHold>,
    /// Every press and lift, for Etterna's InputData file.
    pub input_data: Vec<InputEvent>,
}

/// One press or lift as Etterna's InputData keeps it (InputDataEvent).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InputEvent {
    pub col: usize,
    pub press: bool,
    /// Etterna's music seconds: ours plus rate * global offset
    pub time: f32,
    /// nearest ungraded note in the column, -1 if none
    pub row: i32,
    /// real seconds from that note, negative = early; 0 with no note
    pub offset: f32,
    /// TapNoteType / TapNoteSubType numbers (9 / 3 = invalid)
    pub note_type: u8,
    pub note_subtype: u8,
}

pub const TNT_INVALID: u8 = 9;
pub const TNST_INVALID: u8 = 3;

/// Etterna's (TapNoteType, TapNoteSubType) for a note.
pub fn tap_note_types(k: NoteKind) -> (u8, u8) {
    match k {
        NoteKind::Tap => (1, TNST_INVALID),
        NoteKind::Hold { roll, .. } => (2, roll as u8),
        NoteKind::Mine => (4, TNST_INVALID),
        NoteKind::Lift => (5, TNST_INVALID),
        NoteKind::AutoKeysound => (6, TNST_INVALID),
        NoteKind::Fake => (7, TNST_INVALID),
    }
}

/// `row offset column [type]`; offset is 1.0 for a miss, type 4 a hit mine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReplayTap {
    pub row: i32,
    pub offset: f32,
    pub col: usize,
    /// TapNoteType: 1 tap, 2 hold head, 4 mine, 5 lift
    pub tap_type: u8,
}

/// `H row column [subtype]`: a hold not held to the end, at the row it
/// was dropped on (a missed one's end row); subtype 1 = roll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplayHold {
    pub row: i32,
    pub col: usize,
    pub roll: bool,
}

impl Stats {
    pub fn wife_percent(&self) -> f32 {
        let max = 2.0 * self.total_taps as f32;
        if max <= 0.0 {
            0.0
        } else {
            self.wife_points / max
        }
    }
    /// The score rejudged at another judge scale (1.0 = J4), the way Etterna
    /// keeps SSRNormPercent: taps rescored, mines and holds as they were.
    pub fn wife_at(&self, scale: f32) -> f32 {
        let max = 2.0 * self.total_taps as f32;
        if max <= 0.0 {
            return 0.0;
        }
        let taps: f32 = self
            .offsets
            .iter()
            .map(|&(_, o)| if o >= 1.0 { judge::WIFE3_MISS_WEIGHT } else { judge::wife3(o, scale) })
            .sum();
        let other = self.tns[6] as f32 * judge::WIFE3_MINE_HIT_WEIGHT + (self.let_go + self.missed_hold) as f32 * judge::WIFE3_HOLD_DROP_WEIGHT;
        (taps + other) / max
    }
    pub fn current_percent(&self) -> f32 {
        if self.wife_max_so_far <= 0.0 {
            0.0
        } else {
            self.wife_points / self.wife_max_so_far
        }
    }
    pub fn mean_ms(&self) -> f32 {
        let hits: Vec<f32> = self.offsets.iter().map(|o| o.1).filter(|o| o.abs() < 0.18).collect();
        if hits.is_empty() {
            0.0
        } else {
            hits.iter().sum::<f32>() / hits.len() as f32 * 1000.0
        }
    }
    pub fn sd_ms(&self) -> f32 {
        let hits: Vec<f32> = self.offsets.iter().map(|o| o.1 * 1000.0).filter(|o| o.abs() < 180.0).collect();
        if hits.len() < 2 {
            return 0.0;
        }
        let m = hits.iter().sum::<f32>() / hits.len() as f32;
        (hits.iter().map(|o| (o - m) * (o - m)).sum::<f32>() / (hits.len() - 1) as f32).sqrt()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct JudgeEvent {
    pub col: usize,
    pub tns: Tns,
    pub offset: f32,
}

pub struct PlayState {
    pub notes: Vec<PlayNote>,
    /// Indices of `notes` per column, in time order.
    pub by_col: Vec<Vec<usize>>,
    pub columns: usize,
    pub rate: f32,
    pub windows: Windows,
    pub stats: Stats,
    pub held: Vec<bool>,
    /// music time of each column's last press
    down_at: Vec<f32>,
    /// First not-yet-passed note per column (miss scan cursor).
    cursor: Vec<usize>,
    pub last_event: Option<JudgeEvent>,
    pub events: Vec<JudgeEvent>,
    pub first_time: f32,
    pub last_time: f32,
    /// rate * global offset: Etterna's music seconds are ours plus this
    pub shift: f32,
    td: TimingData,
}

impl PlayState {
    /// `global_offset` is PREFSMAN GlobalOffsetSeconds; Etterna subtracts
    /// rate*offset from every note's time.
    pub fn new(notes: &[Note], td: &TimingData, columns: usize, rate: f32, windows: Windows, global_offset: f32, mirror: bool) -> Self {
        let shift = rate * global_offset;
        let mut out: Vec<PlayNote> = notes
            .iter()
            .filter(|n| (n.col as usize) < columns)
            .map(|n| {
                let col = if mirror { columns - 1 - n.col as usize } else { n.col as usize };
                let hold = match n.kind {
                    NoteKind::Hold { end_row, roll } => Some(HoldState {
                        end_row,
                        end_time: td.time_at_row(end_row) - shift,
                        end_beat: row_to_beat(end_row),
                        roll,
                        life: 1.0,
                        active: false,
                        result: None,
                    }),
                    _ => None,
                };
                PlayNote {
                    row: n.row,
                    beat: row_to_beat(n.row),
                    time: td.time_at_row(n.row) - shift,
                    col,
                    kind: n.kind,
                    judgable: td.is_judgable_at_row(n.row),
                    tns: None,
                    offset: None,
                    hold,
                }
            })
            .collect();
        out.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap().then(a.col.cmp(&b.col)));
        let mut by_col = vec![Vec::new(); columns];
        for (i, n) in out.iter().enumerate() {
            by_col[n.col].push(i);
        }
        let total_taps = out.iter().filter(|n| n.judgable && n.kind.is_scored_tap()).count() as u32;
        let first_time = out.first().map(|n| n.time).unwrap_or(0.0);
        let last_time = out
            .iter()
            .map(|n| n.hold.as_ref().map(|h| h.end_time).unwrap_or(n.time))
            .fold(f32::MIN, f32::max)
            .max(first_time);
        PlayState {
            notes: out,
            by_col,
            columns,
            rate,
            windows,
            stats: Stats { total_taps, ..Default::default() },
            held: vec![false; columns],
            down_at: vec![f32::MIN; columns],
            cursor: vec![0; columns],
            last_event: None,
            events: Vec::new(),
            first_time,
            last_time,
            shift,
            td: td.clone(),
        }
    }

    /// Chart time of a row (before the global offset shift).
    pub fn time_at_row(&self, row: i32) -> f32 {
        self.td.time_at_row(row)
    }

    /// Player::GetClosestNote: the nearest ungraded note in the column
    /// within the step search range (the judge windows plus a beat each
    /// way). A mine already passed doesn't count when a later note is there.
    fn closest_note(&self, col: usize, t: f32) -> Option<usize> {
        let reach = (self.windows.miss_after() + 0.05) * self.rate;
        let pos = t + self.shift;
        let lo = self.td.beat_at_time(pos - reach).0 - 1.0;
        let hi = self.td.beat_at_time(pos + reach).0 + 1.0;
        let (mut prev, mut next) = (None, None);
        for &i in &self.by_col[col] {
            let n = &self.notes[i];
            if n.beat > hi {
                break;
            }
            if n.beat < lo || n.tns.is_some() || !n.judgable || matches!(n.kind, NoteKind::Fake | NoteKind::AutoKeysound) {
                continue;
            }
            if n.time <= t {
                prev = Some(i);
            } else {
                next = Some(i);
                break;
            }
        }
        match (prev, next) {
            (Some(p), Some(n)) => {
                if self.notes[p].kind == NoteKind::Mine || (self.notes[n].time - t).abs() <= (t - self.notes[p].time).abs() {
                    Some(n)
                } else {
                    Some(p)
                }
            }
            (p, n) => p.or(n),
        }
    }

    fn record(&mut self, i: usize, tns: Tns, offset: f32) {
        let n = &mut self.notes[i];
        n.tns = Some(tns);
        n.offset = Some(offset);
        let col = n.col;
        let time = n.time;
        let (row, tap_type) = (n.row, n.kind.tap_note_type());
        let s = &mut self.stats;
        // Etterna writes hit mines too, as offset 0 type 4
        let offset_out = match tns {
            Tns::Miss => 1.0,
            Tns::HitMine => 0.0,
            _ => offset,
        };
        s.replay_taps.push(ReplayTap { row, offset: offset_out, col, tap_type });
        s.tns[tns.index()] += 1;
        match tns {
            Tns::HitMine => {
                s.wife_points += judge::WIFE3_MINE_HIT_WEIGHT;
            }
            Tns::Miss => {
                s.wife_points += judge::WIFE3_MISS_WEIGHT;
                s.wife_max_so_far += 2.0;
                s.combo = 0;
                s.offsets.push((time, 1.0));
            }
            _ => {
                s.wife_points += judge::wife3(offset, self.windows.scale);
                s.wife_max_so_far += 2.0;
                s.offsets.push((time, offset));
                if tns.breaks_combo() {
                    s.combo = 0;
                } else {
                    s.combo += 1;
                    s.max_combo = s.max_combo.max(s.combo);
                }
            }
        }
        let ev = JudgeEvent { col, tns, offset };
        self.last_event = Some(ev);
        self.events.push(ev);
    }

    /// A hold's end. `t` is when: Etterna's replay keeps the song row a
    /// hold was dropped on, and a missed hold's end row (SetHoldJudgment).
    fn hold_result(&mut self, i: usize, r: HoldResult, t: f32) {
        let pos = t + self.shift;
        let now_row = crate::chart::timing::beat_to_row(self.td.beat_at_time(pos).0);
        let h = self.notes[i].hold.as_mut().unwrap();
        if h.result.is_some() {
            return;
        }
        h.result = Some(r);
        h.active = false;
        let roll = h.roll;
        let row = if r == HoldResult::Missed { h.end_row } else { now_row };
        if r != HoldResult::Held {
            let col = self.notes[i].col;
            self.stats.replay_holds.push(ReplayHold { row, col, roll });
        }
        match r {
            HoldResult::Held => self.stats.held += 1,
            HoldResult::LetGo => {
                self.stats.let_go += 1;
                self.stats.wife_points += judge::WIFE3_HOLD_DROP_WEIGHT;
            }
            HoldResult::Missed => {
                self.stats.missed_hold += 1;
                self.stats.wife_points += judge::WIFE3_HOLD_DROP_WEIGHT;
            }
        }
    }

    fn active_hold_in(&self, col: usize, t: f32) -> bool {
        self.by_col[col].iter().any(|&i| {
            let n = &self.notes[i];
            n.hold.as_ref().map(|h| h.active && n.time <= t && t < h.end_time).unwrap_or(false)
        })
    }

    /// Key pressed (`down`) or released in `col` at music time `t`
    /// (Player::Step).
    pub fn step(&mut self, col: usize, t: f32, down: bool) {
        if col >= self.columns {
            return;
        }
        let near = self.closest_note(col, t);
        // InputData: the press or lift and the note it went to
        let pos = t + self.shift;
        self.stats.input_data.push(match near {
            Some(i) => {
                let n = &self.notes[i];
                let (note_type, note_subtype) = tap_note_types(n.kind);
                InputEvent { col, press: down, time: pos, row: n.row, offset: (t - n.time) / self.rate, note_type, note_subtype }
            }
            None => InputEvent { col, press: down, time: pos, row: -1, offset: 0.0, note_type: TNT_INVALID, note_subtype: TNST_INVALID },
        });
        if down && !self.held[col] {
            self.down_at[col] = t;
        }
        self.held[col] = down;
        if down {
            // Rolls refill on every press.
            for &i in &self.by_col[col] {
                let n = &mut self.notes[i];
                if let Some(h) = n.hold.as_mut() {
                    if h.active && h.roll && n.time <= t && t < h.end_time {
                        h.life = 1.0;
                    }
                }
            }
        }
        let Some(i) = near else { return };
        let n = &self.notes[i];
        // fNoteOffset = (step - music)/rate; replay offsets are -fNoteOffset.
        let note_offset = (n.time - t) / self.rate;
        let secs = note_offset.abs();
        let kind = n.kind;
        if kind == NoteKind::Mine {
            if down && secs <= judge::MINE_WINDOW_SEC {
                self.record(i, Tns::HitMine, -note_offset);
            }
            return;
        }
        let is_head = matches!(kind, NoteKind::Hold { .. });
        if !is_head && self.active_hold_in(col, t) && secs > judge::TAP_IN_HOLD_REQ_SEC {
            return;
        }
        if (kind == NoteKind::Lift) != down {
            if let Some(tns) = self.windows.judge(note_offset) {
                self.record(i, tns, -note_offset);
                if let Some(h) = self.notes[i].hold.as_mut() {
                    h.active = true;
                    h.life = 1.0;
                }
            }
        }
    }

    /// Advance to music time `t` (`dt_real` since last update): misses,
    /// mines crossed while held, hold life.
    pub fn update(&mut self, t: f32, dt_real: f32) {
        let miss_after = self.windows.miss_after() * self.rate;
        for col in 0..self.columns {
            let idxs = self.by_col[col].clone();
            let mut c = self.cursor[col];
            while c < idxs.len() {
                let i = idxs[c];
                let n = &self.notes[i];
                let hold_open = n.hold.as_ref().map(|h| h.result.is_none()).unwrap_or(false);
                if n.tns.is_some() && !hold_open {
                    c += 1;
                    continue;
                }
                if n.time > t {
                    break;
                }
                match n.kind {
                    NoteKind::Mine => {
                        if n.tns.is_none() && n.judgable {
                            // CrossedRows: a mine explodes if its column was
                            // already down when the row went by
                            if self.held[col] && self.down_at[col] <= n.time && (t - n.time) / self.rate <= judge::MINE_WINDOW_SEC {
                                self.record(i, Tns::HitMine, 0.0);
                            } else if (t - n.time) / self.rate > judge::MINE_WINDOW_SEC {
                                // avoided
                                self.notes[i].tns = Some(Tns::W1);
                                self.notes[i].offset = None;
                            }
                        }
                        if self.notes[i].tns.is_some() {
                            c += 1;
                        } else {
                            break;
                        }
                    }
                    NoteKind::Fake | NoteKind::AutoKeysound => {
                        self.notes[i].tns = Some(Tns::W1);
                        c += 1;
                    }
                    _ if !n.judgable => {
                        self.notes[i].tns = Some(Tns::W1);
                        if self.notes[i].hold.is_some() {
                            self.notes[i].hold.as_mut().unwrap().result = Some(HoldResult::Held);
                        }
                        c += 1;
                    }
                    _ => {
                        if n.tns.is_none() {
                            if t - n.time > miss_after {
                                self.record(i, Tns::Miss, 1.0);
                                if self.notes[i].hold.is_some() {
                                    self.hold_result(i, HoldResult::Missed, t);
                                }
                                c += 1;
                                continue;
                            }
                            // still hittable; later notes in this column can wait
                            break;
                        }
                        // judged hold head with an open body
                        let held = self.held[col];
                        let h = self.notes[i].hold.as_mut().unwrap();
                        if t >= h.end_time {
                            let r = if h.life > 0.0 { HoldResult::Held } else { HoldResult::LetGo };
                            self.hold_result(i, r, t);
                            c += 1;
                            continue;
                        }
                        if h.roll {
                            h.life -= dt_real / judge::ROLL_DROP_SEC;
                        } else if held {
                            h.life = 1.0;
                        } else {
                            h.life -= dt_real / judge::HOLD_DROP_SEC;
                        }
                        if h.life <= 0.0 {
                            h.life = 0.0;
                            self.hold_result(i, HoldResult::LetGo, t);
                            c += 1;
                            continue;
                        }
                        // hold still running: notes after it may still need
                        // miss checks, so look past it without moving the cursor
                        let mut k = c + 1;
                        while k < idxs.len() {
                            let j = idxs[k];
                            let m = &self.notes[j];
                            if m.time > t {
                                break;
                            }
                            if m.tns.is_none() && m.kind.is_scored_tap() && m.judgable && t - m.time > miss_after {
                                self.record(j, Tns::Miss, 1.0);
                                if self.notes[j].hold.is_some() {
                                    self.hold_result(j, HoldResult::Missed, t);
                                }
                            }
                            k += 1;
                        }
                        break;
                    }
                }
            }
            self.cursor[col] = c;
        }
    }

    pub fn finished(&self, t: f32) -> bool {
        t > self.last_time + 0.5 * self.rate
            && self.notes.iter().all(|n| n.tns.is_some() || !n.kind.is_scored_tap())
    }

    /// Autoplay: perfect hits and holds.
    pub fn autoplay(&mut self, t: f32) {
        for col in 0..self.columns {
            let mut want_down = false;
            let mut press_now = false;
            for &i in &self.by_col[col] {
                let n = &self.notes[i];
                if n.tns.is_none() && n.judgable && matches!(n.kind, NoteKind::Tap | NoteKind::Hold { .. }) && n.time <= t {
                    press_now = true;
                }
                if let Some(h) = &n.hold {
                    if h.active && t < h.end_time {
                        want_down = true;
                    }
                }
            }
            if press_now {
                // judge at exact note times
                let idxs = self.by_col[col].clone();
                for i in idxs {
                    let n = &self.notes[i];
                    if n.tns.is_none() && n.judgable && matches!(n.kind, NoteKind::Tap | NoteKind::Hold { .. }) && n.time <= t {
                        let nt = n.time;
                        self.step(col, nt, true);
                        self.held[col] = false;
                    }
                }
                want_down = want_down || self.by_col[col].iter().any(|&i| self.notes[i].hold.as_ref().map(|h| h.active).unwrap_or(false));
            }
            self.held[col] = want_down;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::timing::Segment;
    use crate::config::Preferences;

    fn td() -> TimingData {
        let mut t = TimingData { bpms: vec![Segment { row: 0, value: 60.0 }], ..Default::default() };
        t.normalize();
        t
    }
    fn st(notes: &[Note]) -> PlayState {
        PlayState::new(notes, &td(), 4, 1.0, Windows::from_prefs(&Preferences::default()), 0.0, false)
    }
    fn tap(row: i32, col: u8) -> Note {
        Note { row, col, kind: NoteKind::Tap }
    }

    #[test]
    fn perfect_and_miss() {
        let mut s = st(&[tap(48, 0), tap(96, 1)]);
        s.step(0, 1.0, true);
        s.step(0, 1.0, false);
        s.update(3.0, 0.01);
        assert_eq!(s.stats.tns[Tns::W1.index()], 1);
        assert_eq!(s.stats.tns[Tns::Miss.index()], 1);
        assert!((s.stats.wife_percent() - (2.0 - 5.5) / 4.0).abs() < 1e-6);
        let text = crate::replay::Replay::from_stats(&s.stats).to_text();
        assert_eq!(text, "48 -0.000000 0\n96 1.000000 1\n");
    }

    #[test]
    fn hold_drop() {
        let mut s = st(&[Note { row: 48, col: 0, kind: NoteKind::Hold { end_row: 192, roll: false } }]);
        s.step(0, 1.0, true);
        s.update(1.1, 0.1);
        s.step(0, 1.2, false);
        let mut t = 1.2;
        while t < 4.5 {
            t += 0.01;
            s.update(t, 0.01);
        }
        assert_eq!(s.stats.let_go, 1);
        assert!((s.stats.wife_points - (2.0 - 4.5)).abs() < 1e-5);
        // rejudging at the scale it was played on changes nothing
        assert!((s.stats.wife_at(s.windows.scale) - s.stats.wife_percent()).abs() < 1e-6);
        // the replay keeps the head (type 2) and the dropped hold
        assert_eq!(s.stats.replay_taps, vec![ReplayTap { row: 48, offset: 0.0, col: 0, tap_type: 2 }]);
        // dropped a quarter second after the lift, at 60 BPM
        assert_eq!(s.stats.replay_holds.len(), 1);
        let h = s.stats.replay_holds[0];
        assert!(h.col == 0 && !h.roll && (h.row - 70).abs() <= 2, "{h:?}");
        let r = crate::replay::Replay::from_stats(&s.stats);
        assert!((r.wife_at(s.windows.scale, None) - s.stats.wife_percent()).abs() < 1e-6);
    }

    #[test]
    fn rescore_at_other_judges() {
        let mut s = st(&[tap(48, 0), tap(96, 1), tap(144, 2)]);
        s.step(0, 1.03, true);
        s.step(1, 2.0, true);
        let mut t = 2.0;
        while t < 4.0 {
            t += 0.01;
            s.update(t, 0.01);
        }
        let here = s.stats.wife_at(s.windows.scale);
        assert!((here - s.stats.wife_percent()).abs() < 1e-6);
        // a stricter judge scores the 30 ms hit lower, a looser one higher
        assert!(s.stats.wife_at(0.5) < here && s.stats.wife_at(1.5) > here);
    }

    #[test]
    fn autoplay_is_perfect() {
        let mut s = st(&[tap(48, 0), tap(72, 1), Note { row: 96, col: 2, kind: NoteKind::Hold { end_row: 144, roll: false } }]);
        let mut t = 0.0;
        while t < 5.0 {
            t += 0.001;
            s.autoplay(t);
            s.update(t, 0.001);
        }
        assert!(s.stats.wife_percent() > 0.999, "{}", s.stats.wife_percent());
        assert_eq!(s.stats.held, 1);
    }
}
