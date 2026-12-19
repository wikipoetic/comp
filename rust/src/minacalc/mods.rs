//! Pattern mods: Agnostic/HA_PatternMods and Dependent/HD_PatternMods, with
//! their default params (the game only reads CalcParams xml in debug mode).

use super::seq::*;
use super::util::*;

// ---------------- hand agnostic ----------------

#[derive(Clone, Debug, Default)]
pub struct StreamMod {
    pub tht: ThtSequencing,
}

impl StreamMod {
    const MIN_MOD: f32 = 0.6;
    pub fn setup(&mut self) {
        self.tht.set_params(1.4, 1.0, 1.0, 0.5, 0.0, 0.0, 1.0);
    }
    pub fn full_reset(&mut self) {
        self.tht.trill.reset();
    }
    pub fn get(&mut self, m: &MetaItvInfo) -> f32 {
        let i = &m.itvi;
        if i.total_taps < 2 {
            return NEUTRAL;
        }
        if i.taps_by_size[SINGLE] == 0 {
            return Self::MIN_MOD;
        }
        let prop_buffer = 1.0f32;
        let prop_component = (i.taps_by_size[SINGLE] as f32 + prop_buffer) / (i.total_taps as f32 - prop_buffer) * 1.41;
        let jack_component = clamp(4.0 - m.actual_jacks as f32, 0.5, 1.0);
        let mut pmod = fastsqrt(prop_component * jack_component);
        let tht_prop = self.tht.get(m);
        pmod *= 1.0 - (tht_prop * 0.0);
        self.tht.trill.reset();
        pmod = clamp(0.0 + pmod, Self::MIN_MOD, 1.0);
        if m.basically_vibro {
            match m.num_var {
                1 => pmod *= 0.5 * 1.0,
                2 => pmod *= 0.9 * 1.0,
                3 => pmod *= 0.95 * 1.0,
                _ => {}
            }
        }
        pmod
    }
}

/// JSMod and HSMod share their shape
#[derive(Clone, Debug)]
pub struct ChordStreamMod {
    hs: bool,
    last_mod: f32,
}

impl ChordStreamMod {
    pub fn new(hs: bool) -> Self {
        ChordStreamMod { hs, last_mod: 0.6 }
    }
    pub fn full_reset(&mut self) {
        self.last_mod = 0.6;
    }
    pub fn get(&mut self, m: &MetaItvInfo) -> f32 {
        let (min_mod, max_mod) = (0.6f32, 1.1f32);
        let i = &m.itvi;
        if i.total_taps == 0 {
            return NEUTRAL;
        }
        let size = if self.hs { HAND } else { JUMP };
        if i.taps_by_size[size] == 0 {
            let pmod = clamp(self.last_mod - 0.05, min_mod, max_mod);
            self.last_mod = pmod;
            return pmod;
        }
        let t_taps = i.total_taps as f32;
        let prop_buffer = 1.0f32;
        let (total_prop, pool, min, not) = if self.hs {
            let tp = 0.4 + ((((i.taps_by_size[HAND] + i.mixed_hs_density_tap_bonus) as f32) + prop_buffer) / (t_taps - prop_buffer) * 5.571);
            (tp, 1.6f32, 0.89f32, m.not_hs)
        } else {
            let tp = (i.taps_by_size[JUMP] as f32 + prop_buffer) / (t_taps - prop_buffer) * 2.714;
            (tp, 1.5, 0.9, m.not_js)
        };
        let total_prop = clamp(fastsqrt(total_prop), min_mod, max_mod);
        let jumptrill_prop = clamp(pool - (not as f32 / t_taps), min, 1.0);
        let jack_prop = clamp(1.35 - (m.actual_jacks as f32 / t_taps), 0.5, 1.0);
        let mut pmod = clamp(total_prop * jumptrill_prop * jack_prop, min_mod, max_mod);
        if m.dunk_it {
            pmod *= 0.99;
        }
        self.last_mod = pmod;
        pmod
    }
}

#[derive(Clone, Debug)]
pub struct CjMod {
    last_mod: f32,
}

impl Default for CjMod {
    fn default() -> Self {
        CjMod { last_mod: 0.0 }
    }
}

impl CjMod {
    pub fn full_reset(&mut self) {
        self.last_mod = 0.6;
    }
    pub fn get(&mut self, m: &MetaItvInfo) -> f32 {
        let (min_mod, max_mod) = (0.6f32, 1.0f32);
        let i = &m.itvi;
        if i.total_taps == 0 {
            return NEUTRAL;
        }
        if i.chord_taps == 0 {
            let pmod = clamp(self.last_mod - 0.1, min_mod, max_mod);
            self.last_mod = pmod;
            return pmod;
        }
        let t_taps = i.total_taps as f32;
        let prop_buffer = 1.0f32;
        let total_prop = (i.chord_taps as f32 + prop_buffer) / (t_taps - prop_buffer) * 5.428;
        let total_prop = clamp(fastsqrt(total_prop), min_mod, max_mod);
        let jack_prop = clamp(m.actual_jacks_cj as f32 - 2.0, 0.625, 1.0);
        let not_jack_prop = clamp(1.2 - ((m.definitely_not_jacks as f32 * 1.0) / t_taps), 0.4, 1.0);
        let mut pmod = clamp(total_prop * jack_prop * not_jack_prop, min_mod, max_mod);
        if m.basically_vibro {
            match m.num_var {
                1 => pmod *= 0.5 * 1.0,
                2 => pmod *= 0.9 * 1.0,
                3 => pmod *= 0.95 * 1.0,
                _ => {}
            }
        }
        self.last_mod = pmod;
        pmod
    }
}

