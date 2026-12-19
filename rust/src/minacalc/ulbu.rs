//! TheGreatBazoinkazoinkInTheSky (Ulbu.h): the 4k pattern mod driver.
//! Runs the hand agnostic row loop, then each hand's dependent loop, and
//! fills the calc's pattern mods and base difficulties.

use super::diff::{actual_cancer, grindscale, Propz, Techyo};
use super::mods::*;
use super::seq::*;
use super::util::*;
use super::CalcData;

pub const PMODS_4K: [&[usize]; NUM_SKILLSETS] = [
    &[],
    &[pm::STREAM, pm::OH_TRILL, pm::VOH_TRILL, pm::ROLL, pm::WR_ROLL, pm::WR_JUMPTRILL, pm::WR_JJ, pm::FLAM_JAM],
    &[pm::JS, pm::WR_BALANCE, pm::WR_JUMPTRILL, pm::WR_JJ, pm::VOH_TRILL, pm::ROLL_JS, pm::FLAM_JAM],
    &[pm::HS, pm::OH_JUMP_MOD, pm::THE_THING, pm::WR_ROLL, pm::WR_JUMPTRILL, pm::WR_JJ, pm::OH_TRILL, pm::VOH_TRILL, pm::FLAM_JAM, pm::HS_DENSITY],
    &[],
    &[],
    &[pm::CJ, pm::OLD_ANCHOR_SCALER, pm::OLD_JUMP_SCALER, pm::OLD_ROLL_SCALER, pm::CJ_DENSITY, pm::WR_CJ_ANCHOR, pm::WR_JUMPTRILL, pm::VOH_TRILL, pm::FLAM_JAM],
    &[
        pm::OH_TRILL,
        pm::VOH_TRILL,
        pm::BALANCE,
        pm::ROLL,
        pm::CHAOS,
        pm::WR_JUMPTRILL,
        pm::WR_JJ,
        pm::WR_BALANCE,
        pm::WR_ROLL,
        pm::FLAM_JAM,
        pm::MINIJACK,
        pm::THE_THING,
        pm::THE_THING2,
    ],
];

pub const BASESCALERS_4K: [f32; NUM_SKILLSETS] = [0.0, 0.91, 0.75, 0.77, 0.93, 1.01, 1.06, 1.06];

pub struct Ulbu4 {
    // agnostic
    mitvi: MetaItvInfo,
    mri: MetaRowInfo,
    last_mri: MetaRowInfo,
    s: StreamMod,
    js: ChordStreamMod,
    hs: ChordStreamMod,
    cj: CjMod,
    fj: FlamJamMod,
    tt: TheThingMod,
    tt2: TheThingMod,
    hb: HandBalanceMod,
    propz: Propz,
    // dependent
    mitvhi: MetaItvHandInfo,
    mhi: MetaHandInfo,
    last_mhi: MetaHandInfo,
    seq: SequencerGeneral,
    ohj: OhjMod,
    cjohj: CjOhjMod,
    chain: CjOhAnchorMod,
    roll: RollMod,
    rolljs: RollMod,
    oht: OhtMod,
    voht: OhtMod,
    ch: ChaosMod,
    rm: RunningManMod,
    mj: MinijackMod,
    wrr: WideRangeRollMod,
    wrjt: WideRangeJumptrillMod,
    wrjj: WideRangeJjMod,
    wrcja: WideRangeCjAnchorMod,
    old_roll: OldRollScalerMod,
    tc: Techyo,
}

