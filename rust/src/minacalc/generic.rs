//! Keymodes other than 4k: Bazoinkazoink (UlbuBase.h) and its 5k/6k/7k
//! variants (UlbuFiveKey.h, UlbuSixKey.h, UlbuSevenKey.h), with the generic
//! hand info and pattern mods they use.

use super::diff::{actual_cancer, LazyJacks, Techyo};
use super::mods::{ChordStreamMod, CjMod, HandBalanceMod};
use super::seq::{MetaItvInfo, MetaRowInfo, NUM_TAP_SIZE};
use super::util::*;
use super::CalcData;

const PMODS: [&[usize]; NUM_SKILLSETS] = [&[], &[pm::G_STREAM], &[pm::G_CHORD_STREAM], &[pm::G_BRACKETING], &[], &[], &[pm::CJ], &[]];
const PMODS_5K: [&[usize]; NUM_SKILLSETS] = [&[], &[pm::G_STREAM], &[pm::G_CHORD_STREAM], &[pm::G_BRACKETING], &[], &[], &[pm::CJ], &[pm::HAND_BALANCE, pm::HAND_SWITCH]];
const BASESCALERS: [f32; NUM_SKILLSETS] = [0.0, 1.0, 1.0, 1.0, 0.93, 1.0, 1.0, 1.0];

// generic_base_type
const HARD_TRILL: usize = 0;
const EASY_TRILL: usize = 1;
const SINGLE_SINGLE: usize = 2;
const SINGLE_CHORD_JACK: usize = 3;
const SINGLE_CHORD_TRILL: usize = 4;
const CHORD_CHORD_JACK: usize = 5;
const CHORD_CHORD_TRILL: usize = 6;
const CHORD_WEIRD: usize = 7;
const NUM_GBASE_TYPES: usize = 8;
const GBASE_INIT: usize = 9;

fn is_only_1_bit(n: u32) -> bool {
    n != 0 && (n & (n - 1)) == 0
}

fn hard_trill_mask(last_notes: u32, hand_mask: u32) -> u32 {
    let k = hand_mask.count_ones();
    let left = (hand_mask & 1) > 0;
    if k <= 2 || k > 5 {
        return 0;
    }
    let m = match k {
        3 => {
            if left {
                0b011
            } else {
                0b110
            }
        }
        4 => 0b0110,
        _ => {
            if left {
                0b01100
            } else {
                0b00110
            }
        }
    };
    if (m & last_notes) > 0 {
        m & !last_notes
    } else {
        0
    }
}

fn generic_base_type(now: u32, last: u32, hand_mask: u32) -> usize {
    if last == 0 || now == 0 {
        return GBASE_INIT;
    }
    let now_single = is_only_1_bit(now);
    let last_single = is_only_1_bit(last);
    let has_jack = (now & last) > 0;
    if now_single && last_single {
        if has_jack {
            return SINGLE_SINGLE;
        }
        if (now & hard_trill_mask(last, hand_mask)) > 0 {
            return HARD_TRILL;
        }
        return EASY_TRILL;
    }
    if now_single || last_single {
        return if has_jack { SINGLE_CHORD_JACK } else { SINGLE_CHORD_TRILL };
    }
    if has_jack {
        if (now ^ last) > 0 {
            CHORD_WEIRD
        } else {
            CHORD_CHORD_JACK
        }
    } else {
        CHORD_CHORD_TRILL
    }
}

fn stops_bracket(bt: usize) -> bool {
    matches!(bt, SINGLE_SINGLE | CHORD_CHORD_JACK | SINGLE_CHORD_JACK | EASY_TRILL | CHORD_WEIRD)
}

/// metaItvGenericHandInfo
#[derive(Clone, Debug)]
struct GenericHandInfo {
    lastlast_row: u32,
    last_row: u32,
    last_type: usize,
    total_taps: i32,
    chord_taps: i32,
    taps_bracketing: i32,
    bracketing: bool,
    base_types: [i32; NUM_GBASE_TYPES],
    taps_by_size: [i32; NUM_TAP_SIZE],
}

