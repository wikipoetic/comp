//! Save/Keymaps.ini. Values look like `Key_x`, `::Key_escape` or
//! `Key_period::Key_comma`: slots separated by `:`, each a device button
//! named the way RageInputDevice.cpp names them.

use super::ini::Ini;
use macroquad::input::KeyCode;
use std::path::Path;

/// Game buttons the dance game uses, in Etterna's names.
pub const DANCE_LANES: [&str; 4] = ["Left", "Down", "Up", "Right"];

#[derive(Debug, Clone, Default)]
pub struct Keymap {
    /// One entry per lane: every key bound to it.
    pub lanes: Vec<Vec<KeyCode>>,
    pub back: Vec<KeyCode>,
    pub start: Vec<KeyCode>,
    pub restart: Vec<KeyCode>,
    pub menu_up: Vec<KeyCode>,
    pub menu_down: Vec<KeyCode>,
    pub menu_left: Vec<KeyCode>,
    pub menu_right: Vec<KeyCode>,
    pub effect_up: Vec<KeyCode>,
    pub effect_down: Vec<KeyCode>,
    /// Device names we could not map (joystick buttons, unknown keys).
    pub unmapped: Vec<String>,
}

impl Keymap {
    pub fn load(path: &Path, game: &str) -> anyhow::Result<Self> {
        let ini = Ini::load(path)?;
        Ok(Self::from_ini(&ini, game))
    }

    pub fn from_ini(ini: &Ini, game: &str) -> Self {
        let mut km = Keymap::default();
        let mut read = |button: &str| -> Vec<KeyCode> {
            let mut out = Vec::new();
            if let Some(v) = ini.get(game, &format!("1_{button}")) {
                for slot in v.split(':') {
                    let slot = slot.trim();
                    if slot.is_empty() {
                        continue;
                    }
                    match device_to_keycode(slot) {
                        Some(k) => out.push(k),
                        None => km.unmapped.push(slot.to_string()),
                    }
                }
            }
            out
        };
        let lanes: Vec<_> = DANCE_LANES.iter().map(|b| read(b)).collect();
        let back = read("Back");
        let start = read("Start");
        let restart = read("RestartGameplay");
        let menu_up = read("MenuUp");
        let menu_down = read("MenuDown");
        let menu_left = read("MenuLeft");
        let menu_right = read("MenuRight");
        let effect_up = read("EffectUp");
        let effect_down = read("EffectDown");
        km.lanes = lanes;
        km.back = back;
        km.start = start;
        km.restart = restart;
        km.menu_up = menu_up;
        km.menu_down = menu_down;
        km.menu_left = menu_left;
        km.menu_right = menu_right;
        km.effect_up = effect_up;
        km.effect_down = effect_down;
        if km.back.is_empty() {
            km.back.push(KeyCode::Escape);
        }
        if km.lanes.iter().all(|l| l.is_empty()) {
            km.lanes = vec![
                vec![KeyCode::D],
                vec![KeyCode::F],
                vec![KeyCode::J],
                vec![KeyCode::K],
            ];
        }
        km
    }
}

/// `Key_x` → KeyCode, following RageInputDevice.cpp's names. Printable keys
/// are named by their character.
pub fn device_to_keycode(dev: &str) -> Option<KeyCode> {
    use KeyCode::*;
    let name = dev.strip_prefix("Key_")?;
    let k = match name {
        "period" => Period,
        "comma" => Comma,
        "colon" | ";" => Semicolon,
        "space" => Space,
        "delete" => Delete,
        "backslash" | "\\" => Backslash,
        "backspace" => Backspace,
        "tab" => Tab,
        "enter" => Enter,
        "pause" => Pause,
        "escape" => Escape,
        "left ctrl" => LeftControl,
        "right ctrl" => RightControl,
        "left shift" => LeftShift,
        "right shift" => RightShift,
        "left alt" => LeftAlt,
        "right alt" => RightAlt,
        "left meta" | "left super" => LeftSuper,
        "right meta" | "right super" => RightSuper,
        "menu" => Menu,
        "num lock" => NumLock,
        "scroll lock" => ScrollLock,
        "caps lock" => CapsLock,
        "prtsc" => PrintScreen,
        "up" => Up,
        "down" => Down,
        "left" => Left,
        "right" => Right,
        "insert" => Insert,
        "home" => Home,
        "end" => End,
        "pgup" => PageUp,
        "pgdn" => PageDown,
        "KP 0" => Kp0,
        "KP 1" => Kp1,
        "KP 2" => Kp2,
        "KP 3" => Kp3,
        "KP 4" => Kp4,
        "KP 5" => Kp5,
        "KP 6" => Kp6,
        "KP 7" => Kp7,
        "KP 8" => Kp8,
        "KP 9" => Kp9,
        "KP /" => KpDivide,
        "KP *" => KpMultiply,
        "KP -" => KpSubtract,
        "KP +" => KpAdd,
        "KP ." => KpDecimal,
        "KP =" => KpEqual,
        "KP enter" => KpEnter,
        "/" => Slash,
        "`" => GraveAccent,
        "-" => Minus,
        "=" => Equal,
        "[" => LeftBracket,
        "]" => RightBracket,
        "'" => Apostrophe,
        "." => Period,
        "," => Comma,
        _ => {
            if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
                return fkey(n);
            }
            let mut chars = name.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            return char_key(c);
        }
    };
    Some(k)
}

fn fkey(n: u8) -> Option<KeyCode> {
    use KeyCode::*;
    Some(match n {
        1 => F1,
        2 => F2,
        3 => F3,
        4 => F4,
        5 => F5,
        6 => F6,
        7 => F7,
        8 => F8,
        9 => F9,
        10 => F10,
        11 => F11,
        12 => F12,
        13 => F13,
        14 => F14,
        15 => F15,
        16 => F16,
        _ => return None,
    })
}

fn char_key(c: char) -> Option<KeyCode> {
    use KeyCode::*;
    Some(match c.to_ascii_lowercase() {
        'a' => A,
        'b' => B,
        'c' => C,
        'd' => D,
        'e' => E,
        'f' => F,
        'g' => G,
        'h' => H,
        'i' => I,
        'j' => J,
        'k' => K,
        'l' => L,
        'm' => M,
        'n' => N,
        'o' => O,
        'p' => P,
        'q' => Q,
        'r' => R,
        's' => S,
        't' => T,
        'u' => U,
        'v' => V,
        'w' => W,
        'x' => X,
        'y' => Y,
        'z' => Z,
        '0' => Key0,
        '1' => Key1,
        '2' => Key2,
        '3' => Key3,
        '4' => Key4,
        '5' => Key5,
        '6' => Key6,
        '7' => Key7,
        '8' => Key8,
        '9' => Key9,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_user_layout() {
        let ini = Ini::parse(
            "[dance]\n1_Left=Key_z\n1_Down=Key_x\n1_Up=Key_period::Key_comma\n1_Right=Key_/\n1_Back=::Key_escape\n1_RestartGameplay=::Key_`\n",
        );
        let km = Keymap::from_ini(&ini, "dance");
        assert_eq!(km.lanes[0], vec![KeyCode::Z]);
        assert_eq!(km.lanes[2], vec![KeyCode::Period, KeyCode::Comma]);
        assert_eq!(km.lanes[3], vec![KeyCode::Slash]);
        assert_eq!(km.back, vec![KeyCode::Escape]);
        assert_eq!(km.restart, vec![KeyCode::GraveAccent]);
    }
}
