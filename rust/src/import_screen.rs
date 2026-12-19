//! comp's Import screen (Themes/comp/BGAnimations/ScreenCompImport
//! overlay.lua): pick which games to import mania maps from, start the
//! import, watch its progress. Up/Down pick, Enter toggles a game or
//! starts, Esc leaves (a running import keeps going; its songs join the
//! list when it's done).

use macroquad::prelude::*;

use crate::config::GameConfig;
use crate::import::{self, SOURCE_LAZER, SOURCE_QUAVER, SOURCE_STABLE};
use crate::ui::*;

/// (pack name, source bit, what it reads)
const GAMES: [(&str, u32, &str); 3] = [
    ("osu!lazer", SOURCE_LAZER, "beatmaps in osu!lazer's library (read from its database, never changed)"),
    ("osu!", SOURCE_STABLE, "the osu! (stable) Songs folder"),
    ("Quaver", SOURCE_QUAVER, "Quaver's Songs folder (charts are converted to .osu)"),
];

const ABOUT: &str = "Only mania maps are imported, with their audio and background. They go into the port's Songs folder as packs called osu!lazer, osu! and Quaver, each difficulty under its own name. Rate copies (1.1x, 1.2x...) are left out, since you can pick any rate in game. The other games' files are only read. Running it again adds just the new maps.";

pub enum Out {
    Stay,
    Back,
    Toast(String, bool),
}

#[derive(Default)]
pub struct ImportView {
    /// SOURCE_* bits found on this PC, looked up on entering the screen
    found: Option<u32>,
    /// SOURCE_* bits switched on
    on: u32,
    cursor: usize,
}

impl ImportView {
    pub fn new() -> Self {
        Self::default()
    }

    /// Looks the games up again next time the screen opens.
    pub fn leave(&mut self) {
        self.found = None;
    }

    fn start(&self, cfg: &GameConfig) -> Out {
        let mask = self.on & self.found.unwrap_or(0);
        if mask == 0 {
            return Out::Toast("Pick at least one game".into(), true);
        }
        if import::start(import::songs_dir(), cfg.song_dirs(), mask) {
            Out::Toast(format!("Importing maps from {}", import::names(mask)), false)
        } else {
            Out::Toast("An import is already running".into(), true)
        }
    }

    /// Enter / click on row i: toggle a found game, or start.
    fn activate(&mut self, cfg: &GameConfig, i: usize) -> Out {
        let found = self.found.unwrap_or(0);
        match GAMES.get(i) {
            Some(g) if found & g.1 != 0 => {
                self.on ^= g.1;
                Out::Stay
            }
            Some(_) => Out::Stay,
            None => self.start(cfg),
        }
    }

    pub fn frame(&mut self, ui: &Ui, cfg: &GameConfig, top: f32) -> Out {
        let found = *self.found.get_or_insert_with(|| {
            let f = import::detect();
            self.on = f;
            f
        });
        let rows = GAMES.len() + 1;

        // layout (comp's px() units; the top bar stands in for its header)
        let (w, h) = (ui.w(), ui.h());
        let pad = h * 0.035;
        let box_w = (w * 0.62).min(h * 1.3);
        let box_x = (w - box_w) / 2.0;
        let row_h = h * 0.06;
        let (text, small) = (22.0, 16.0);
        let list_y = top + pad * 4.2;
        let row_y = |i: usize| list_y + i as f32 * row_h * 1.15;

        // ---- input
        let mut out = Out::Stay;
        while get_char_pressed().is_some() {}
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Backspace) {
            return Out::Back;
        }
        if is_key_pressed(KeyCode::Up) {
            self.cursor = if self.cursor == 0 { rows - 1 } else { self.cursor - 1 };
        }
        if is_key_pressed(KeyCode::Down) {
            self.cursor = (self.cursor + 1) % rows;
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            out = self.activate(cfg, self.cursor);
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            if let Some(i) = (0..rows).find(|&i| ui.hover(box_x, row_y(i), box_w, row_h)) {
                self.cursor = i;
                out = self.activate(cfg, i);
            }
        }

        // ---- draw
        ui.text_ex("Up/Down pick   Enter toggle / start   Esc back", w - pad, top - 18.0, 15.0, DIM, Align::Right, None, false);
        ui.large("Import maps", box_x, top + pad, 24.0, ui.accent, Align::Left, None);
        crate::stats_screen::wrapped(ui, ABOUT, box_x, top + pad * 1.9, box_w, small, DIM, 4);

        for i in 0..rows {
            let y = row_y(i);
            let sel = i == self.cursor;
            if sel {
                ui.rect(box_x, y, box_w, row_h, alpha(ui.accent, 0.16));
                ui.rect(box_x, y, 3.0, row_h, ui.accent);
            } else {
                ui.rect(box_x, y, box_w, row_h, SURFACE);
            }
            let tx = box_x + pad * 0.6;
            match GAMES.get(i) {
                Some(&(name, bit, note)) => {
                    let ok = found & bit != 0;
                    ui.text_ex(name, tx, y + row_h * 0.36, text, if ok { TEXT } else { FAINT }, Align::Left, None, false);
                    let note = if ok { note } else { "not found on this PC" };
                    ui.text_ex(note, tx, y + row_h * 0.74, small * 0.85, DIM, Align::Left, Some(box_w * 0.75), false);
                    let (v, c) = match (ok, self.on & bit != 0) {
                        (false, _) => ("-", FAINT),
                        (true, true) => ("On", ui.accent),
                        (true, false) => ("Off", DIM),
                    };
                    ui.text_ex(v, box_x + box_w - pad * 0.6, y + row_h / 2.0, text, c, Align::Right, None, false);
                }
                None => ui.text_ex("Start import", tx, y + row_h / 2.0, text, ui.accent, Align::Left, None, false),
            }
        }

        // progress
        let py = row_y(rows) + pad;
        let bar_h = h * 0.012;
        ui.rect(box_x, py, box_w, bar_h, SURFACE2);
        let status = import::status();
        let f = match &status {
            Some(p) if p.finished => 1.0,
            Some(p) if p.sets_total > 0 => p.sets_done as f32 / p.sets_total as f32,
            _ => 0.0,
        };
        ui.rect(box_x, py, box_w * f, bar_h, ui.accent);
        let lines = match &status {
            None if found != 0 => vec![format!("Found: {}", import::names(found))],
            None => vec!["No osu!lazer, osu! or Quaver install found.".to_string()],
            Some(p) => {
                let mut l = p.lines();
                // the menu adds a finished import's songs before drawing
                if p.finished && p.sets_imported > 0 {
                    l.push("The new packs are in the song list.".into());
                }
                l
            }
        };
        let mut ly = py + h * 0.03;
        for l in &lines {
            let n = crate::stats_screen::wrapped(ui, l, box_x, ly, box_w, small * 1.1, TEXT, 3);
            ly += n.max(1) as f32 * small * 1.1 * 1.4;
        }
        out
    }
}