/// CJDensityMod (sqrt = false) and HSDensityMod (sqrt = true)
pub fn density_mod(m: &MetaItvInfo, hs: bool) -> f32 {
    let i = &m.itvi;
    if i.total_taps == 0 {
        return NEUTRAL;
    }
    let t = i.total_taps as f32;
    let (min_mod, max_mod, s, j, h, q) = if hs { (1.0f32, 1.0f32, 2.0f32, 1.2f32, 0.95f32, 0.95f32) } else { (0.7, 1.0, 1.0, 1.0, 0.95, 0.75) };
    let a0 = (i.taps_by_size[SINGLE] as f32 * s) / t;
    let a1 = (i.taps_by_size[JUMP] as f32 * j) / t;
    let a2 = (i.taps_by_size[HAND] as f32 * h) / t;
    let a3 = (i.taps_by_size[QUAD] as f32 * q) / t;
    let aaa = a0 + a1 + a2 + a3;
    if hs {
        clamp(0.0 + fastsqrt(aaa), min_mod, max_mod)
    } else {
        clamp(0.0 + aaa, min_mod, max_mod)
    }
}

#[derive(Clone, Debug, Default)]
pub struct FlamJamMod {
    pub fj: FjSequencer,
}

impl FlamJamMod {
    pub fn setup(&mut self) {
        self.fj.set_params(35.0, 17.5, 0.001);
    }
    pub fn get(&mut self) -> f32 {
        if self.fj.mod_parts[0] == 1.0 {
            return NEUTRAL;
        }
        let mut pmod = 1.0f32;
        for mp in self.fj.mod_parts {
            pmod += mp;
        }
        pmod /= 5.0;
        pmod = clamp(0.5 + pmod, 0.3, 1.0);
        self.fj.handle_interval_end();
        pmod
    }
}

#[derive(Clone, Debug)]
pub struct TheThingMod {
    pub tt: TtSequencing,
}

impl TheThingMod {
    pub fn new(second: bool) -> Self {
        TheThingMod { tt: TtSequencing::new(second) }
    }
    pub fn setup(&mut self) {
        self.tt.set_params(0.2);
    }
    pub fn get(&mut self) -> f32 {
        let p = &self.tt.mod_parts;
        let mut pmod = p[0] + p[1] + p[2] + p[3];
        pmod /= 4.0;
        pmod = clamp(0.05 + pmod, 0.15, 1.0);
        self.tt.reset();
        pmod
    }
}

pub fn old_jump_scaler(m: &MetaItvInfo) -> f32 {
    let i = &m.itvi;
    let pmod = if i.total_taps == 0 {
        NEUTRAL
    } else {
        let taps = i.total_taps as f32;
        let jumps = i.taps_by_size[JUMP];
        fastsqrt(fastsqrt(1.0 - (jumps as f32 / taps / 6.0)))
    };
    clamp(pmod, 0.6, 1.1)
}

#[derive(Clone, Debug, Default)]
pub struct HandBalanceMod {
    left: f32,
    right: f32,
}

impl HandBalanceMod {
    pub fn full_reset(&mut self) {
        self.left = 0.0;
        self.right = 0.0;
    }
    pub fn advance(&mut self, notes: u32, masks: [u32; 2]) {
        self.left += (notes & masks[0]).count_ones() as f32;
        self.right += (notes & masks[1]).count_ones() as f32;
    }
    pub fn get(&mut self) -> f32 {
        if self.left == 0.0 && self.right == 0.0 {
            return NEUTRAL;
        }
        let diff = (self.left - self.right).abs() / ((self.left + self.right) / 2.0);
        let prop = fastpow((1.0 - diff) as f64, 0.5);
        let pmod = clamp(prop, 0.5, 1.0);
        self.left = 0.0;
        self.right = 0.0;
        pmod
    }
}

// ---------------- hand dependent ----------------

#[derive(Clone, Debug)]
pub struct OhjMod {
    pub ohj: OhjSequencer,
    pmod: f32,
}

impl Default for OhjMod {
    fn default() -> Self {
        OhjMod { ohj: OhjSequencer::default(), pmod: NEUTRAL }
    }
}

impl OhjMod {
    pub fn full_reset(&mut self) {
        *self = OhjMod::default();
    }
    pub fn get(&mut self, m: &MetaItvHandInfo) -> f32 {
        let (min_mod, max_mod) = (0.75f32, 1.0f32);
        let i = &m.itvhi;
        let cc_taps = m.base_types[Bt::LeftRight as usize] + m.base_types[Bt::RightLeft as usize];
        let max_seq = self.ohj.cur_seq_taps.max(self.ohj.max_seq_taps);
        let seq_comp = |base_seq_prop: f32| {
            let c = 1.2 - (base_seq_prop * 2.0);
            fastsqrt(if c < 0.1 { 0.1 } else { c })
        };
        let prop_comp = |base_jump_prop: f32| {
            let c = 1.5 - (base_jump_prop * 1.0);
            fastsqrt(if c < 0.1 { 0.1 } else { c })
        };
        self.pmod = if i.taps_nowi() == 0 || i.col_taps_nowi(Ct::OhJump) == 0 {
            NEUTRAL
        } else if max_seq >= i.taps_nowi() {
            min_mod
        } else if max_seq < 3 {
            clamp(prop_comp(i.col_taps_nowf(Ct::OhJump) / i.taps_nowf()), min_mod, max_mod)
        } else if cc_taps == 0 {
            clamp(seq_comp(max_seq as f32 / i.taps_nowf()), min_mod, max_mod)
        } else {
            let s = clamp(seq_comp(max_seq as f32 / i.taps_nowf()), 0.1, max_mod);
            let p = clamp(prop_comp(i.col_taps_nowf(Ct::OhJump) / i.taps_nowf()), 0.1, max_mod);
            clamp(weighted_average(s, p, 0.65, 1.0), min_mod, max_mod)
        };
        self.ohj.max_seq_taps = 0;
        self.pmod
    }
}

#[derive(Clone, Debug)]
pub struct CjOhjMod {
    pub ohj: OhjSequencer,
    pmod: f32,
}

impl Default for CjOhjMod {
    fn default() -> Self {
        CjOhjMod { ohj: OhjSequencer::default(), pmod: NEUTRAL }
    }
}

