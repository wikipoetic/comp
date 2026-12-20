//! comp's Discord Rich Presence editor (Themes/comp/BGAnimations/
//! ScreenCompDiscord overlay.lua) with a live preview. Up/Down pick a row,
//! Enter (or click) edits or toggles it, Left/Right switch which situation
//! is shown (playing, results, song select, menus). While the editor is
//! open Discord shows that situation too.

use macroquad::prelude::*;

use crate::config::GameConfig;
use crate::discord::{self as dc, ChartFacts, CONTEXTS, SWITCHES, TOKENS};
use crate::ui::*;

pub enum Out {
    Stay,
    Back,
}

#[derive(Clone, Copy, PartialEq)]
enum Row {
    Preset,
    SavePreset,
    DeletePreset,
    Context,
    Template(&'static str),
    Large,
    Custom,
    Lines,
    Switch(usize),
    Reset,
}

fn rows() -> Vec<(Row, String)> {
    let mut r = vec![
        (Row::Preset, "Preset".to_string()),
        (Row::SavePreset, "Save as preset".into()),
        (Row::DeletePreset, "Delete preset".into()),
        (Row::Context, "Showing".into()),
        (Row::Template("details"), "Line 1".into()),
        (Row::Template("state"), "Line 2".into()),
        (Row::Large, "Hover text".into()),
        (Row::Custom, "Custom text".into()),
        (Row::Lines, "Random lines".into()),
    ];
    for (i, s) in SWITCHES.iter().enumerate() {
        r.push((Row::Switch(i), format!("Show {}", s.1)));
    }
    r.push((Row::Reset, "Reset to defaults".into()));
    r
}

#[derive(Default)]
pub struct DiscordView {
    row: usize,
    context: usize,
    /// editing a text row: what's typed so far
    typing: Option<String>,
    /// why the typed preset name can't be used
    error: Option<&'static str>,
    /// what happened when the lines file was opened
    lines_note: Option<&'static str>,
}

impl DiscordView {
    pub fn new() -> Self {
        Self::default()
    }

    /// The situation shown, for the presence sent while on this screen.
    pub fn context(&self) -> &'static str {
        CONTEXTS[self.context].0
    }

    fn value(&self, cfg: &GameConfig, r: Row) -> String {
        let ctx = self.context();
        match r {
            Row::Preset => {
                let n = dc::preset_name(cfg);
                let n = if n.is_empty() {
                    "Custom (not saved)".to_string()
                } else if dc::is_user_preset(cfg, &n) {
                    format!("{n}  (yours)")
                } else {
                    n
                };
                format!("< {n} >")
            }
            Row::SavePreset => {
                let n = dc::preset_name(cfg);
                if dc::is_user_preset(cfg, &n) {
                    format!("Update \"{n}\" or save as new")
                } else {
                    "Name it and keep it".into()
                }
            }
            Row::DeletePreset => {
                let n = dc::preset_name(cfg);
                if dc::is_user_preset(cfg, &n) {
                    format!("Delete \"{n}\"")
                } else {
                    "(pick one of your presets first)".into()
                }
            }
            Row::Lines => match self.lines_note {
                Some(n) => n.to_string(),
                None => format!("{} lines for {{random}}   Enter: open the file", dc::read_lines(cfg).len()),
            },
            Row::Context => format!("< {} >", CONTEXTS[self.context].1),
            Row::Template(line) => dc::template(cfg, ctx, line),
            Row::Large => dc::large_template(cfg),
            Row::Custom => {
                let c = dc::custom_text(cfg);
                if c.is_empty() {
                    "(none)".into()
                } else {
                    c
                }
            }
            Row::Switch(i) => (if dc::switch(cfg, SWITCHES[i].0) { "On" } else { "Off" }).into(),
            Row::Reset => String::new(),
        }
    }

    /// The text a row edits, for the prompt.
    fn editable(&self, cfg: &GameConfig, r: Row) -> Option<String> {
        match r {
            Row::Template(line) => Some(dc::template(cfg, self.context(), line)),
            Row::Large => Some(dc::large_template(cfg)),
            Row::Custom => Some(dc::custom_text(cfg)),
            Row::SavePreset => {
                let n = dc::preset_name(cfg);
                Some(if dc::is_user_preset(cfg, &n) { n } else { String::new() })
            }
            _ => None,
        }
    }

