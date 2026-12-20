//! Song select: typing to search, Etterna's Ctrl hotkeys and the small boxes
//! that open over it (the sort menu, naming a playlist or a tag). The wheel
//! itself is in wheel.rs, what stands beside it depends on the look.

use super::*;

/// What a typed text is for.
#[derive(Clone, PartialEq)]
pub(super) enum Ask {
    Playlist,
    Tag,
}

/// A box over song select; it has the mouse and the keys while it's open.
#[derive(Clone)]
pub(super) enum Popup {
    /// the sort menu and its choice
    Sort(usize),
    /// pick a playlist for the current chart
    Playlist(usize),
    Text { title: &'static str, text: String, ask: Ask },
}

/// Radar values 'Til Death and Rebirth list: notes, jumps, hands, holds,
/// rolls, mines, lifts.
#[derive(Clone, Copy, Default)]
pub(super) struct Radar {
    pub notes: usize,
    pub jumps: usize,
    pub hands: usize,
    pub holds: usize,
    pub rolls: usize,
    pub mines: usize,
    pub lifts: usize,
}

impl Radar {
    pub fn of(notes: &[crate::chart::Note]) -> Radar {
        use crate::chart::NoteKind;
        let mut r = Radar::default();
        // notes come in row order
        for row in notes.chunk_by(|a, b| a.row == b.row) {
            let taps = row.iter().filter(|n| n.kind.is_scored_tap()).count();
            r.notes += taps;
            r.jumps += (taps >= 2) as usize;
            r.hands += (taps >= 3) as usize;
            for n in row {
                match n.kind {
                    NoteKind::Hold { roll: false, .. } => r.holds += 1,
                    NoteKind::Hold { .. } => r.rolls += 1,
                    NoteKind::Mine => r.mines += 1,
                    NoteKind::Lift => r.lifts += 1,
                    _ => {}
                }
            }
        }
        r
    }
}

impl App {
    /// Letters typed since the last frame, without control characters.
    pub(super) fn typed(&self) -> Option<char> {
        while let Some(ch) = get_char_pressed() {
            if !ch.is_control() && !ctrl() {
                return Some(ch);
            }
        }
        None
    }

    pub(super) async fn select(&mut self) -> Result<Next> {
        let tips = self.tips_open;
        let popup = self.popup.is_some() || tips;
        if !popup {
            self.search_keys();
            self.hotkeys();
        }
        match self.wheel_frame(!popup).await {
            Wheel::Played => return Ok(None),
            Wheel::Leave => return Ok(Some(Some(Screen::Title))),
            Wheel::Stay => {}
        }
        let badges = self.draw_wheel_side();
        let mut next = match self.ui.look.kind {
            Kind::Comp => {
                let banner = self.current.as_ref().and_then(|c| c.song.banner.clone().or(c.song.background.clone())).and_then(|p| self.ui.images.get(&p));
                self.draw_song_panel(banner.as_ref(), &badges);
                None
            }
            _ => self.tabs(!popup),
        };
        next = self.top_bar(Screen::Select).or(next);
        self.draw_search_line();
        self.popup_frame(popup);
        // 'Til Death's help: F12, then any key or click hides it
        if tips {
            self.tips();
            self.tips_open = get_last_key_pressed().is_none() && !is_mouse_button_pressed(MouseButton::Left);
        } else if self.ui.look.kind == Kind::TilDeath && is_key_pressed(KeyCode::F12) {
            self.tips_open = true;
        }
        Ok(next)
    }

    /// Typing: a key that isn't a game or menu button starts a search; once
    /// typing, everything types until Enter (keeps the search) or Esc.
    fn search_keys(&mut self) {
        let km = &self.cfg.keymap;
        let effect = pressed(&km.effect_up) || pressed(&km.effect_down);
        let lanes = km.lanes.iter().take(4).any(|k| pressed(k));
        let bound = lanes || [&km.menu_left, &km.menu_down, &km.menu_up, &km.menu_right, &km.start, &km.back].iter().any(|k| pressed(k));
        // the other looks switch tabs with the number keys
        let tabs = self.ui.look.kind != Kind::Comp;
        let mut changed = false;
        while let Some(ch) = self.typed() {
            if effect || !self.search_typing && (bound || ch == ' ' || tabs && (ch.is_ascii_digit() || self.tab_types())) {
                continue;
            }
            self.search_typing = true;
            self.search.fields[0].push(ch);
            changed = true;
        }
        if repeat(&[KeyCode::Backspace]) && !self.tab_types() && self.search.fields[0].pop().is_some() {
            self.search_typing = !self.search.fields[0].is_empty();
            changed = true;
        }
        if changed {
            self.cursor = 0;
            self.wheel_pos = 0.0;
            self.relist();
        }
    }

