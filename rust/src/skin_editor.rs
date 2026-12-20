//! comp's skin editor (ScreenCompSkin): the look of the notes and receptors.
//!
//! Works on comp skins (crate::osk): comp's own and editable copies of the
//! noteskins you have installed. An installed noteskin is only shown until a
//! copy of it is saved here; the copy is what you edit. Before a skin is
//! first changed its comp-skin.json is backed up. Playfield width is per key
//! count and works with any skin.

use crate::comp_theme::{parse_hex, PickOut, Picker};
use crate::config::GameConfig;
use crate::game::{draw_preview, Skin};
use crate::noteskin::NoteSkinSpec;
use crate::osk::{self, SkinData};
use crate::ui::{alpha, Align, Ui, DIM, SURFACE, TEXT};
use macroquad::prelude::*;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Skin,
    Source,
    Keys,
    Feedback,
    ShowKeys,
    KeyScale,
    BodyScale,
    Lighting,
    Playfield,
    Mode,
    Lane(usize),
    Snap(usize),
    Reset,
    SaveAs,
    Delete,
}

/// Rows that work while an installed noteskin is only shown.
fn free_row(r: Row) -> bool {
    matches!(r, Row::Skin | Row::Source | Row::Keys | Row::Playfield)
}

fn label(r: Row) -> String {
    match r {
        Row::Skin => "Skin".into(),
        Row::Source => "Edit one of your noteskins".into(),
        Row::Keys => "Key count".into(),
        Row::Feedback => "Receptor feedback".into(),
        Row::ShowKeys => "Receptors".into(),
        Row::KeyScale => "Receptor size".into(),
        Row::BodyScale => "Long note width".into(),
        Row::Lighting => "Hit lighting".into(),
        Row::Playfield => "Playfield width".into(),
        Row::Mode => "Note colours".into(),
        Row::Lane(i) => format!("Lane {}", i + 1),
        Row::Snap(i) => format!("{} notes", osk::SNAPS[i]),
        Row::Reset => "Reset colours".into(),
        Row::SaveAs => "Save as a new skin".into(),
        Row::Delete => "Delete this skin".into(),
    }
}

pub enum Out {
    Stay,
    Back,
    Toast(String, bool),
}

enum Naming {
    /// a copy of installed noteskin (its name)
    Copy(String),
    SaveAs,
}

#[derive(Default)]
pub struct SkinEditor {
    started: bool,
    row: usize,
    /// the skin shown: a comp skin (data) or an installed noteskin (name)
    data: Option<SkinData>,
    original: Option<String>,
    keys: usize,
    sources: Vec<String>,
    source: usize,
    /// colour being edited
    edit: Option<Row>,
    picker: Picker,
    backed_up: HashSet<String>,
    confirm_delete: bool,
    naming: Option<(Naming, String)>,
    /// changed, not saved/rebuilt yet (seconds of the change)
    dirty_at: Option<f64>,
    preview: Option<Skin>,
    preview_key: Option<(String, usize)>,
    start: f64,
}

fn pct(v: f32) -> String {
    format!("{}%", (v * 100.0).round())
}

fn on_off(v: bool, on: &str, off: &str) -> String {
    (if v { on } else { off }).to_string()
}

fn cycle<T: PartialEq + Clone>(list: &[T], cur: &T, dir: i32) -> T {
    let i = list.iter().position(|x| x == cur).unwrap_or(0) as i32;
    list[(i + dir).rem_euclid(list.len() as i32) as usize].clone()
}

impl SkinEditor {
    pub fn new() -> Self {
        Self::default()
    }

    fn name(&self) -> Option<String> {
        self.data.as_ref().map(|d| d.name.clone())
    }

