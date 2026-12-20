//! MinaCalc, Etterna's difficulty calculator (src/Etterna/MinaCalc, calc
//! version 527), ported to Rust. `msd` gives a chart's 8 skillset ratings at
//! a rate (what the song cache holds) and `ssr` the ratings a score at a
//! given Wife3 percent earns.
//!
//! The float math follows the C++ (f32 vs f64, rsqrtss based fastsqrt, the
//! bit-hack fastpow, the C runtime's erf/pow), so values match the game's.

pub mod cli;
mod diff;
mod generic;
mod mods;
mod seq;
mod ulbu;
mod util;

use util::*;

pub use util::{DEFAULT_SCORE_GOAL, NUM_SKILLSETS};

pub const CALC_VERSION: i32 = 527;

pub const SKILLSET_NAMES: [&str; NUM_SKILLSETS] = ["Overall", "Stream", "Jumpstream", "Handstream", "Stamina", "JackSpeed", "Chordjack", "Technical"];

/// One row of notes: `notes` has bit `c` set for a tap in column `c`, `time`
/// is seconds from the first row at rate 1.0 (Etterna's NoteInfo).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteRow {
    pub notes: u32,
    pub time: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RowInfo {
    pub notes: u32,
    pub count: i32,
    pub hand_counts: [i32; 2],
    pub time: f32,
}

/// Interval data the pattern mods and the chisel share (Calc's members).
pub(crate) struct CalcData {
    pub keycount: u32,
    pub hand_col_masks: [u32; 2],
    pub col_masks: Vec<u32>,
    pub adj_ni: Vec<[RowInfo; MAX_ROWS_FOR_SINGLE_INTERVAL]>,
    pub itv_size: Vec<usize>,
    pub itv_points: [Vec<i32>; 2],
    /// [hand][pattern mod][interval]
    pub pmod_vals: [Vec<Vec<f32>>; 2],
    /// [hand][diff value][interval] (init_base_diff_vals)
    pub base_diff: [Vec<Vec<f32>>; 2],
    /// [hand][skillset][interval]
    pub base_adj_diff: [Vec<Vec<f32>>; 2],
    pub base_diff_for_stam_mod: [Vec<Vec<f32>>; 2],
    pub stam_adj_diff: Vec<f32>,
    pub jack_diff: [Vec<(f32, f32)>; 2],
    pub numitv: usize,
    pub max_points: f32,
    pub grindscaler: f32,
}

impl CalcData {
    fn new() -> Self {
        let mut c = CalcData {
            keycount: 4,
            hand_col_masks: [0; 2],
            col_masks: Vec::new(),
            adj_ni: Vec::new(),
            itv_size: Vec::new(),
            itv_points: [Vec::new(), Vec::new()],
            pmod_vals: [vec![Vec::new(); pm::COUNT], vec![Vec::new(); pm::COUNT]],
            base_diff: [vec![Vec::new(); dv::COUNT], vec![Vec::new(); dv::COUNT]],
            base_adj_diff: [vec![Vec::new(); NUM_SKILLSETS], vec![Vec::new(); NUM_SKILLSETS]],
            base_diff_for_stam_mod: [vec![Vec::new(); NUM_SKILLSETS], vec![Vec::new(); NUM_SKILLSETS]],
            stam_adj_diff: Vec::new(),
            jack_diff: [Vec::new(), Vec::new()],
            numitv: 0,
            max_points: 0.0,
            grindscaler: 1.0,
        };
        c.resize(1000);
        c
    }

    fn resize(&mut self, amt: usize) {
        if amt < self.adj_ni.len() {
            return;
        }
        self.adj_ni.resize(amt, [RowInfo::default(); MAX_ROWS_FOR_SINGLE_INTERVAL]);
        self.itv_size.resize(amt, 0);
        for h in 0..2 {
            self.itv_points[h].resize(amt, 0);
            for v in self.pmod_vals[h].iter_mut().chain(self.base_diff[h].iter_mut()) {
                v.resize(amt, 0.0);
            }
            for v in self.base_adj_diff[h].iter_mut().chain(self.base_diff_for_stam_mod[h].iter_mut()) {
                v.resize(amt, 0.0);
            }
        }
        self.stam_adj_diff.resize(amt, 0.0);
    }

