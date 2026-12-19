//! Helpers shared by the calc: PatternModHelpers.h, SequencingHelpers.h,
//! MinaCalcHelpers.h and CalcWindow.h. Float math follows the C++ step by
//! step (f32 where it uses float, f64 where it promotes) so values match.

pub const NUM_SKILLSETS: usize = 8;
pub const OVERALL: usize = 0;
pub const STREAM: usize = 1;
pub const JUMPSTREAM: usize = 2;
pub const HANDSTREAM: usize = 3;
pub const STAMINA: usize = 4;
pub const JACKSPEED: usize = 5;
pub const CHORDJACK: usize = 6;
pub const TECHNICAL: usize = 7;

pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;

pub const MAX_ROWS_FOR_SINGLE_INTERVAL: usize = 50;
pub const MAX_INTERVALS: usize = 100_000;

pub const MAX_RATING: f32 = 100.0;
pub const MIN_RATING: f32 = 0.0;
pub const DEFAULT_SCORE_GOAL: f32 = 0.93;
pub const LOW_ACC_CUTOFF: f32 = 0.9;
pub const SSR_GOAL_CAP: f32 = 0.965;

pub const NEUTRAL: f32 = 1.0;
/// default for any field tracking seconds
pub const S_INIT: f32 = -5.0;
/// default for any field tracking milliseconds
pub const MS_INIT: f32 = 5000.0;
pub const FINALSCALER: f32 = 3.632 * 1.06;
pub const INTERVAL_SPAN: f32 = 0.5;

/// CalcPatternMod (NoteDataStructures.h)
pub mod pm {
    pub const STREAM: usize = 0;
    pub const JS: usize = 1;
    pub const HS: usize = 2;
    pub const CJ: usize = 3;
    pub const CJ_DENSITY: usize = 4;
    pub const HS_DENSITY: usize = 5;
    pub const CJ_OH_ANCHOR: usize = 6;
    pub const OH_JUMP_MOD: usize = 7;
    pub const CJ_OH_JUMP: usize = 8;
    pub const BALANCE: usize = 9;
    pub const ROLL: usize = 10;
    pub const ROLL_JS: usize = 11;
    pub const OH_TRILL: usize = 12;
    pub const VOH_TRILL: usize = 13;
    pub const CHAOS: usize = 14;
    pub const FLAM_JAM: usize = 15;
    pub const WR_ROLL: usize = 16;
    pub const WR_JUMPTRILL: usize = 17;
    pub const WR_JJ: usize = 18;
    pub const WR_BALANCE: usize = 19;
    pub const WR_ANCHOR: usize = 20;
    pub const WR_CJ_ANCHOR: usize = 21;
    pub const THE_THING: usize = 22;
    pub const THE_THING2: usize = 23;
    pub const RAN_MAN: usize = 24;
    pub const MINIJACK: usize = 25;
    pub const TOTAL_PATTERN_MOD: usize = 26;
    pub const G_STREAM: usize = 27;
    pub const G_CHORD_STREAM: usize = 28;
    pub const G_BRACKETING: usize = 29;
    pub const HAND_SWITCH: usize = 30;
    pub const OLD_ANCHOR_SCALER: usize = 31;
    pub const OLD_JUMP_SCALER: usize = 32;
    pub const OLD_OHJ_SCALER: usize = 33;
    pub const OLD_ROLL_SCALER: usize = 34;
    pub const HAND_BALANCE: usize = 35;
    pub const COUNT: usize = 36;
}

/// CalcDiffValue
pub mod dv {
    pub const NPS_BASE: usize = 0;
    pub const MS_BASE: usize = 1;
    pub const JACK_BASE: usize = 2;
    pub const CJ_BASE: usize = 3;
    pub const TECH_BASE: usize = 4;
    pub const RMA_BASE: usize = 5;
    pub const MSD: usize = 6;
    pub const COUNT: usize = 7;
}

pub const AGNOSTIC_MODS: [usize; 12] = [
    pm::STREAM,
    pm::JS,
    pm::HS,
    pm::CJ,
    pm::CJ_DENSITY,
    pm::HS_DENSITY,
    pm::FLAM_JAM,
    pm::THE_THING,
    pm::THE_THING2,
    pm::G_CHORD_STREAM,
    pm::OLD_JUMP_SCALER,
    pm::HAND_BALANCE,
];