    fn begin(&mut self, cfg: &GameConfig) {
        self.started = true;
        self.start = get_time();
        osk::ensure_builtin();
        self.sources = crate::config::list_dirs(&cfg.game_dir.join("NoteSkins").join("dance")).into_iter().filter(|n| !n.eq_ignore_ascii_case("common")).collect();
        self.sources.sort_by_key(|n| n.to_lowercase());
        let cur = cfg.modifiers.noteskin.clone().unwrap_or_default();
        if let Some(n) = osk::find(&cur) {
            self.use_skin(&n, None);
        } else if let Some(i) = self.sources.iter().position(|s| s.eq_ignore_ascii_case(&cur)) {
            // you play with an installed noteskin: show it as it is
            self.source = i;
            self.show_original(i);
        } else {
            self.use_skin(osk::BUILTIN, None);
        }
        self.keys = self.keymodes()[0];
    }

    fn keymodes(&self) -> Vec<usize> {
        self.data.as_ref().map(|d| d.keymodes()).unwrap_or_else(|| osk::KEYMODES.to_vec())
    }

    /// Shows comp skin `name`; with cfg, makes it the skin you play with.
    fn use_skin(&mut self, name: &str, cfg: Option<&mut GameConfig>) {
        self.data = osk::load(name);
        self.original = None;
        self.preview_key = None;
        if let (Some(cfg), Some(d)) = (cfg, &self.data) {
            apply(cfg, &d.name);
        }
        if !self.keymodes().contains(&self.keys) {
            self.keys = self.keymodes()[0];
        }
    }

    fn show_original(&mut self, i: usize) {
        self.data = None;
        self.original = self.sources.get(i).cloned();
        self.preview_key = None;
    }

    fn rows(&self) -> Vec<Row> {
        let mut v = vec![Row::Skin, Row::Source, Row::Keys, Row::Feedback, Row::ShowKeys, Row::KeyScale, Row::BodyScale, Row::Lighting, Row::Playfield, Row::Mode];
        if self.data.as_ref().map(|d| d.snap_mode()).unwrap_or(false) {
            v.extend((0..8).map(Row::Snap));
        } else {
            v.extend((0..self.keys).map(Row::Lane));
        }
        v.extend([Row::Reset, Row::SaveAs, Row::Delete]);
        v
    }

    /// Before the first change to a skin: back it up.
    fn before_edit(&mut self) {
        if let Some(n) = self.name() {
            if self.backed_up.insert(n.to_lowercase()) {
                osk::backup(&n);
            }
        }
    }

    fn changed(&mut self) {
        self.dirty_at = Some(get_time());
    }

    fn color_of(&self, r: Row) -> Option<String> {
        let d = self.data.as_ref()?;
        match r {
            Row::Lane(i) => d.keymode(self.keys)?.columns.get(i)?.color.clone(),
            Row::Snap(i) => d.snap_color(i),
            _ => None,
        }
    }

    fn set_color(&mut self, r: Row, hex: Option<String>) {
        self.before_edit();
        let keys = self.keys;
        let Some(d) = self.data.as_mut() else { return };
        match r {
            Row::Lane(i) => {
                if let Some(c) = d.keymode_mut(keys).and_then(|k| k.columns.get_mut(i)) {
                    c.color = hex;
                }
            }
            Row::Snap(i) => d.set_snap_color(i, hex),
            _ => return,
        }
        self.changed();
    }