impl CjOhjMod {
    pub fn full_reset(&mut self) {
        *self = CjOhjMod::default();
    }
    pub fn get(&mut self, m: &MetaItvHandInfo) -> f32 {
        let (min_mod, max_mod) = (0.57f32, 1.0f32);
        let i = &m.itvhi;
        let max_seq = self.ohj.cur_seq_taps.max(self.ohj.max_seq_taps);
        self.pmod = if i.taps_nowi() == 0 || i.col_taps_nowi(Ct::OhJump) == 0 {
            NEUTRAL
        } else if max_seq >= i.taps_nowi() {
            min_mod
        } else {
            let ohjcount = i.col_taps_nowf(Ct::OhJump) / 2.0;
            let tapcount = (i.col_taps_nowf(Ct::Left) - ohjcount) + (i.col_taps_nowf(Ct::Right) - ohjcount);
            let rows = ohjcount + tapcount;
            let base_jump_prop = ohjcount / rows;
            let mut c = 1.0 - (base_jump_prop * 0.63);
            c = if c < 0.1 { 0.1 } else { c };
            c = clamp(c, 0.1, max_mod);
            clamp(c, min_mod, max_mod)
        };
        self.ohj.max_seq_taps = 0;
        self.pmod
    }
}

pub fn balance_mod(i: &ItvHandInfo) -> f32 {
    let (min_mod, max_mod) = (0.95f32, 1.05f32);
    if i.taps_nowi() == 0 {
        return NEUTRAL;
    }
    if i.cols_equal_now() {
        return min_mod;
    }
    if i.col_taps_nowi(Ct::Left) == 0 || i.col_taps_nowi(Ct::Right) == 0 {
        return max_mod;
    }
    let p = i.col_prop_low_by_high();
    clamp(0.325 + (1.0 + (1.0 / p)) / 4.0, min_mod, max_mod)
}

/// RollMod (jj_scaler 2.5) and RollJSMod (2.0)
#[derive(Clone, Debug)]
pub struct RollMod {
    jj_scaler: f32,
    lc: usize,
    rc: usize,
    current_problems: f32,
    pmod: f32,
    left: [f32; MAX_ROWS_FOR_SINGLE_INTERVAL],
    right: [f32; MAX_ROWS_FOR_SINGLE_INTERVAL],
}

impl RollMod {
    const MS_THRESHOLD: f32 = 0.0701;
    pub fn new(jj_scaler: f32) -> Self {
        RollMod { jj_scaler, lc: 0, rc: 0, current_problems: 0.0, pmod: NEUTRAL, left: [0.0; MAX_ROWS_FOR_SINGLE_INTERVAL], right: [0.0; MAX_ROWS_FOR_SINGLE_INTERVAL] }
    }
    pub fn full_reset(&mut self) {
        self.interval_end();
        self.pmod = NEUTRAL;
    }
    fn check(&mut self) {
        let (mut l, mut r) = (0, 0);
        while l < self.lc && r < self.rc {
            let (a, b) = (self.left[l], self.right[r]);
            let diff = (a - b).abs();
            if diff <= Self::MS_THRESHOLD {
                l += 1;
                r += 1;
                let x = (diff / fmax(Self::MS_THRESHOLD, 0.00001)).powf(1.0);
                self.current_problems += 1.0 + (x / (x - 2.0));
            } else if a > b {
                r += 1;
            } else if b > a {
                l += 1;
            } else {
                l += 1;
                r += 1;
            }
        }
    }
    pub fn advance(&mut self, ct: Ct, t: f32) {
        push_times(&mut self.left, &mut self.right, &mut self.lc, &mut self.rc, ct, t);
    }
    pub fn get(&mut self, i: &ItvHandInfo) -> f32 {
        self.check();
        self.pmod = if i.taps_nowi() == 0 || self.current_problems == 0.0 || i.taps_nowf() < 6.0 {
            NEUTRAL
        } else {
            let p = i.taps_nowf() / ((self.current_problems * 2.0) * self.jj_scaler);
            clamp(0.1 + p, 0.85, 1.0)
        };
        self.interval_end();
        self.pmod
    }
    fn interval_end(&mut self) {
        self.current_problems = 0.0;
        self.left = [S_INIT; MAX_ROWS_FOR_SINGLE_INTERVAL];
        self.right = [S_INIT; MAX_ROWS_FOR_SINGLE_INTERVAL];
        self.lc = 0;
        self.rc = 0;
    }
}

fn push_times(left: &mut [f32], right: &mut [f32], lc: &mut usize, rc: &mut usize, ct: Ct, t: f32) {
    if *lc >= MAX_ROWS_FOR_SINGLE_INTERVAL || *rc >= MAX_ROWS_FOR_SINGLE_INTERVAL {
        return;
    }
    match ct {
        Ct::Left => {
            left[*lc] = t;
            *lc += 1;
        }
        Ct::Right => {
            right[*rc] = t;
            *rc += 1;
        }
        Ct::OhJump => {
            left[*lc] = t;
            *lc += 1;
            right[*rc] = t;
            *rc += 1;
        }
        _ => {}
    }
}

/// OHTrillMod and VOHTrillMod (v = true)
#[derive(Clone, Debug)]
pub struct OhtMod {
    v: bool,
    window: usize,
    cc_window: usize,
    luca_turilli: bool,
    badjuju: Mw<f32>,
    mw_oht_taps: Mw<i32>,
    foundyatrills: [i32; 4],
    found_oht: usize,
    oht_len: i32,
    oht_taps: i32,
    moving_cv: f32,
    pmod: f32,
}