    /// fast_walk_and_check_for_skip: rate-scale the rows into intervals.
    /// True means a junk file the calc rates all zero.
    fn fill(&mut self, ni: &[NoteRow], rate: f32, offset: f32) -> bool {
        let lastt = ni[ni.len() - 1].time;
        if lastt.is_infinite() || lastt.is_nan() {
            return true;
        }
        let guess = time_to_itv_idx(lastt / rate) + 1;
        if guess < 0 {
            return true;
        }
        let guess = guess as usize;
        if guess >= self.itv_size.len() {
            if guess >= MAX_INTERVALS {
                return true;
            }
            self.resize(guess + 2);
        }
        if ni.windows(2).any(|w| w[0].time >= w[1].time) {
            return true;
        }
        let max_keycount_notes = keycount_to_bin(self.keycount);
        let all_columns_without_middle = mask_to_remove_middle_column(self.keycount);
        let middle_note_mask = middle_mask(self.keycount) & max_keycount_notes;
        let left = left_mask(self.keycount) | (middle_note_mask & max_keycount_notes);
        let right = right_mask(self.keycount) & all_columns_without_middle;
        self.hand_col_masks = [left, right];
        self.col_masks = (0..self.keycount).map(|i| 1u32 << i).collect();

        let mut itv = 0usize;
        let mut last_itv = 0usize;
        let mut row_counter = 0usize;
        for r in ni {
            if row_counter >= MAX_ROWS_FOR_SINGLE_INTERVAL {
                return true;
            }
            if r.notes > max_keycount_notes {
                return true;
            }
            let scaled_time = (r.time + offset) / rate;
            let i = time_to_itv_idx(scaled_time);
            if i < 0 {
                return true;
            }
            itv = i as usize;
            if itv + 2 > self.itv_size.len() {
                self.resize(itv + 2);
            }
            if itv > last_itv {
                for j in last_itv + 1..itv {
                    self.itv_size[j] = 0;
                }
                self.itv_size[last_itv] = row_counter;
                last_itv = itv;
                row_counter = 0;
            }
            let nri = &mut self.adj_ni[itv][row_counter];
            nri.notes = r.notes;
            nri.count = column_count(r.notes);
            nri.time = scaled_time;
            nri.hand_counts = [(r.notes & left).count_ones() as i32, (r.notes & right).count_ones() as i32];
            row_counter += 1;
        }
        for j in last_itv + 1..itv {
            self.itv_size[j] = 0;
        }
        self.itv_size[itv] = row_counter;
        self.numitv = itv + 1;
        false
    }
}

enum Ulbu {
    Four(Box<ulbu::Ulbu4>),
    Other(Box<generic::UlbuGeneric>),
}

/// A calculator. Pattern state carries over between runs as it does in the
/// game, so reuse one for a chart's rates.
pub struct Calc {
    d: CalcData,
    ulbus: Vec<(u32, Ulbu)>,
    ssr: bool,
}

impl Default for Calc {
    fn default() -> Self {
        Self::new()
    }
}

impl Calc {
    pub fn new() -> Self {
        Calc { d: CalcData::new(), ulbus: Vec::new(), ssr: true }
    }

    fn ulbu_index(&mut self, keycount: u32) -> usize {
        let key = if (4..=7).contains(&keycount) { keycount } else { 0 };
        if let Some(i) = self.ulbus.iter().position(|(k, _)| *k == key) {
            return i;
        }
        let u = if key == 4 { Ulbu::Four(Box::default()) } else { Ulbu::Other(Box::new(generic::UlbuGeneric::new(key))) };
        self.ulbus.push((key, u));
        self.ulbus.len() - 1
    }

    /// Skillsets a score at `goal` (Wife3, 1.0 = 100%) on these rows at `rate`
    /// earns (MinaSDCalc for scores).
    pub fn ssr(&mut self, rows: &[NoteRow], rate: f32, goal: f32, keycount: u32) -> [f32; NUM_SKILLSETS] {
        if rows.len() <= 1 {
            return [0.0; NUM_SKILLSETS];
        }
        self.ssr = true;
        self.d.keycount = keycount;
        self.calc_main(rows, rate, fmin(goal, SSR_GOAL_CAP))
    }

