//! A score's accuracy in other systems (Themes/comp/Scripts/43
//! comp_accuracy.lua): Wife3 and Wife2 at any judge, StepMania dance points,
//! and osu!mania accuracy (ScoreV1 and ScoreV2) at any OD. Worked out from
//! the play's tap offsets, so it is exact for Wife and DP and close for osu!
//! (osu! also judges long note releases, which Etterna doesn't record).

use std::sync::Mutex;

use crate::judge;
use crate::play::Stats;

const MISS_MS: f32 = 180.0;

/// What the measures need from a play.
#[derive(Debug, Clone, Default)]
pub struct PlayData {
    /// tap offsets in ms; misses are 1000
    pub offsets: Vec<f32>,
    pub taps: u32,
    /// misses the replay has no offset for
    pub unrecorded: u32,
    pub holds: u32,
    pub holds_hit: u32,
    pub holds_missed: u32,
    pub mines_hit: u32,
}

impl PlayData {
    pub fn from_stats(s: &Stats) -> Self {
        let r = crate::replay::Replay::from_stats(s);
        let offsets: Vec<f32> = r.notes().map(|t| if t.offset >= 1.0 || t.offset.abs() * 1000.0 >= MISS_MS { 1000.0 } else { t.offset * 1000.0 }).collect();
        let total = (s.tns[..6].iter().sum::<u32>()).max(offsets.len() as u32);
        let holds = s.held + s.let_go + s.missed_hold;
        PlayData {
            unrecorded: total - offsets.len() as u32,
            offsets,
            taps: total,
            holds,
            holds_hit: s.held.min(holds),
            holds_missed: holds - s.held.min(holds),
            mines_hit: r.mines_hit() as u32,
        }
    }

    /// points over the taps, holds and mines, as a percent of 2 per tap
    fn wife_like(&self, per_tap: impl Fn(f32) -> f32, hold_miss: f32, mine_hit: f32) -> f32 {
        if self.taps == 0 {
            return 0.0;
        }
        let p: f32 = self.offsets.iter().map(|&o| per_tap(o)).sum::<f32>()
            + self.unrecorded as f32 * per_tap(1000.0)
            + self.holds_missed as f32 * hold_miss
            + self.mines_hit as f32 * mine_hit;
        p / (self.taps as f32 * 2.0) * 100.0
    }

    /// counts per window (upper bounds in ms); the last count is the misses
    fn count_windows(&self, windows: &[f32]) -> Vec<u32> {
        let mut c = vec![0u32; windows.len() + 1];
        for o in &self.offsets {
            let a = o.abs();
            let i = windows.iter().position(|&b| a <= b).unwrap_or(windows.len());
            c[i] += 1;
        }
        c[windows.len()] += self.unrecorded;
        c
    }

    fn osu(&self, od: i32, v2: bool) -> f32 {
        if self.taps == 0 {
            return 0.0;
        }
        let od = od as f32;
        let c = self.count_windows(&[16.0, 64.0 - 3.0 * od, 97.0 - 3.0 * od, 127.0 - 3.0 * od, 151.0 - 3.0 * od]);
        let max = if v2 { 305.0 } else { 300.0 };
        let pts = max * c[0] as f32 + 300.0 * c[1] as f32 + 200.0 * c[2] as f32 + 100.0 * c[3] as f32 + 50.0 * c[4] as f32;
        pts / (max * self.taps as f32) * 100.0
    }
}

/// Etterna's wife2 curve, `ms` the offset in ms.
fn wife2(ms: f32, ts: f32) -> f32 {
    let dev = 95.0 * ts;
    let y = (1.0 - 2f32.powf(-ms * ms / (dev * dev))).powi(2);
    (2.0 - -8.0) * (1.0 - y) + -8.0
}

/// ms.JudgeScalers for J4..Justice (settings 4..9)
fn scale(j: i32) -> f32 {
    judge::JUDGES.get((j - 1).clamp(0, 8) as usize).map(|x| x.0).unwrap_or(1.0)
}

pub const JUDGES: &[i32] = &[4, 5, 6, 7, 8, 9];
pub const ODS: &[i32] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Measure {
    Wife3,
    Wife2,
    Dp,
    Osu,
    OsuV2,
}

pub const MEASURES: [Measure; 5] = [Measure::Wife3, Measure::Wife2, Measure::Dp, Measure::Osu, Measure::OsuV2];