impl OhtMod {
    pub fn new(v: bool) -> Self {
        OhtMod {
            v,
            window: 0,
            cc_window: 0,
            luca_turilli: false,
            badjuju: Mw::default(),
            mw_oht_taps: Mw::default(),
            foundyatrills: [0; 4],
            found_oht: 0,
            oht_len: 0,
            oht_taps: 0,
            moving_cv: 1.0,
            pmod: if v { 0.25 } else { 0.9 },
        }
    }
    // window_param, min_mod, base, suppression, cv_threshhold
    fn params(&self) -> (f32, f32, f32, f32, f32) {
        if self.v {
            (2.0, 0.25, 1.5, 0.2, 0.25)
        } else {
            (3.0, 0.9, 1.35, 0.4, 0.5)
        }
    }
    pub fn full_reset(&mut self) {
        self.badjuju.zero();
        // VOHT keeps its oht tap window across hands
        if !self.v {
            self.mw_oht_taps.zero();
        }
        self.luca_turilli = false;
        self.found_oht = 0;
        self.oht_len = 0;
        self.foundyatrills = [0; 4];
        self.moving_cv = 1.0;
        self.pmod = NEUTRAL;
    }
    pub fn setup(&mut self) {
        let w = clampi(self.params().0 as i32, 1, MAX_MOVING_WINDOW_SIZE as i32) as usize;
        self.window = w;
        self.cc_window = w;
    }
    fn make_thing(&mut self, itv_taps: f32) -> f32 {
        let suppression = self.params().3;
        let mut goat = 0.0f32;
        if self.found_oht == 0 {
            return 0.0;
        }
        for &v in &self.foundyatrills {
            if v == 0 {
                continue;
            }
            goat = (v as f32 / itv_taps) - suppression;
        }
        clamp(goat, 0.1, 1.0)
    }
    fn complete_seq(&mut self) {
        if !self.luca_turilli || self.oht_len == 0 {
            return;
        }
        if self.found_oht < 4 {
            self.foundyatrills[self.found_oht] = self.oht_len;
        }
        self.luca_turilli = false;
        self.oht_len = 0;
        self.found_oht += 1;
        self.moving_cv = (self.moving_cv + 1.0) / 2.0;
    }
    pub fn advance(&mut self, mt: Mt, ms_any: &Mw<f32>) {
        match mt {
            Mt::Cccccc => {
                self.moving_cv = (self.moving_cv + ms_any.cv(self.cc_window)) / 2.0;
                if self.moving_cv < self.params().4 {
                    if self.luca_turilli {
                        self.oht_len += 1;
                        self.oht_taps += 1;
                    } else {
                        self.luca_turilli = true;
                        self.oht_len += 3;
                        self.oht_taps += 3;
                    }
                } else {
                    self.complete_seq();
                }
            }
            Mt::Ccacc => {}
            _ => self.complete_seq(),
        }
    }
    pub fn get(&mut self, i: &ItvHandInfo) -> f32 {
        if self.oht_len > 0 && self.found_oht < 4 {
            self.foundyatrills[self.found_oht] = self.oht_len;
            self.found_oht += 1;
        }
        self.mw_oht_taps.push(self.oht_taps);
        let (_, min_mod, base, _, _) = self.params();
        let w = self.window;
        let total = self.mw_oht_taps.total(w);
        self.pmod = if i.taps_windowi(w) == 0 || total == 0 || (self.v && (total as f32) < 8.0) {
            NEUTRAL
        } else if i.taps_windowi(w) == total {
            min_mod
        } else {
            let t = self.make_thing(i.taps_nowf());
            self.badjuju.push(t);
            clamp(base - self.badjuju.mean(w), min_mod, 1.0)
        };
        self.foundyatrills = [0; 4];
        self.found_oht = 0;
        self.oht_len = 0;
        self.oht_taps = 0;
        self.pmod
    }
}

#[derive(Clone, Debug, Default)]
pub struct ChaosMod {
    u: Mw<f32>,
    wot: Mw<f32>,
}

impl ChaosMod {
    pub fn full_reset(&mut self) {
        self.u.zero();
        self.wot.zero();
    }
    pub fn advance(&mut self, ms_any: &Mw<f32>) {
        let a = ms_any.now();
        let b = ms_any.last();
        if any_ms_is_zero(a) || any_ms_is_zero(b) || any_ms_is_close(a, b) {
            self.u.push(1.0);
            let m = self.u.mean(6);
            self.wot.push(m);
            return;
        }
        let prop = div_high_by_low(a, b);
        let mop = prop as i32;
        let mut flop = prop - mop as f32;
        if flop == 0.0 {
            flop = 1.0;
        } else if flop >= 0.5 {
            flop = (flop - 1.0).abs() + 1.0;
        } else if flop < 0.5 {
            flop += 1.0;
        }
        self.u.push(flop);
        let m = self.u.mean(6);
        self.wot.push(m);
    }
    pub fn get(&self, total_taps: i32) -> f32 {
        if total_taps == 0 {
            return NEUTRAL;
        }
        clamp(-0.088 + self.wot.mean(MAX_MOVING_WINDOW_SIZE), 0.88, 1.07)
    }
}

#[derive(Clone, Debug)]
pub struct CjOhAnchorMod {
    pub chain: CjOhAnchorSequencer,
    pmod: f32,
}

impl Default for CjOhAnchorMod {
    fn default() -> Self {
        CjOhAnchorMod { chain: CjOhAnchorSequencer::default(), pmod: NEUTRAL }
    }
}

impl CjOhAnchorMod {
    pub fn full_reset(&mut self) {
        self.chain.zero();
        self.pmod = NEUTRAL;
    }
    pub fn get(&mut self, m: &MetaItvHandInfo) -> f32 {
        let i = &m.itvhi;
        let bts = &m.base_types;
        let max_chain_swaps = self.chain.max_chain_swaps();
        let max_total_len = self.chain.max_total_len();
        let max_anchor_len = self.chain.max_anchor_len();
        if i.taps_nowi() != 0 {
            let seq = bts[Bt::SingleSingle as usize] + bts[Bt::SingleJump as usize] + bts[Bt::JumpSingle as usize];
            let taps = clampi(seq, 1, 1.max(max_total_len)) as f32;
            let len_worth = weighted_average(max_total_len as f32, max_anchor_len as f32, 1.0, 1.0);
            let anchor_worth = fastsqrt(len_worth / taps) * 0.2;
            let swap_worth = fastsqrt(max_chain_swaps as f32 / taps) * 0.10775;
            self.pmod = clamp(0.5 + anchor_worth + swap_worth + 0.019, 1.0, 1.1);
        } else {
            self.pmod = NEUTRAL;
        }
        self.chain.reset_max_seq();
        self.pmod
    }
}

pub fn wide_range_balance(i: &ItvHandInfo) -> f32 {
    let (min_mod, max_mod) = (0.94f32, 1.05f32);
    let window = 2;
    if i.taps_nowi() == 0 {
        return NEUTRAL;
    }
    if i.cols_equal_window(window) {
        return min_mod;
    }
    let p = i.col_prop_low_by_high_window(window);
    clamp(0.425 + (1.0 + (1.0 / p)) / 4.0, min_mod, max_mod)
}