    fn value(&self, cfg: &GameConfig, r: Row) -> String {
        if let Some((n, text)) = &self.naming {
            let mine = matches!((n, r), (Naming::Copy(_), Row::Source) | (Naming::SaveAs, Row::SaveAs));
            if mine {
                return format!("{text}_   (Enter save, Esc cancel)");
            }
        }
        let d = self.data.as_ref();
        if d.is_none() && !free_row(r) {
            return "-".into();
        }
        let p = d.map(|d| d.params.clone()).unwrap_or_default();
        match r {
            Row::Skin => match (&self.original, d) {
                (Some(o), _) => format!("< {o} >   (as installed)"),
                (None, Some(d)) => {
                    let in_use = cfg.modifiers.noteskin.as_deref().map(|n| n.eq_ignore_ascii_case(&d.name)).unwrap_or(false);
                    format!("< {} >{}", d.name, if in_use { "" } else { "   (Enter: use it)" })
                }
                _ => "-".into(),
            },
            Row::Source => match self.sources.get(self.source) {
                Some(s) => format!("< {s} >   (Enter: save a copy to edit)"),
                None => "No noteskins found".into(),
            },
            Row::Keys => format!("< {}K >", self.keys),
            Row::Feedback => on_off(p.receptor_feedback, "On", "Off"),
            Row::ShowKeys => on_off(p.show_keys, "Shown", "Hidden"),
            Row::KeyScale => format!("< {} >", pct(p.key_scale)),
            Row::BodyScale => format!("< {} >", pct(p.body_scale)),
            Row::Lighting => on_off(p.explosions, "On", "Off"),
            Row::Playfield => format!("< {} >   ({}K, any skin)", pct(playfield_width(cfg, self.keys)), self.keys),
            Row::Mode => format!("< {} >", if p.color_mode == "snap" { "By snap" } else { "By lane" }),
            Row::Lane(_) | Row::Snap(_) => self.color_of(r).unwrap_or_else(|| "The skin's own".into()),
            Row::Reset => String::new(),
            Row::SaveAs => "Enter: name it".into(),
            Row::Delete => match d {
                Some(d) if d.builtin.is_some() => "comp's own skin can't be deleted".into(),
                Some(d) if self.confirm_delete => format!("Enter again to delete {} for good", d.name),
                Some(d) => format!("Enter: delete {}", d.name),
                None => "-".into(),
            },
        }
    }

    fn change(&mut self, cfg: &mut GameConfig, r: Row, dir: i32) -> Option<Out> {
        if self.data.is_none() && !free_row(r) {
            return self.original.as_ref().map(|o| Out::Toast(format!("{o} is shown as installed: save a copy of it to edit it"), false));
        }
        let step = |v: f32, s: f32, lo: f32, hi: f32| (((v + dir as f32 * s) * 100.0).round() / 100.0).clamp(lo, hi);
        match r {
            Row::Skin => {
                let skins = osk::installed();
                if !skins.is_empty() {
                    let cur = self.name().and_then(|n| skins.iter().find(|s| s.eq_ignore_ascii_case(&n)).cloned()).unwrap_or_default();
                    let n = cycle(&skins, &cur, dir);
                    self.use_skin(&n, Some(cfg));
                }
            }
            Row::Source => {
                if !self.sources.is_empty() {
                    self.source = (self.source as i32 + dir).rem_euclid(self.sources.len() as i32) as usize;
                    self.show_original(self.source);
                }
            }
            Row::Keys => {
                self.keys = cycle(&self.keymodes(), &self.keys, dir);
                self.preview_key = None;
            }
            Row::Playfield => {
                let w = step(playfield_width(cfg, self.keys), 0.05, 0.5, 2.0);
                let km = format!("{}K", self.keys);
                cfg.set_player(&format!("GameplaySizes.{km}.NoteFieldWidth"), format!("{w}"));
                cfg.set_player(&format!("GameplaySizes.{km}.NoteFieldSpacing"), format!("{}", osk::UNIT * (w - 1.0)));
            }
            Row::Feedback | Row::ShowKeys | Row::Lighting | Row::KeyScale | Row::BodyScale | Row::Mode => {
                self.before_edit();
                let d = self.data.as_mut()?;
                let p = &mut d.params;
                match r {
                    Row::Feedback => p.receptor_feedback = !p.receptor_feedback,
                    Row::ShowKeys => p.show_keys = !p.show_keys,
                    Row::Lighting => p.explosions = !p.explosions,
                    Row::KeyScale => p.key_scale = step(p.key_scale, 0.05, 0.3, 2.0),
                    Row::BodyScale => p.body_scale = step(p.body_scale, 0.05, 0.5, 1.0),
                    _ => p.color_mode = if p.color_mode == "snap" { "lane".into() } else { "snap".into() },
                }
                if r == Row::Mode {
                    self.edit = None;
                }
                self.changed();
            }
            _ => {}
        }
        None
    }