    /// The chart's difficulty at `rate` (what the song cache holds).
    pub fn msd(&mut self, rows: &[NoteRow], rate: f32, keycount: u32) -> [f32; NUM_SKILLSETS] {
        if rows.len() <= 1 {
            return [0.0; NUM_SKILLSETS];
        }
        self.ssr = false;
        self.d.keycount = keycount;
        self.calc_main(rows, rate, DEFAULT_SCORE_GOAL)
    }

    /// MSD at the cached rates 0.7x..2.0x (MinaSDCalc for the cache).
    pub fn msd_all_rates(&mut self, rows: &[NoteRow], keycount: u32) -> Vec<[f32; NUM_SKILLSETS]> {
        (7..21).map(|i| self.msd(rows, i as f32 / 10.0, keycount)).collect()
    }

    fn calc_main(&mut self, rows: &[NoteRow], rate: f32, goal: f32) -> [f32; NUM_SKILLSETS] {
        let ui = self.ulbu_index(self.d.keycount);
        let (pmods, basescalers): (&[&[usize]; NUM_SKILLSETS], [f32; NUM_SKILLSETS]) = match &self.ulbus[ui].1 {
            Ulbu::Four(_) => (&ulbu::PMODS_4K, ulbu::BASESCALERS_4K),
            Ulbu::Other(g) => (g.pmods(), g.basescalers()),
        };

        if self.d.fill(rows, rate, 0.0) {
            return [0.0; NUM_SKILLSETS];
        }
        match &mut self.ulbus[ui].1 {
            Ulbu::Four(u) => u.run(&mut self.d),
            Ulbu::Other(g) => g.run(&mut self.d),
        }
        for hand in 0..2 {
            self.init_adj_diff(ui, hand, pmods, &basescalers);
        }

        let mut mp = 0i32;
        for i in 0..self.d.numitv {
            mp += self.d.itv_points[LEFT][i] + self.d.itv_points[RIGHT][i];
        }
        self.d.max_points = mp as f32;

        let mut v = [0.0f32; NUM_SKILLSETS];
        for (i, x) in v.iter_mut().enumerate() {
            *x = self.chisel(0.1, 10.24, goal, i, false);
        }
        let highest_base = max_index(&v);
        let base = v[highest_base];
        for i in 0..NUM_SKILLSETS {
            if v[i] > base * 0.9 {
                v[i] = self.chisel(v[i] * 0.9, 0.32, goal, i, true);
            }
        }
        let highest_stam_adjusted = max_index(&v);
        let mut stam_value = v[highest_base];
        if highest_stam_adjusted == JACKSPEED {
            stam_value *= 0.8;
        }
        let mult = clamp(((stam_value / base) - 0.015).powf(2.5), 0.8, 1.08);
        v[STAMINA] = stam_value * mult * basescalers[STAMINA];

        if let Ulbu::Four(u) = &self.ulbus[ui].1 {
            u.apply_keymode_multipliers(&mut v);
        }

        let kc = self.d.keycount;
        if kc != 4 {
            let scale = 4.0 / kc as f32;
            for (ss, x) in v.iter_mut().enumerate() {
                if ss != JACKSPEED && ss != TECHNICAL {
                    *x *= scale;
                }
            }
        }

        if self.ssr {
            for r in v.iter_mut() {
                *r = downscale_low_accuracy_scores(*r, goal);
                *r = fmin(*r, 40.0);
                if highest_stam_adjusted == JACKSPEED {
                    *r = downscale_low_accuracy_scores(*r, goal);
                }
            }
        }

        let agg = aggregate_skill(&v, 0.25, 1.11, 0.0, 10.24);
        let highest = max_val(&v);
        v[OVERALL] = if agg > highest { agg } else { highest };

        // the average over offset passes (there is one): x / 1
        for x in v.iter_mut() {
            *x /= 1.0;
        }

        let mut highest_final = OVERALL;
        let mut highest_final_v = -1.0f32;
        for (i, &x) in v.iter().enumerate().skip(1) {
            if x > highest_final_v {
                highest_final = i;
                highest_final_v = x;
            }
        }
        if self.ssr {
            let mut g = self.d.grindscaler;
            if highest_final == JACKSPEED || highest_final == CHORDJACK {
                g = fastsqrt(g);
            }
            for x in v.iter_mut() {
                *x *= g;
            }
            // the C++ keeps the lightened scaler (only 4k recomputes it)
            self.d.grindscaler = g;
        }
        v
    }

