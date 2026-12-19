//! Row by row sequencing: Agnostic/ (meta row and interval info, trill, flam
//! and "thing" sequencers) and Dependent/ (column/base/meta types, anchor and
//! jack sequencers, runningman, ohj and cj-anchor sequencers).

use super::util::*;

// ---- hand dependent basics (HD_BasicSequencing.h, HD_MetaSequencing.h) ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ct {
    Left = 0,
    Right = 1,
    OhJump = 2,
    Empty = 4,
    Init = 5,
}

pub const CT_LOOP_NO_JUMPS: [Ct; 2] = [Ct::Left, Ct::Right];

/// what kind of tap a row is for the hand with columns `hand_id` (4k only)
pub fn determine_col_type(notes: u32, hand_id: u32) -> Ct {
    let shirt = notes & hand_id;
    if shirt == 0 {
        return Ct::Empty;
    }
    if hand_id == 3 {
        match shirt {
            3 => return Ct::OhJump,
            1 => return Ct::Left,
            2 => return Ct::Right,
            _ => {}
        }
    } else if hand_id == 12 {
        match shirt {
            12 => return Ct::OhJump,
            8 => return Ct::Right,
            4 => return Ct::Left,
            _ => {}
        }
    }
    Ct::Init
}

fn invert_col(c: Ct) -> Ct {
    if c == Ct::Left {
        Ct::Right
    } else {
        Ct::Left
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bt {
    LeftRight = 0,
    RightLeft = 1,
    JumpSingle = 2,
    SingleSingle = 3,
    SingleJump = 4,
    JumpJump = 5,
    Init = 7,
}

pub const NUM_BASE_TYPES: usize = 6;

pub fn determine_base_pattern_type(now: Ct, last: Ct) -> Bt {
    if last == Ct::Init {
        return Bt::Init;
    }
    let single_tap = now == Ct::Left || now == Ct::Right;
    if last == Ct::OhJump {
        if single_tap {
            return Bt::JumpSingle;
        }
        return Bt::JumpJump;
    } else if !single_tap {
        return Bt::SingleJump;
    } else if now == Ct::Left && last == Ct::Right {
        return Bt::RightLeft;
    } else if now == Ct::Right && last == Ct::Left {
        return Bt::LeftRight;
    } else if now == last {
        return Bt::SingleSingle;
    }
    Bt::Init
}

pub fn is_cc_tap(bt: Bt) -> bool {
    bt == Bt::LeftRight || bt == Bt::RightLeft
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mt {
    Cccccc = 0,
    Ccacc = 1,
    Acca = 2,
    Ccsjjscc = 3,
    CcsjjsccInverted = 4,
    Enigma = 5,
    MetaEnigma = 6,
    UnknowableEnigma = 7,
    Init = 9,
}

pub const NUM_META_TYPES: usize = 8;

fn determine_meta_type(now: Bt, last: Bt, last_last: Bt, last_last_last: Bt, last_mt: Mt) -> Mt {
    if is_cc_tap(now) && is_cc_tap(last_last) {
        return if now == last_last { Mt::Cccccc } else { Mt::Ccacc };
    }
    // 1122, 2211
    if now == Bt::SingleSingle && is_cc_tap(last) && last_last == Bt::SingleSingle {
        return Mt::Acca;
    }
    if is_cc_tap(now) && is_cc_tap(last_last_last) && last == Bt::JumpSingle && last_last == Bt::SingleJump {
        return if now == last_last_last { Mt::Ccsjjscc } else { Mt::CcsjjsccInverted };
    }
    if last_mt == Mt::Enigma {
        return Mt::MetaEnigma;
    }
    if last_mt == Mt::MetaEnigma {
        return Mt::UnknowableEnigma;
    }
    Mt::Enigma
}

/// metaHandInfo: pattern state of one hand, built from the last row's
#[derive(Clone, Copy, Debug)]
pub struct MetaHandInfo {
    pub ct: Ct,
    pub last_ct: Ct,
    pub bt: Bt,
    pub last_bt: Bt,
    pub last_last_bt: Bt,
    pub mt: Mt,
    pub last_mt: Mt,
}

impl Default for MetaHandInfo {
    fn default() -> Self {
        MetaHandInfo { ct: Ct::Init, last_ct: Ct::Init, bt: Bt::Init, last_bt: Bt::Init, last_last_bt: Bt::Init, mt: Mt::Init, last_mt: Mt::Init }
    }
}

impl MetaHandInfo {
    pub fn advance(&mut self, last: &MetaHandInfo, ct: Ct) {
        self.ct = ct;
        self.last_ct = last.ct;
        self.last_last_bt = last.last_bt;
        self.last_bt = last.bt;
        self.last_mt = last.mt;
        self.bt = determine_base_pattern_type(ct, self.last_ct);
        self.mt = determine_meta_type(self.bt, self.last_bt, self.last_last_bt, last.last_last_bt, self.last_mt);
    }
}

// ---- interval hand info (IntervalHandInfo.h, MetaIntervalHandInfo.h) ----

#[derive(Clone, Debug, Default)]
pub struct ItvHandInfo {
    col_taps: [i32; 3],
    mw_col_taps: [Mw<i32>; 3],
    mw_hand_taps: Mw<i32>,
}

impl ItvHandInfo {
    pub fn set_col_taps(&mut self, col: Ct) {
        match col {
            Ct::Left | Ct::Right => self.col_taps[col as usize] += 1,
            Ct::OhJump => {
                self.col_taps[0] += 1;
                self.col_taps[1] += 1;
                self.col_taps[2] += 2;
            }
            _ => {}
        }
    }
    pub fn interval_end(&mut self) {
        self.mw_hand_taps.push(self.col_taps[0] + self.col_taps[1]);
        for c in 0..3 {
            self.mw_col_taps[c].push(self.col_taps[c]);
        }
        self.col_taps = [0; 3];
    }
    pub fn zero(&mut self) {
        self.col_taps = [0; 3];
        for mw in &mut self.mw_col_taps {
            mw.zero();
        }
        self.mw_hand_taps.zero();
    }
    pub fn col_taps_nowi(&self, ct: Ct) -> i32 {
        self.mw_col_taps[ct as usize].now()
    }
    pub fn col_taps_nowf(&self, ct: Ct) -> f32 {
        self.col_taps_nowi(ct) as f32
    }
    pub fn col_taps_windowi(&self, ct: Ct, window: usize) -> i32 {
        self.mw_col_taps[ct as usize].total(window)
    }
    pub fn col_taps_windowf(&self, ct: Ct, window: usize) -> f32 {
        self.col_taps_windowi(ct, window) as f32
    }
    pub fn cols_equal_now(&self) -> bool {
        self.col_taps_nowi(Ct::Left) == self.col_taps_nowi(Ct::Right)
    }
    pub fn cols_equal_window(&self, window: usize) -> bool {
        self.col_taps_windowi(Ct::Left, window) == self.col_taps_windowi(Ct::Right, window)
    }
    pub fn col_prop_low_by_high(&self) -> f32 {
        div_low_by_high(self.col_taps_nowf(Ct::Left), self.col_taps_nowf(Ct::Right))
    }
    pub fn col_prop_low_by_high_window(&self, window: usize) -> f32 {
        div_low_by_high(self.col_taps_windowf(Ct::Left, window), self.col_taps_windowf(Ct::Right, window))
    }
    pub fn taps_nowi(&self) -> i32 {
        self.mw_hand_taps.now()
    }
    pub fn taps_nowf(&self) -> f32 {
        self.taps_nowi() as f32
    }
    pub fn taps_windowi(&self, window: usize) -> i32 {
        self.mw_hand_taps.total(window)
    }
    pub fn taps_windowf(&self, window: usize) -> f32 {
        self.taps_windowi(window) as f32
    }
}

#[derive(Clone, Debug, Default)]
pub struct MetaItvHandInfo {
    pub itvhi: ItvHandInfo,
    pub base_types: [i32; NUM_BASE_TYPES],
    pub meta_types: [i32; NUM_META_TYPES],
}

impl MetaItvHandInfo {
    pub fn interval_end(&mut self) {
        self.base_types = [0; NUM_BASE_TYPES];
        self.meta_types = [0; NUM_META_TYPES];
        self.itvhi.interval_end();
    }
    pub fn zero(&mut self) {
        self.base_types = [0; NUM_BASE_TYPES];
        self.meta_types = [0; NUM_META_TYPES];
        self.itvhi.zero();
    }
}

// ---- agnostic interval info (IntervalInfo.h, MetaIntervalInfo.h) ----

pub const SINGLE: usize = 0;
pub const JUMP: usize = 1;
pub const HAND: usize = 2;
pub const QUAD: usize = 3;
pub const NUM_TAP_SIZE: usize = 16;

#[derive(Clone, Debug, Default)]
pub struct ItvInfo {
    pub total_taps: i32,
    pub chord_taps: i32,
    pub taps_by_size: [i32; NUM_TAP_SIZE],
    pub mixed_hs_density_tap_bonus: i32,
}

impl ItvInfo {
    pub fn handle_interval_end(&mut self) {
        *self = ItvInfo::default();
    }
    pub fn update_tap_counts(&mut self, row_count: i32) {
        self.total_taps += row_count;
        if row_count > 1 {
            self.chord_taps += row_count;
        }
        if let Some(t) = self.taps_by_size.get_mut((row_count - 1).max(0) as usize) {
            *t += row_count;
        }
        if self.taps_by_size[HAND] > 0 {
            self.mixed_hs_density_tap_bonus += self.taps_by_size[JUMP];
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MetaItvInfo {
    pub itvi: ItvInfo,
    pub seriously_not_js: i32,
    pub definitely_not_jacks: i32,
    pub actual_jacks: i32,
    pub actual_jacks_cj: i32,
    pub not_js: i32,
    pub not_hs: i32,
    pub shared_chord_jacks: i32,
    pub dunk_it: bool,
    pub row_variations: [u32; 3],
    pub num_var: i32,
    pub basically_vibro: bool,
}

impl MetaItvInfo {
    pub fn reset(&mut self) {
        // basically_vibro starts false here (and true after every interval)
        *self = MetaItvInfo::default();
    }
    pub fn handle_interval_end(&mut self) {
        // seriously_not_js carries on
        self.definitely_not_jacks = 0;
        self.actual_jacks = 0;
        self.actual_jacks_cj = 0;
        self.not_js = 0;
        self.not_hs = 0;
        self.shared_chord_jacks = 0;
        self.row_variations = [0; 3];
        self.num_var = 0;
        self.basically_vibro = true;
        self.dunk_it = false;
        self.itvi.handle_interval_end();
    }
}

fn is_single_tap(a: u32) -> bool {
    (a & a.wrapping_sub(1)) == 0
}

fn is_alternating_chord_single(a: i32, b: i32) -> bool {
    (a > 1 && b == 1) || (a == 1 && b > 1)
}

fn is_alternating_chord_stream(a: u32, b: u32, c: u32) -> bool {
    if is_single_tap(a) {
        if is_single_tap(b) || !is_single_tap(c) {
            return false;
        }
    } else if !is_single_tap(b) || is_single_tap(c) {
        return false;
    }
    !((a & b) != 0 && (b & c) != 0)
}

/// metaRowInfo: hand agnostic row sequencing
#[derive(Clone, Copy, Debug)]
pub struct MetaRowInfo {
    pub time: f32,
    pub ms_now: f32,
    pub count: i32,
    pub last_count: i32,
    pub last_last_count: i32,
    pub notes: u32,
    pub last_notes: u32,
    pub last_last_notes: u32,
    pub twas_jack: bool,
}

impl Default for MetaRowInfo {
    fn default() -> Self {
        MetaRowInfo { time: S_INIT, ms_now: MS_INIT, count: 0, last_count: 0, last_last_count: 0, notes: 0, last_notes: 0, last_last_notes: 0, twas_jack: false }
    }
}

impl MetaRowInfo {
    fn set_row_variations(&self, mitvi: &mut MetaItvInfo) {
        if !mitvi.basically_vibro {
            return;
        }
        for i in 0..3 {
            let t = mitvi.row_variations[i];
            if t != 0 {
                if t == self.notes {
                    return;
                }
            } else {
                mitvi.row_variations[i] = self.notes;
                mitvi.num_var += 1;
                if mitvi.row_variations[2] != 0 {
                    mitvi.basically_vibro = false;
                }
                return;
            }
        }
    }

    fn jack_scan(&mut self, mitvi: &mut MetaItvInfo, col_masks: &[u32]) {
        self.twas_jack = false;
        for &id in col_masks {
            if (id & self.notes) != 0 && (id & self.last_notes) != 0 {
                mitvi.actual_jacks += 1;
                self.twas_jack = true;
                if self.count > 1 && column_count(self.last_notes) > 1 {
                    mitvi.shared_chord_jacks += 1;
                }
            }
        }
        if self.twas_jack {
            mitvi.actual_jacks_cj += 1;
        }
    }

    fn basic_row_sequencing(&mut self, last: &MetaRowInfo, mitvi: &mut MetaItvInfo, col_masks: &[u32]) {
        self.jack_scan(mitvi, col_masks);
        self.set_row_variations(mitvi);
        if is_alternating_chord_stream(self.notes, self.last_notes, last.last_notes) {
            mitvi.definitely_not_jacks += 1;
        }
        if is_alternating_chord_single(self.count, last.count) && !self.twas_jack {
            mitvi.seriously_not_js -= 3;
        }
        if last.count == 1 && self.count == 1 {
            mitvi.seriously_not_js = mitvi.seriously_not_js.max(0);
            mitvi.seriously_not_js += 1;
            if mitvi.seriously_not_js > 3 {
                mitvi.not_js += mitvi.seriously_not_js;
                mitvi.not_hs += mitvi.seriously_not_js;
            }
        } else if last.count > 1 && self.count > 1 {
            mitvi.not_hs += self.count;
            mitvi.not_js += self.count;
            if (self.notes & self.last_notes) == 0 {
                mitvi.not_hs += 1;
                mitvi.not_js += 1;
            }
        }
        if (self.notes & self.last_notes) == 0 && self.count > 1 && self.last_count > 1 && (self.last_notes & last.last_notes) == 0 {
            mitvi.dunk_it = true;
        }
    }

    pub fn advance(&mut self, last: &MetaRowInfo, mitvi: &mut MetaItvInfo, row_time: f32, row_count: i32, row_notes: u32, col_masks: &[u32]) {
        self.time = row_time;
        self.last_last_count = last.last_count;
        self.last_count = last.count;
        self.count = row_count;
        self.last_last_notes = last.last_notes;
        self.last_notes = last.notes;
        self.notes = row_notes;
        self.ms_now = ms_from(self.time, last.time);
        mitvi.itvi.update_tap_counts(self.count);
        self.basic_row_sequencing(last, mitvi, col_masks);
    }
}

// ---- anchors and jacks (GenericSequencing.h) ----

const ANCHOR_SPACING_BUFFER_MS: f32 = 10.0;
const ANCHOR_SPEED_INCREASE_CUTOFF_FACTOR: f32 = 2.34;
const ANCHOR_LEN_CAP: i32 = 50;
pub const JACK_SPACING_BUFFER_MS: f32 = 10.0;
pub const JACK_SPEED_INCREASE_CUTOFF_FACTOR: f32 = 1.9;
pub const JACK_LEN_CAP: i32 = 4;
pub const GUARANTEED_RESET_BUFFER_MS: f32 = 1000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchStatus {
    ResetTooSlow,
    ResetTooFast,
    Anchoring,
    Init,
}

/// Finger_Sequencing: one column's anchor (or jack) sequence
#[derive(Clone, Copy, Debug)]
pub struct FingerSeq {
    jack: bool,
    pub status: AnchStatus,
    pub len: i32,
    pub sc_ms: f32,
    pub max_ms: f32,
    pub len_cap_ms: f32,
    pub last: f32,
    pub start: f32,
}

impl FingerSeq {
    fn new(jack: bool) -> Self {
        FingerSeq { jack, status: AnchStatus::Init, len: 1, sc_ms: MS_INIT, max_ms: MS_INIT, len_cap_ms: MS_INIT, last: S_INIT, start: S_INIT }
    }
    pub fn full_reset(&mut self) {
        *self = FingerSeq::new(self.jack);
    }
    fn advance(&mut self, now: f32) {
        self.sc_ms = ms_from(now, self.last);
        let (buffer, factor) = if self.jack {
            (JACK_SPACING_BUFFER_MS, JACK_SPEED_INCREASE_CUTOFF_FACTOR)
        } else {
            (ANCHOR_SPACING_BUFFER_MS, ANCHOR_SPEED_INCREASE_CUTOFF_FACTOR)
        };
        self.status = if self.sc_ms > self.max_ms + buffer {
            AnchStatus::ResetTooSlow
        } else if self.sc_ms * factor < self.max_ms {
            AnchStatus::ResetTooFast
        } else {
            AnchStatus::Anchoring
        };
        match self.status {
            AnchStatus::ResetTooSlow | AnchStatus::ResetTooFast => {
                self.start = self.last;
                self.len = 2;
            }
            AnchStatus::Anchoring => self.len += 1,
            AnchStatus::Init => {}
        }
        self.max_ms = self.sc_ms;
        self.last = now;
    }
    /// adjusted ms average, not converted to nps
    pub fn get_ms(&mut self) -> f32 {
        let (cap, avg_ms_mult, buffer, min_ms, two_mult_floor) = if self.jack {
            (JACK_LEN_CAP, 1.5f32, 30.0f32, 95.0f32, 180.0f32)
        } else {
            (ANCHOR_LEN_CAP, 1.0, 0.0, 0.0, 155.0)
        };
        if self.len > cap {
            return self.len_cap_ms;
        }
        let total_ms = ms_from(self.last, self.start);
        let len = (self.len - 1) as f32;
        let avg_ms = total_ms / len;
        let adj_total_ms = total_ms + buffer + avg_ms * avg_ms_mult;
        let mut ms = adj_total_ms / len;
        if self.len == 2 {
            ms *= 1.1;
            ms = if ms < two_mult_floor { two_mult_floor } else { ms };
        }
        ms = if ms < min_ms { min_ms } else { ms };
        if ms.is_nan() {
            ms = self.max_ms;
        }
        if self.len == cap {
            self.len_cap_ms = ms;
        }
        ms
    }
}

#[derive(Clone, Debug)]
pub struct AnchorSequencer {
    pub anch: [FingerSeq; 2],
    pub jack: [FingerSeq; 2],
    max_seen: [i32; 2],
    mw_max: [Mw<i32>; 2],
}

impl Default for AnchorSequencer {
    fn default() -> Self {
        AnchorSequencer { anch: [FingerSeq::new(false); 2], jack: [FingerSeq::new(true); 2], max_seen: [0; 2], mw_max: Default::default() }
    }
}

impl AnchorSequencer {
    pub fn full_reset(&mut self) {
        self.max_seen = [0; 2];
        for c in 0..2 {
            self.anch[c].full_reset();
            self.jack[c].full_reset();
            self.mw_max[c].zero();
        }
    }
    fn advance(&mut self, ct: Ct, row_time: f32) {
        if ct == Ct::Left || ct == Ct::Right {
            let c = ct as usize;
            let o = invert_col(ct) as usize;
            self.anch[c].advance(row_time);
            self.jack[c].advance(row_time);
            self.max_seen[c] = self.max_seen[c].max(self.anch[c].len);
            if ms_from(row_time, self.anch[o].last) > GUARANTEED_RESET_BUFFER_MS {
                self.anch[o].full_reset();
                self.jack[o].full_reset();
            }
        } else if ct == Ct::OhJump {
            for c in 0..2 {
                self.anch[c].advance(row_time);
                self.jack[c].advance(row_time);
                self.max_seen[c] = self.max_seen[c].max(self.anch[c].len);
            }
        }
    }
    pub fn max_for_window_and_col(&self, ct: Ct, window: usize) -> i32 {
        self.mw_max[ct as usize].max(window)
    }
    fn interval_end(&mut self) {
        for c in 0..2 {
            self.mw_max[c].push(self.max_seen[c]);
            self.max_seen[c] = 0;
        }
    }
    pub fn lowest_jack_ms(&mut self) -> f32 {
        let a = self.jack[0].get_ms();
        let b = self.jack[1].get_ms();
        fmin(a, b)
    }
}

/// SequencerGeneral: timing windows for one hand
#[derive(Clone, Debug, Default)]
pub struct SequencerGeneral {
    pub mw_any_ms: Mw<f32>,
    pub mw_cc_ms: Mw<f32>,
    pub mw_sc_ms: [Mw<f32>; 2],
    pub as_: AnchorSequencer,
}

impl SequencerGeneral {
    fn set_sc_ms(&mut self, ct: Ct) {
        if ct == Ct::Left || ct == Ct::Right {
            let c = ct as usize;
            self.mw_sc_ms[c].push(self.as_.anch[c].sc_ms);
        }
        if ct == Ct::OhJump {
            for c in 0..2 {
                self.mw_sc_ms[c].push(self.as_.anch[c].sc_ms);
            }
        }
    }
    fn set_cc_ms(&mut self, ct: Ct, row_time: f32) {
        if ct == Ct::Left || ct == Ct::Right {
            let v = ms_from(row_time, self.as_.anch[invert_col(ct) as usize].last);
            self.mw_cc_ms.push(v);
        }
        if ct == Ct::OhJump {
            let v = self.sc_ms_now(Ct::OhJump, true);
            self.mw_cc_ms.push(v);
        }
    }
    pub fn advance(&mut self, ct: Ct, row_time: f32, ms_now: f32) {
        if ct != Ct::OhJump {
            let c = ct as usize;
            if ms_from(row_time, self.as_.anch[c].last) > GUARANTEED_RESET_BUFFER_MS {
                self.as_.anch[c].full_reset();
                self.as_.jack[c].full_reset();
                self.mw_sc_ms[c].fill(MS_INIT);
                self.mw_cc_ms.fill(MS_INIT);
                self.mw_any_ms.fill(MS_INIT);
            }
        }
        self.as_.advance(ct, row_time);
        self.set_sc_ms(ct);
        self.set_cc_ms(ct, row_time);
        self.mw_any_ms.push(ms_now);
    }
    pub fn sc_ms_now(&self, ct: Ct, lower: bool) -> f32 {
        match ct {
            Ct::Init => MS_INIT,
            Ct::OhJump => {
                let (l, r) = (self.mw_sc_ms[0].now(), self.mw_sc_ms[1].now());
                if lower {
                    if l < r {
                        l
                    } else {
                        r
                    }
                } else if l > r {
                    l
                } else {
                    r
                }
            }
            _ => self.mw_sc_ms[ct as usize].now(),
        }
    }
    pub fn cc_ms_now(&self) -> f32 {
        self.mw_cc_ms.now()
    }
    pub fn interval_end(&mut self) {
        self.as_.interval_end();
    }
    pub fn full_reset(&mut self) {
        self.mw_any_ms.fill(MS_INIT);
        self.mw_cc_ms.fill(MS_INIT);
        for c in 0..2 {
            self.mw_sc_ms[c].fill(MS_INIT);
        }
        self.as_.full_reset();
    }
}

// ---- runningman (RMSequencing.h) ----

const RMA_DIFF_SCALER: f32 = 1.06 * 1.06;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rmb {
    OffTapOh,
    OffTapSh,
    Anchor,
    Jack,
    Init,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RunningMan {
    pub ran_taps: i32,
    pub len: i32,
    pub off_taps: i32,
    pub off_len: i32,
    pub off_taps_sh: i32,
    pub oht_taps: i32,
    pub oht_len: i32,
    pub ot_sh_len: i32,
    pub jack_taps: i32,
    pub jack_len: i32,
    pub anch_len: i32,
}

impl RunningMan {
    fn full_reset(&mut self) {
        let (ran_taps, ot_sh_len) = (self.ran_taps, self.ot_sh_len);
        *self = RunningMan { ran_taps, ot_sh_len, ..Default::default() };
    }
    fn add_off_tap_sh(&mut self) {
        self.off_taps_sh += 1;
        self.ot_sh_len += 1;
        self.add_off_tap();
    }
    fn add_off_tap(&mut self) {
        self.off_len += 1;
        self.off_taps += 1;
        self.ran_taps += 1;
    }
    fn add_oht_tap(&mut self) {
        self.oht_len += 1;
        self.oht_taps += 1;
    }
    fn add_anchor_tap(&mut self) {
        self.len += 1;
        self.anch_len += 1;
        self.ran_taps += 1;
    }
    fn add_jack_tap(&mut self) {
        self.jack_len += 1;
        self.jack_taps += 1;
        self.ran_taps += 1;
    }
    fn end_off_tap_run(&mut self) {
        self.off_len = 0;
        self.ot_sh_len = 0;
    }
    fn restart(&mut self) {
        self.off_taps_sh = 0;
        self.off_taps = 0;
        self.off_len = 0;
        self.oht_taps = 0;
        self.oht_len = 0;
        self.jack_taps = 0;
        self.jack_len = 0;
        self.anch_len = 0;
    }
    pub fn offhand_tap_prop(&self) -> f32 {
        if self.off_taps - self.off_taps_sh <= 0 {
            return 0.0;
        }
        (self.off_taps - self.off_taps_sh) as f32 / self.len as f32
    }
    pub fn off_tap_same_prop(&self) -> f32 {
        if self.off_taps_sh == 0 {
            return 0.0;
        }
        self.off_taps_sh as f32 / self.len as f32
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RmSequencer {
    max_oht_len: i32,
    max_off_len: i32,
    max_ot_sh_len: i32,
    max_burst_len: i32,
    max_jack_len: i32,
    max_anchor_len: i32,
    pub ct: Ct,
    pub running: bool,
    rmb: Rmb,
    last_rmb: Rmb,
    pub rm: RunningMan,
    is_bursting: bool,
    had_burst: bool,
    last_anchor_time: f32,
    start: f32,
}

impl Default for RmSequencer {
    fn default() -> Self {
        RmSequencer {
            max_oht_len: 0,
            max_off_len: 0,
            max_ot_sh_len: 0,
            max_burst_len: 0,
            max_jack_len: 0,
            max_anchor_len: 0,
            ct: Ct::Init,
            running: false,
            rmb: Rmb::Init,
            last_rmb: Rmb::Init,
            rm: RunningMan::default(),
            is_bursting: false,
            had_burst: false,
            last_anchor_time: S_INIT,
            start: S_INIT,
        }
    }
}

impl RmSequencer {
    pub fn set_params(&mut self, p: [f32; 6]) {
        self.max_oht_len = p[0] as i32;
        self.max_off_len = p[1] as i32;
        self.max_ot_sh_len = p[2] as i32;
        self.max_burst_len = p[3] as i32;
        self.max_jack_len = p[4] as i32;
        self.max_anchor_len = p[5] as i32;
    }
    pub fn full_reset(&mut self) {
        self.running = false;
        self.rmb = Rmb::Init;
        self.last_rmb = Rmb::Init;
        self.start = S_INIT;
        self.last_anchor_time = S_INIT;
        self.is_bursting = false;
        self.had_burst = false;
        self.rm.full_reset();
    }
    fn restart(&mut self, a: &FingerSeq) {
        self.start = a.last - (a.sc_ms / 1000.0);
        self.last_anchor_time = a.last;
        self.rm.len = 2;
        self.rm.ran_taps = 2;
        self.is_bursting = false;
        self.had_burst = false;
        self.rm.restart();
        // handle_last_rmb: only same hand off taps can restart
        if self.last_rmb == Rmb::OffTapSh {
            self.rm.add_off_tap_sh();
        }
    }
    fn end_off_tap_run(&mut self) {
        if self.is_bursting {
            self.is_bursting = false;
            self.had_burst = true;
        }
        self.rm.end_off_tap_run();
    }
    fn off_len_exceeds_max(&mut self) -> bool {
        if self.rm.off_len <= self.max_off_len {
            return false;
        }
        if self.had_burst || self.rm.off_len > self.max_burst_len {
            return true;
        }
        self.is_bursting = true;
        false
    }
    fn handle_anchor_behavior(&mut self, a: &FingerSeq) {
        if self.rm.anch_len > self.max_anchor_len {
            self.running = false;
            return;
        }
        match a.status {
            AnchStatus::ResetTooSlow | AnchStatus::ResetTooFast => {
                if self.last_rmb == Rmb::OffTapSh {
                    self.restart(a);
                } else {
                    self.running = false;
                }
            }
            AnchStatus::Anchoring => {
                self.rm.add_anchor_tap();
                self.rm.end_off_tap_run();
            }
            AnchStatus::Init => {}
        }
    }
    fn handle_off_tap_sh_behavior(&mut self) {
        self.rm.add_off_tap_sh();
        if self.off_len_exceeds_max() || self.rm.ot_sh_len > self.max_ot_sh_len {
            self.running = false;
        } else {
            self.rm.anch_len = 0;
            self.rm.jack_len = 0;
        }
    }
    fn handle_off_tap_oh_behavior(&mut self) {
        self.rm.add_off_tap();
        if self.off_len_exceeds_max() {
            self.running = false;
        } else {
            self.rm.jack_len = 0;
        }
    }
    fn handle_jack_behavior(&mut self) {
        self.rm.add_jack_tap();
        if self.rm.jack_len > self.max_jack_len {
            self.running = false;
        } else {
            self.end_off_tap_run();
        }
    }
    fn handle_oht_behavior(&mut self, ct: Ct) {
        if ct != self.ct {
            if self.rm.oht_len == 0 {
                self.rm.add_oht_tap();
            }
            self.rm.add_oht_tap();
            if self.rm.oht_len > self.max_oht_len {
                self.running = false;
            }
        }
    }
    pub fn advance_off_hand_sequencing(&mut self) {
        self.handle_off_tap_oh_behavior();
        self.last_rmb = Rmb::OffTapOh;
    }
    pub fn advance(&mut self, ct: Ct, bt: Bt, mt: Mt, a: &FingerSeq) {
        if mt == Mt::Cccccc {
            self.handle_oht_behavior(ct);
        }
        self.last_anchor_time = a.last;
        if self.last_anchor_time == S_INIT {
            self.full_reset();
            return;
        }
        self.rmb = match bt {
            Bt::LeftRight | Bt::RightLeft | Bt::SingleSingle => {
                if self.ct == ct {
                    Rmb::Anchor
                } else {
                    Rmb::OffTapSh
                }
            }
            Bt::JumpSingle => {
                if self.last_rmb == Rmb::OffTapOh {
                    if self.ct == ct {
                        Rmb::Anchor
                    } else {
                        Rmb::OffTapSh
                    }
                } else {
                    Rmb::Jack
                }
            }
            Bt::SingleJump | Bt::JumpJump => {
                if self.last_rmb == Rmb::OffTapOh {
                    Rmb::Anchor
                } else {
                    Rmb::Jack
                }
            }
            Bt::Init => return,
        };
        if !self.running {
            if self.rmb == Rmb::Anchor && self.last_rmb == Rmb::OffTapSh {
                self.running = true;
                self.restart(a);
            }
        } else {
            match self.rmb {
                Rmb::OffTapSh => self.handle_off_tap_sh_behavior(),
                Rmb::Anchor => self.handle_anchor_behavior(a),
                Rmb::Jack => self.handle_jack_behavior(),
                _ => {}
            }
        }
        self.last_rmb = self.rmb;
    }
    pub fn get_difficulty(&self) -> f32 {
        if !self.running || self.rm.len < 3 {
            return 1.0;
        }
        let flool = ms_from(self.last_anchor_time, self.start);
        let len = self.rm.len as f32;
        let len_1 = (self.rm.len - 1) as f32;
        let pule = (flool / len_1) * (len / len_1);
        ms_to_scaled_nps(pule) * RMA_DIFF_SCALER
    }
}

// ---- one hand jumps (OHJSequencing.h) ----

#[derive(Clone, Copy, Debug, Default)]
pub struct OhjSequencer {
    pub cur_seq_taps: i32,
    pub max_seq_taps: i32,
}

impl OhjSequencer {
    fn largest(&self) -> i32 {
        self.cur_seq_taps.max(self.max_seq_taps)
    }
    fn complete_seq(&mut self) {
        self.max_seq_taps = self.largest();
        self.cur_seq_taps = 0;
    }
    pub fn zero(&mut self) {
        *self = OhjSequencer::default();
    }
    pub fn advance(&mut self, ct: Ct, bt: Bt) {
        if self.cur_seq_taps == 0 {
            if ct != Ct::OhJump {
                return;
            }
            self.cur_seq_taps += 2;
        }
        match bt {
            Bt::JumpJump => self.cur_seq_taps += 2,
            Bt::JumpSingle | Bt::Init => {}
            Bt::LeftRight | Bt::RightLeft => {
                if self.cur_seq_taps == 2 {
                    self.cur_seq_taps -= 1;
                } else {
                    self.cur_seq_taps -= 3;
                }
                self.complete_seq();
            }
            Bt::SingleSingle | Bt::SingleJump => self.complete_seq(),
        }
    }
}

// ---- chordjack one hand anchors (CJOHASequencing.h) ----

const CHAIN_SLOWDOWN_SCALE_THRESHOLD: f32 = 1.99;

#[derive(Clone, Copy, Debug)]
pub struct CjOhAnchorSequencer {
    chain_swaps: i32,
    not_swaps: i32,
    cur_len: i32,
    cur_anchor_len: i32,
    chain_swapping: bool,
    max_chain_swaps: i32,
    max_not_swaps: i32,
    max_total_len: i32,
    max_anchor_len: i32,
    anchor_col: Ct,
    last_ms: f32,
}

impl Default for CjOhAnchorSequencer {
    fn default() -> Self {
        CjOhAnchorSequencer {
            chain_swaps: 0,
            not_swaps: 0,
            cur_len: 0,
            cur_anchor_len: 0,
            chain_swapping: false,
            max_chain_swaps: 0,
            max_not_swaps: 0,
            max_total_len: 0,
            max_anchor_len: 0,
            anchor_col: Ct::Init,
            last_ms: MS_INIT,
        }
    }
}

impl CjOhAnchorSequencer {
    pub fn zero(&mut self) {
        *self = CjOhAnchorSequencer::default();
    }
    fn reset_seq(&mut self) {
        self.chain_swaps = 0;
        self.not_swaps = 0;
        self.cur_len = 0;
        self.cur_anchor_len = 0;
        self.chain_swapping = false;
        self.anchor_col = Ct::Init;
    }
    pub fn reset_max_seq(&mut self) {
        self.max_chain_swaps = 0;
        self.max_not_swaps = 0;
        self.max_total_len = 0;
        self.max_anchor_len = 0;
    }
    fn complete_seq(&mut self) {
        if self.chain_swapping {
            self.swap_failed();
        }
        if self.chain_swaps != 0 || self.not_swaps != 0 {
            self.max_chain_swaps = self.max_chain_swaps();
            self.max_not_swaps = self.max_not_swaps();
            self.max_total_len = self.max_total_len();
            self.max_anchor_len = self.max_anchor_len();
        }
        self.reset_seq();
    }
    fn chain_swap(&mut self) {
        self.chain_swapping = false;
        self.max_anchor_len = self.max_anchor_len();
        self.cur_anchor_len = 0;
        self.chain_swaps += 1;
    }
    fn swap_failed(&mut self) {
        self.chain_swapping = false;
        self.not_swaps += 1;
    }
    pub fn advance(&mut self, ct: Ct, bt: Bt, last_ct: Ct, any_ms: f32) {
        if self.last_ms * CHAIN_SLOWDOWN_SCALE_THRESHOLD < any_ms {
            self.complete_seq();
        }
        self.last_ms = any_ms;
        match bt {
            Bt::LeftRight | Bt::RightLeft => self.complete_seq(),
            Bt::JumpJump => {
                self.cur_len += 1;
                self.cur_anchor_len += 1;
                if self.anchor_col != Ct::Init {
                    self.chain_swapping = true;
                }
            }
            Bt::SingleSingle => {
                self.anchor_col = ct;
                self.cur_len += 1;
                self.cur_anchor_len += 1;
            }
            Bt::SingleJump => {
                self.anchor_col = last_ct;
                self.cur_len += 1;
                self.chain_swapping = true;
            }
            Bt::JumpSingle => {
                self.cur_len += 1;
                self.cur_anchor_len += 1;
                if (self.anchor_col == Ct::Left && ct == Ct::Right) || (self.anchor_col == Ct::Right && ct == Ct::Left) {
                    if self.chain_swapping {
                        self.chain_swap();
                    }
                } else if self.chain_swapping {
                    self.swap_failed();
                }
                self.anchor_col = ct;
            }
            Bt::Init => {}
        }
    }
    pub fn max_total_len(&self) -> i32 {
        self.cur_len.max(self.max_total_len)
    }
    pub fn max_anchor_len(&self) -> i32 {
        self.cur_anchor_len.max(self.max_anchor_len)
    }
    pub fn max_chain_swaps(&self) -> i32 {
        self.chain_swaps.max(self.max_chain_swaps)
    }
    pub fn max_not_swaps(&self) -> i32 {
        self.not_swaps.max(self.max_not_swaps)
    }
}

// ---- two hand trills (TrillSequencing.h) ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrillState {
    Lack,
    NeedOpposite,
}

#[derive(Clone, Copy, Debug)]
pub struct TwoHandTrill {
    current_hand: usize,
    left_hand_state: Ct,
    right_hand_state: Ct,
    scenario: TrillState,
    cur_length: i32,
    pub jump_count: i32,
    trill_ms: Mw<f32>,
    pub total_taps: i32,
    last_notes: u32,
    last_last_notes: u32,
}

impl Default for TwoHandTrill {
    fn default() -> Self {
        TwoHandTrill {
            current_hand: LEFT,
            left_hand_state: Ct::Init,
            right_hand_state: Ct::Init,
            scenario: TrillState::Lack,
            cur_length: 0,
            jump_count: 0,
            trill_ms: Mw::default(),
            total_taps: 0,
            last_notes: 0,
            last_last_notes: 0,
        }
    }
}

fn two_hand_jump(notes: u32) -> bool {
    (notes & 0b1100) != 0 && (notes & 0b0011) != 0
}

impl TwoHandTrill {
    fn process(&mut self, ms_now: f32, notes: u32) {
        let notes_hand;
        let notes_coltype;
        let prev_notes = self.last_notes;
        let prev_prev_notes = self.last_last_notes;
        self.last_last_notes = self.last_notes;
        self.last_notes = notes;

        if two_hand_jump(notes) {
            if two_hand_jump(prev_notes) || two_hand_jump(prev_prev_notes) || (notes & 0b1111) == 0b1111 {
                self.dead_trill();
                return;
            } else if (notes & 0b1100) == 0b1100 {
                notes_hand = LEFT;
                notes_coltype = Ct::OhJump;
            } else if (notes & 0b0011) == 0b0011 {
                notes_hand = RIGHT;
                notes_coltype = Ct::OhJump;
            } else if (notes & prev_prev_notes) != 0 && (notes & prev_notes) == 0 {
                let ppn = notes & prev_prev_notes;
                if (ppn & 0b1100) != 0 {
                    notes_hand = LEFT;
                    notes_coltype = determine_col_type(notes, 0b1100);
                } else if (ppn & 0b0011) != 0 {
                    notes_hand = RIGHT;
                    notes_coltype = determine_col_type(notes, 0b0011);
                } else {
                    self.dead_trill();
                    return;
                }
            } else {
                self.dead_trill();
                return;
            }
        } else if (notes & 0b1100) != 0 {
            notes_hand = LEFT;
            notes_coltype = determine_col_type(notes, 0b1100);
        } else if (notes & 0b0011) != 0 {
            notes_hand = RIGHT;
            notes_coltype = determine_col_type(notes, 0b0011);
        } else {
            self.reset();
            return;
        }

        match self.scenario {
            TrillState::Lack => {
                self.current_hand = notes_hand;
                if self.current_hand == LEFT {
                    self.left_hand_state = notes_coltype;
                } else {
                    self.right_hand_state = notes_coltype;
                }
                self.scenario = TrillState::NeedOpposite;
            }
            TrillState::NeedOpposite => {
                if self.current_hand == notes_hand {
                    self.dead_trill();
                } else {
                    if notes_coltype == Ct::OhJump {
                        self.jump_count += 1;
                    }
                    let state = if self.current_hand == LEFT { &mut self.right_hand_state } else { &mut self.left_hand_state };
                    if *state == Ct::Init || *state == notes_coltype {
                        *state = notes_coltype;
                        self.trill_ms.push(ms_now);
                        self.cur_length += 1;
                        self.total_taps += 1;
                    } else {
                        self.dead_trill();
                        if self.current_hand == LEFT {
                            self.right_hand_state = notes_coltype;
                        } else {
                            self.left_hand_state = notes_coltype;
                        }
                        self.scenario = TrillState::NeedOpposite;
                    }
                }
            }
        }
    }

    pub fn reset(&mut self) {
        // jump_count is never reset
        self.total_taps = 0;
        self.cur_length = 0;
        self.trill_ms.zero();
        self.scenario = TrillState::Lack;
        self.left_hand_state = Ct::Init;
        self.right_hand_state = Ct::Init;
        self.last_notes = 0;
        self.last_last_notes = 0;
    }

    fn dead_trill(&mut self) {
        self.cur_length = 0;
        self.trill_ms.zero();
        self.scenario = TrillState::Lack;
        self.left_hand_state = Ct::Init;
        self.right_hand_state = Ct::Init;
        self.last_notes = 0;
        self.last_last_notes = 0;
    }
}

/// THT_Sequencing
#[derive(Clone, Copy, Debug, Default)]
pub struct ThtSequencing {
    pub trill: TwoHandTrill,
    trill_buffer: f32,
    trill_scaler: f32,
    jump_buffer: f32,
    jump_scaler: f32,
    jump_weight: f32,
    min_val: f32,
    max_val: f32,
}

impl ThtSequencing {
    #[allow(clippy::too_many_arguments)]
    pub fn set_params(&mut self, tbuffer: f32, tscaler: f32, jbuffer: f32, jscaler: f32, jweight: f32, min: f32, max: f32) {
        self.trill_buffer = tbuffer;
        self.trill_scaler = tscaler;
        self.jump_buffer = jbuffer;
        self.jump_scaler = jscaler;
        self.jump_weight = jweight;
        self.min_val = min;
        self.max_val = max;
    }
    pub fn advance(&mut self, ms_now: f32, notes: u32) {
        self.trill.process(ms_now, notes);
    }
    pub fn get(&self, mitvi: &MetaItvInfo) -> f32 {
        let trill_taps = self.trill.total_taps as f32;
        let trill_jumps = self.trill.jump_count as f32;
        let taps = mitvi.itvi.total_taps as f32;
        if taps == 0.0 {
            return 0.0;
        }
        let jumps = mitvi.itvi.taps_by_size[2] as f32;
        let trill_proportion = (trill_taps + self.trill_buffer) / fmax(taps - self.trill_buffer, 1.0) * self.trill_scaler;
        let jump_proportion = (jumps - trill_jumps + self.jump_buffer) / fmax(taps - self.jump_buffer, 1.0) * self.jump_scaler;
        let prop = weighted_average(trill_proportion, jump_proportion, clamp(1.0 - self.jump_weight, 0.0, 1.0), 1.0);
        clamp(prop, self.min_val, self.max_val)
    }
}

// ---- flams (FlamSequencing.h) ----

const MAX_FLAM_JAMMIES: usize = 4;

#[derive(Clone, Copy, Debug)]
struct Flam {
    unseen: u32,
    size: usize,
    flammin: bool,
    ms: [f32; 3],
}

impl Default for Flam {
    fn default() -> Self {
        Flam { unseen: 0, size: 1, flammin: false, ms: [0.0; 3] }
    }
}

impl Flam {
    fn dur(&self) -> f32 {
        match self.size {
            1 | 2 => self.ms[0],
            3 => self.ms[0] + self.ms[1],
            4 => self.ms[0] + self.ms[1] + self.ms[2],
            _ => 0.0,
        }
    }
    fn start(&mut self, ms_now: f32, notes: u32) {
        self.flammin = true;
        self.unseen = 0;
        self.grow(ms_now, notes);
    }
    fn grow(&mut self, ms_now: f32, notes: u32) {
        if self.size == MAX_FLAM_JAMMIES {
            return;
        }
        self.unseen |= notes;
        self.ms[self.size - 1] = ms_now;
        self.size += 1;
    }
    fn reset(&mut self) {
        self.flammin = false;
        self.size = 1;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FjSequencer {
    flim: Flam,
    group_tol: f32,
    step_tol: f32,
    mod_scaler: f32,
    flam_counter: usize,
    pub mod_parts: [f32; 4],
    the_fifth_flammament: bool,
}

impl Default for FjSequencer {
    fn default() -> Self {
        FjSequencer { flim: Flam::default(), group_tol: 0.0, step_tol: 0.0, mod_scaler: 0.0, flam_counter: 0, mod_parts: [1.0; 4], the_fifth_flammament: false }
    }
}

impl FjSequencer {
    pub fn set_params(&mut self, gt: f32, st: f32, ms: f32) {
        self.group_tol = gt;
        self.step_tol = st;
        self.mod_scaler = ms;
    }
    fn complete_seq(&mut self) {
        if self.flam_counter < MAX_FLAM_JAMMIES {
            self.mod_parts[self.flam_counter] = self.construct_mod_part();
            self.flam_counter += 1;
        } else {
            self.the_fifth_flammament = true;
        }
        self.flim.reset();
    }
    fn tol_check(&self, ms_now: f32) -> bool {
        if ms_now > self.group_tol {
            return false;
        }
        if self.flim.dur() + ms_now > self.group_tol {
            return false;
        }
        true
    }
    pub fn advance(&mut self, ms_now: f32, notes: u32) {
        if self.the_fifth_flammament {
            return;
        }
        if !self.flim.flammin {
            if ms_now > self.step_tol {
                return;
            }
            self.flim.start(ms_now, notes);
        } else if self.tol_check(ms_now) {
            if (self.flim.unseen & notes) == 0 {
                self.flim.grow(ms_now, notes);
            } else {
                self.complete_seq();
                self.flim.start(ms_now, notes);
            }
        } else {
            self.complete_seq();
        }
    }
    pub fn handle_interval_end(&mut self) {
        self.the_fifth_flammament = false;
        self.flam_counter = 0;
        self.mod_parts = [1.0; 4];
    }
    fn construct_mod_part(&self) -> f32 {
        let dur = self.flim.dur();
        let mut dur_prop = dur / self.group_tol;
        dur_prop /= self.flim.size as f32 / self.mod_scaler;
        dur_prop = clamp(dur_prop, 0.0, 1.0);
        fastsqrt(dur_prop)
    }
}

// ---- the thing (ThingSequencing.h) ----

/// the_slip / the_slip2: [xx]a[yy]b[zz] style jumptrillable sequences
#[derive(Clone, Copy, Debug, Default)]
struct Slip {
    slip: u32,
    slippin: bool,
    slide: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct TtSequencing {
    second: bool,
    fizz: Slip,
    slip_counter: usize,
    pub mod_parts: [f32; 4],
    scaler: f32,
}

impl TtSequencing {
    pub fn new(second: bool) -> Self {
        TtSequencing { second, fizz: Slip::default(), slip_counter: 0, mod_parts: [1.0; 4], scaler: 0.0 }
    }
    pub fn set_params(&mut self, ms: f32) {
        self.scaler = ms;
    }
    fn boot(&self, notes: u32) -> bool {
        let s = self.fizz.slip;
        if !self.second {
            let left = s == 3 || s == 7;
            match self.fizz.slide {
                1 => (left && notes == 8) || (!left && notes == 1),
                2 => notes == 6,
                3 => (left && notes == 1) || (!left && notes == 8),
                4 => (left && (notes == 12 || notes == 14)) || (!left && (notes == 3 || notes == 7)),
                _ => false,
            }
        } else {
            let left = s == 3;
            match self.fizz.slide {
                1 => (left && notes == 4) || (!left && notes == 2),
                2 => (left && notes == 10) || (!left && notes == 5),
                3 => (left && notes == 1) || (!left && notes == 8),
                4 => (left && notes == 12) || (!left && notes == 3),
                _ => false,
            }
        }
    }
    fn start(&mut self, notes: u32) {
        self.fizz.slip = notes;
        self.fizz.slide = 0;
        self.fizz.slippin = true;
        self.fizz.slide += 1;
    }
    fn start_test(&self, notes: u32) -> bool {
        if self.second {
            notes == 3 || notes == 12
        } else {
            notes == 3 || notes == 7 || notes == 12 || notes == 14
        }
    }
    pub fn advance(&mut self, notes: u32) {
        if notes == 15 {
            if self.fizz.slippin {
                self.fizz.slippin = false;
            }
            return;
        }
        if !self.fizz.slippin {
            if self.start_test(notes) {
                self.start(notes);
            }
            return;
        }
        if self.boot(notes) {
            self.fizz.slide += 1;
            if self.fizz.slide == 5 {
                if self.slip_counter < 4 {
                    self.mod_parts[self.slip_counter] = self.scaler;
                }
                self.slip_counter += 1;
                self.start(notes);
            }
        } else {
            self.fizz.slippin = false;
        }
    }
    pub fn reset(&mut self) {
        self.slip_counter = 0;
        self.mod_parts = [1.0; 4];
    }
}