#[derive(Clone, Debug)]
pub struct WideRangeRollMod {
    window: usize,
    mw_max: Mw<i32>,
    mw_adj_ms: Mw<f32>,
    last_passed_check: bool,
    nah_this_file_aint_for_real: i32,
    max_thingy: i32,
    hi_im_a_float: f32,
    idk_ms: [f32; 4],
    seq_ms: [f32; 3],
    moving_cv: f32,
    pmod: f32,
}

impl Default for WideRangeRollMod {
    fn default() -> Self {
        WideRangeRollMod {
            window: 0,
            mw_max: Mw::default(),
            mw_adj_ms: Mw::default(),
            last_passed_check: false,
            nah_this_file_aint_for_real: 0,
            max_thingy: 0,
            hi_im_a_float: 0.0,
            idk_ms: [0.0; 4],
            seq_ms: [0.0; 3],
            moving_cv: 1.0,
            pmod: 0.25,
        }
    }
}

impl WideRangeRollMod {
    const CV_THRESHOLD: f32 = 0.35;
    const OTHER_CV_THRESHOLD: f32 = 0.3;
    pub fn full_reset(&mut self) {
        let window = self.window;
        *self = WideRangeRollMod { window, pmod: NEUTRAL, ..Default::default() };
    }
    pub fn setup(&mut self) {
        self.window = 5;
    }
    fn zoop_the_woop(&mut self, pos: usize, div: f32, scaler: f32) {
        self.seq_ms[pos] /= div;
        self.last_passed_check = self.do_timing_thing(scaler);
        self.seq_ms[pos] *= div;
    }
    fn do_timing_thing(&mut self, scaler: f32) -> bool {
        self.mw_adj_ms.push(self.seq_ms[1]);
        if self.mw_adj_ms.cv(self.window) > Self::OTHER_CV_THRESHOLD {
            return false;
        }
        self.hi_im_a_float = cv(&self.seq_ms);
        if self.hi_im_a_float < 0.12 {
            self.moving_cv = (self.hi_im_a_float + self.moving_cv + self.hi_im_a_float) / 3.0;
            return true;
        }
        self.moving_cv = (self.hi_im_a_float + self.moving_cv) / 2.0;
        self.moving_cv < Self::CV_THRESHOLD / scaler
    }
    fn do_other_timing_thing(&mut self, scaler: f32) -> bool {
        self.mw_adj_ms.push(self.idk_ms[1]);
        self.mw_adj_ms.push(self.idk_ms[2]);
        if self.mw_adj_ms.cv(self.window) > Self::OTHER_CV_THRESHOLD {
            return false;
        }
        self.hi_im_a_float = cv(&self.idk_ms);
        if self.hi_im_a_float < 0.12 {
            self.moving_cv = (self.hi_im_a_float + self.moving_cv + self.hi_im_a_float) / 3.0;
            return true;
        }
        self.moving_cv = (self.hi_im_a_float + self.moving_cv) / 2.0;
        self.moving_cv < Self::CV_THRESHOLD / scaler
    }
    fn handle_roll_timing_check(&mut self) {
        if any_ms_is_greater(self.seq_ms[1], self.seq_ms[0]) {
            self.zoop_the_woop(1, 2.5, 1.0);
        } else {
            self.seq_ms[0] /= 2.5;
            self.seq_ms[2] /= 2.5;
            self.last_passed_check = self.do_timing_thing(1.0);
            self.seq_ms[0] *= 2.5;
            self.seq_ms[2] *= 2.5;
        }
    }
    fn handle_ccsjjscc_timing_check(&mut self, now: f32) {
        self.idk_ms[2] = self.seq_ms[0];
        self.idk_ms[1] = self.seq_ms[1];
        self.idk_ms[0] = self.seq_ms[2];
        self.idk_ms[3] = now;
        self.idk_ms[1] /= 2.5;
        self.idk_ms[2] /= 2.5;
        self.do_other_timing_thing(1.25);
        self.idk_ms[1] *= 2.5;
        self.idk_ms[2] *= 2.5;
        if self.last_passed_check {
            return;
        }
        self.idk_ms[1] /= 3.0;
        self.idk_ms[2] /= 3.0;
        self.do_other_timing_thing(1.25);
        self.idk_ms[1] *= 3.0;
        self.idk_ms[2] *= 3.0;
    }
    fn complete_seq(&mut self) {
        if self.nah_this_file_aint_for_real > 0 {
            self.max_thingy = self.max_thingy.max(self.nah_this_file_aint_for_real);
        }
        self.nah_this_file_aint_for_real = 0;
    }
    fn bibblybop(&mut self, last_mt: Mt) {
        if last_mt == Mt::Enigma {
            self.moving_cv = (self.moving_cv + self.hi_im_a_float) / 2.0;
        } else if last_mt == Mt::MetaEnigma {
            self.moving_cv = (self.moving_cv + self.hi_im_a_float + self.hi_im_a_float) / 3.0;
        }
        if !self.last_passed_check {
            self.complete_seq();
            return;
        }
        self.nah_this_file_aint_for_real += 1;
        if last_mt == Mt::Enigma {
            self.nah_this_file_aint_for_real += 1;
        }
        if last_mt == Mt::MetaEnigma {
            self.nah_this_file_aint_for_real += 2;
        }
    }
    pub fn advance(&mut self, bt: Bt, mt: Mt, last_mt: Mt, any_ms: f32, tc_ms: f32) {
        self.seq_ms[0] = self.seq_ms[1];
        self.seq_ms[1] = self.seq_ms[2];
        self.seq_ms[2] = if bt == Bt::SingleSingle { tc_ms } else { any_ms };
        if bt == Bt::SingleJump || bt == Bt::JumpSingle {
            return;
        }
        if bt == Bt::JumpJump {
            if self.nah_this_file_aint_for_real > 0 {
                self.bibblybop(last_mt);
            }
            return;
        }
        match mt {
            Mt::Acca => self.complete_seq(),
            Mt::Cccccc => {
                self.handle_roll_timing_check();
                self.bibblybop(last_mt);
            }
            Mt::Ccacc => {
                self.zoop_the_woop(1, 2.5, 1.25);
                self.bibblybop(last_mt);
            }
            Mt::Ccsjjscc | Mt::CcsjjsccInverted => {
                self.handle_ccsjjscc_timing_check(any_ms);
                self.bibblybop(last_mt);
            }
            Mt::Init | Mt::Enigma => {}
            Mt::MetaEnigma | Mt::UnknowableEnigma => self.complete_seq(),
        }
    }
    pub fn get(&mut self, i: &ItvHandInfo) -> f32 {
        self.max_thingy = self.max_thingy.max(self.nah_this_file_aint_for_real);
        self.mw_max.push(self.max_thingy);
        let w = self.window;
        if i.taps_nowi() == 0 || i.taps_windowi(w) == 0 || self.mw_max.total(w) == 0 {
            self.pmod = NEUTRAL;
        } else {
            let zomg = i.taps_windowf(w) / self.mw_max.totalf(w);
            self.pmod *= zomg;
            self.pmod = clamp(0.15 + fastsqrt(self.pmod), 0.25, 1.0);
        }
        self.max_thingy = 0;
        self.pmod
    }
}