impl Default for Ulbu4 {
    fn default() -> Self {
        Ulbu4 {
            mitvi: MetaItvInfo::default(),
            mri: MetaRowInfo::default(),
            last_mri: MetaRowInfo::default(),
            s: StreamMod::default(),
            js: ChordStreamMod::new(false),
            hs: ChordStreamMod::new(true),
            cj: CjMod::default(),
            fj: FlamJamMod::default(),
            tt: TheThingMod::new(false),
            tt2: TheThingMod::new(true),
            hb: HandBalanceMod::default(),
            propz: Propz::default(),
            mitvhi: MetaItvHandInfo::default(),
            mhi: MetaHandInfo::default(),
            last_mhi: MetaHandInfo::default(),
            seq: SequencerGeneral::default(),
            ohj: OhjMod::default(),
            cjohj: CjOhjMod::default(),
            chain: CjOhAnchorMod::default(),
            roll: RollMod::new(2.5),
            rolljs: RollMod::new(2.0),
            oht: OhtMod::new(false),
            voht: OhtMod::new(true),
            ch: ChaosMod::default(),
            rm: RunningManMod::default(),
            mj: MinijackMod::default(),
            wrr: WideRangeRollMod::default(),
            wrjt: WideRangeJumptrillMod::default(),
            wrjj: WideRangeJjMod::default(),
            wrcja: WideRangeCjAnchorMod::default(),
            old_roll: OldRollScalerMod::default(),
            tc: Techyo::default(),
        }
    }
}

fn set(c: &mut CalcData, hand: usize, pmod: usize, itv: usize, v: f32) {
    c.pmod_vals[hand][pmod][itv] = v;
}

impl Ulbu4 {
    /// adjust one skillset's interval difficulty after the pmod product
    pub fn adj_diff_func(c: &CalcData, itv: usize, hand: usize, adj_diff: &mut f32, stam_base: &mut f32, adj_npsbase: f32, ss: usize, prod: &[f32; NUM_SKILLSETS]) {
        let pv = &c.pmod_vals[hand];
        let nps = c.base_diff[hand][dv::NPS_BASE][itv];
        match ss {
            JUMPSTREAM => {
                *adj_diff /= fmax(pv[pm::HS][itv], 1.0);
                *adj_diff /= fastsqrt(pv[pm::OH_JUMP_MOD][itv] * 0.95);
                let b = nps * prod[HANDSTREAM];
                *stam_base = fmax(*adj_diff, b);
            }
            HANDSTREAM => {
                let b = nps * prod[JUMPSTREAM];
                *stam_base = fmax(adj_npsbase, b);
            }
            CHORDJACK => {
                *adj_diff *= fastsqrt(pv[pm::OLD_OHJ_SCALER][itv]);
            }
            TECHNICAL => {
                *adj_diff = c.base_diff[hand][dv::TECH_BASE][itv] * prod[ss] * BASESCALERS_4K[ss] / fmax(fastpow((pv[pm::CJ][itv] + 0.05) as f64, 2.0), 1.0);
                *adj_diff *= fastsqrt(pv[pm::OH_JUMP_MOD][itv]);
            }
            _ => {}
        }
    }

    pub fn apply_keymode_multipliers(&self, v: &mut [f32]) {
        let qprop = self.propz.prop(QUAD);
        let hprop = self.propz.prop(HAND);
        let jprop = self.propz.prop(JUMP);
        let definitelycj = clamp(qprop + hprop + jprop + 0.2, 0.5, 1.0);
        v[CHORDJACK] *= definitelycj * 1.015;
    }

    /// reset, then both pmod loops
    pub fn run(&mut self, c: &mut CalcData) {
        for h in 0..2 {
            for v in c.base_diff[h][dv::TECH_BASE].iter_mut() {
                *v = 0.0;
            }
            c.jack_diff[h].clear();
        }
        self.full_hand_reset();
        self.full_agnostic_reset();
        self.mitvi.reset();
        self.run_agnostic_pmod_loop(c);
        self.run_dependent_pmod_loop(c);
    }

    fn full_agnostic_reset(&mut self) {
        self.s.full_reset();
        self.js.full_reset();
        self.hs.full_reset();
        self.cj.full_reset();
        self.hb.full_reset();
        self.mri = MetaRowInfo::default();
        self.last_mri = MetaRowInfo::default();
        self.propz.full_reset();
    }