    fn init_adj_diff(&mut self, ui: usize, hand: usize, pmods: &[&[usize]; NUM_SKILLSETS], basescalers: &[f32; NUM_SKILLSETS]) {
        let d = &mut self.d;
        for i in 0..d.numitv {
            let mut prod = [1.0f32; NUM_SKILLSETS];
            for ss in 0..NUM_SKILLSETS {
                if ss == OVERALL || ss == STAMINA {
                    continue;
                }
                for &p in pmods[ss] {
                    prod[ss] *= d.pmod_vals[hand][p][i];
                }
            }
            for ss in 0..NUM_SKILLSETS {
                if ss == OVERALL || ss == STAMINA {
                    continue;
                }
                let adj_npsbase = d.base_diff[hand][dv::NPS_BASE][i] * prod[ss] * basescalers[ss];
                let mut adj = adj_npsbase;
                let mut stam = adj_npsbase;
                match &self.ulbus[ui].1 {
                    Ulbu::Four(_) => ulbu::Ulbu4::adj_diff_func(d, i, hand, &mut adj, &mut stam, adj_npsbase, ss, &prod),
                    Ulbu::Other(g) => g.adj_diff_func(d, i, hand, &mut adj, &mut stam, adj_npsbase, ss, &prod),
                }
                d.base_adj_diff[hand][ss][i] = adj;
                d.base_diff_for_stam_mod[hand][ss][i] = stam;
            }
        }
    }

    fn stam_adjust(&mut self, x: f32, ss: usize, hand: usize) {
        let d = &mut self.d;
        let (stam_ceil, stam_mag, stam_fscale, stam_prop) = (1.075_234f32, 243.0f32, 500.0f32, 0.69424f32);
        let mut stam_floor = 0.95f32;
        let mut m = 0.95f32;
        let mut avs2 = 0.0f32;
        let super_stam_ceil = 1.09f32;
        for i in 0..d.numitv {
            let avs1 = avs2;
            avs2 = d.base_diff_for_stam_mod[hand][ss][i];
            m += (((avs1 + avs2) / 2.0) / (stam_prop * x) - 1.0) / stam_mag;
            if m > 0.95 {
                stam_floor += (m - 0.95) / stam_fscale;
            }
            let local_ceil = stam_ceil * stam_floor;
            m = fmin(clamp(m, stam_floor, local_ceil), super_stam_ceil);
            d.stam_adj_diff[i] = d.base_adj_diff[hand][ss][i] * m;
        }
    }

    fn jackloss(&self, x: f32, hand: usize, stam: bool) -> f32 {
        let diff = &self.d.jack_diff[hand];
        let mut total = 0.0f32;
        let mut add = |y: f32| {
            if x < y && y > 0.0 {
                total += fmax(12.0 * erf_f32(0.04 * (y - x)), 0.0);
            }
        };
        if stam {
            // JackStamAdjust
            let (stam_ceil, stam_mag, stam_fscale, stam_prop) = (1.05234f32, 23.0f32, 750.0f32, 0.49424f32);
            let mut stam_floor = 0.95f32;
            let mut m = 1.0f32;
            let mut avs2 = 0.0f32;
            let super_stam_ceil = 1.01f32;
            for &(_, v) in diff {
                let avs1 = avs2;
                avs2 = v;
                m += (((avs1 + avs2) / 2.0) / (stam_prop * x) - 1.0) / stam_mag;
                if m > 0.95 {
                    stam_floor += (m - 0.95) / stam_fscale;
                }
                let local_ceil = stam_ceil * stam_floor;
                m = fmin(clamp(m, stam_floor, local_ceil), super_stam_ceil);
                add(v * m);
            }
        } else {
            for &(_, v) in diff {
                add(v);
            }
        }
        total
    }