#[derive(Clone, Debug, Default)]
pub struct WideRangeJumptrillMod {
    window: usize,
    mw_jt: Mw<i32>,
    jt_counter: i32,
    bro_is_this_file_for_real: bool,
    last_passed_check: bool,
    pmod: f32,
}

impl WideRangeJumptrillMod {
    const CV_FACTOR: f32 = 3.0;
    const CV_THRESHHOLD: f32 = 0.05;
    pub fn full_reset(&mut self) {
        let window = self.window;
        *self = WideRangeJumptrillMod { window, pmod: NEUTRAL, ..Default::default() };
    }
    pub fn setup(&mut self) {
        self.window = 3;
    }
    fn bibblybop(&mut self, mt: Mt) {
        self.jt_counter += 1;
        if self.bro_is_this_file_for_real {
            self.jt_counter += 1;
        }
        if (mt == Mt::Acca || mt == Mt::Ccacc || mt == Mt::Cccccc) && self.last_passed_check {
            self.jt_counter += 1;
            self.bro_is_this_file_for_real = true;
        }
    }
    pub fn advance(&mut self, bt: Bt, mt: Mt, last_mt: Mt, ms_any: &mut Mw<f32>) {
        if bt == Bt::JumpJump || bt == Bt::SingleJump {
            return;
        }
        let passed = match mt {
            Mt::Cccccc => Some(ms_any.roll_timing_check(Self::CV_FACTOR, Self::CV_THRESHHOLD)),
            Mt::Ccacc => Some(ms_any.ccacc_timing_check(Self::CV_FACTOR, Self::CV_THRESHHOLD)),
            Mt::Acca => Some(ms_any.acca_timing_check(Self::CV_FACTOR, Self::CV_THRESHHOLD)),
            _ => None,
        };
        if let Some(p) = passed {
            self.last_passed_check = p;
            if p {
                self.bibblybop(last_mt);
                return;
            }
        }
        self.bro_is_this_file_for_real = false;
    }
    pub fn get(&mut self, i: &ItvHandInfo) -> f32 {
        self.mw_jt.push(self.jt_counter);
        let w = self.window;
        let total = self.mw_jt.total(w);
        self.pmod = if i.taps_windowi(w) == 0 || total == 0 || total < 20 {
            NEUTRAL
        } else {
            clamp(i.taps_windowf(w) / self.mw_jt.totalf(w) * 0.75, 0.25, 1.0)
        };
        self.jt_counter = 0;
        self.pmod
    }
}

#[derive(Clone, Debug)]
pub struct WideRangeJjMod {
    window: usize,
    lc: usize,
    rc: usize,
    mw_max_problems: Mw<f32>,
    current_problems: f32,
    max_interval_problems: f32,
    pmod: f32,
    left: [f32; MAX_ROWS_FOR_SINGLE_INTERVAL],
    right: [f32; MAX_ROWS_FOR_SINGLE_INTERVAL],
}

impl Default for WideRangeJjMod {
    fn default() -> Self {
        WideRangeJjMod {
            window: 0,
            lc: 0,
            rc: 0,
            mw_max_problems: Mw::default(),
            current_problems: 0.0,
            max_interval_problems: 0.0,
            pmod: NEUTRAL,
            left: [0.0; MAX_ROWS_FOR_SINGLE_INTERVAL],
            right: [0.0; MAX_ROWS_FOR_SINGLE_INTERVAL],
        }
    }
}

impl WideRangeJjMod {
    const MS_THRESHOLD: f32 = 0.065;
    pub fn full_reset(&mut self) {
        self.mw_max_problems.zero();
        self.interval_end();
        self.pmod = NEUTRAL;
    }
    pub fn setup(&mut self) {
        self.window = 3;
    }
    fn check(&mut self) {
        let (mut l, mut r) = (0, 0);
        let mut jumpjacking = false;
        let (mut failed_left, mut failed_right) = (false, false);
        while l < self.lc && r < self.rc {
            let (a, b) = (self.left[l], self.right[r]);
            let diff = (a - b).abs();
            if diff < Self::MS_THRESHOLD {
                l += 1;
                r += 1;
                if !jumpjacking {
                    self.current_problems = 0.0;
                }
                let x = (diff / fmax(Self::MS_THRESHOLD, 0.00001)).powf(6.0);
                self.current_problems += 1.0 + (x / (x - 2.0));
                if self.current_problems > self.max_interval_problems {
                    self.max_interval_problems = self.current_problems;
                }
                jumpjacking = true;
            } else if a > b {
                r += 1;
                if failed_right {
                    jumpjacking = false;
                }
                failed_right = true;
            } else if b > a {
                l += 1;
                if failed_left {
                    jumpjacking = false;
                }
                failed_left = true;
            } else {
                l += 1;
                r += 1;
                if failed_left || failed_right {
                    jumpjacking = false;
                }
                failed_left = true;
                failed_right = true;
            }
        }
    }
    pub fn advance(&mut self, ct: Ct, t: f32) {
        push_times(&mut self.left, &mut self.right, &mut self.lc, &mut self.rc, ct, t);
    }
    pub fn get(&mut self, i: &ItvHandInfo) -> f32 {
        self.check();
        self.mw_max_problems.push(self.max_interval_problems);
        let taps_in_window = i.taps_windowf(self.window) * 1.2;
        let problems_in_window = self.mw_max_problems.totalf(self.window) * 2.5;
        if taps_in_window == 0.0 || problems_in_window < 30.0 {
            self.pmod = fastsqrt(self.pmod + clamp(0.05, 0.0, 1.0));
        } else {
            self.pmod = taps_in_window / problems_in_window * 0.75;
        }
        self.pmod = clamp(self.pmod, 0.25, 1.0);
        self.interval_end();
        self.pmod
    }
    fn interval_end(&mut self) {
        self.current_problems = 0.0;
        self.max_interval_problems = 0.0;
        self.left = [S_INIT; MAX_ROWS_FOR_SINGLE_INTERVAL];
        self.right = [S_INIT; MAX_ROWS_FOR_SINGLE_INTERVAL];
        self.lc = 0;
        self.rc = 0;
    }
}