pub const DEPENDENT_MODS: [usize; 21] = [
    pm::OH_JUMP_MOD,
    pm::BALANCE,
    pm::ROLL,
    pm::ROLL_JS,
    pm::OH_TRILL,
    pm::VOH_TRILL,
    pm::CHAOS,
    pm::WR_BALANCE,
    pm::WR_ROLL,
    pm::WR_JUMPTRILL,
    pm::WR_JJ,
    pm::WR_ANCHOR,
    pm::RAN_MAN,
    pm::MINIJACK,
    pm::CJ_OH_JUMP,
    pm::G_STREAM,
    pm::G_BRACKETING,
    pm::HAND_SWITCH,
    pm::OLD_ANCHOR_SCALER,
    pm::OLD_OHJ_SCALER,
    pm::OLD_ROLL_SCALER,
];

// The C runtime's erf family, as the C++ calls them.
extern "C" {
    fn erff(x: f32) -> f32;
    fn erfc(x: f64) -> f64;
}

pub fn erf_f32(x: f32) -> f32 {
    // SAFETY: pure libm function
    unsafe { erff(x) }
}

pub fn erfc_f64(x: f64) -> f64 {
    // SAFETY: pure libm function
    unsafe { erfc(x) }
}

/// std::clamp
#[inline]
pub fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo {
        lo
    } else if hi < v {
        hi
    } else {
        v
    }
}

#[inline]
pub fn clampi(v: i32, lo: i32, hi: i32) -> i32 {
    if v < lo {
        lo
    } else if hi < v {
        hi
    } else {
        v
    }
}

