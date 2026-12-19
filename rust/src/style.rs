//! Play styles from GameManager.cpp: which game a steps type belongs to,
//! where its columns sit and which controller button feeds each column.

use macroquad::input::KeyCode;

#[derive(Debug)]
pub struct Style {
    /// Game name: the Keymaps.ini section and the NoteSkins folder.
    pub game: &'static str,
    pub steps_type: &'static str,
    /// Rebirth's keymode name (getCurrentKeyMode), the playerConfig key.
    pub keymode: &'static str,
    /// Column centres in player units (m_ColumnInfo fXOffset).
    pub x: &'static [f32],
    /// Per column: controller (1 or 2) and game button (m_iInputColumn).
    pub inputs: &'static [(u8, &'static str)],
    /// Etterna's AutoMappings for this game, used when Keymaps.ini binds
    /// nothing: controller, button, key.
    pub auto: &'static [(u8, &'static str, KeyCode)],
}

const DS: f32 = 64.0; // DANCE_COL_SPACING
const PS: f32 = 48.0; // PUMP_COL_SPACING
const KS: f32 = 64.0; // KB7_COL_SPACING

use KeyCode::*;
const DANCE_AUTO: &[(u8, &str, KeyCode)] = &[
    (1, "Left", Z), (1, "Down", X), (1, "Up", Comma), (1, "Right", Period),
    (2, "Left", Kp4), (2, "Right", Kp6), (2, "Up", Kp8), (2, "Down", Kp2),
];
const SOLO_AUTO: &[(u8, &str, KeyCode)] = &[
    (1, "Left", Z), (1, "Right", Period), (1, "UpRight", Comma), (1, "UpLeft", X), (1, "Down", C), (1, "Up", M),
];
const PUMP_AUTO: &[(u8, &str, KeyCode)] = &[
    (1, "UpLeft", X), (1, "UpRight", Comma), (1, "Center", Space), (1, "DownLeft", Z), (1, "DownRight", Period),
];
const KB7_AUTO: &[(u8, &str, KeyCode)] = &[
    (1, "Key1", S), (1, "Key2", D), (1, "Key3", F), (1, "Key4", Space), (1, "Key5", J), (1, "Key6", K), (1, "Key7", L),
];

pub const STYLES: &[Style] = &[
    Style {
        game: "dance",
        steps_type: "dance-single",
        keymode: "4K",
        x: &[-DS * 1.5, -DS * 0.5, DS * 0.5, DS * 1.5],
        inputs: &[(1, "Left"), (1, "Down"), (1, "Up"), (1, "Right")],
        auto: DANCE_AUTO,
    },
    Style {
        game: "dance",
        steps_type: "dance-double",
        keymode: "8K",
        x: &[-DS * 3.5, -DS * 2.5, -DS * 1.5, -DS * 0.5, DS * 0.5, DS * 1.5, DS * 2.5, DS * 3.5],
        inputs: &[(1, "Left"), (1, "Down"), (1, "Up"), (1, "Right"), (2, "Left"), (2, "Down"), (2, "Up"), (2, "Right")],
        auto: DANCE_AUTO,
    },
    Style {
        game: "dance",
        steps_type: "dance-threepanel",
        keymode: "3K",
        x: &[-DS, 0.0, DS],
        inputs: &[(1, "Left"), (1, "Down"), (1, "Right")],
        auto: DANCE_AUTO,
    },
    Style {
        game: "solo",
        steps_type: "dance-solo",
        keymode: "6K",
        x: &[-DS * 2.5, -DS * 1.5, -DS * 0.5, DS * 0.5, DS * 1.5, DS * 2.5],
        inputs: &[(1, "Left"), (1, "UpLeft"), (1, "Down"), (1, "Up"), (1, "UpRight"), (1, "Right")],
        auto: SOLO_AUTO,
    },
    Style {
        game: "pump",
        steps_type: "pump-single",
        keymode: "5K",
        x: &[-PS * 2.0, -PS, 0.0, PS, PS * 2.0],
        inputs: &[(1, "DownLeft"), (1, "UpLeft"), (1, "Center"), (1, "UpRight"), (1, "DownRight")],
        auto: PUMP_AUTO,
    },
    Style {
        game: "pump",
        steps_type: "pump-halfdouble",
        keymode: "6K",
        x: &[-PS * 2.5 - 4.0, -PS * 1.5 - 4.0, -PS * 0.5 - 4.0, PS * 0.5 + 4.0, PS * 1.5 + 4.0, PS * 2.5 + 4.0],
        inputs: &[(1, "Center"), (1, "UpRight"), (1, "DownRight"), (2, "DownLeft"), (2, "UpLeft"), (2, "Center")],
        auto: PUMP_AUTO,
    },
    Style {
        game: "pump",
        steps_type: "pump-double",
        keymode: "10K",
        x: &[
            -PS * 4.5 - 4.0, -PS * 3.5 - 4.0, -PS * 2.5 - 4.0, -PS * 1.5 - 4.0, -PS * 0.5 - 4.0,
            PS * 0.5 + 4.0, PS * 1.5 + 4.0, PS * 2.5 + 4.0, PS * 3.5 + 4.0, PS * 4.5 + 4.0,
        ],
        inputs: &[
            (1, "DownLeft"), (1, "UpLeft"), (1, "Center"), (1, "UpRight"), (1, "DownRight"),
            (2, "DownLeft"), (2, "UpLeft"), (2, "Center"), (2, "UpRight"), (2, "DownRight"),
        ],
        auto: PUMP_AUTO,
    },
    Style {
        game: "kb7",
        steps_type: "kb7-single",
        keymode: "7K",
        x: &[-KS * 3.0, -KS * 2.0, -KS, 0.0, KS, KS * 2.0, KS * 3.0],
        inputs: &[(1, "Key1"), (1, "Key2"), (1, "Key3"), (1, "Key4"), (1, "Key5"), (1, "Key6"), (1, "Key7")],
        auto: KB7_AUTO,
    },
];

impl Style {
    pub fn for_steps_type(st: &str) -> Option<&'static Style> {
        STYLES.iter().find(|s| s.steps_type.eq_ignore_ascii_case(st.trim()))
    }

    pub fn cols(&self) -> usize {
        self.x.len()
    }

    /// The noteskin button each column draws with (ColToButtonName).
    pub fn buttons(&self) -> Vec<&'static str> {
        self.inputs.iter().map(|i| i.1).collect()
    }

    /// Style::GetWidth: centre to centre plus one average column.
    pub fn width(&self) -> f32 {
        let (l, r) = (self.x[0], self.x[self.cols() - 1]);
        let w = r - l;
        if self.cols() > 1 { w + w / (self.cols() - 1) as f32 } else { 64.0 }
    }
}

/// Steps types a game plays (its m_apStyles), as Etterna's wheel lists them.
pub fn steps_types_for_game(game: &str) -> Vec<&'static str> {
    STYLES.iter().filter(|s| s.game.eq_ignore_ascii_case(game)).map(|s| s.steps_type).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn styles_match_column_counts() {
        for s in STYLES {
            assert_eq!(s.x.len(), s.inputs.len(), "{}", s.steps_type);
            assert_eq!(crate::chart::columns_for(s.steps_type), Some(s.cols()), "{}", s.steps_type);
        }
        assert_eq!(steps_types_for_game("dance"), vec!["dance-single", "dance-double", "dance-threepanel"]);
        assert_eq!(Style::for_steps_type("dance-single").unwrap().width(), 256.0);
    }
}