pub fn wide_range_anchor(a: &AnchorSequencer) -> f32 {
    let (min_mod, max_mod) = (1.0f32, 1.1f32);
    let window = 2;
    let (diff_min, diff_max) = (4.0f32, 16.0f32);
    let divisor = fmax((diff_max as i32 - diff_min as i32) as f32, 0.1);
    let l = a.max_for_window_and_col(Ct::Left, window);
    let r = a.max_for_window_and_col(Ct::Right, window);
    let diff = diff_high_by_low(l, r);
    if l == 0 && r == 0 {
        return NEUTRAL;
    }
    if l == 0 || r == 0 {
        return max_mod;
    }
    if diff <= diff_min as i32 {
        return min_mod;
    }
    if diff > diff_max as i32 {
        return max_mod;
    }
    clamp(1.0 + (0.5 * ((diff as f32 - diff_min) / divisor)), min_mod, max_mod)
}

#[derive(Clone, Debug)]
pub struct WideRangeCjAnchorMod {
    pmod: f32,
}

impl Default for WideRangeCjAnchorMod {
    fn default() -> Self {
        WideRangeCjAnchorMod { pmod: 0.5 }
    }
}

impl WideRangeCjAnchorMod {
    pub fn full_reset(&mut self) {
        self.pmod = NEUTRAL;
    }
    pub fn get(&mut self, i: &ItvHandInfo, a: &AnchorSequencer) -> f32 {
        if i.taps_nowf() < 7.0 {
            self.pmod = fastsqrt(self.pmod);
        } else {
            let l = a.max_for_window_and_col(Ct::Left, 2);
            let r = a.max_for_window_and_col(Ct::Right, 2);
            let anchorest = l.max(r);
            if anchorest < 3 {
                self.pmod = fastsqrt(self.pmod);
            } else if anchorest == 3 {
                self.pmod = fastsqrt(self.pmod) + 0.01;
            } else {
                self.pmod += fastpow(1.025f32 as f64, anchorest as f64) * -0.0034;
            }
        }
        self.pmod = clamp(self.pmod, 0.5, 1.0);
        self.pmod
    }
}

#[derive(Clone, Debug, Default)]
pub struct MinijackMod {
    left_ms: Mw<f32>,
    right_ms: Mw<f32>,
    minijacks: i32,
    left_since_last_right: i32,
    right_since_last_left: i32,
    left_notes: Mw<i32>,
    right_notes: Mw<i32>,
    off_since_last_on: i32,
    off_hand_notes: Mw<i32>,
}

impl MinijackMod {
    pub fn full_reset(&mut self) {
        self.minijacks = 0;
        self.left_ms.fill(MS_INIT);
        self.right_ms.fill(MS_INIT);
        self.left_notes.zero();
        self.right_notes.zero();
        self.off_hand_notes.zero();
        self.left_since_last_right = 0;
        self.right_since_last_left = 0;
        self.off_since_last_on = 0;
    }
    fn check(&mut self, right: bool, off_counts_left: bool) {
        let mv = if right { self.right_ms } else { self.left_ms };
        let off = if off_counts_left { self.left_notes } else { self.right_notes };
        let max = mv.max(3);
        if max != MS_INIT {
            let min = mv.min(3);
            let recent_ms = mv.v[5];
            let last_ms = mv.v[4];
            let last_last_ms = mv.v[3];
            if last_ms > 149.5 {
                return;
            }
            if last_ms == min && recent_ms > last_ms * 1.3 && last_last_ms > last_ms * 1.9 && off.v[4] == 0 && self.off_hand_notes.v[4] == 0 {
                self.minijacks += 1;
            }
        }
    }
    fn commit_off_hand_taps(&mut self) {
        self.off_hand_notes.push(self.off_since_last_on);
        self.off_since_last_on = 0;
    }
    pub fn advance(&mut self, ct: Ct, ms_now: f32) {
        match ct {
            Ct::Left => {
                if self.right_since_last_left > 0 || self.left_since_last_right > 0 {
                    self.right_notes.push(self.right_since_last_left);
                }
                self.left_since_last_right += 1;
                self.right_since_last_left = 0;
                self.left_ms.push(ms_now);
                self.commit_off_hand_taps();
                self.check(false, false);
            }
            Ct::Right => {
                if self.left_since_last_right > 0 || self.right_since_last_left > 0 {
                    self.left_notes.push(self.left_since_last_right);
                }
                self.right_since_last_left += 1;
                self.left_since_last_right = 0;
                self.right_ms.push(ms_now);
                self.commit_off_hand_taps();
                self.check(true, true);
            }
            Ct::OhJump => {
                self.left_notes.push(self.left_since_last_right);
                self.right_notes.push(self.right_since_last_left);
                self.left_since_last_right = 0;
                self.right_since_last_left = 0;
                self.left_ms.push(ms_now);
                self.right_ms.push(ms_now);
                self.commit_off_hand_taps();
                self.check(false, false);
                self.check(true, true);
            }
            _ => {}
        }
    }
    pub fn advance_off_hand_sequencing(&mut self) {
        self.off_since_last_on += 1;
    }
    pub fn get(&mut self, i: &ItvHandInfo) -> f32 {
        let pmod = if self.minijacks == 0 || i.taps_nowi() == 0 {
            NEUTRAL
        } else {
            let mj = (self.minijacks as f32 + 0.3) * 2.6;
            let taps = i.taps_nowf() - 0.3;
            clamp(0.4 + mj / taps, 1.0, 1.25)
        };
        self.minijacks = 0;
        pmod
    }
}