    fn activate(&mut self, cfg: &mut GameConfig, r: Row) -> Option<Out> {
        if self.data.is_none() && !free_row(r) {
            return self.change(cfg, r, 1);
        }
        match r {
            Row::Lane(_) | Row::Snap(_) => self.edit = Some(r),
            Row::Skin => {
                if let Some(n) = self.name() {
                    self.use_skin(&n, Some(cfg));
                    return Some(Out::Toast(format!("Playing with {n}"), false));
                }
            }
            Row::Source => {
                let s = self.sources.get(self.source)?.clone();
                self.naming = Some((Naming::Copy(s.clone()), osk::free_name(&osk::safe_name(&s), &cfg.noteskins)));
            }
            Row::SaveAs => {
                let n = self.name()?;
                self.flush();
                self.naming = Some((Naming::SaveAs, osk::free_name(&format!("{n} edit"), &cfg.noteskins)));
            }
            Row::Reset => {
                self.before_edit();
                self.data.as_mut()?.reset_colors();
                self.edit = None;
                self.changed();
            }
            Row::Delete => {
                let d = self.data.as_ref()?;
                if d.builtin.is_some() {
                    return None;
                }
                if !self.confirm_delete {
                    self.confirm_delete = true;
                    return None;
                }
                self.confirm_delete = false;
                let gone = d.name.clone();
                self.dirty_at = None;
                if let Err(e) = osk::delete(&gone) {
                    return Some(Out::Toast(format!("Not deleted: {e}"), true));
                }
                cfg.noteskins.retain(|n| !n.eq_ignore_ascii_case(&gone));
                let playing = cfg.modifiers.noteskin.as_deref().map(|n| n.eq_ignore_ascii_case(&gone)).unwrap_or(false);
                self.use_skin(osk::BUILTIN, if playing { Some(cfg) } else { None });
                return Some(Out::Toast(format!("Deleted {gone}"), false));
            }
            other => return self.change(cfg, other, 1),
        }
        None
    }

    /// Typed a name: make the copy or the new skin.
    fn finish_naming(&mut self, cfg: &mut GameConfig) -> Option<Out> {
        let (what, text) = self.naming.take()?;
        let made = match what {
            Naming::Copy(src) => osk::from_noteskin(&cfg.game_dir.join("NoteSkins").join("dance").join(&src), &text, &cfg.noteskins),
            Naming::SaveAs => osk::save_as(&self.name()?, &text, &cfg.noteskins),
        };
        Some(match made {
            Ok(n) => {
                if !cfg.noteskins.iter().any(|x| x.eq_ignore_ascii_case(&n)) {
                    cfg.noteskins.insert(0, n.clone());
                }
                self.use_skin(&n, Some(cfg));
                Out::Toast(format!("Saved {n}"), false)
            }
            Err(e) => Out::Toast(format!("Not saved: {e}"), true),
        })
    }

    /// Saves pending changes and rebuilds the preview.
    fn flush(&mut self) {
        if self.dirty_at.take().is_some() {
            if let Some(d) = &self.data {
                let _ = osk::save(d);
            }
            self.preview_key = None;
        }
    }

    fn ensure_preview(&mut self, cfg: &GameConfig) {
        let id = self.name().or_else(|| self.original.clone()).unwrap_or_default();
        let key = (id.clone(), self.keys);
        if self.preview_key.as_ref() == Some(&key) {
            return;
        }
        self.preview_key = Some(key);
        let buttons = preview_buttons(self.keys);
        let dance = cfg.game_dir.join("NoteSkins").join("dance");
        let th = &cfg.for_keymode(&format!("{}K", self.keys)).profile.theme;
        let hs = th.size("NoteFieldHeight") / th.size("NoteFieldWidth").max(0.01);
        self.preview = match &self.data {
            Some(d) => {
                let fb = dance.join("default");
                let fb = fb.is_dir().then(|| NoteSkinSpec::load(&fb, buttons, false));
                let b = osk::build_data(d, self.keys, fb.as_ref());
                Some(Skin::load_with(b.spec, b.images, Some(b.look)))
            }
            None => self.original.as_ref().map(|o| Skin::load_with(NoteSkinSpec::load(&dance.join(o), buttons, cfg.modifiers.reverse >= 0.5), Default::default(), None)),
        };
        if let Some(s) = self.preview.as_mut() {
            s.set_hs(hs);
        }
    }