    /// Etterna's: Ctrl+F favourite, Ctrl+M permamirror, Ctrl+G goal, Ctrl+A
    /// add to a playlist, Ctrl+P
    /// playlist, Ctrl+T tag.
    fn hotkeys(&mut self) {
        if !ctrl() {
            return;
        }
        if is_key_pressed(KeyCode::P) {
            return self.open_popup(Popup::Text { title: "Name of the new playlist", text: String::new(), ask: Ask::Playlist });
        }
        if is_key_pressed(KeyCode::T) {
            return self.open_popup(Popup::Text { title: "Name of the new tag", text: String::new(), ask: Ask::Tag });
        }
        let Some(key) = self.chart_key() else { return };
        if is_key_pressed(KeyCode::F) {
            self.favorite(&key);
        }
        if is_key_pressed(KeyCode::M) {
            let on = self.col.toggle_mirrored(&key);
            self.toast(if on { "Permamirror on" } else { "Permamirror off" }, false);
        }
        if is_key_pressed(KeyCode::A) {
            if self.col.playlists().is_empty() {
                self.toast("Ctrl+P makes a playlist", true);
            } else {
                self.open_popup(Popup::Playlist(0));
            }
        }
        if is_key_pressed(KeyCode::G) {
            self.new_goal(&key);
        }
    }

    pub(super) fn favorite(&mut self, key: &str) {
        let on = self.col.toggle_favorite(key);
        self.toast(if on { "Added to favorites" } else { "Removed from favorites" }, false);
    }

    pub(super) fn new_goal(&mut self, key: &str) {
        match self.col.add_goal(key, self.rate) {
            Ok(()) => self.toast(format!("Goal set: 93% at {}", ui::rate_text(self.rate)), false),
            Err(e) => self.toast(e, true),
        }
    }

    pub(super) fn open_popup(&mut self, p: Popup) {
        clear_input_queue();
        self.popup = Some(p);
    }

    /// What is searched for, over the top of the wheel.
    fn draw_search_line(&self) {
        if self.search.is_empty() {
            return;
        }
        let ui = &self.ui;
        let b = self.wheel_box();
        let y = b.top + 12.0;
        ui.rect(b.x, y, b.w, 40.0, alpha(SURFACE2, 0.97));
        ui.rect(b.x, y, 4.0, 40.0, ui.accent);
        ui.text_ex(&format!("search  ·  {}{}", self.search.text(), if self.search_typing { "_" } else { "" }), b.x + 18.0, y + 20.0, 16.0, TEXT, Align::Left, Some(b.w - 140.0), false);
        ui.text_ex(&format!("{} songs", self.rows.len()), b.x + b.w - 14.0, y + 20.0, 13.0, DIM, Align::Right, None, false);
    }