/// std::max
#[inline]
pub fn fmax(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// std::min
#[inline]
pub fn fmin(a: f32, b: f32) -> f32 {
    if b < a {
        b
    } else {
        a
    }
}

/// Relies on the double's bit layout (significantly inaccurate).
#[inline]
pub fn fastpow(a: f64, b: f64) -> f32 {
    let hi = (a.to_bits() >> 32) as u32 as i32;
    let v = b * hi.wrapping_sub(1_072_632_447) as f64 + 1_072_632_447.0;
    // cvttsd2si gives i32::MIN when out of range
    let n = if v.is_nan() || v >= 2_147_483_648.0 || v < -2_147_483_648.0 { i32::MIN } else { v as i32 };
    f64::from_bits((n as u32 as u64) << 32) as f32
}

/// rsqrtss times x: not super accurate, but the same as the game's.
#[inline]
pub fn fastsqrt(x: f32) -> f32 {
    if x == 0.0 {
        return 0.0;
    }
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::*;
        // SAFETY: SSE is always present on x86_64
        unsafe {
            let v = _mm_set_ss(x);
            _mm_cvtss_f32(_mm_mul_ss(v, _mm_rsqrt_ss(v)))
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        x * (1.0 / x.sqrt())
    }
}

pub fn sum(v: &[f32]) -> f32 {
    let mut o = 0.0f32;
    for x in v {
        o += x;
    }
    o
}

pub fn mean(v: &[f32]) -> f32 {
    sum(v) / v.len() as f32
}

/// Coefficient of variation
pub fn cv(input: &[f32]) -> f32 {
    let mut sd = 0.0f32;
    let average = mean(input);
    for &i in input {
        sd += (i - average) * (i - average);
    }
    fastsqrt(sd / input.len() as f32) / average
}

/// cv of a vector truncated to num_vals, or filled with dummies up to it
pub fn cv_trunc_fill(input: &[f32], num_vals: usize, ms_dummy: f32) -> f32 {
    let n = input.len();
    let mut sd = 0.0f32;
    let mut average = 0.0f32;
    if n >= num_vals {
        for &x in &input[..num_vals] {
            average += x;
        }
        average /= num_vals as f32;
        for &x in &input[..num_vals] {
            sd += (x - average) * (x - average);
        }
        return fastsqrt(sd / num_vals as f32) / average;
    }
    for &x in input {
        average += x;
    }
    for _ in 0..num_vals - n {
        average += ms_dummy;
    }
    average /= num_vals as f32;
    for &x in input {
        sd += (x - average) * (x - average);
    }
    for _ in 0..num_vals - n {
        sd += (ms_dummy - average) * (ms_dummy - average);
    }
    fastsqrt(sd / num_vals as f32) / average
}

pub fn sum_trunc_fill(input: &[f32], num_vals: usize, ms_dummy: f32) -> f32 {
    let mut s = 0.0f32;
    for &x in input.iter().take(num_vals) {
        s += x;
    }
    if input.len() >= num_vals {
        return s;
    }
    for _ in 0..num_vals - input.len() {
        s += ms_dummy;
    }
    s
}

pub fn div_high_by_low(a: f32, b: f32) -> f32 {
    if b > a {
        b / a
    } else {
        a / b
    }
}

pub fn div_low_by_high(a: f32, b: f32) -> f32 {
    if b > a {
        a / b
    } else {
        b / a
    }
}

pub fn diff_high_by_low(a: i32, b: i32) -> i32 {
    if b > a {
        b - a
    } else {
        a - b
    }
}

pub fn weighted_average(a: f32, b: f32, x: f32, y: f32) -> f32 {
    (x * a + ((y - x) * b)) / y
}

pub fn ms_from(now: f32, last: f32) -> f32 {
    (now - last) * 1000.0
}

pub fn ms_to_bpm(x: f32) -> f32 {
    15000.0 / x
}

pub fn ms_to_scaled_nps(ms: f32) -> f32 {
    (1000.0 / ms) * FINALSCALER
}

pub fn max_val(v: &[f32]) -> f32 {
    v[max_index(v)]
}

/// first index of the largest value (std::max_element)
pub fn max_index(v: &[f32]) -> usize {
    let mut best = 0;
    for i in 1..v.len() {
        if v[best] < v[i] {
            best = i;
        }
    }
    best
}

const ANY_MS_EPSILON: f32 = 0.1;

pub fn any_ms_is_greater(a: f32, b: f32) -> bool {
    (a - b) > ANY_MS_EPSILON
}

pub fn any_ms_is_close(a: f32, b: f32) -> bool {
    (a - b).abs() <= ANY_MS_EPSILON
}

pub fn any_ms_is_zero(a: f32) -> bool {
    any_ms_is_close(a, 0.0)
}

pub fn column_count(notes: u32) -> i32 {
    notes.count_ones() as i32
}

// 0b1111 for 4, 0b111 for 3
pub fn keycount_to_bin(keycount: u32) -> u32 {
    if keycount < 2 {
        return 0b11;
    }
    !(!1u32 << (keycount - 1))
}

// 0b1100 for 4, 0b100 for 3
pub fn right_mask(keycount: u32) -> u32 {
    if keycount <= 2 {
        return 0b10;
    }
    keycount_to_bin(keycount) >> (keycount / 2) << (keycount / 2)
}

// 0b0011 for 4, 0b001 for 3
pub fn left_mask(keycount: u32) -> u32 {
    let m = right_mask(keycount);
    let p = (m as f64).log2().ceil().exp2() as i32 - 1;
    !m & p as u32
}

pub fn mask_to_remove_middle_column(keycount: u32) -> u32 {
    if keycount % 2 == 0 {
        return keycount_to_bin(keycount);
    }
    keycount_to_bin(keycount) ^ (1 << (keycount / 2))
}

pub fn middle_mask(keycount: u32) -> u32 {
    !mask_to_remove_middle_column(keycount)
}

pub fn find_non_empty_cols(notes: u32) -> Vec<usize> {
    (0..32).filter(|i| notes & (1 << i) != 0).collect()
}

pub fn time_to_itv_idx(time: f32) -> i32 {
    ((time + 0.0005) / INTERVAL_SPAN) as i32
}

pub fn itv_idx_to_time(idx: i32) -> f32 {
    idx as f32 * INTERVAL_SPAN
}

/// average of 3 neighbours, biased toward `neutral` at the start
pub fn smooth(input: &mut [f32], neutral: f32, end: usize) {
    let (mut f2, mut f3) = (neutral, neutral);
    for x in input.iter_mut().take(end) {
        let f1 = f2;
        f2 = f3;
        f3 = *x;
        *x = (f1 + f2 + f3) / 3.0;
    }
}

/// average of 2 neighbours
pub fn ms_smooth(input: &mut [f32], neutral: f32, end: usize) {
    let mut f2 = neutral;
    for x in input.iter_mut().take(end) {
        let f1 = f2;
        f2 = *x;
        *x = (f1 + f2) / 2.0;
    }
}

pub fn downscale_low_accuracy_scores(f: f32, sg: f32) -> f32 {
    if sg >= LOW_ACC_CUTOFF {
        f
    } else {
        fmin(fmax(f / (1.0 + (LOW_ACC_CUTOFF - sg)).powf(3.25), MIN_RATING), MAX_RATING)
    }
}

/// sigmoidal aggregation of the skillsets into overall (a binary search)
pub fn aggregate_skill(v: &[f32], delta_multiplier: f64, result_multiplier: f32, mut rating: f32, mut resolution: f32) -> f32 {
    for _ in 0..11 {
        loop {
            rating += resolution;
            let mut s = 0.0f64;
            for &vv in v {
                let x = 2.0f32 as f64 / erfc_f64(delta_multiplier * (vv - rating) as f64) - 2.0;
                s += if 0.0 < x { x } else { 0.0 };
            }
            if !(2f64.powf(rating as f64 * 0.1) < s) {
                break;
            }
        }
        rating -= resolution;
        resolution /= 2.0;
    }
    rating += resolution * 2.0;
    rating * result_multiplier
}

pub const MAX_MOVING_WINDOW_SIZE: usize = 6;
const CCACC_TIMING_CHECK_SIZE: usize = 3;

pub trait WinVal: Copy + PartialOrd + std::ops::AddAssign + Default {
    fn to_f32(self) -> f32;
}
impl WinVal for f32 {
    fn to_f32(self) -> f32 {
        self
    }
}
impl WinVal for i32 {
    fn to_f32(self) -> f32 {
        self as f32
    }
}

/// CalcMovingWindow: the last 6 values, oldest first.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mw<T: WinVal> {
    pub v: [T; MAX_MOVING_WINDOW_SIZE],
}