    fn activate(&mut self, cfg: &mut GameConfig, r: Row) {
        match r {
            Row::Preset => dc::cycle_preset(cfg, 1),
            Row::SavePreset => {
                self.error = None;
                self.typing = self.editable(cfg, r);
            }
            Row::DeletePreset => {
                let n = dc::preset_name(cfg);
                if dc::is_user_preset(cfg, &n) {
                    dc::delete_preset(cfg, &n);
                }
            }
            Row::Lines => {
                self.lines_note = Some(if dc::open_lines_file(cfg) {
                    "Opened. Saved changes show up with the next line picked"
                } else {
                    "Couldn't open it: see %LOCALAPPDATA%\\etterna-rs\\comp_discord_lines.txt"
                });
                dc::reroll_random();
            }
            Row::Context => self.context = (self.context + 1) % CONTEXTS.len(),
            Row::Template(_) | Row::Large | Row::Custom => self.typing = self.editable(cfg, r),
            Row::Switch(i) => {
                let k = SWITCHES[i].0;
                dc::set_switch(cfg, k, !dc::switch(cfg, k));
            }
            Row::Reset => dc::reset(cfg),
        }
    }

    /// false: the text can't be used (the prompt stays open)
    fn commit(&mut self, cfg: &mut GameConfig, r: Row, text: &str) -> bool {
        match r {
            Row::SavePreset => {
                if let Some(e) = dc::check_preset_name(text) {
                    self.error = Some(e);
                    return false;
                }
                dc::save_preset(cfg, text);
            }
            Row::Template(line) => dc::set_template(cfg, self.context(), line, text),
            Row::Large => dc::set_template(cfg, "largeText", "", text),
            Row::Custom => dc::set_custom_text(cfg, text),
            _ => {}
        }
        true
    }