    /// The open box: its input (not on the frame it opened) and drawing.
    fn popup_frame(&mut self, input: bool) {
        let Some(mut p) = self.popup.take() else { return };
        let names: Vec<String> = match &p {
            Popup::Sort(_) => SORTS.iter().map(|s| s.0.to_string()).collect(),
            Popup::Playlist(_) => self.col.playlists().iter().map(|l| format!("{} ({})", l.name, l.charts.len())).collect(),
            Popup::Text { .. } => Vec::new(),
        };
        let title = match &p {
            Popup::Sort(_) => "Sort by",
            Popup::Playlist(_) => "Add to playlist",
            Popup::Text { title, .. } => title,
        };
        let row = 40.0;
        let (w, h) = (560.0, 90.0 + names.len().max(1) as f32 * row);
        let (x, y) = ((self.ui.w() - w) / 2.0, (1080.0 - h) / 2.0);
        let mut done = input && self.back_pressed();
        let mut picked = None;
        if let Popup::Sort(sel) | Popup::Playlist(sel) = &mut p {
            let n = names.len().max(1);
            if input {
                let km = self.cfg.keymap.clone();
                if repeat(&self.keys(KeyCode::Up, &km.menu_up)) {
                    *sel = (*sel + n - 1) % n;
                }
                if repeat(&self.keys(KeyCode::Down, &km.menu_down)) {
                    *sel = (*sel + 1) % n;
                }
                if self.ok_pressed() {
                    picked = Some(*sel);
                }
                let over = (0..names.len()).find(|i| self.ui.hover(x, y + 64.0 + *i as f32 * row, w, row));
                if let Some(i) = over {
                    if mouse_delta_position().length() > 0.0 {
                        *sel = i;
                    }
                    if is_mouse_button_pressed(MouseButton::Left) {
                        picked = Some(i);
                    }
                } else if is_mouse_button_pressed(MouseButton::Left) && !self.ui.hover(x, y, w, h) {
                    done = true;
                }
            }
        }
        if let (Popup::Text { text, ask, .. }, true) = (&mut p, input) {
            while let Some(c) = self.typed() {
                text.push(c);
            }
            if repeat(&[KeyCode::Backspace]) {
                text.pop();
            }
            if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
                let r = match ask {
                    Ask::Playlist => self.col.add_playlist(text),
                    Ask::Tag => self.col.add_tag(text),
                };
                match r {
                    Ok(()) => {
                        self.toast(format!("Added {}", text.trim()), false);
                        done = true;
                    }
                    Err(e) => self.toast(e, true),
                }
            }
        }
        let ui = &self.ui;
        ui.rect(0.0, 0.0, ui.w(), 1080.0, alpha(BLACK, 0.55));
        ui.rect(x, y, w, h, SURFACE);
        ui.rect(x, y, w, 3.0, ui.accent);
        ui.text_ex(title, x + 20.0, y + 32.0, 22.0, TEXT, Align::Left, Some(w - 40.0), false);
        match &p {
            Popup::Sort(sel) | Popup::Playlist(sel) => {
                for (i, n) in names.iter().enumerate() {
                    let cy = y + 84.0 + i as f32 * row;
                    if i == *sel {
                        ui.rect(x, cy - row / 2.0, w, row, alpha(ui.accent, 0.16));
                    }
                    ui.text_ex(n, x + 24.0, cy, 18.0, if i == *sel { TEXT } else { DIM }, Align::Left, Some(w - 48.0), false);
                }
            }
            Popup::Text { text, .. } => {
                ui.rect(x + 20.0, y + 62.0, w - 40.0, 44.0, SURFACE2);
                ui.text_ex(&format!("{text}_"), x + 32.0, y + 84.0, 18.0, TEXT, Align::Left, Some(w - 64.0), false);
            }
        }
        if let Some(i) = picked {
            done = true;
            match &p {
                Popup::Sort(_) => self.set_sort(SORTS[i].1),
                Popup::Playlist(_) => {
                    if let (Some(key), true) = (self.chart_key(), i < names.len()) {
                        self.col.add_to_playlist(i, &key, self.rate);
                        self.toast("Chart added to the playlist", false);
                    }
                }
                Popup::Text { .. } => {}
            }
        }
        if !done {
            self.popup = Some(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::{Note, NoteKind};

    #[test]
    fn radar_counts_rows_and_notes() {
        let n = |row, col, kind| Note { row, col, kind };
        let r = Radar::of(&[n(0, 0, NoteKind::Tap), n(0, 1, NoteKind::Tap), n(48, 0, NoteKind::Hold { end_row: 96, roll: false }), n(48, 1, NoteKind::Tap), n(48, 2, NoteKind::Tap), n(60, 3, NoteKind::Mine)]);
        assert_eq!((r.notes, r.jumps, r.hands, r.holds, r.rolls, r.mines), (5, 2, 1, 1, 0, 1));
    }
}