    pub fn frame(&mut self, ui: &Ui, cfg: &mut GameConfig, top: f32) -> Out {
        if !self.started {
            self.begin(cfg);
        }
        let mut out = Out::Stay;
        let rows = self.rows();
        self.row = self.row.min(rows.len() - 1);

        let w = ui.w();
        let h = 1080.0;
        let pad = 28.0;
        let y0 = top + pad;
        let list_w = w * 0.36;
        let row_h = ((h - y0 - pad) / 25.0).min(50.0);
        let pv_x = pad * 2.0 + list_w;
        let pv_w = (w - pv_x - pad * 2.0) * 0.5;
        let pv_h = h - y0 - pad;
        let rx = pv_x + pv_w + pad;
        let rw = w - rx - pad;
        let boxs = 300f32.min(rw - 260.0).max(100.0);
        let pick_h = boxs + 120.0;

        // ---- input
        if let Some((_, text)) = self.naming.as_mut() {
            while let Some(c) = get_char_pressed() {
                if !c.is_control() && text.chars().count() < 48 {
                    text.push(c);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                text.pop();
            }
            if is_key_pressed(KeyCode::Escape) {
                self.naming = None;
            } else if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
                if let Some(o) = self.finish_naming(cfg) {
                    out = o;
                }
            }
        } else if !self.picker.typing() {
            while get_char_pressed().is_some() {}
            if is_key_pressed(KeyCode::Escape) {
                self.flush();
                self.started = false;
                return Out::Back;
            }
            let nav = [KeyCode::Up, KeyCode::Down, KeyCode::Left, KeyCode::Right];
            if nav.iter().any(|k| is_key_pressed(*k)) {
                self.confirm_delete = false;
            }
            if is_key_pressed(KeyCode::Up) {
                self.row = if self.row == 0 { rows.len() - 1 } else { self.row - 1 };
            }
            if is_key_pressed(KeyCode::Down) {
                self.row = (self.row + 1) % rows.len();
            }
            for (key, d) in [(KeyCode::Left, -1), (KeyCode::Right, 1)] {
                if is_key_pressed(key) {
                    if let Some(o) = self.change(cfg, rows[self.row], d) {
                        out = o;
                    }
                }
            }
            if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
                if let Some(o) = self.activate(cfg, rows[self.row]) {
                    out = o;
                }
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                for (i, r) in rows.iter().enumerate() {
                    if ui.hover(pad, y0 + i as f32 * row_h, list_w, row_h - 5.0) {
                        self.row = i;
                        if let Some(o) = self.activate(cfg, *r) {
                            out = o;
                        }
                    }
                }
            }
        }
        // a short pause after the last change before saving and repainting
        if self.dirty_at.map(|t| get_time() - t > 0.25).unwrap_or(false) {
            self.flush();
        }
        let rows = self.rows();
        self.row = self.row.min(rows.len() - 1);