impl Default for GenericHandInfo {
    fn default() -> Self {
        GenericHandInfo {
            lastlast_row: 0,
            last_row: 0,
            last_type: GBASE_INIT,
            total_taps: 0,
            chord_taps: 0,
            taps_bracketing: 0,
            bracketing: false,
            base_types: [0; NUM_GBASE_TYPES],
            taps_by_size: [0; NUM_TAP_SIZE],
        }
    }
}

impl GenericHandInfo {
    /// interval_end and zero; the last rows carry on
    fn interval_end(&mut self) {
        *self = GenericHandInfo { lastlast_row: self.lastlast_row, last_row: self.last_row, ..Default::default() };
    }
    fn handle_row(&mut self, new_row: u32, hand_mask: u32) {
        let t = generic_base_type(new_row, self.last_row, hand_mask);
        let taps = new_row.count_ones() as i32;
        self.total_taps += taps;
        if taps > 1 {
            self.chord_taps += taps;
        }
        if t >= NUM_GBASE_TYPES {
            self.lastlast_row = self.last_row;
            self.last_row = new_row;
            return;
        }
        if stops_bracket(t) {
            self.bracketing = false;
        } else if !stops_bracket(self.last_type) {
            let (n, l, ll) = (new_row, self.last_row, self.lastlast_row);
            if (n ^ l) > 0 && (l ^ ll) > 0 && (n & ll) > 0 {
                if self.bracketing {
                    self.taps_bracketing += taps;
                } else {
                    self.bracketing = true;
                    self.taps_bracketing += taps + l.count_ones() as i32 + ll.count_ones() as i32;
                }
            }
        }
        self.lastlast_row = self.last_row;
        self.last_row = new_row;
        self.last_type = t;
        self.base_types[t] += 1;
        if let Some(s) = self.taps_by_size.get_mut((taps - 1) as usize) {
            *s += taps;
        }
    }
}

fn gstream(g: &GenericHandInfo) -> f32 {
    let min_mod = 0.6f32;
    if g.total_taps < 2 {
        return NEUTRAL;
    }
    if g.taps_by_size[0] == 0 {
        return min_mod;
    }
    let prop = (g.taps_by_size[0] as f32 + 1.0) / (g.total_taps as f32 - 1.0) * 1.41;
    clamp(0.0 + fastsqrt(prop), min_mod, 1.0)
}

#[derive(Clone, Debug)]
struct GBracketingMod {
    last_mod: f32,
}

impl GBracketingMod {
    fn get(&mut self, g: &GenericHandInfo) -> f32 {
        let (min_mod, max_mod) = (0.6f32, 1.1f32);
        if g.total_taps == 0 {
            return NEUTRAL;
        }
        if g.taps_bracketing == 0 || g.total_taps == 1 {
            let p = clamp(self.last_mod - 0.05, min_mod, max_mod);
            self.last_mod = p;
            return p;
        }
        let t = g.total_taps as f32;
        let b = g.taps_bracketing as f32;
        let total_prop = 0.4 + ((b + 1.0) / (t - 1.0) * 5.571);
        let p = clamp(clamp(fastsqrt(total_prop), min_mod, max_mod), min_mod, max_mod);
        self.last_mod = p;
        p
    }
}

#[derive(Clone, Debug)]
struct HandSwitchMod {
    pmod: f32,
    last_mod: f32,
    length: i32,
    eml: i32,
    nm: i32,
    om: i32,
    last: u32,
}

impl Default for HandSwitchMod {
    fn default() -> Self {
        HandSwitchMod { pmod: 0.5, last_mod: 0.5, length: 0, eml: 0, nm: 0, om: 0, last: 0 }
    }
}

