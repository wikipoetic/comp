//! Config Key/Joy Mappings (ScreenMapControllers): every game button of the
//! current game with three Keymaps.ini slots for each player. Enter (or a
//! click) waits for a key, Delete clears the slot, Space marks slots for
//! Assign List. Changes go to the port's own settings (overrides.rs
//! [Keymaps]); comp's Keymaps.ini is never written.

use crate::config::keymaps::{device_to_keycode, keycode_to_device};
use crate::config::GameConfig;
use crate::look::Kind;
use crate::ui::{alpha, hex, Align, Ui, TEXT};
use macroquad::prelude::*;

/// InputMapper's NUM_SHOWN_GAME_TO_DEVICE_SLOTS
const SLOTS: usize = 3;
/// slots of both players in a row
const COLS: usize = 2 * SLOTS;
/// where those are, from the screen's centre (metrics.ini)
const COL_X: [f32; COLS] = [-607.5, -438.75, -270.0, 270.0, 438.75, 607.5];
const HEADS: [&str; SLOTS] = ["Primary", "Secondary", "Default"];
const GREY: u32 = 0x808080;

/// The buttons every game has, listed above its own.
const SYSTEM: [(&str, &str); 8] = [
    ("Start", "Start"),
    ("Select", "Select"),
    ("Back", "Back"),
    ("Coin", "Insert Coin"),
    ("Operator", "Operator"),
    ("EffectUp", "EffectUp"),
    ("EffectDown", "EffectDown"),
    ("RestartGameplay", "RestartGameplay"),
];
const MENU: [&str; 4] = ["MenuLeft", "MenuDown", "MenuUp", "MenuRight"];

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Clear,
    Reload,
    Save,
    Assign,
    Exit,
}

const ACTIONS: [(&str, Action); 5] = [
    ("Clear To Default", Action::Clear),
    ("Reload From Disk", Action::Reload),
    ("Save To Disk", Action::Save),
    ("Assign List", Action::Assign),
    ("Exit", Action::Exit),
];

#[derive(Debug, Clone, PartialEq)]
struct Row {
    /// Keymaps.ini key without the player: `Left`
    button: String,
    label: String,
    /// the menu button it doubles as
    menu: Option<&'static str>,
}

impl Row {
    /// Keymaps.ini key of a column: `1_Left`
    fn key(&self, col: usize) -> String {
        format!("{}_{}", col / SLOTS + 1, self.button)
    }
}

pub enum Out {
    Stay,
    Back,
    Toast(String, bool),
}

#[derive(Default)]
pub struct KeybindView {
    /// button row, or past them an action
    cursor: usize,
    col: usize,
    /// waiting for a key for the selected slot (since when)
    waiting: Option<f64>,
    /// slots marked for Assign List: (row, column)
    marked: Vec<(usize, usize)>,
    /// those of them still to be asked for
    queue: Vec<(usize, usize)>,
}