impl<T: WinVal> Mw<T> {
    pub fn push(&mut self, x: T) {
        self.v.copy_within(1.., 0);
        self.v[MAX_MOVING_WINDOW_SIZE - 1] = x;
    }
    pub fn now(&self) -> T {
        self.v[MAX_MOVING_WINDOW_SIZE - 1]
    }
    pub fn last(&self) -> T {
        self.v[MAX_MOVING_WINDOW_SIZE - 2]
    }
    fn win(&self, window: usize) -> std::ops::Range<usize> {
        MAX_MOVING_WINDOW_SIZE - window..MAX_MOVING_WINDOW_SIZE
    }
    pub fn total(&self, window: usize) -> T {
        let mut o = T::default();
        for i in self.win(window).rev() {
            o += self.v[i];
        }
        o
    }
    pub fn max(&self, window: usize) -> T {
        let mut o = T::default();
        for i in self.win(window).rev() {
            if self.v[i] > o {
                o = self.v[i];
            }
        }
        o
    }
    pub fn min(&self, window: usize) -> T {
        let mut o = self.now();
        for i in self.win(window).rev() {
            if self.v[i] < o {
                o = self.v[i];
            }
        }
        o
    }
    pub fn mean(&self, window: usize) -> f32 {
        self.total(window).to_f32() / window as f32
    }
    pub fn totalf(&self, window: usize) -> f32 {
        let mut o = 0.0f32;
        for i in self.win(window).rev() {
            o += self.v[i].to_f32();
        }
        o
    }
    pub fn cv(&self, window: usize) -> f32 {
        let mut sd = 0.0f32;
        let avg = self.mean(window);
        for i in self.win(window).rev() {
            let x = self.v[i].to_f32();
            sd += (x - avg) * (x - avg);
        }
        fastsqrt(sd / window as f32) / avg
    }
    pub fn fill(&mut self, x: T) {
        self.v = [x; MAX_MOVING_WINDOW_SIZE];
    }
    pub fn zero(&mut self) {
        self.fill(T::default());
    }
}

impl Mw<f32> {
    pub fn ccacc_timing_check(&mut self, factor: f32, threshold: f32) -> bool {
        self.v[4] /= factor;
        let o = self.cv(CCACC_TIMING_CHECK_SIZE);
        self.v[4] *= factor;
        o < threshold
    }
    pub fn acca_timing_check(&mut self, factor: f32, threshold: f32) -> bool {
        self.v[4] *= factor;
        let o = self.cv(CCACC_TIMING_CHECK_SIZE);
        self.v[4] /= factor;
        o < threshold
    }
    pub fn roll_timing_check(&mut self, factor: f32, threshold: f32) -> bool {
        if any_ms_is_greater(self.v[4], self.v[5]) {
            self.ccacc_timing_check(factor, threshold)
        } else {
            self.acca_timing_check(factor, threshold)
        }
    }
}