#[derive(Clone, Debug)]
pub struct RunningManMod {
    pub rms: [RmSequencer; 2],
    highest_rm: RmSequencer,
}

impl Default for RunningManMod {
    fn default() -> Self {
        RunningManMod { rms: [RmSequencer::default(); 2], highest_rm: RmSequencer::default() }
    }
}

impl RunningManMod {
    pub fn full_reset(&mut self) {
        for rm in &mut self.rms {
            rm.full_reset();
        }
    }
    pub fn setup(&mut self) {
        for c in CT_LOOP_NO_JUMPS {
            let rm = &mut self.rms[c as usize];
            rm.ct = c;
            rm.set_params([2.0, 3.0, 2.0, 6.0, 3.0, 5.0]);
        }
    }
    pub fn advance_off_hand_sequencing(&mut self) {
        for rm in &mut self.rms {
            rm.advance_off_hand_sequencing();
        }
    }
    pub fn advance(&mut self, ct: Ct, bt: Bt, mt: Mt, a: &AnchorSequencer) {
        for c in 0..2 {
            self.rms[c].advance(ct, bt, mt, &a.anch[c]);
        }
        let (l, r) = (&self.rms[0], &self.rms[1]);
        self.highest_rm = if l.running && r.running {
            if l.get_difficulty() > r.get_difficulty() {
                *l
            } else {
                *r
            }
        } else if l.running {
            *l
        } else {
            *r
        };
    }
    pub fn highest_anchor_difficulty(&self) -> f32 {
        let oht_p = clamp(1.7 - (self.highest_rm.rm.offhand_tap_prop() * 1.1), 0.75, 1.0);
        self.highest_rm.get_difficulty() * oht_p
    }
    pub fn get(&mut self, total_taps: i32) -> f32 {
        let pmod = if total_taps == 0 {
            NEUTRAL
        } else {
            let rm = &self.highest_rm.rm;
            if (rm.len as f32) < 5.0 || (rm.ran_taps as f32) < 1.0 || (rm.off_taps_sh as f32) < 1.0 {
                1.0
            } else {
                let offhand_tap_prop = clamp(1.7 - (rm.offhand_tap_prop() * 1.0), 0.0, 1.0);
                let off_tap_same_prop = clamp(0.8 + (rm.off_tap_same_prop() * 1.0), 0.0, 1.25);
                let anchor_len_comp = clamp(rm.len as f32 / 5.0, 0.0, 1.25);
                let jack_bonus = if rm.jack_taps as f32 >= 1.0 { 0.1 } else { 0.0 };
                let oht_bonus = if rm.oht_taps as f32 >= 1.0 { 0.1 } else { 0.0 };
                let p = 0.5 + anchor_len_comp + jack_bonus + oht_bonus;
                clamp(fastsqrt(p * off_tap_same_prop * offhand_tap_prop), 1.0, 1.1)
            }
        };
        self.highest_rm.full_reset();
        pmod
    }
}

pub fn old_anchor_scaler(i: &ItvHandInfo) -> f32 {
    let pmod = if i.col_taps_nowi(Ct::Left) == 0 || i.col_taps_nowi(Ct::Right) == 0 {
        NEUTRAL
    } else {
        let (l, r) = (i.col_taps_nowf(Ct::Left), i.col_taps_nowf(Ct::Right));
        let minval = fmin(l, r);
        let maxval = fmax(l, r);
        fastsqrt(1.0 - (minval / maxval / 4.45))
    };
    clamp(pmod, 0.8, 1.05)
}

pub fn old_ohj_scaler(i: &ItvHandInfo) -> f32 {
    let pmod = if i.taps_nowi() == 0 {
        NEUTRAL
    } else {
        let taps = i.taps_nowf();
        let jumptaps = i.col_taps_nowf(Ct::OhJump);
        fastpow((1.0 - (jumptaps / taps / 1.0)) as f64, 0.24f32 as f64)
    };
    clamp(pmod, 0.6, 1.1)
}

#[derive(Clone, Debug)]
pub struct OldRollScalerMod {
    all_ms: Vec<f32>,
    left_empty: bool,
    right_empty: bool,
}

impl Default for OldRollScalerMod {
    fn default() -> Self {
        OldRollScalerMod { all_ms: Vec::new(), left_empty: true, right_empty: true }
    }
}

impl OldRollScalerMod {
    pub fn full_reset(&mut self) {
        self.interval_end();
    }
    fn interval_end(&mut self) {
        self.all_ms.clear();
        self.left_empty = true;
        self.right_empty = true;
    }
    pub fn advance(&mut self, ct: Ct, any_ms: f32) {
        match ct {
            Ct::Left => {
                self.left_empty = false;
                self.all_ms.push(any_ms);
            }
            Ct::Right => {
                self.right_empty = false;
                self.all_ms.push(any_ms);
            }
            Ct::OhJump => {
                self.all_ms.push(any_ms);
                self.all_ms.push(any_ms);
                self.left_empty = false;
                self.right_empty = false;
            }
            _ => {}
        }
    }
    pub fn get(&mut self) -> f32 {
        let pmod = if self.left_empty || self.right_empty || self.all_ms.len() == 1 {
            NEUTRAL
        } else {
            let mmm = mean(&self.all_ms);
            for x in &mut self.all_ms {
                *x = if mmm / *x < 0.6 { mmm } else { *x };
            }
            let dacv = cv(&self.all_ms);
            if dacv >= 0.15 {
                fastsqrt(fastsqrt(0.85 + dacv))
            } else {
                fastpow((0.85 + dacv) as f64, 6.0)
            }
        };
        self.interval_end();
        clamp(pmod, 0.9, 1.075)
    }
}
