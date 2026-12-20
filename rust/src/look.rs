//! Looks: comp's own, and ones in the style of Etterna's themes 'Til Death
//! and Rebirth. Every screen names comp's colours (ui.rs); a look says what
//! each turns into. How the title screen, the top bar, the wheel and the song
//! panel are laid out in the others is in looks.rs. The player picks one with
//! the Theme preference.

use crate::config::GameConfig;
use crate::ui::hex;
use macroquad::prelude::Color;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Comp,
    TilDeath,
    Rebirth,
}

pub struct Look {
    pub kind: Kind,
    /// the theme's folder name, as the Theme preference has it
    pub name: &'static str,
    /// the theme's own highlight; None: the player's theme colours
    accent: Option<u32>,
    /// comp's colour -> the look's
    colors: &'static [(u32, u32)],
    /// how strongly the song's background shows in song select
    pub background: f32,
    /// opacity of the wheel and the song panel over it
    pub panel: f32,
    /// difficulty numbers coloured by how hard they are
    pub msd_colors: bool,
}

/// comp's judgment colours (ui::judge_color) -> the ones both themes use.
const JUDGE: [(u32, u32); 6] = [(0x9ad8ff, 0x99ccff), (0xf4e28c, 0xf2cb30), (0x8ee39a, 0x14cc8f), (0x6fb3f2, 0x1ab2ff), (0xd58cf2, 0xff1ab3), (0xf38b8b, 0xcc2929)];

pub static LOOKS: [Look; 3] = [
    Look { kind: Kind::Comp, name: "comp", accent: None, colors: &[], background: 0.16, panel: 0.94, msd_colors: false },
    // 'Til Death's color_config.lua: frames, tabs, highlight, positive, title
    Look {
        kind: Kind::TilDeath,
        name: "Til Death",
        accent: Some(0x9654fd),
        colors: &[
            (0x0b0b0c, 0x161515),
            (0x141416, 0x222222),
            (0x1c1c1f, 0x2e2e2e),
            (0x26262b, 0x614080),
            (0xececef, 0xffffff),
            (0xe6e6e8, 0xffffff),
            (0x8d8d96, 0xb99be8),
            (0x9a9aa2, 0xb99be8),
            (0x55555c, 0x8468ad),
            (0x9be3a6, 0x66cc66),
            (0xf39a9a, 0xff9999),
            JUDGE[0],
            JUDGE[1],
            JUDGE[2],
            JUDGE[3],
            JUDGE[4],
            JUDGE[5],
        ],
        background: 0.5,
        panel: 0.75,
        msd_colors: true,
    },
    // Rebirth's color_config.lua: main, musicwheel, title
    Look {
        kind: Kind::Rebirth,
        name: "Rebirth",
        accent: Some(0xffffff),
        colors: &[
            (0x0b0b0c, 0x1a1a1a),
            (0x141416, 0x111111),
            (0x1c1c1f, 0x2b2b2b),
            (0x26262b, 0x999999),
            (0xececef, 0xffffff),
            (0xe6e6e8, 0xffffff),
            (0x8d8d96, 0xc8c8c8),
            (0x9a9aa2, 0xc8c8c8),
            (0x55555c, 0x8f8f8f),
            (0x9be3a6, 0x66cc66),
            (0xf39a9a, 0xff9999),
            JUDGE[0],
            JUDGE[1],
            JUDGE[2],
            JUDGE[3],
            JUDGE[4],
            JUDGE[5],
        ],
        background: 0.45,
        panel: 0.8,
        msd_colors: true,
    },
];

/// Set while the look keeps its theme's highlight instead of the player's
/// colours. Picking a look turns it on, picking colours turns it off.
pub const OWN_COLORS: &str = "LookColours";

impl Look {
    pub fn from_cfg(cfg: &GameConfig) -> &'static Look {
        let name = cfg.prefs.raw.get("Theme").map(|v| v.trim()).unwrap_or_default();
        LOOKS.iter().find(|l| l.name.eq_ignore_ascii_case(name)).unwrap_or(&LOOKS[0])
    }

    /// The look's highlight, unless the player wants their own.
    pub fn accent_for(&self, cfg: &GameConfig) -> Option<Color> {
        self.accent.filter(|_| cfg.comp_on(OWN_COLORS, true)).map(hex)
    }

    /// What one of comp's colours is in this look.
    pub fn color(&self, c: Color) -> Color {
        if self.colors.is_empty() {
            return c;
        }
        let byte = |v: f32| (v * 255.0 + 0.5) as u32;
        let rgb = byte(c.r) << 16 | byte(c.g) << 8 | byte(c.b);
        match self.colors.iter().find(|m| m.0 == rgb) {
            Some(m) => Color { a: c.a, ..hex(m.1) },
            None => c,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{alpha, BAD, BASE, DIM, FAINT, GOOD, LINE, SURFACE, SURFACE2, TEXT};

    #[test]
    fn looks_turn_every_comp_colour() {
        for l in &LOOKS {
            for c in [BASE, SURFACE, SURFACE2, LINE, TEXT, DIM, FAINT, GOOD, BAD].into_iter().chain((0..6).map(crate::ui::judge_color)) {
                assert_eq!(l.color(c) == c, l.kind == Kind::Comp, "{}: {c:?}", l.name);
                assert_eq!(l.color(alpha(c, 0.3)).a, 0.3);
            }
            let own = hex(0x123456);
            assert_eq!(l.color(own), own);
        }
    }
}