        // ---- the list
        let hint = if self.naming.is_some() {
            "Type a name   Enter save   Esc cancel"
        } else {
            "Up/Down row   Left/Right change   Enter choose   click a colour to edit   Esc back"
        };
        ui.text_ex(hint, w - pad, top - 18.0, 15.0, DIM, Align::Right, None, false);
        let vx = pad + list_w * 0.42;
        for (i, r) in rows.iter().enumerate() {
            let y = y0 + i as f32 * row_h;
            let rh = row_h - 5.0;
            let sel = i == self.row;
            let editing = self.edit == Some(*r);
            ui.rect(pad, y, list_w, rh, if sel { alpha(ui.accent, 0.14) } else { SURFACE });
            if sel {
                ui.rect(pad, y, 3.0, rh, ui.accent);
            }
            let lab = if editing { format!("{}  (editing)", label(*r)) } else { label(*r) };
            ui.text_ex(&lab, pad + 18.0, y + rh / 2.0, 16.0, if sel || editing { TEXT } else { DIM }, Align::Left, Some(vx - pad - 24.0), false);
            let is_color = matches!(r, Row::Lane(_) | Row::Snap(_));
            if is_color {
                let c = self.color_of(*r).and_then(|h| parse_hex(&h));
                ui.rect(vx, y + 9.0, 26.0, rh - 18.0, c.unwrap_or(Color::new(1.0, 1.0, 1.0, 0.12)));
            }
            let value = self.value(cfg, *r);
            ui.text_ex(&value, vx + if is_color { 40.0 } else { 0.0 }, y + rh / 2.0, 16.0, TEXT, Align::Left, Some(list_w - (vx - pad) - 56.0), false);
        }

        // ---- the colour picker
        crate::stats_screen::panel(ui, rx, y0, rw, pick_h, Some("Colour"));
        let edited = self.edit.filter(|e| rows.contains(e));
        match edited {
            Some(r) => {
                ui.text_ex(&label(r), rx + rw - 18.0, y0 + 26.0, 14.0, DIM, Align::Right, None, false);
                let id = match r {
                    Row::Lane(i) => i,
                    Row::Snap(i) => 100 + i,
                    _ => 0,
                };
                let cur = self.color_of(r).unwrap_or_else(|| "#FFFFFF".into());
                let (bx, by) = (rx + 24.0, y0 + 54.0);
                match self.picker.frame(ui, bx, by, boxs, id, &cur) {
                    PickOut::Set(h) => self.set_color(r, Some(h)),
                    PickOut::Toast(m) => out = Out::Toast(m, true),
                    PickOut::Stay => {}
                }
                // back to the skin's own colours
                let (ox, oy, ow, oh) = (bx + boxs + 72.0, by + 214.0, 170.0, 32.0);
                let hot = ui.hover(ox, oy, ow, oh);
                ui.rect(ox, oy, ow, oh, if hot { alpha(ui.accent, 0.3) } else { crate::ui::SURFACE2 });
                ui.text_ex("Use the skin's own", ox + ow / 2.0, oy + oh / 2.0, 15.0, DIM, Align::Center, Some(ow - 8.0), false);
                if hot && is_mouse_button_pressed(MouseButton::Left) {
                    self.set_color(r, if matches!(r, Row::Snap(_)) { Some(String::new()) } else { None });
                }
            }
            None => {
                let hint = if self.data.is_some() {
                    "Choose a lane (or, with Note colours By snap, a snap) to paint it. Lanes you leave alone keep the skin's own colours; painting keeps the skin's shading."
                } else {
                    "This noteskin is shown as installed. Save a copy of it (Edit one of your noteskins, Enter) to change it; the noteskin itself is never changed."
                };
                crate::stats_screen::wrapped(ui, hint, rx + 24.0, y0 + 60.0, rw - 48.0, 17.0, DIM, 8);
            }
        }