    pub fn frame(&mut self, ui: &Ui, cfg: &mut GameConfig, top: f32, selected: Option<ChartFacts>, rate: f32) -> Out {
        let rows = rows();
        self.row = self.row.min(rows.len() - 1);
        let (w, h) = (ui.w(), ui.h());
        let pad = h * 0.035;
        let (list_x, list_w) = (pad, w * 0.5);
        let card_x = list_x + list_w + pad * 2.0;
        let card_w = w - card_x - pad;
        let row_h = h * 0.042;
        let y0 = top + pad;
        let (text, small) = (19.0, 15.0);

        // ---- input
        if let Some(t) = self.typing.as_mut() {
            while let Some(c) = get_char_pressed() {
                if !c.is_control() && t.chars().count() < 128 {
                    t.push(c);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                t.pop();
            }
            if is_key_pressed(KeyCode::Escape) {
                self.typing = None;
                self.error = None;
            } else if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
                let t = self.typing.take().unwrap_or_default();
                if self.commit(cfg, rows[self.row].0, &t) {
                    self.error = None;
                } else {
                    self.typing = Some(t);
                }
            }
        } else {
            while get_char_pressed().is_some() {}
            if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Backspace) {
                return Out::Back;
            }
            let n = rows.len();
            if is_key_pressed(KeyCode::Up) {
                self.row = (self.row + n - 1) % n;
                self.lines_note = None;
            }
            if is_key_pressed(KeyCode::Down) {
                self.row = (self.row + 1) % n;
                self.lines_note = None;
            }
            let on_preset = rows[self.row].0 == Row::Preset;
            if is_key_pressed(KeyCode::Left) {
                if on_preset {
                    dc::cycle_preset(cfg, -1);
                } else {
                    self.context = (self.context + CONTEXTS.len() - 1) % CONTEXTS.len();
                }
            }
            if is_key_pressed(KeyCode::Right) {
                if on_preset {
                    dc::cycle_preset(cfg, 1);
                } else {
                    self.context = (self.context + 1) % CONTEXTS.len();
                }
            }
            if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
                self.activate(cfg, rows[self.row].0);
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                if let Some(i) = (0..n).find(|&i| ui.hover(list_x, y0 + i as f32 * row_h, list_w, row_h * 0.9)) {
                    self.row = i;
                    self.activate(cfg, rows[i].0);
                }
            }
        }

        // ---- draw: the list
        let hint = match (&self.typing, self.error) {
            (Some(_), Some(e)) => e,
            (Some(_), None) if rows[self.row].0 == Row::SavePreset => "Name the preset (an existing name of yours is replaced)   Enter OK   Esc cancel",
            (Some(_), None) => "Type the text   Enter OK   Esc cancel",
            _ => "Up/Down row   Enter edit   Left/Right situation (preset on the Preset row)   Esc back",
        };
        ui.text_ex(hint, w - pad, top - 18.0, 15.0, DIM, Align::Right, None, false);
        for (i, (r, label)) in rows.iter().enumerate() {
            let y = y0 + i as f32 * row_h;
            let sel = i == self.row;
            if sel {
                ui.rect(list_x, y, list_w, row_h * 0.9, alpha(ui.accent, 0.16));
                ui.rect(list_x, y, 3.0, row_h * 0.9, ui.accent);
            } else {
                ui.rect(list_x, y, list_w, row_h * 0.9, SURFACE);
            }
            let cy = y + row_h * 0.45;
            ui.text_ex(label, list_x + pad * 0.5, cy, text, if sel { TEXT } else { DIM }, Align::Left, Some(list_w * 0.3), false);
            let (v, c) = match (&self.typing, r) {
                (Some(t), _) if sel => (format!("{t}_"), ui.accent),
                (_, Row::Switch(k)) => (self.value(cfg, *r), if dc::switch(cfg, SWITCHES[*k].0) { ui.accent } else { DIM }),
                _ => (self.value(cfg, *r), TEXT),
            };
            ui.text_ex(&v, list_x + list_w * 0.33, cy, text, c, Align::Left, Some(list_w * 0.64), false);
        }
        let help = format!("Tokens: {}", TOKENS.iter().map(|t| format!("{{{}}} {}", t.0, t.1)).collect::<Vec<_>>().join("   "));
        crate::stats_screen::wrapped(ui, &help, list_x, y0 + rows.len() as f32 * row_h + pad * 0.4, list_w, small * 0.9, DIM, 6);

        // the preview card, drawn like Discord's activity card
        let card_h = h * 0.3;
        let img = card_h * 0.5;
        ui.rect(card_x, y0, card_w, card_h, hex(0x232428));
        ui.text_ex("PLAYING A GAME", card_x + pad * 0.7, y0 + pad * 0.8, small, hex(0xb5bac1), Align::Left, None, false);
        ui.image(&ui.logo, card_x + pad * 0.7, y0 + pad * 1.6, img, img, WHITE);
        let tx = card_x + pad * 1.4 + img;
        let tw = card_w - img - pad * 2.2;
        ui.text_ex("comp", tx, y0 + pad * 1.6 + text * 0.6, text * 1.1, hex(0xf2f3f5), Align::Left, None, false);
        let ctx = self.context();
        let built = dc::build(cfg, &dc::preview_info(ctx, selected, rate));
        let timer = match (built.timer, ctx) {
            (false, _) => "",
            (true, "gameplay") => "02:41 left",
            _ => "12:34 elapsed",
        };
        for (n, l) in [built.details.as_str(), built.state.as_str(), timer].iter().enumerate() {
            ui.text_ex(l, tx, y0 + pad * 1.6 + (n + 1) as f32 * img * 0.24 + text * 0.45, text * 0.95, hex(0xdbdee1), Align::Left, Some(tw), false);
        }
        let hover = format!("Hover: {}", if built.large_text.is_empty() { "comp" } else { &built.large_text });
        ui.text_ex(&hover, card_x + pad * 0.7, y0 + pad * 2.0 + img + small * 0.6, small, hex(0x949ba4), Align::Left, Some(card_w - pad * 1.4), false);
        let mut note = "The preview uses the chart selected in song select (or an example). While you are on this screen Discord shows the situation picked above, so you can see your changes there right away.".to_string();
        note.push_str(if dc::enabled(cfg) { " Turn it all off with EnableDiscord=0 in Preferences.ini." } else { " It is off now: EnableDiscord=0 in Preferences.ini." });
        crate::stats_screen::wrapped(ui, &note, card_x, y0 + card_h + pad * 0.6, card_w, small, DIM, 8);
        Out::Stay
    }
}
