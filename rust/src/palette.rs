//! Color Config: the colours a theme lets the player change. Drawing asks
//! for a colour by its key and gives the look's own; what the player picked
//! goes first. Each look keeps its own picks (compConfig "Colour.<look>.<key>").

use crate::config::GameConfig;
use crate::look::{Kind, Look};
use crate::ui::hex;
use macroquad::prelude::Color;
use std::cell::RefCell;
use std::collections::HashMap;

pub struct Entry {
    pub category: &'static str,
    pub name: &'static str,
    pub key: &'static str,
    /// comp, 'Til Death, Rebirth; None: the look doesn't use it
    colors: [Option<u32>; 3],
}

const fn all(category: &'static str, name: &'static str, key: &'static str, comp: u32, themes: u32) -> Entry {
    Entry { category, name, key, colors: [Some(comp), Some(themes), Some(themes)] }
}
const fn til_death(category: &'static str, name: &'static str, key: &'static str, c: u32) -> Entry {
    Entry { category, name, key, colors: [None, Some(c), None] }
}

/// In the order the screen lists them.
pub const ENTRIES: &[Entry] = &[
    all("Difficulty", "Beginner", "difficulty.Beginner", 0x66ccff, 0x66ccff),
    all("Difficulty", "Easy", "difficulty.Easy", 0x099948, 0x099948),
    all("Difficulty", "Medium", "difficulty.Medium", 0xddaa00, 0xddaa00),
    all("Difficulty", "Hard", "difficulty.Hard", 0xff6666, 0xff6666),
    all("Difficulty", "Challenge", "difficulty.Challenge", 0xc97bff, 0xc97bff),
    all("Difficulty", "Edit", "difficulty.Edit", 0x666666, 0x666666),
    all("Grade", "AAAAA", "grades.AAAAA", 0xffffff, 0xffffff),
    all("Grade", "AAAA", "grades.AAAA", 0x66ccff, 0x66ccff),
    all("Grade", "AAA", "grades.AAA", 0xeebb00, 0xeebb00),
    all("Grade", "AA", "grades.AA", 0x66cc66, 0x66cc66),
    all("Grade", "A", "grades.A", 0xda5757, 0xda5757),
    all("Grade", "B", "grades.B", 0x5b78bb, 0x5b78bb),
    all("Grade", "C", "grades.C", 0xc97bff, 0xc97bff),
    all("Grade", "D", "grades.D", 0x8c6239, 0x8c6239),
    all("Judgments", "Marvelous", "judgment.0", 0x9ad8ff, 0x99ccff),
    all("Judgments", "Perfect", "judgment.1", 0xf4e28c, 0xf2cb30),
    all("Judgments", "Great", "judgment.2", 0x8ee39a, 0x14cc8f),
    all("Judgments", "Good", "judgment.3", 0x6fb3f2, 0x1ab2ff),
    all("Judgments", "Bad", "judgment.4", 0xd58cf2, 0xff1ab3),
    all("Judgments", "Miss", "judgment.5", 0xf38b8b, 0xcc2929),
    til_death("Main Interface", "Frames", "main.frames", 0x000111),
    til_death("Main Interface", "Highlight", "main.highlight", 0x614080),
    til_death("Main Interface", "Positive", "main.positive", 0x9654fd),
    til_death("Main Interface", "Tabs", "main.tabs", 0x2e2e2e),
    til_death("Title Screen", "Background Left", "title.BG_Left", 0x161515),
    til_death("Title Screen", "Background Right", "title.BG_Right", 0x222222),
    til_death("Title Screen", "Line Left", "title.Line_Left", 0xb87cf0),
    til_death("Title Screen", "Line Right", "title.Line_Right", 0x59307f),
];

impl Entry {
    pub fn default(&self, kind: Kind) -> Option<u32> {
        self.colors[match kind {
            Kind::Comp => 0,
            Kind::TilDeath => 1,
            Kind::Rebirth => 2,
        }]
    }
}

thread_local!(static PICKED: RefCell<HashMap<&'static str, Color>> = RefCell::new(HashMap::new()));

fn setting(look: &Look, key: &str) -> String {
    format!("Colour.{}.{key}", look.name)
}

pub fn parse(s: &str) -> Option<u32> {
    let h = s.trim().trim_start_matches('#');
    (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten()
}

/// Take the look's picks from the settings.
pub fn load(cfg: &GameConfig) {
    let look = Look::from_cfg(cfg);
    let over = &cfg.overrides.comp;
    let picked = ENTRIES.iter().filter_map(|e| Some((e.key, hex(parse(over.get(&setting(look, e.key))?)?)))).collect();
    PICKED.with(|p| *p.borrow_mut() = picked);
}

pub fn set(cfg: &mut GameConfig, key: &str, color: Option<u32>) {
    let name = setting(Look::from_cfg(cfg), key);
    match color {
        Some(c) => cfg.set_comp(&name, format!("#{c:06X}")),
        None => {
            cfg.overrides.comp.remove(&name);
            cfg.save_changes();
        }
    }
    load(cfg);
}

/// The player's colour for `key`, else `own`.
pub fn get(key: &str, own: Color) -> Color {
    PICKED.with(|p| p.borrow().get(key).copied()).unwrap_or(own)
}

/// As 0xRRGGBB, for the screen that lists them.
pub fn value(e: &Entry, kind: Kind) -> Option<u32> {
    let d = e.default(kind)?;
    let c = get(e.key, hex(d));
    let b = |v: f32| (v * 255.0 + 0.5) as u32;
    Some(b(c.r) << 16 | b(c.g) << 8 | b(c.b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_parse_and_fall_back() {
        assert_eq!([parse("#ff00AA"), parse("12"), parse("zzzzzz")], [Some(0xff00aa), None, None]);
        assert_eq!(get("nothing", hex(0x123456)), hex(0x123456));
        for k in [Kind::Comp, Kind::TilDeath, Kind::Rebirth] {
            assert!(ENTRIES.iter().filter(|e| e.default(k).is_some()).all(|e| value(e, k) == e.default(k)));
        }
        let mut keys: Vec<_> = ENTRIES.iter().map(|e| e.key).collect();
        keys.dedup();
        assert_eq!(keys.len(), ENTRIES.len());
    }
}