impl HandSwitchMod {
    fn full_reset(&mut self) {
        let pmod = self.pmod;
        *self = HandSwitchMod { pmod, ..Default::default() };
    }
    fn advance(&mut self, notes: u32) {
        self.eml -= 1;
        if (notes & 0b11) >= 0b11 && (notes & 0b11000) >= 0b11000 {
            self.eml = 0;
            return;
        }
        if notes == self.last && notes != 0b00100 {
            self.eml = 0;
            return;
        }
        if notes & 0b00100 != 0 {
            if (notes & 0b11) != 0 && (notes & 0b11000) != 0 {
                self.eml = 0;
                return;
            }
            self.eml = 2;
            self.om += 1;
            if self.length == 0 {
                self.length += 1;
            }
        }
        if self.eml > 0 && notes & 0b11011 != 0 {
            self.nm += 1;
        }
        if self.eml > 0 && self.length > 0 {
            self.length += 1;
        }
        self.last = notes;
    }
    fn get(&mut self, g: &GenericHandInfo) -> f32 {
        let (min_mod, max_mod) = (0.5f32, 1.5f32);
        if g.total_taps == 0 {
            return NEUTRAL;
        }
        if self.eml <= 0 {
            self.pmod = clamp(self.last_mod - 1.0, min_mod, max_mod);
            self.last_mod = self.pmod;
            self.length = 0;
            self.nm = 0;
            self.om = 0;
            return self.pmod;
        }
        let c = self.om as f32 * 0.5;
        let x = self.nm as f32 * 0.45;
        let m = (1.0 + clamp(0.25 * self.length as f32, 0.0, 1.0)) * (c + x) / self.length.max(1) as f32;
        let value = fmax(0.67 * m + 0.0, 0.0);
        self.pmod = clamp(0.6 + value, min_mod, max_mod);
        self.last_mod = self.pmod;
        self.pmod
    }
}

pub struct UlbuGeneric {
    key: u32,
    mitvi: MetaItvInfo,
    mri: MetaRowInfo,
    last_mri: MetaRowInfo,
    gchordstream: ChordStreamMod,
    cj: CjMod,
    hb: HandBalanceMod,
    ghi: GenericHandInfo,
    gbracketing: GBracketingMod,
    hsw: HandSwitchMod,
    lazy_jacks: LazyJacks,
    tc: Techyo,
}

impl UlbuGeneric {
    pub fn new(key: u32) -> Self {
        UlbuGeneric {
            key,
            mitvi: MetaItvInfo::default(),
            mri: MetaRowInfo::default(),
            last_mri: MetaRowInfo::default(),
            gchordstream: ChordStreamMod::new(false),
            cj: CjMod::default(),
            hb: HandBalanceMod::default(),
            ghi: GenericHandInfo::default(),
            gbracketing: GBracketingMod { last_mod: 0.6 },
            hsw: HandSwitchMod::default(),
            lazy_jacks: LazyJacks::default(),
            tc: Techyo::default(),
        }
    }