    fn calc_internal(&mut self, gotpoints: &mut f32, x: f32, ss: usize, stam: bool, hand: usize) {
        if stam {
            self.stam_adjust(x, ss, hand);
        }
        let d = &self.d;
        let v = if stam { &d.stam_adj_diff } else { &d.base_adj_diff[hand][ss] };
        let pow = match ss {
            CHORDJACK => 1.8f32,
            TECHNICAL => 2.0,
            _ => 1.7,
        };
        for i in 0..d.numitv {
            if x < v[i] {
                let pts = d.itv_points[hand][i] as f32;
                *gotpoints -= pts - (pts * fastpow((x / v[i]) as f64, pow as f64));
            }
        }
    }

    fn gotpoints(&mut self, skill: f32, ss: usize, stam: bool) -> f32 {
        let mp = self.d.max_points;
        let mut got = match ss {
            TECHNICAL => mp * 1.0,
            JACKSPEED => mp * 1.0175,
            STREAM => mp * 1.01,
            _ => mp * 1.0,
        };
        let cap = mp * 0.1;
        for hand in 0..2 {
            if ss == JACKSPEED {
                got -= self.jackloss(skill, hand, stam);
            } else {
                self.calc_internal(&mut got, skill, ss, stam, hand);
            }
            if ss == TECHNICAL {
                got -= fastsqrt(fmin(cap, self.jackloss(skill * 0.75, hand, stam) * 0.85));
            }
        }
        got
    }

    /// skill needed to reach `goal` on this skillset (a stepped search)
    fn chisel(&mut self, player_skill: f32, resolution: f32, goal: f32, ss: usize, stam: bool) -> f32 {
        if ss == OVERALL || ss == STAMINA {
            return MIN_RATING;
        }
        let reqpoints = self.d.max_points * goal;
        let mut skill = player_skill;
        let mut res = resolution;
        loop {
            if skill > MAX_RATING {
                return MIN_RATING;
            }
            skill += res;
            if !(self.gotpoints(skill, ss, stam) < reqpoints) {
                break;
            }
        }
        skill -= res;
        res /= 2.0;
        for _ in 0..7 {
            if skill > MAX_RATING {
                return MIN_RATING;
            }
            skill += res;
            if self.gotpoints(skill, ss, stam) > reqpoints {
                skill -= res;
            }
            res /= 2.0;
        }
        skill + 2.0 * res
    }
}

/// A chart's rows for the calc, from its notes and timing: taps and hold
/// heads on judgable rows (NoteData::SerializeNoteData2). Rows with only
/// mines, lifts or fakes are skipped, but times start at the first of any.
pub fn note_rows(chart: &crate::chart::Chart, song: &crate::chart::Song) -> Vec<NoteRow> {
    use crate::chart::NoteKind;
    let td = chart.timing(song);
    let notes = chart.notes();
    // (row, tap mask); mine/lift/fake-only rows stay with mask 0
    let mut rows: Vec<(i32, u32)> = Vec::new();
    for n in &notes {
        if !td.is_judgable_at_row(n.row) {
            continue;
        }
        let tap = matches!(n.kind, NoteKind::Tap | NoteKind::Hold { .. });
        let bit = if tap { 1u32 << n.col } else { 0 };
        match rows.last_mut() {
            Some(last) if last.0 == n.row => last.1 |= bit,
            _ => rows.push((n.row, bit)),
        }
    }
    let nerv: Vec<i32> = rows.iter().map(|r| r.0).collect();
    let times = etaner(td, &nerv);
    let t0 = times.first().copied().unwrap_or(0.0);
    // the game marks tapless rows 128, so a row with only column 8 tapped
    // drops out too
    rows.iter().zip(&times).filter(|(r, _)| r.1 != 0 && r.1 != 128).map(|(r, &t)| NoteRow { notes: r.1, time: t - t0 }).collect()
}

