//! Base difficulties (SequencedBaseDiffCalc.h): nps base and interval
//! points, the grindscaler, the tech base (techyo) and the generic jack
//! sequencer. The chordjack/ms bases there only feed debug output.

use super::seq::{Ct, SequencerGeneral, GUARANTEED_RESET_BUFFER_MS, JACK_LEN_CAP, JACK_SPACING_BUFFER_MS, JACK_SPEED_INCREASE_CUTOFF_FACTOR};
use super::util::*;
use super::CalcData;

const MIN_THRESHOLD: f32 = 0.65;

/// NPSBase and itv_points for this hand
pub fn actual_cancer(c: &mut CalcData, hand: usize) {
    for itv in 0..c.numitv {
        let mut notes = 0;
        for row in 0..c.itv_size[itv] {
            notes += c.adj_ni[itv][row].hand_counts[hand];
        }
        let nps = notes as f32 * FINALSCALER * 1.6;
        c.base_diff[hand][dv::NPS_BASE][itv] = nps;
        c.itv_points[hand][itv] = notes * 2;
    }
}

/// grindscaler from the smoothed nps base
pub fn grindscale(c: &mut CalcData) {
    let mut populated = 0;
    let mut avg_notes = 0.0f32;
    let notes_at = |c: &CalcData, itv: usize| {
        let mut n = 0.0f32;
        for h in 0..2 {
            n += c.base_diff[h][dv::NPS_BASE][itv];
        }
        n
    };
    for itv in 0..c.numitv {
        let n = notes_at(c, itv);
        if n > 0.0 {
            avg_notes += n;
            populated += 1;
        }
    }
    if populated > 0 {
        avg_notes /= populated as f32;
        let mut failed = 0;
        for itv in 0..c.numitv {
            let n = notes_at(c, itv);
            if n > 0.0 && n < avg_notes * MIN_THRESHOLD {
                failed += 1;
            }
        }
        let file_length = itv_idx_to_time(populated - failed);
        let ping = 0.3f32;
        let timescaler = (ping * ((file_length + 1.0).ln() / 6.2f32.ln())) + ping;
        c.grindscaler = clamp(timescaler, 0.1, 1.0);
    } else {
        c.grindscaler = 0.1;
    }
}

/// techyo: tech base from a small moving window of chaos values
#[derive(Clone, Debug, Default)]
pub struct Techyo {
    row_counter: usize,
    teehee: Mw<f32>,
    rm_itv_max_diff: f32,
    tc_static: Vec<f32>,
}

impl Techyo {
    pub fn advance_base(&mut self, seq: &SequencerGeneral, ct: Ct) {
        if self.row_counter >= MAX_ROWS_FOR_SINGLE_INTERVAL {
            return;
        }
        let chaos = calc_chaos_comp(seq, ct);
        self.teehee.push(chaos);
        let v = self.teehee.mean(2);
        if self.tc_static.len() <= self.row_counter {
            self.tc_static.resize(self.row_counter + 1, 0.0);
        }
        self.tc_static[self.row_counter] = v;
        self.row_counter += 1;
    }
    pub fn advance_rm_comp(&mut self, rm_diff: f32) {
        self.rm_itv_max_diff = fmax(self.rm_itv_max_diff, rm_diff);
    }
    fn tc_base(&self) -> f32 {
        if self.row_counter == 0 {
            return 0.0;
        }
        let mut ms_total = 0.0f32;
        for i in 0..self.row_counter {
            ms_total += self.tc_static[i];
        }
        ms_to_scaled_nps(ms_total / self.row_counter as f32)
    }
    /// TechBase for the interval
    pub fn itv_diff(&self, nps_base: f32) -> f32 {
        let mut rmbase = self.rm_itv_max_diff;
        let nps_biased_chaos_base = weighted_average(self.tc_base(), nps_base, 4.0, 9.0);
        if rmbase >= nps_biased_chaos_base {
            rmbase = weighted_average(rmbase, nps_biased_chaos_base, 1.0, 1.0);
        }
        fmax(nps_biased_chaos_base, rmbase)
    }
    pub fn interval_end(&mut self) {
        self.row_counter = 0;
        self.rm_itv_max_diff = 0.0;
    }
    pub fn full_reset(&mut self) {
        self.row_counter = 0;
        self.rm_itv_max_diff = 0.0;
        self.teehee.zero();
    }
}