/// The system buttons, the game's lanes, then the menu buttons.
fn rows(game: &str) -> Vec<Row> {
    let mut out: Vec<Row> = SYSTEM.iter().map(|(b, l)| Row { button: b.to_string(), label: l.to_string(), menu: None }).collect();
    for st in crate::style::STYLES.iter().filter(|s| s.game == game) {
        for &(_, b) in st.inputs {
            if !out.iter().any(|r| r.button == b) {
                out.push(Row { button: b.to_string(), label: b.to_string(), menu: MENU.into_iter().find(|m| m.strip_prefix("Menu") == Some(b)) });
            }
        }
    }
    out.extend(MENU.iter().map(|b| Row { button: b.to_string(), label: b.to_string(), menu: None }));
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

/// How a slot reads on screen: `Key_a` as `Key A`, `Key_left ctrl` as
/// `left ctrl`.
fn shown(dev: &str) -> String {
    let Some(k) = dev.strip_prefix("Key_") else { return dev.to_string() };
    let k = match k {
        "period" => ".",
        "comma" => ",",
        _ => k.strip_prefix("KP ").unwrap_or(k),
    };
    let name = if k.chars().count() == 1 { format!("Key {}", k.to_uppercase()) } else { k.to_string() };
    if device_to_keycode(dev).is_some() { name } else { format!("{name} (?)") }
}

/// The slots left after the first two of each player are cleared.
fn defaults_only(v: &str) -> String {
    let mut s = slots_of(v);
    s[..SLOTS - 1].iter_mut().for_each(String::clear);
    join(&s)
}

impl KeybindView {
    pub fn new() -> Self {
        Self::default()
    }

    fn act(&mut self, cfg: &mut GameConfig, game: &str, rows: &[Row], a: Action) -> Out {
        match a {
            Action::Clear => {
                let ini = cfg.keymap_ini();
                for key in rows.iter().flat_map(|r| [r.key(0), r.key(SLOTS)]) {
                    let old = ini.get(game, &key).unwrap_or("");
                    let new = defaults_only(old);
                    if new != join(&slots_of(old)) {
                        cfg.set_keymap(game, &key, &new);
                    }
                }
                Out::Toast("Only the Default keys are left".into(), false)
            }
            Action::Reload => {
                cfg.reset_keymaps();
                Out::Toast("Keys read from comp's Keymaps.ini again".into(), false)
            }
            Action::Save => Out::Toast("Saved. Every change is saved right away.".into(), false),
            Action::Assign => {
                if self.marked.is_empty() {
                    return Out::Toast("Mark slots with Space first".into(), true);
                }
                self.queue = std::mem::take(&mut self.marked);
                self.queue.reverse();
                self.ask_next();
                Out::Stay
            }
            Action::Exit => Out::Back,
        }
    }

    /// Wait for the next slot of Assign List.
    fn ask_next(&mut self) {
        self.waiting = self.queue.pop().map(|(row, col)| {
            (self.cursor, self.col) = (row, col);
            get_time()
        });
    }

    pub fn frame(&mut self, ui: &Ui, cfg: &mut GameConfig) -> Out {
        let game = cfg.prefs.current_game.clone();
        let rows = rows(&game);
        let total = rows.len() + ACTIONS.len();
        self.cursor = self.cursor.min(total - 1);
        let mut out = Out::Stay;

        // 'Til Death's rows are 24 theme units apart, the others' 20
        let td = ui.look.kind == Kind::TilDeath;
        let (step, size) = if td { (54.0, 40.0) } else { (45.0, 33.0) };
        let cx = ui.w() / 2.0;
        // the list moves up to keep the cursor's row above the bottom edge
        let last = 1080.0 - 0.6 * step;
        let y_at = |cursor: usize, i: usize| 144.0 + (i + 2) as f32 * step - (144.0 + (cursor + 2) as f32 * step - last).max(0.0);

        if let Some(since) = self.waiting {
            // any key binds it; Escape gives up (a short grace so the Enter
            // that started waiting doesn't bind itself)
            if get_time() - since > 0.15 {
                if is_key_pressed(KeyCode::Escape) {
                    self.waiting = None;
                    self.queue.clear();
                } else if let Some(k) = get_keys_pressed().into_iter().next() {
                    match keycode_to_device(k) {
                        Some(dev) => self.bind(cfg, &game, &rows, &dev),
                        None => out = Out::Toast(format!("{k:?} can't be bound"), true),
                    }
                    self.ask_next();
                }
            }
        } else {
            let on_action = self.cursor >= rows.len();
            let by = |a: KeyCode, b: KeyCode| is_key_pressed(b) as i32 - is_key_pressed(a) as i32;
            let down = by(KeyCode::Up, KeyCode::Down) - mouse_wheel().1.signum() as i32 * (mouse_wheel().1 != 0.0) as i32;
            if is_key_pressed(KeyCode::Escape) {
                return Out::Back;
            }
            self.cursor = (self.cursor as i32 + down).rem_euclid(total as i32) as usize;
            self.col = (self.col as i32 + by(KeyCode::Left, KeyCode::Right)).rem_euclid(COLS as i32) as usize;
            if down == 0 && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)) {
                if on_action {
                    return self.act(cfg, &game, &rows, ACTIONS[self.cursor - rows.len()].1);
                }
                self.waiting = Some(get_time());
            }
            if !on_action && down == 0 {
                if is_key_pressed(KeyCode::Space) {
                    let at = (self.cursor, self.col);
                    match self.marked.iter().position(|m| *m == at) {
                        Some(i) => {
                            self.marked.remove(i);
                        }
                        None => self.marked.push(at),
                    }
                }
                if is_key_pressed(KeyCode::Delete) || is_key_pressed(KeyCode::Backspace) {
                    let key = rows[self.cursor].key(self.col);
                    let mut s = slots_of(cfg.keymap_ini().get(&game, &key).unwrap_or(""));
                    s[self.col % SLOTS].clear();
                    cfg.set_keymap(&game, &key, &join(&s));
                }
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                let cursor = self.cursor;
                for i in 0..total {
                    let y = y_at(cursor, i) - step / 2.0;
                    if let Some((_, a)) = i.checked_sub(rows.len()).map(|a| ACTIONS[a]) {
                        if ui.hover(cx - 180.0, y, 360.0, step) {
                            self.cursor = i;
                            return self.act(cfg, &game, &rows, a);
                        }
                    } else if let Some(c) = COL_X.iter().position(|x| ui.hover(cx + x - 82.0, y, 164.0, step)) {
                        (self.cursor, self.col) = (i, c);
                        self.waiting = Some(get_time());
                    }
                }
            }
        }
        while get_char_pressed().is_some() {}

        // draw
        let glow = {
            // diffuseshift between white and grey, once a second
            let t = 0.5 + 0.5 * (get_time() as f32 * std::f32::consts::TAU).cos();
            let v = 0.5 + 0.5 * t;
            Color::new(v, v, v, 1.0)
        };
        let ini = cfg.keymap_ini();
        let y = |i: usize| y_at(self.cursor, i);
        let name_up = if td { 14.0 } else { 11.0 };
        let cut = Some(162.0);
        // rows that moved up go under the headings
        let visible = |y: f32| y > if td { 110.0 } else { 100.0 };
        let hy = y(0) - step;
        if visible(hy) {
            ui.text_ex("Key Name", cx, hy - name_up, size * 0.93, TEXT, Align::Center, None, false);
            for (c, x) in COL_X.iter().enumerate() {
                ui.text_ex(HEADS[c % SLOTS], cx + x, hy, size, if c == self.col { TEXT } else { hex(GREY) }, Align::Center, cut, false);
            }
            let side = if self.col < SLOTS { -578.0 } else { 578.0 };
            ui.text_ex(&format!("P{} slots", self.col / SLOTS + 1), cx + side, hy - 0.98 * step, size, TEXT, Align::Center, None, false);
        }
        for (i, r) in rows.iter().enumerate() {
            let y = y(i);
            if !visible(y) || y > 1080.0 + step {
                continue;
            }
            ui.text_ex(&r.label, cx, y - name_up, size * 0.93, TEXT, Align::Center, Some(330.0), false);
            if let Some(m) = r.menu {
                ui.text_ex(m, cx, y + name_up, size * 0.65, TEXT, Align::Center, None, false);
            }
            let both = [slots_of(ini.get(&game, &r.key(0)).unwrap_or("")), slots_of(ini.get(&game, &r.key(SLOTS)).unwrap_or(""))];
            for (c, x) in COL_X.iter().enumerate() {
                let dev = &both[c / SLOTS][c % SLOTS];
                let text = if dev.is_empty() { "-----------".to_string() } else { shown(dev) };
                let at = (i, c) == (self.cursor, self.col);
                let (size, color) = match (at, self.waiting) {
                    (true, Some(_)) => (size * (1.05 + 0.25 * (get_time() as f32 * 2.0 * std::f32::consts::TAU).sin()), hex(0xff8080)),
                    (true, None) => (size, glow),
                    _ => (size, hex(GREY)),
                };
                if self.marked.contains(&(i, c)) || self.queue.contains(&(i, c)) {
                    ui.rect(cx + x - 81.0, y - step / 2.0, 162.0, step, alpha(hex(0xff0000), 0.35));
                }
                ui.text_ex(&text, cx + x, y, size, color, Align::Center, cut, false);
            }
        }
        for (k, (name, _)) in ACTIONS.iter().enumerate() {
            let i = rows.len() + k;
            let size = if td { size } else { 24.5 };
            ui.text_ex(name, cx, y(i), size, if i == self.cursor { glow } else { hex(GREY) }, Align::Center, None, false);
        }
        for (i, t) in ["Keyboard (Key)", "Mouse (Mouse)"].iter().enumerate() {
            let y = if td { 29.0 + 48.0 * i as f32 } else { 19.0 + 53.0 * i as f32 };
            ui.text_ex(t, cx, y, size, TEXT, Align::Center, None, false);
        }
        out
    }

    /// InputMapper::SetInputMap: the key leaves every other button of the
    /// game first, then takes the slot.
    fn bind(&self, cfg: &mut GameConfig, game: &str, rows: &[Row], dev: &str) {
        let ini = cfg.keymap_ini();
        let target = rows[self.cursor].key(self.col);
        for key in rows.iter().flat_map(|r| [r.key(0), r.key(SLOTS)]) {
            let mut s = slots_of(ini.get(game, &key).unwrap_or(""));
            let before = join(&s);
            s.iter_mut().filter(|v| v.eq_ignore_ascii_case(dev)).for_each(String::clear);
            if key == target {
                s[self.col % SLOTS] = dev.to_string();
            }
            let after = join(&s);
            if after != before {
                cfg.set_keymap(game, &key, &after);
            }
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
        let names: Vec<&str> = r[8..].iter().map(|r| r.button.as_str()).collect();
        assert_eq!(names[..4], ["Left", "Down", "Up", "Right"]);
        assert_eq!((r[8].menu, r[8].key(0), r[8].key(3)), (Some("MenuLeft"), "1_Left".to_string(), "2_Left".to_string()));
        assert!(r.iter().any(|r| r.button == "Back"));
        assert!(names.ends_with(&MENU));
    }

    #[test]
    fn slots_as_shown() {
        assert_eq!((shown("Key_a"), shown("Key_period"), shown("Key_KP 4")), ("Key A".into(), "Key .".into(), "Key 4".into()));
        assert_eq!(shown("Key_enter"), "enter");
        assert_eq!(defaults_only("Key_a:Key_b:Key_c"), "::Key_c");
        assert_eq!(defaults_only(":Key_b"), "");
    }
}