/// TimingData::BuildAndGetEtaner: seconds at each row, with its fast paths
/// for charts without stops, delays or warps.
fn etaner(td: &crate::chart::timing::TimingData, nerv: &[i32]) -> Vec<f32> {
    use crate::chart::timing::row_to_beat;
    if !td.stops.is_empty() || !td.warps.is_empty() || !td.delays.is_empty() || nerv.is_empty() || td.bpms.is_empty() {
        return nerv.iter().map(|&n| td.time_at_row(n)).collect();
    }
    let offset = td.offset;
    if td.bpms.len() == 1 {
        let bps = td.bpm_at_row(0) / 60.0;
        return nerv.iter().map(|&n| row_to_beat(n) / bps - offset).collect();
    }
    // AddSegment drops a BPM change to the BPM already in effect
    let mut bpms = td.bpms.clone();
    bpms.dedup_by(|b, a| b.value == a.value);
    if bpms.len() == 1 {
        let bps = bpms[0].value / 60.0;
        return nerv.iter().map(|&n| row_to_beat(n) / bps - offset).collect();
    }
    let mut out = Vec::with_capacity(nerv.len());
    let mut last_time = 0.0f32;
    let mut bps = td.bpm_at_row(0) / 60.0;
    let mut lastbpmrow = 0;
    let mut idx = 0;
    for seg in &bpms[1..] {
        let event_row = seg.row;
        let time_to_next_event = row_to_beat(event_row - lastbpmrow) / bps;
        let next_event_time = last_time + time_to_next_event;
        while idx < nerv.len() && nerv[idx] <= event_row {
            let perc = (nerv[idx] - lastbpmrow) as f32 / (event_row - lastbpmrow) as f32;
            out.push(last_time + time_to_next_event * perc - offset);
            idx += 1;
        }
        last_time = next_event_time;
        bps = seg.value / 60.0;
        lastbpmrow = event_row;
    }
    let last = nerv[nerv.len() - 1];
    let time_to_next_event = row_to_beat(last - lastbpmrow) / bps;
    while idx < nerv.len() {
        let perc = (nerv[idx] - lastbpmrow) as f32 / (last - lastbpmrow) as f32;
        out.push(last_time + time_to_next_event * perc - offset);
        idx += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(rows: usize, gap: f32, pattern: &[u32]) -> Vec<NoteRow> {
        (0..rows).map(|i| NoteRow { notes: pattern[i % pattern.len()], time: i as f32 * gap }).collect()
    }

    #[test]
    fn fastpow_and_fastsqrt_follow_the_bit_hacks() {
        // fastpow(x, 1) keeps the top half of the double
        assert!((fastpow(2.0, 1.0) - 2.0).abs() < 1e-6);
        assert!((fastpow(0.5, 2.0) - 0.25).abs() < 0.02);
        assert!((fastsqrt(4.0) - 2.0).abs() < 0.002);
        assert_eq!(fastsqrt(0.0), 0.0);
    }

    #[test]
    fn hand_masks() {
        assert_eq!((left_mask(4), right_mask(4)), (0b0011, 0b1100));
        assert_eq!((left_mask(6), right_mask(6)), (0b000111, 0b111000));
        assert_eq!(middle_mask(5) & keycount_to_bin(5), 0b00100);
    }

    #[test]
    fn faster_streams_rate_higher() {
        let mut c = Calc::new();
        let p = [1, 2, 4, 8, 4, 2];
        let slow = c.msd(&stream(800, 0.1, &p), 1.0, 4);
        let fast = c.msd(&stream(800, 0.1, &p), 1.5, 4);
        assert!(slow[STREAM] > 5.0 && slow[STREAM] < 40.0, "{slow:?}");
        assert!(fast[STREAM] > slow[STREAM] * 1.3, "{slow:?} {fast:?}");
        assert_eq!(slow[OVERALL], max_val(&slow));
        // a score below the msd goal rates lower
        let ssr = c.ssr(&stream(800, 0.1, &p), 1.0, 0.85, 4);
        assert!(ssr[OVERALL] < slow[OVERALL]);
    }

    #[test]
    fn junk_rates_zero() {
        let mut c = Calc::new();
        assert_eq!(c.msd(&[NoteRow { notes: 1, time: 0.0 }], 1.0, 4), [0.0; 8]);
        // rows out of order
        let rows = [NoteRow { notes: 1, time: 1.0 }, NoteRow { notes: 2, time: 0.5 }];
        assert_eq!(c.msd(&rows, 1.0, 4), [0.0; 8]);
    }
}