        // ---- every comp skin; click one to edit it
        let ly = y0 + pick_h + pad;
        let lh = h - ly - pad;
        crate::stats_screen::panel(ui, rx, ly, rw, lh, Some("Skins"));
        let skins = osk::installed();
        ui.text_ex(&format!("{} skin{}", skins.len(), if skins.len() == 1 { "" } else { "s" }), rx + rw - 18.0, ly + 26.0, 14.0, DIM, Align::Right, None, false);
        let srh = 26.0;
        let fit = (((lh - 54.0) / srh).floor() as usize).max(1);
        let cur = self.name().and_then(|n| skins.iter().position(|s| s.eq_ignore_ascii_case(&n)));
        let first = cur.unwrap_or(0).saturating_sub(fit / 2).min(skins.len().saturating_sub(fit));
        let mut pick = None;
        for (i, sk) in skins.iter().enumerate().skip(first).take(fit) {
            let y = ly + 44.0 + (i - first) as f32 * srh;
            let on = Some(i) == cur;
            let (bx, bw) = (rx + 12.0, rw - 24.0);
            ui.rect(bx, y, bw, srh - 3.0, if on { alpha(ui.accent, 0.14) } else { SURFACE });
            let own = if sk.eq_ignore_ascii_case(osk::BUILTIN) { "  (comp's own)" } else { "" };
            ui.text_ex(&format!("{sk}{own}"), bx + 10.0, y + (srh - 3.0) / 2.0, 14.0, if on { TEXT } else { DIM }, Align::Left, Some(bw - 100.0), false);
            let in_use = cfg.modifiers.noteskin.as_deref().map(|n| n.eq_ignore_ascii_case(sk)).unwrap_or(false);
            if in_use {
                ui.text_ex("in use", bx + bw - 10.0, y + (srh - 3.0) / 2.0, 13.0, DIM, Align::Right, None, false);
            }
            if self.naming.is_none() && ui.clicked(bx, y, bw, srh - 3.0) {
                pick = Some(sk.clone());
            }
        }
        if let Some(sk) = pick {
            self.flush();
            self.use_skin(&sk, Some(cfg));
        }

        // ---- preview: the field as it will look, playing a demo
        crate::stats_screen::panel(ui, pv_x, y0, pv_w, pv_h, Some("Preview"));
        let info = match (&self.data, &self.original) {
            (Some(d), _) => {
                if d.author.is_empty() { d.title.clone() } else { format!("{}  by {}", d.title, d.author) }
            }
            (None, Some(o)) => format!("{o}  (as installed)"),
            _ => String::new(),
        };
        ui.text_ex(&info, pv_x + pv_w - 18.0, y0 + 26.0, 14.0, DIM, Align::Right, Some(pv_w - 140.0), false);
        self.ensure_preview(cfg);
        if let Some(s) = &self.preview {
            let (ftop, fh) = (y0 + 44.0, pv_h - 54.0);
            let width = playfield_width(cfg, self.keys);
            let size = (fh * osk::UNIT / 480.0 * width).min((pv_w - 20.0) / (self.keys as f32 + 1.0));
            let sc = ui.s;
            let reverse = cfg.modifiers.reverse >= 0.5;
            // clipped to the panel
            let mut gl = unsafe { get_internal_gl() };
            gl.flush();
            gl.quad_gl.scissor(Some(((pv_x * sc) as i32, (ftop * sc) as i32, (pv_w * sc) as i32, (fh * sc) as i32)));
            draw_preview(s, self.keys, (pv_x + pv_w / 2.0) * sc, ftop * sc, fh * sc, size * sc, (get_time() - self.start) as f32, reverse);
            gl.flush();
            gl.quad_gl.scissor(None);
        }
        out
    }
}

/// The dance buttons the preview loads a noteskin with.
fn preview_buttons(keys: usize) -> &'static [&'static str] {
    match keys {
        6 => &["Left", "UpLeft", "Down", "Up", "UpRight", "Right"],
        7 => &["Left", "Down", "Up", "Down", "Up", "Down", "Right"],
        _ => &["Left", "Down", "Up", "Right"],
    }
}

/// Rebirth's per-keymode NoteFieldWidth.
fn playfield_width(cfg: &GameConfig, keys: usize) -> f32 {
    cfg.for_keymode(&format!("{keys}K")).profile.theme.size("NoteFieldWidth")
}

/// Makes comp skin `name` the noteskin you play with.
fn apply(cfg: &mut GameConfig, name: &str) {
    if !cfg.noteskins.iter().any(|x| x.eq_ignore_ascii_case(name)) {
        cfg.noteskins.insert(0, name.to_string());
    }
    let mut m = cfg.modifiers.clone();
    m.noteskin = Some(name.to_string());
    cfg.set_modifiers(&m);
}
