//! Customize Keybinds (ScreenMapControllers): every game button of the
//! current game with its three shown Keymaps.ini slots. Enter (or a click)
//! waits for a key, Delete clears the slot. Changes go to the port's own
//! settings (overrides.rs [Keymaps]); comp's Keymaps.ini is never written.

use crate::config::keymaps::{device_to_keycode, keycode_to_device};
use crate::config::GameConfig;
use crate::ui::{alpha, Align, Ui, DIM, FAINT, LINE, SURFACE, SURFACE2, TEXT};
use macroquad::prelude::*;

/// InputMapper's NUM_SHOWN_GAME_TO_DEVICE_SLOTS
const SLOTS: usize = 3;
const ROW_H: f32 = 44.0;

/// The system buttons every game has (GameButton START..RESTART), then the
/// menu buttons.
const SYSTEM: [(&str, &str); 9] = [
    ("Start", "Start"),
    ("Back", "Back"),
    ("EffectUp", "Effect Up"),
    ("EffectDown", "Effect Down"),
    ("RestartGameplay", "Restart Gameplay"),
    ("MenuLeft", "Menu Left"),
    ("MenuRight", "Menu Right"),
    ("MenuUp", "Menu Up"),
    ("MenuDown", "Menu Down"),
];

#[derive(Debug, Clone, PartialEq)]
struct Row {
    /// Keymaps.ini key: `1_Left`
    key: String,
    label: String,
}

pub enum Out {
    Stay,
    Back,
    Toast(String, bool),
}

#[derive(Default)]
pub struct KeybindView {
    cursor: usize,
    slot: usize,
    /// waiting for a key for the selected slot (since when)
    waiting: Option<f64>,
    scroll: f32,
}

/// The game's buttons: its styles' lanes (player 1, then player 2 for the
/// doubles), then the system and menu buttons.
fn rows(game: &str) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for pad in [1u8, 2] {
        for st in crate::style::STYLES.iter().filter(|s| s.game == game) {
            for &(p, b) in st.inputs {
                let key = format!("{p}_{b}");
                if p == pad && !out.iter().any(|r| r.key == key) {
                    out.push(Row { key, label: if p == 1 { b.to_string() } else { format!("P2 {b}") } });
                }
            }
        }
    }
    for (b, label) in SYSTEM {
        out.push(Row { key: format!("1_{b}"), label: label.to_string() });
    }
    out
}

fn slots_of(v: &str) -> Vec<String> {
    let mut s: Vec<String> = v.split(':').map(|x| x.trim().to_string()).collect();
    if s.len() < SLOTS {
        s.resize(SLOTS, String::new());
    }
    s
}

fn join(slots: &[String]) -> String {
    let mut v = slots.to_vec();
    while v.last().is_some_and(String::is_empty) {
        v.pop();
    }
    v.join(":")
}

/// How a slot reads on screen: `Key_left ctrl` → `left ctrl`.
fn shown(dev: &str) -> String {
    match dev.strip_prefix("Key_") {
        Some(k) if device_to_keycode(dev).is_some() => k.to_string(),
        Some(k) => format!("{k} (?)"),
        None => dev.to_string(),
    }
}

impl KeybindView {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn frame(&mut self, ui: &Ui, cfg: &mut GameConfig, top: f32) -> Out {
        let game = cfg.prefs.current_game.clone();
        let rows = rows(&game);
        let ini = cfg.keymap_ini();
        let value = |key: &str| ini.get(&game, key).unwrap_or("").to_string();
        let mut out = Out::Stay;
        self.cursor = self.cursor.min(rows.len().saturating_sub(1));

        // layout
        let (x, w) = (ui.w() / 2.0 - 520.0, 1040.0);
        let list_top = top + 120.0;
        let list_h = 1080.0 - list_top - 70.0;
        let label_w = 280.0;
        let slot_w = (w - label_w) / SLOTS as f32;

        if let Some(since) = self.waiting {
            // any key binds it; Escape gives up (a short grace so the Enter
            // that started waiting doesn't bind itself)
            if get_time() - since > 0.15 {
                if is_key_pressed(KeyCode::Escape) {
                    self.waiting = None;
                } else if let Some(k) = get_keys_pressed().into_iter().next() {
                    self.waiting = None;
                    match keycode_to_device(k) {
                        Some(dev) => {
                            self.bind(cfg, &game, &rows, &dev);
                            out = Out::Toast(format!("{} slot {}: {}", rows[self.cursor].label, self.slot + 1, shown(&dev)), false);
                        }
                        None => out = Out::Toast(format!("{k:?} can't be bound"), true),
                    }
                }
            }
            while get_char_pressed().is_some() {}
        } else {
            if is_key_pressed(KeyCode::Escape) {
                return Out::Back;
            }
            if is_key_pressed(KeyCode::Up) {
                self.cursor = self.cursor.saturating_sub(1);
            }
            if is_key_pressed(KeyCode::Down) {
                self.cursor = (self.cursor + 1).min(rows.len() - 1);
            }
            if is_key_pressed(KeyCode::Left) {
                self.slot = self.slot.saturating_sub(1);
            }
            if is_key_pressed(KeyCode::Right) {
                self.slot = (self.slot + 1).min(SLOTS - 1);
            }
            if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
                self.waiting = Some(get_time());
            }
            if is_key_pressed(KeyCode::Delete) || is_key_pressed(KeyCode::Backspace) {
                let key = &rows[self.cursor].key;
                let mut s = slots_of(&value(key));
                s[self.slot].clear();
                cfg.set_keymap(&game, key, &join(&s));
            }
            if is_key_pressed(KeyCode::F5) {
                cfg.reset_keymaps();
                out = Out::Toast("Keybinds reset to comp's Keymaps.ini".into(), false);
            }
            while get_char_pressed().is_some() {}
            // wheel scrolls, a click picks a slot and waits for its key
            let wy = mouse_wheel().1;
            if wy != 0.0 && ui.hover(x, list_top, w, list_h) {
                self.scroll = (self.scroll - wy.signum() * ROW_H * 2.0).max(0.0);
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                for (i, _) in rows.iter().enumerate() {
                    let y = list_top + i as f32 * ROW_H - self.scroll;
                    for s in 0..SLOTS {
                        let sx = x + label_w + s as f32 * slot_w;
                        if y >= list_top && y + ROW_H <= list_top + list_h && ui.hover(sx + 4.0, y + 4.0, slot_w - 8.0, ROW_H - 8.0) {
                            self.cursor = i;
                            self.slot = s;
                            self.waiting = Some(get_time());
                        }
                    }
                }
            }
        }