    pub fn pmods(&self) -> &'static [&'static [usize]; NUM_SKILLSETS] {
        if self.key == 5 {
            &PMODS_5K
        } else {
            &PMODS
        }
    }

    pub fn basescalers(&self) -> [f32; NUM_SKILLSETS] {
        BASESCALERS
    }

    #[allow(clippy::too_many_arguments)]
    pub fn adj_diff_func(&self, c: &CalcData, itv: usize, hand: usize, adj_diff: &mut f32, stam_base: &mut f32, adj_npsbase: f32, ss: usize, prod: &[f32; NUM_SKILLSETS]) {
        let nps = c.base_diff[hand][dv::NPS_BASE][itv];
        let five_or_seven = self.key == 5 || self.key == 7;
        match ss {
            JUMPSTREAM if five_or_seven => *stam_base = fmax(*adj_diff, nps * prod[HANDSTREAM]),
            HANDSTREAM if five_or_seven => *stam_base = fmax(adj_npsbase, nps * prod[JUMPSTREAM]),
            TECHNICAL => {
                *adj_diff = c.base_diff[hand][dv::TECH_BASE][itv] * prod[ss] * BASESCALERS[ss];
                if self.key == 5 {
                    *adj_diff /= fmax(fastpow((c.pmod_vals[hand][pm::CJ][itv] + 0.05) as f64, 2.0), 1.0);
                }
            }
            _ => {}
        }
    }

    pub fn run(&mut self, c: &mut CalcData) {
        for h in 0..2 {
            for v in c.base_diff[h][dv::TECH_BASE].iter_mut() {
                *v = 0.0;
            }
            c.jack_diff[h].clear();
        }
        self.full_hand_reset(c);
        self.gchordstream.full_reset();
        self.cj.full_reset();
        self.hb.full_reset();
        self.mri = MetaRowInfo::default();
        self.last_mri = MetaRowInfo::default();
        self.mitvi.reset();
        self.run_agnostic(c);
        self.run_dependent(c);
    }

    fn full_hand_reset(&mut self, c: &CalcData) {
        self.lazy_jacks.init(c.keycount as usize);
        self.gbracketing.last_mod = 0.6;
        if self.key == 5 {
            self.hsw.full_reset();
            self.tc.full_reset();
        }
        self.ghi.interval_end();
    }

    fn run_agnostic(&mut self, c: &mut CalcData) {
        for itv in 0..c.numitv {
            for row in 0..c.itv_size[itv] {
                let ri = c.adj_ni[itv][row];
                self.mri.advance(&self.last_mri, &mut self.mitvi, ri.time, ri.count, ri.notes, &c.col_masks);
                self.hb.advance(self.mri.notes, c.hand_col_masks);
                std::mem::swap(&mut self.mri, &mut self.last_mri);
            }
            c.pmod_vals[LEFT][pm::G_CHORD_STREAM][itv] = self.gchordstream.get(&self.mitvi);
            c.pmod_vals[LEFT][pm::CJ][itv] = self.cj.get(&self.mitvi);
            c.pmod_vals[LEFT][pm::HAND_BALANCE][itv] = self.hb.get();
            self.mitvi.handle_interval_end();
        }
        let n = c.numitv;
        for pmod in AGNOSTIC_MODS {
            smooth(&mut c.pmod_vals[LEFT][pmod], NEUTRAL, n);
        }
        for pmod in AGNOSTIC_MODS {
            for i in 0..n {
                c.pmod_vals[RIGHT][pmod][i] = c.pmod_vals[LEFT][pmod][i];
            }
        }
    }

    fn run_dependent(&mut self, c: &mut CalcData) {
        for hand in 0..2 {
            let ids = c.hand_col_masks[hand];
            self.full_hand_reset(c);
            actual_cancer(c, hand);
            let n = c.numitv;
            smooth(&mut c.base_diff[hand][dv::NPS_BASE], 0.0, n);
            for itv in 0..c.numitv {
                for row in 0..c.itv_size[itv] {
                    let ri = c.adj_ni[itv][row];
                    if self.key == 5 {
                        self.hsw.advance(ri.notes);
                    }
                    let masked = ri.notes & ids;
                    let cols = find_non_empty_cols(masked);
                    if cols.is_empty() {
                        continue;
                    }
                    for col in cols {
                        self.lazy_jacks.advance(col, ri.time);
                    }
                    self.ghi.handle_row(masked, ids);
                    let mut jd = ms_to_scaled_nps(self.lazy_jacks.lowest_jack_ms(hand)) * BASESCALERS[JACKSPEED];
                    if jd.is_nan() {
                        jd = 0.0;
                    }
                    c.jack_diff[hand].push((ri.time, jd));
                }
                // handle_dependent_interval_end
                c.pmod_vals[hand][pm::G_STREAM][itv] = gstream(&self.ghi);
                c.pmod_vals[hand][pm::G_BRACKETING][itv] = self.gbracketing.get(&self.ghi);
                if self.key == 5 {
                    c.pmod_vals[hand][pm::HAND_SWITCH][itv] = self.hsw.get(&self.ghi);
                    let nps = c.base_diff[hand][dv::NPS_BASE][itv];
                    c.base_diff[hand][dv::TECH_BASE][itv] = self.tc.itv_diff(nps);
                }
                self.ghi.interval_end();
                if self.key == 5 {
                    self.tc.interval_end();
                }
            }
            for pmod in DEPENDENT_MODS {
                for h in 0..2 {
                    smooth(&mut c.pmod_vals[h][pmod], NEUTRAL, n);
                }
            }
        }
        // no grindscale here: the scaler keeps its last value
    }
}