fn calc_chaos_comp(seq: &SequencerGeneral, ct: Ct) -> f32 {
    let a = seq.sc_ms_now(ct, true);
    let b = if ct == Ct::OhJump { seq.sc_ms_now(ct, false) } else { seq.cc_ms_now() };
    let c = (a + b) / 2.0;
    let pineapple = clamp(seq.mw_any_ms.cv(4) + 0.5, 0.5, 1.0);
    let porcupine = clamp(seq.mw_sc_ms[0].cv(4) + 0.5, 0.5, 1.0);
    let sequins = clamp(seq.mw_sc_ms[1].cv(4) + 0.5, 0.5, 1.0);
    let vertebrae = clamp((pineapple + porcupine + sequins) / 3.0, 0.5, 1.0);
    c / vertebrae
}

/// propz: chord proportions for the 4k chordjack multiplier
#[derive(Clone, Debug, Default)]
pub struct Propz {
    taps_by_size: [i32; 4],
}

impl Propz {
    pub fn advance(&mut self, row_count: i32) {
        if row_count - 1 >= 4 || row_count < 1 {
            return;
        }
        self.taps_by_size[(row_count - 1) as usize] += row_count;
    }
    pub fn prop(&self, size: usize) -> f32 {
        let n = self.taps_by_size[size] as f32;
        let d = self.taps_by_size[0] as f32;
        if d == 0.0 {
            return 9_999_999.0;
        }
        n / d
    }
    pub fn full_reset(&mut self) {
        self.taps_by_size = [0; 4];
    }
}

/// jack_col: one column of oversimplified_jacks
#[derive(Clone, Copy, Debug)]
struct JackCol {
    len: i32,
    last_ms: f32,
    max_ms: f32,
    len_capped_ms: f32,
    last_note_sec: f32,
    start_note_sec: f32,
}

impl Default for JackCol {
    fn default() -> Self {
        JackCol { len: 1, last_ms: MS_INIT, max_ms: MS_INIT, len_capped_ms: MS_INIT, last_note_sec: S_INIT, start_note_sec: S_INIT }
    }
}

impl JackCol {
    fn check_reset(&mut self, now: f32) {
        if ms_from(now, self.last_note_sec) > GUARANTEED_RESET_BUFFER_MS {
            *self = JackCol::default();
        }
    }
    fn advance(&mut self, now: f32) {
        self.last_ms = ms_from(now, self.last_note_sec);
        if self.last_ms > self.max_ms + JACK_SPACING_BUFFER_MS || self.last_ms * JACK_SPEED_INCREASE_CUTOFF_FACTOR < self.max_ms {
            self.start_note_sec = self.last_note_sec;
            self.len = 2;
        } else {
            self.len += 1;
        }
        self.max_ms = self.last_ms;
        self.last_note_sec = now;
    }
    fn get_ms(&mut self) -> f32 {
        if self.len > JACK_LEN_CAP {
            return self.len_capped_ms;
        }
        let total_ms = ms_from(self.last_note_sec, self.start_note_sec);
        let len = (self.len - 1) as f32;
        let avg_ms = total_ms / len;
        let adj_total_ms = total_ms + 30.0 + avg_ms * 1.5;
        let mut ms = adj_total_ms / len;
        if self.len == 2 {
            ms *= 1.1;
            ms = if ms < 180.0 { 180.0 } else { ms };
        }
        ms = if ms < 95.0 { 95.0 } else { ms };
        if ms.is_nan() {
            ms = self.max_ms;
        }
        if self.len == JACK_LEN_CAP {
            self.len_capped_ms = ms;
        }
        ms
    }
}

/// oversimplified_jacks: per column jack sequencing for other keymodes
#[derive(Clone, Debug, Default)]
pub struct LazyJacks {
    cols: Vec<JackCol>,
    left: Vec<usize>,
    right: Vec<usize>,
}

impl LazyJacks {
    pub fn init(&mut self, keycount: usize) {
        self.cols = vec![JackCol::default(); keycount];
        self.left = (0..keycount / 2).collect();
        self.right = (keycount / 2..keycount).collect();
    }
    pub fn advance(&mut self, column: usize, now: f32) {
        for c in &mut self.cols {
            c.check_reset(now);
        }
        self.cols[column].advance(now);
    }
    pub fn lowest_jack_ms(&mut self, hand: usize) -> f32 {
        let mask = if hand == LEFT { self.left.clone() } else { self.right.clone() };
        let mut min = MS_INIT;
        for col in mask {
            let v = self.cols[col].get_ms();
            if v < min {
                min = v;
            }
        }
        min
    }
}
