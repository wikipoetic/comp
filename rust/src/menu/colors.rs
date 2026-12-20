//! Color Config (ScreenColorChange): categories, names and colours in three
//! columns; Enter moves right, then types the new colour. What can be changed
//! is palette.rs's list.

use super::*;
use crate::palette::{self, Entry, ENTRIES};

#[derive(Default)]
pub(super) struct Colors {
    cat: usize,
    /// the name picked in it; None: still choosing the category
    item: Option<usize>,
    /// the colour being typed
    typing: Option<String>,
    from: Option<Screen>,
}

impl App {
    pub(super) fn open_colors(&mut self) -> Next {
        self.colors = Colors { from: Some(self.screen), ..Default::default() };
        Some(Some(Screen::Colors))
    }

    pub(super) fn colors_screen(&mut self) -> Next {
        let kind = self.ui.look.kind;
        let used: Vec<&Entry> = ENTRIES.iter().filter(|e| e.default(kind).is_some()).collect();
        let mut cats: Vec<&str> = used.iter().map(|e| e.category).collect();
        cats.dedup();
        let in_cat = |c: usize| used.iter().filter(|e| e.category == cats[c]).copied().collect::<Vec<_>>();
        self.colors.cat = self.colors.cat.min(cats.len() - 1);
        let mut names = in_cat(self.colors.cat);
        let km = self.cfg.keymap.clone();

        if let Some(mut text) = self.colors.typing.take() {
            while let Some(c) = self.typed() {
                if c.is_ascii_hexdigit() && text.len() < 6 {
                    text.push(c.to_ascii_uppercase());
                }
            }
            if repeat(&[KeyCode::Backspace]) {
                text.pop();
            }
            let enter = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
            match palette::parse(&text) {
                Some(c) if enter => {
                    if let Some(e) = self.colors.item.and_then(|i| names.get(i)) {
                        palette::set(&mut self.cfg, e.key, Some(c));
                        self.ui.set_theme(&self.cfg);
                    }
                }
                _ if is_key_pressed(KeyCode::Escape) => {}
                _ => {
                    if enter {
                        self.toast("A colour has six digits, like FF8800", true);
                    }
                    self.colors.typing = Some(text);
                }
            }
        } else {
            let step = repeat(&self.keys(KeyCode::Down, &km.menu_down)) as i32 - repeat(&self.keys(KeyCode::Up, &km.menu_up)) as i32;
            let wrap = |at: usize, n: usize| (at as i32 + step).rem_euclid(n as i32) as usize;
            let ok = self.ok_pressed() || repeat(&self.keys(KeyCode::Right, &km.menu_right));
            let back = self.back_pressed();
            let left = repeat(&self.keys(KeyCode::Left, &km.menu_left));
            match self.colors.item {
                None => {
                    self.colors.cat = wrap(self.colors.cat, cats.len());
                    if ok {
                        self.colors.item = Some(0);
                    } else if back {
                        return Some(Some(self.colors.from.take().unwrap_or(Screen::Title)));
                    }
                }
                Some(i) => {
                    let i = wrap(i, names.len());
                    self.colors.item = if back || left { None } else { Some(i) };
                    if ok {
                        clear_input_queue();
                        self.colors.typing = Some(palette::value(names[i], kind).map_or(String::new(), |c| format!("{c:06X}")));
                    }
                    if is_key_pressed(KeyCode::Delete) {
                        palette::set(&mut self.cfg, names[i].key, None);
                        self.ui.set_theme(&self.cfg);
                    }
                }
            }
            let click = is_mouse_button_pressed(MouseButton::Left);
            if let Some(c) = (0..cats.len()).find(|i| click && self.ui.hover(60.0, 180.0 + *i as f32 * 44.0 - 22.0, 320.0, 44.0)) {
                (self.colors.cat, self.colors.item) = (c, None);
            }
            names = in_cat(self.colors.cat);
            if let Some(i) = (0..names.len()).find(|i| click && self.ui.hover(400.0, 180.0 + *i as f32 * 44.0 - 22.0, 1100.0, 44.0)) {
                if self.colors.item == Some(i) {
                    clear_input_queue();
                    self.colors.typing = Some(palette::value(names[i], kind).map_or(String::new(), |c| format!("{c:06X}")));
                }
                self.colors.item = Some(i);
            }
        }

        let ui = &self.ui;
        let w = ui.w();
        let l = |k, d| self.lang.get("ScreenColorChange", k, d);
        let mark = looks::highlight();
        let (bar, line) = match kind {
            Kind::TilDeath => (looks::frames(), mark),
            _ => (SURFACE, LINE),
        };
        let hot = if kind == Kind::TilDeath { mark } else { ui.accent };
        ui.rect(0.0, 0.0, w, 1080.0, BLACK);
        ui.rect(0.0, 0.0, w, 68.0, bar);
        ui.rect(0.0, 68.0, w, 8.0, line);
        ui.rect(0.0, 950.0, w, 8.0, line);
        ui.rect(0.0, 958.0, w, 122.0, bar);
        ui.text_ex(l("Title", "Color Config:"), 12.0, 42.0, 59.0, hot, Align::Left, None, false);
        for (t, d, x) in [("Category", "Category:", 68.0), ("Name", "Name:", 403.0), ("Color", "Color:", 1005.0)] {
            ui.text_ex(l(t, d), x, 122.0, 32.0, WHITE, Align::Left, None, false);
        }
        let grey = ui::hex(0x8a8a8a);
        let item = self.colors.item;
        for (i, c) in cats.iter().enumerate() {
            let on = i == self.colors.cat;
            ui.text_ex(c, 68.0, 180.0 + i as f32 * 44.0, 38.0, if on { hot } else if item.is_none() { WHITE } else { grey }, Align::Left, Some(325.0), false);
        }
        for (i, e) in names.iter().enumerate() {
            let y = 180.0 + i as f32 * 44.0;
            let on = item == Some(i);
            let c = if on { hot } else if item.is_some() { WHITE } else { grey };
            ui.text_ex(e.name, 403.0, y, 38.0, c, Align::Left, Some(580.0), false);
            let v = palette::value(e, kind).unwrap_or(0);
            let text = match (&self.colors.typing, on) {
                (Some(t), true) => format!("#{t}_"),
                _ => format!("#{v:06X}"),
            };
            ui.text_ex(&text, 1005.0, y, 38.0, c, Align::Left, None, false);
            let sw = match (&self.colors.typing, on) {
                (Some(t), true) => palette::parse(t).unwrap_or(v),
                _ => v,
            };
            ui.rect(1210.0, y - 17.0, 70.0, 34.0, WHITE);
            ui.rect(1212.0, y - 15.0, 66.0, 30.0, ui::hex(sw));
        }
        let hint = match (&self.colors.typing, item) {
            (Some(_), _) => "Type six digits 0-9 A-F  ·  Enter saves  ·  Esc leaves it",
            (None, Some(_)) => "Enter or click again: type a colour  ·  Delete: the theme's own  ·  Esc: categories",
            _ => "Enter: its colours  ·  Esc: back",
        };
        ui.text_ex(hint, w / 2.0, 1018.0, 30.0, grey, Align::Center, None, false);
        None
    }
}
