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
    /// The whole file, for other games' sections.
    ini: Ini,
}

impl Keymap {
    pub fn load(path: &Path, game: &str) -> anyhow::Result<Self> {
        let ini = Ini::load(path)?;
        Ok(Self::from_ini(&ini, game))
    }

    pub fn from_ini(ini: &Ini, game: &str) -> Self {
        let mut km = Keymap { ini: ini.clone(), ..Keymap::default() };
        let mut read = |button: &str| -> Vec<KeyCode> { read_button(ini, game, 1, button, &mut km.unmapped) };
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

    /// The keys for each column of a style: its game's Keymaps.ini section,
    /// or Etterna's AutoMappings for that game when nothing there is bound.
    pub fn lanes_for(&self, style: &crate::style::Style) -> Vec<Vec<KeyCode>> {
        let mut junk = Vec::new();
        let lanes: Vec<Vec<KeyCode>> = style.inputs.iter().map(|&(pad, b)| read_button(&self.ini, style.game, pad, b, &mut junk)).collect();
        let bound = |pad: u8| style.inputs.iter().zip(&lanes).any(|(i, l)| i.0 == pad && !l.is_empty());
        let (p1, p2) = (bound(1), bound(2));
        if style.game == "dance" && style.cols() == 4 && !p1 {
            return self.lanes.clone();
        }
        style
            .inputs
            .iter()
            .zip(lanes)
            .map(|(&(pad, b), l)| {
                let any = if pad == 1 { p1 } else { p2 };
                if any {
                    l
                } else {
                    style.auto.iter().filter(|a| a.0 == pad && a.1 == b).map(|a| a.2).collect()
                }
            })
            .collect()
    }
}

/// `<pad>_<button>` of a game section: every slot that names a key.
fn read_button(ini: &Ini, game: &str, pad: u8, button: &str, unmapped: &mut Vec<String>) -> Vec<KeyCode> {
    let mut out = Vec::new();
    if let Some(v) = ini.get(game, &format!("{pad}_{button}")) {
        for slot in v.split(':') {
            let slot = slot.trim();
            if slot.is_empty() {
                continue;
            }
            match device_to_keycode(slot) {
                Some(k) => out.push(k),
                None => unmapped.push(slot.to_string()),
            }
        }
    }
    out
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

/// KeyCode → its Keymaps.ini name (`Key_z`, `Key_left ctrl`), the way
/// RageInputDevice.cpp writes it.
pub fn keycode_to_device(k: KeyCode) -> Option<String> {
    use KeyCode::*;
    let named = match k {
        Period => ".",
        Comma => ",",
        Semicolon => ";",
        Space => "space",
        Delete => "delete",
        Backslash => "\\",
        Backspace => "backspace",
        Tab => "tab",
        Enter => "enter",
        Pause => "pause",
        Escape => "escape",
        LeftControl => "left ctrl",
        RightControl => "right ctrl",
        LeftShift => "left shift",
        RightShift => "right shift",
        LeftAlt => "left alt",
        RightAlt => "right alt",
        LeftSuper => "left meta",
        RightSuper => "right meta",
        Menu => "menu",
        NumLock => "num lock",
        ScrollLock => "scroll lock",
        CapsLock => "caps lock",
        PrintScreen => "prtsc",
        Up => "up",
        Down => "down",
        Left => "left",
        Right => "right",
        Insert => "insert",
        Home => "home",
        End => "end",
        PageUp => "pgup",
        PageDown => "pgdn",
        Kp0 => "KP 0",
        Kp1 => "KP 1",
        Kp2 => "KP 2",
        Kp3 => "KP 3",
        Kp4 => "KP 4",
        Kp5 => "KP 5",
        Kp6 => "KP 6",
        Kp7 => "KP 7",
        Kp8 => "KP 8",
        Kp9 => "KP 9",
        KpDivide => "KP /",
        KpMultiply => "KP *",
        KpSubtract => "KP -",
        KpAdd => "KP +",
        KpDecimal => "KP .",
        KpEqual => "KP =",
        KpEnter => "KP enter",
        Slash => "/",
        GraveAccent => "`",
        Minus => "-",
        Equal => "=",
        LeftBracket => "[",
        RightBracket => "]",
        Apostrophe => "'",
        _ => "",
    };
    if !named.is_empty() {
        return Some(format!("Key_{named}"));
    }
    for n in 1..=16u8 {
        if fkey(n) == Some(k) {
            return Some(format!("Key_F{n}"));
        }
    }
    for c in ('a'..='z').chain('0'..='9') {
        if char_key(c) == Some(k) {
            return Some(format!("Key_{c}"));
        }
    }
    None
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
        let double = crate::style::Style::for_steps_type("dance-double").unwrap();
        let l = km.lanes_for(double);
        assert_eq!(l[3], vec![KeyCode::Slash]);
        // nothing bound for player 2: Etterna's keypad defaults
        assert_eq!(l[4], vec![KeyCode::Kp4]);
        for k in [KeyCode::Z, KeyCode::Slash, KeyCode::Kp4, KeyCode::LeftControl, KeyCode::F11, KeyCode::Period, KeyCode::Key7] {
            assert_eq!(device_to_keycode(&keycode_to_device(k).unwrap()), Some(k), "{k:?}");
        }
                let kb7 = km.lanes_for(crate::style::Style::for_steps_type("kb7-single").unwrap());
        assert_eq!(kb7[3], vec![KeyCode::Space]);
    }
}
