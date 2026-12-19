//! Judging and Wife3 scoring, ported from Player.cpp, RageUtil.h and Grade.cpp.

use crate::config::Preferences;

pub const MISS_WINDOW_BEGIN_SEC: f32 = 0.18;
pub const MINE_WINDOW_SEC: f32 = 0.075;
pub const TAP_IN_HOLD_REQ_SEC: f32 = 0.135;
pub const HOLD_DROP_SEC: f32 = 0.250;
pub const ROLL_DROP_SEC: f32 = 0.500;

pub const WIFE3_MINE_HIT_WEIGHT: f32 = -7.0;
pub const WIFE3_HOLD_DROP_WEIGHT: f32 = -4.5;
pub const WIFE3_MISS_WEIGHT: f32 = -5.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tns {
    W1,
    W2,
    W3,
    W4,
    W5,
    Miss,
    HitMine,
}

impl Tns {
    pub fn name(self) -> &'static str {
        match self {
            Tns::W1 => "Marvelous",
            Tns::W2 => "Perfect",
            Tns::W3 => "Great",
            Tns::W4 => "Good",
            Tns::W5 => "Bad",
            Tns::Miss => "Miss",
            Tns::HitMine => "Mine",
        }
    }
    pub fn index(self) -> usize {
        self as usize
    }
    /// Breaks combo (Etterna: W4 and below).
    pub fn breaks_combo(self) -> bool {
        matches!(self, Tns::W4 | Tns::W5 | Tns::Miss)
    }
}

/// Erf approximation A&S 7.1.26 (`werwerwerwerf` in RageUtil.h).
pub fn erf(x: f32) -> f32 {
    const A1: f32 = 0.254829592;
    const A2: f32 = -0.284496736;
    const A3: f32 = 1.421413741;
    const A4: f32 = -1.453152027;
    const A5: f32 = 1.061405429;
    const P: f32 = 0.3275911;
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let x = x.abs();
    let t = 1.0 / (1.0 + P * x);
    let y = 1.0 - (((((A5 * t + A4) * t) + A3) * t + A2) * t + A1) * t * (-x * x).exp();
    sign * y
}

/// Wife3 points for a tap `maxms` seconds off, at judge scale `ts`.
pub fn wife3(maxms: f32, ts: f32) -> f32 {
    const J_POW: f32 = 0.75;
    const MAX_POINTS: f32 = 2.0;
    let ridic = 5.0 * ts;
    let max_boo_weight = 180.0 * ts;
    let maxms = (maxms * 1000.0).abs();
    if maxms <= ridic {
        return MAX_POINTS;
    }
    let zero = 65.0 * ts.powf(J_POW);
    let dev = 22.7 * ts.powf(J_POW);
    if maxms <= zero {
        return MAX_POINTS * erf((zero - maxms) / dev);
    }
    if maxms <= max_boo_weight {
        return (maxms - zero) * WIFE3_MISS_WEIGHT / (max_boo_weight - zero);
    }
    WIFE3_MISS_WEIGHT
}

#[derive(Debug, Clone, Copy)]
pub struct Windows {
    pub w: [f32; 5],
    pub scale: f32,
}

impl Windows {
    pub fn from_prefs(p: &Preferences) -> Self {
        let scale = p.judge_scale();
        let f = |s: f32| (s * scale).clamp(0.0, MISS_WINDOW_BEGIN_SEC);
        Windows {
            w: [f(p.tw_w1), f(p.tw_w2), f(p.tw_w3), f(p.tw_w4), f(p.tw_w5)],
            scale,
        }
    }

    /// Etterna's default windows at a judge scale (rescoring a replay).
    pub fn at_scale(scale: f32) -> Self {
        let f = |s: f32| (s * scale).clamp(0.0, MISS_WINDOW_BEGIN_SEC);
        Windows { w: [f(0.0225), f(0.045), f(0.09), f(0.135), f(0.18)], scale }
    }

    /// Judge a tap `off` real seconds from the note (Player::Step).
    pub fn judge(&self, off: f32) -> Option<Tns> {
        let a = off.abs();
        if a <= self.w[0] {
            Some(Tns::W1)
        } else if a <= self.w[1] {
            Some(Tns::W2)
        } else if a <= self.w[2] {
            Some(Tns::W3)
        } else if a <= self.w[3] {
            Some(Tns::W4)
        } else if a <= self.w[4].max(MISS_WINDOW_BEGIN_SEC) {
            Some(Tns::W5)
        } else {
            None
        }
    }

    /// Late edge of the hittable window; past this an unhit note is a miss.
    pub fn miss_after(&self) -> f32 {
        self.w[4].max(MISS_WINDOW_BEGIN_SEC)
    }

    /// Etterna's judge number for this scale (J4 = 1.0).
    pub fn judge_name(&self) -> String {
        JUDGES
            .iter()
            .find(|(s, _)| (s - self.scale).abs() < 0.005)
            .map(|(_, n)| n.to_string())
            .unwrap_or_else(|| format!("x{:.2}", self.scale))
    }
}

/// Etterna's judges, J1..Justice, as timing window scales.
pub const JUDGES: [(f32, &str); 9] = [
    (1.50, "J1"),
    (1.33, "J2"),
    (1.16, "J3"),
    (1.00, "J4"),
    (0.84, "J5"),
    (0.66, "J6"),
    (0.50, "J7"),
    (0.33, "J8"),
    (0.20, "Justice"),
];

/// Grade.cpp GetGradeFromPercent.
pub fn grade(pc: f32, mid_grades: bool) -> (&'static str, &'static str) {
    let tiers: [(f32, bool, &str, &str); 15] = [
        (0.999935, false, "Tier01", "AAAAA"),
        (0.9998, true, "Tier02", "AAAA:"),
        (0.9997, true, "Tier03", "AAAA."),
        (0.99955, false, "Tier04", "AAAA"),
        (0.999, true, "Tier05", "AAA:"),
        (0.998, true, "Tier06", "AAA."),
        (0.997, false, "Tier07", "AAA"),
        (0.99, true, "Tier08", "AA:"),
        (0.965, true, "Tier09", "AA."),
        (0.93, false, "Tier10", "AA"),
        (0.9, true, "Tier11", "A:"),
        (0.85, true, "Tier12", "A."),
        (0.8, false, "Tier13", "A"),
        (0.7, false, "Tier14", "B"),
        (0.6, false, "Tier15", "C"),
    ];
    for (min, mid, tier, name) in tiers {
        if (!mid || mid_grades) && pc >= min {
            return (tier, name);
        }
    }
    ("Tier16", "D")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wife3_curve() {
        assert_eq!(wife3(0.0, 1.0), 2.0);
        assert_eq!(wife3(0.004, 1.0), 2.0);
        assert!((wife3(0.065, 1.0)).abs() < 1e-6);
        assert_eq!(wife3(0.5, 1.0), WIFE3_MISS_WEIGHT);
        assert!(wife3(0.03, 1.0) > 1.0 && wife3(0.03, 1.0) < 2.0);
        assert!((wife3(0.18, 1.0) - WIFE3_MISS_WEIGHT).abs() < 1e-5);
    }
    #[test]
    fn grades() {
        assert_eq!(grade(0.9035, false).0, "Tier13");
        assert_eq!(grade(0.9035, true).0, "Tier11");
        assert_eq!(grade(0.99999, false).1, "AAAAA");
        assert_eq!(grade(0.5, false).1, "D");
    }
}