impl Measure {
    pub fn name(self) -> &'static str {
        match self {
            Measure::Wife3 => "Wife3",
            Measure::Wife2 => "Wife2",
            Measure::Dp => "DP",
            Measure::Osu => "osu!mania",
            Measure::OsuV2 => "osu!mania V2",
        }
    }

    pub fn settings(self) -> &'static [i32] {
        match self {
            Measure::Osu | Measure::OsuV2 => ODS,
            _ => JUDGES,
        }
    }

    pub fn label(self, s: i32) -> String {
        match self {
            Measure::Osu | Measure::OsuV2 => format!("OD{s}"),
            _ if s == 9 => "Justice".into(),
            _ => format!("J{s}"),
        }
    }

    /// percent
    pub fn compute(self, p: &PlayData, s: i32) -> f32 {
        match self {
            Measure::Wife3 => {
                let ts = scale(s);
                p.wife_like(|o| judge::wife3(o.abs() / 1000.0, ts), judge::WIFE3_HOLD_DROP_WEIGHT, judge::WIFE3_MINE_HIT_WEIGHT)
            }
            Measure::Wife2 => {
                let ts = scale(s);
                p.wife_like(|o| wife2(o.abs().min(1000.0), ts), -6.0, -8.0)
            }
            Measure::Dp => {
                let ts = scale(s);
                let c = p.count_windows(&[22.5 * ts, 45.0 * ts, 90.0 * ts, 135.0 * ts, (180.0 * ts).max(180.0)]);
                let pts = 2.0 * (c[0] + c[1]) as f32 + c[2] as f32 - 4.0 * c[4] as f32 - 8.0 * c[5] as f32 + 6.0 * p.holds_hit as f32 - 8.0 * p.mines_hit as f32;
                let max = 2.0 * p.taps as f32 + 6.0 * p.holds as f32;
                if max > 0.0 {
                    pts / max * 100.0
                } else {
                    0.0
                }
            }
            Measure::Osu => p.osu(s, false),
            Measure::OsuV2 => p.osu(s, true),
        }
    }
}

/// The player's pick, kept while the game runs: (measure, setting per measure).
static STATE: Mutex<(usize, [Option<i32>; 5])> = Mutex::new((0, [None; 5]));

/// A.current; `judge` is the play's judge (4..9), the start for judge systems.
pub fn current(judge: i32) -> (Measure, i32) {
    let st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let m = MEASURES[st.0 % MEASURES.len()];
    let s = st.1[st.0 % MEASURES.len()].unwrap_or(if m.settings() == JUDGES { judge.clamp(4, 9) } else { 8 });
    (m, s)
}

/// A.step: `dm` moves through the systems, `ds` through the judges / ODs.
pub fn step(dm: i32, ds: i32, judge: i32) {
    let n = MEASURES.len() as i32;
    {
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        st.0 = (st.0 as i32 + dm).rem_euclid(n) as usize;
    }
    if ds != 0 {
        let (m, s) = current(judge);
        let set = m.settings();
        let i = set.iter().position(|&v| v == s).unwrap_or(0) as i32;
        let v = set[(i + ds).clamp(0, set.len() as i32 - 1) as usize];
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let k = st.0;
        st.1[k] = Some(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(offsets: &[f32]) -> PlayData {
        PlayData { offsets: offsets.to_vec(), taps: offsets.len() as u32, ..Default::default() }
    }

    #[test]
    fn perfect_play_is_100_everywhere() {
        let p = play(&[0.0, 1.0, -1.5, 0.5]);
        for m in MEASURES {
            for &s in m.settings().iter().take(3) {
                assert!((m.compute(&p, s) - 100.0).abs() < 1e-3, "{} {s}", m.name());
            }
        }
    }

    #[test]
    fn osu_windows() {
        // OD8: 300g <=16, 300 <=40, 200 <=73, 100 <=103, 50 <=127
        let p = play(&[10.0, 30.0, 60.0, 100.0, 120.0, 1000.0]);
        let v1 = Measure::Osu.compute(&p, 8);
        assert!((v1 - (300.0 + 300.0 + 200.0 + 100.0 + 50.0) / 1800.0 * 100.0).abs() < 1e-3);
        let v2 = Measure::OsuV2.compute(&p, 8);
        assert!((v2 - (305.0 + 300.0 + 200.0 + 100.0 + 50.0) / (305.0 * 6.0) * 100.0).abs() < 1e-3);
    }

    #[test]
    fn dp_and_misses() {
        let mut p = play(&[0.0, 1000.0]);
        p.holds = 1;
        p.holds_hit = 1;
        // (2 - 8 + 6) / (4 + 6)
        assert!(Measure::Dp.compute(&p, 4).abs() < 1e-3);
        assert!(Measure::Wife3.compute(&p, 4) < 50.0);
        assert!(wife2(1000.0, 1.0) < -7.9);
    }
}