        // keep the cursor row on screen
        let cy = self.cursor as f32 * ROW_H;
        if cy < self.scroll {
            self.scroll = cy;
        }
        if cy + ROW_H > self.scroll + list_h {
            self.scroll = cy + ROW_H - list_h;
        }
        self.scroll = self.scroll.min((rows.len() as f32 * ROW_H - list_h).max(0.0));

        // draw
        ui.rect(x - 24.0, top + 24.0, w + 48.0, 1080.0 - top - 48.0, alpha(SURFACE, 0.97));
        ui.large("Customize Keybinds", x, top + 66.0, 30.0, ui.accent, Align::Left, None);
        ui.text_ex(&format!("game: {game}"), x + w, top + 66.0, 15.0, DIM, Align::Right, None, false);
        for (s, name) in ["Slot 1", "Slot 2", "Slot 3"].iter().enumerate() {
            ui.text_ex(name, x + label_w + (s as f32 + 0.5) * slot_w, list_top - 16.0, 14.0, DIM, Align::Center, None, false);
        }
        for (i, r) in rows.iter().enumerate() {
            let y = list_top + i as f32 * ROW_H - self.scroll;
            if y < list_top - 1.0 || y + ROW_H > list_top + list_h + 1.0 {
                continue;
            }
            let on = i == self.cursor;
            if on {
                ui.rect(x, y, w, ROW_H, alpha(SURFACE2, 0.9));
                ui.rect(x, y, 3.0, ROW_H, ui.accent);
            }
            ui.rect(x, y + ROW_H - 1.0, w, 1.0, LINE);
            ui.text_ex(&r.label, x + 16.0, y + ROW_H / 2.0, 17.0, if on { TEXT } else { DIM }, Align::Left, Some(label_w - 24.0), false);
            let slots = slots_of(&value(&r.key));
            for s in 0..SLOTS {
                let sx = x + label_w + s as f32 * slot_w;
                let sel = on && s == self.slot;
                let (bx, by, bw, bh) = (sx + 6.0, y + 6.0, slot_w - 12.0, ROW_H - 12.0);
                ui.rect(bx, by, bw, bh, if sel { alpha(ui.accent, 0.18) } else { alpha(SURFACE2, 0.7) });
                ui.rect_lines(bx, by, bw, bh, 1.0, if sel { ui.accent } else { LINE });
                let (txt, c) = if sel && self.waiting.is_some() {
                    ("press a key…".to_string(), ui.accent)
                } else if slots[s].is_empty() {
                    ("-".to_string(), FAINT)
                } else {
                    (shown(&slots[s]), TEXT)
                };
                ui.text_ex(&txt, bx + bw / 2.0, y + ROW_H / 2.0, 15.0, c, Align::Center, Some(bw - 12.0), false);
            }
        }
        ui.text_ex(
            "Up/Down/Left/Right pick a slot  ·  Enter or click: bind a key (Esc cancels)  ·  Delete clears  ·  F5 resets to comp's  ·  Esc back",
            ui.w() / 2.0,
            1080.0 - 46.0,
            13.0,
            DIM,
            Align::Center,
            Some(w),
            false,
        );
        out
    }

    /// InputMapper::SetInputMap: the key leaves every other button of the
    /// game first, then takes the slot.
    fn bind(&self, cfg: &mut GameConfig, game: &str, rows: &[Row], dev: &str) {
        let ini = cfg.keymap_ini();
        let target = &rows[self.cursor].key;
        let mut changes: Vec<(String, String)> = Vec::new();
        for r in rows {
            let mut s = slots_of(ini.get(game, &r.key).unwrap_or(""));
            let before = join(&s);
            for v in s.iter_mut() {
                if v.eq_ignore_ascii_case(dev) {
                    v.clear();
                }
            }
            if &r.key == target {
                s[self.slot] = dev.to_string();
            }
            let after = join(&s);
            if after != before {
                changes.push((r.key.clone(), after));
            }
        }
        for (k, v) in changes {
            cfg.set_keymap(game, &k, &v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_round_trip() {
        let s = slots_of("::Key_escape");
        assert_eq!(s, vec!["", "", "Key_escape"]);
        assert_eq!(join(&s), "::Key_escape");
        assert_eq!(join(&slots_of("Key_z")), "Key_z");
        assert_eq!(join(&["".into(), "".into(), "".into()]), "");
    }

    #[test]
    fn dance_rows() {
        let r = rows("dance");
        assert_eq!(r[0].key, "1_Left");
        assert!(r.iter().any(|r| r.key == "2_Right"));
        assert!(r.iter().any(|r| r.key == "1_Back"));
    }
}