    fn run_agnostic_pmod_loop(&mut self, c: &mut CalcData) {
        self.s.setup();
        self.fj.setup();
        self.tt.setup();
        self.tt2.setup();
        for itv in 0..c.numitv {
            for row in 0..c.itv_size[itv] {
                let ri = c.adj_ni[itv][row];
                self.mri.advance(&self.last_mri, &mut self.mitvi, ri.time, ri.count, ri.notes, &c.col_masks);
                let (ms, notes) = (self.mri.ms_now, self.mri.notes);
                self.propz.advance(self.mri.count);
                self.s.tht.advance(ms, notes);
                self.fj.fj.advance(ms, notes);
                self.tt.tt.advance(notes);
                self.tt2.tt.advance(notes);
                self.hb.advance(notes, c.hand_col_masks);
                std::mem::swap(&mut self.mri, &mut self.last_mri);
            }
            let m = &self.mitvi;
            let v = self.s.get(m);
            set(c, LEFT, pm::STREAM, itv, v);
            let v = self.js.get(m);
            set(c, LEFT, pm::JS, itv, v);
            let v = self.hs.get(m);
            set(c, LEFT, pm::HS, itv, v);
            let v = self.cj.get(m);
            set(c, LEFT, pm::CJ, itv, v);
            set(c, LEFT, pm::CJ_DENSITY, itv, density_mod(m, false));
            set(c, LEFT, pm::HS_DENSITY, itv, density_mod(m, true));
            let v = self.fj.get();
            set(c, LEFT, pm::FLAM_JAM, itv, v);
            let v = self.tt.get();
            set(c, LEFT, pm::THE_THING, itv, v);
            let v = self.tt2.get();
            set(c, LEFT, pm::THE_THING2, itv, v);
            set(c, LEFT, pm::OLD_JUMP_SCALER, itv, old_jump_scaler(m));
            let v = self.hb.get();
            set(c, LEFT, pm::HAND_BALANCE, itv, v);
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

    fn full_hand_reset(&mut self) {
        self.ohj.full_reset();
        self.chain.full_reset();
        self.cjohj.full_reset();
        self.roll.full_reset();
        self.rolljs.full_reset();
        self.oht.full_reset();
        self.voht.full_reset();
        self.ch.full_reset();
        self.rm.full_reset();
        self.wrr.full_reset();
        self.wrjt.full_reset();
        self.wrjj.full_reset();
        self.wrcja.full_reset();
        self.mj.full_reset();
        self.old_roll.full_reset();
        self.seq.full_reset();
        self.mitvhi.zero();
        self.mhi = MetaHandInfo::default();
        self.last_mhi = MetaHandInfo::default();
        self.tc.full_reset();
    }

    fn setup_dependent_mods(&mut self) {
        self.oht.setup();
        self.voht.setup();
        self.rm.setup();
        self.wrr.setup();
        self.wrjt.setup();
        self.wrjj.setup();
    }

    fn row_dependent_advancement(&mut self, row_time: f32) {
        let (ct, bt, mt) = (self.mhi.ct, self.mhi.bt, self.mhi.mt);
        self.ohj.ohj.advance(ct, bt);
        self.cjohj.ohj.advance(ct, bt);
        self.chain.chain.advance(ct, bt, self.mhi.last_ct, self.seq.mw_any_ms.now());
        self.oht.advance(mt, &self.seq.mw_any_ms);
        self.voht.advance(mt, &self.seq.mw_any_ms);
        self.rm.advance(ct, bt, mt, &self.seq.as_);
        let sc = self.seq.sc_ms_now(ct, true);
        self.wrr.advance(bt, mt, self.mhi.last_mt, self.seq.mw_any_ms.now(), sc);
        self.wrjt.advance(bt, mt, self.mhi.last_mt, &mut self.seq.mw_any_ms);
        self.wrjj.advance(ct, row_time);
        self.ch.advance(&self.seq.mw_any_ms);
        self.roll.advance(ct, row_time);
        self.rolljs.advance(ct, row_time);
        self.mj.advance(ct, sc);
        self.old_roll.advance(ct, self.seq.mw_any_ms.now());
    }

    fn interval_end(&mut self, c: &mut CalcData, hand: usize, itv: usize) {
        self.mitvhi.interval_end();
        self.seq.interval_end();
        let i = &self.mitvhi.itvhi;
        let taps = i.taps_nowi();
        let vals = [
            (pm::OH_JUMP_MOD, self.ohj.get(&self.mitvhi)),
            (pm::CJ_OH_ANCHOR, self.chain.get(&self.mitvhi)),
            (pm::CJ_OH_JUMP, self.cjohj.get(&self.mitvhi)),
            (pm::OH_TRILL, self.oht.get(i)),
            (pm::VOH_TRILL, self.voht.get(i)),
            (pm::BALANCE, balance_mod(i)),
            (pm::ROLL, self.roll.get(i)),
            (pm::ROLL_JS, self.rolljs.get(i)),
            (pm::CHAOS, self.ch.get(taps)),
            (pm::RAN_MAN, self.rm.get(taps)),
            (pm::WR_BALANCE, wide_range_balance(i)),
            (pm::WR_ROLL, self.wrr.get(i)),
            (pm::WR_JUMPTRILL, self.wrjt.get(i)),
            (pm::WR_JJ, self.wrjj.get(i)),
            (pm::WR_ANCHOR, wide_range_anchor(&self.seq.as_)),
            (pm::WR_CJ_ANCHOR, self.wrcja.get(i, &self.seq.as_)),
            (pm::MINIJACK, self.mj.get(i)),
            (pm::OLD_ANCHOR_SCALER, old_anchor_scaler(i)),
            (pm::OLD_OHJ_SCALER, old_ohj_scaler(i)),
            (pm::OLD_ROLL_SCALER, self.old_roll.get()),
        ];
        for (p, v) in vals {
            set(c, hand, p, itv, v);
        }
        let nps = c.base_diff[hand][dv::NPS_BASE][itv];
        c.base_diff[hand][dv::TECH_BASE][itv] = self.tc.itv_diff(nps);
        self.tc.interval_end();
    }

    fn run_dependent_pmod_loop(&mut self, c: &mut CalcData) {
        self.setup_dependent_mods();
        for hand in 0..2 {
            let ids = c.hand_col_masks[hand];
            let mut last_row_time = S_INIT;
            self.full_hand_reset();
            c.jack_diff[hand].clear();
            actual_cancer(c, hand);
            let n = c.numitv;
            smooth(&mut c.base_diff[hand][dv::NPS_BASE], 0.0, n);

            for itv in 0..c.numitv {
                for row in 0..c.itv_size[itv] {
                    let ri = c.adj_ni[itv][row];
                    let row_time = ri.time;
                    let any_ms = ms_from(row_time, last_row_time);
                    let ct = determine_col_type(ri.notes, ids);
                    if ct == Ct::Empty {
                        self.rm.advance_off_hand_sequencing();
                        self.mj.advance_off_hand_sequencing();
                        if ri.count == 2 {
                            self.rm.advance_off_hand_sequencing();
                        }
                        continue;
                    }
                    self.seq.advance(ct, row_time, any_ms);
                    let last = self.last_mhi;
                    self.mhi.advance(&last, ct);
                    self.mitvhi.itvhi.set_col_taps(ct);
                    self.row_dependent_advancement(row_time);

                    // base difficulties
                    let mut jd = ms_to_scaled_nps(self.seq.as_.lowest_jack_ms()) * BASESCALERS_4K[JACKSPEED];
                    if jd.is_nan() {
                        jd = 0.0;
                    }
                    c.jack_diff[hand].push((row_time, jd));
                    self.tc.advance_base(&self.seq, ct);
                    self.tc.advance_rm_comp(self.rm.highest_anchor_difficulty());
                    self.seq.as_.lowest_jack_ms();

                    if self.mhi.bt != Bt::Init {
                        self.mitvhi.base_types[self.mhi.bt as usize] += 1;
                        self.mitvhi.meta_types[self.mhi.mt as usize] += 1;
                    }
                    std::mem::swap(&mut self.mhi, &mut self.last_mhi);
                    last_row_time = row_time;
                }
                self.interval_end(c, hand, itv);
            }
            for pmod in DEPENDENT_MODS {
                for h in 0..2 {
                    smooth(&mut c.pmod_vals[h][pmod], NEUTRAL, n);
                }
            }
        }
        grindscale(c);
    }
}
