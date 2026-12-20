//! Asset Settings: the player's toasty, avatar and judgment pictures from the
//! install's Assets folder. A panel beside the wheel, 'Til Death's a screen.

use super::*;

/// Name, folder under Assets, and the setting it's kept as.
const KINDS: [(&str, &str, &str); 3] = [("Toasty", "Toasties", "toasty"), ("Avatar", "Avatars", "avatar"), ("Judgment", "Judgments", "judgment")];
const PER_ROW: usize = 5;

pub(super) struct Assets {
    kind: usize,
    cursor: usize,
    /// the files of `kind`, read when it's picked
    files: Vec<PathBuf>,
    read: Option<usize>,
    from: Option<Screen>,
}

impl Default for Assets {
    fn default() -> Self {
        Assets { kind: 1, cursor: 0, files: Vec::new(), read: None, from: None }
    }
}

fn is_picture(p: &std::path::Path) -> bool {
    p.extension().is_some_and(|x| ["png", "jpg", "jpeg", "bmp", "gif"].iter().any(|k| x.eq_ignore_ascii_case(k)))
}

/// A toasty is a folder with a picture and a sound, the others are pictures.
fn scan(dir: &std::path::Path, folders: bool) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).filter(|p| if folders { p.is_dir() } else { is_picture(p) }).collect()).unwrap_or_default();
    v.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    v
}

/// "Name 2x6 (doubleres).png": columns and rows of its sheet.
fn sheet(name: &str) -> (f32, f32) {
    name.split([' ', '.', '('])
        .filter_map(|t| t.split_once('x'))
        .find_map(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)))
        .filter(|s| s.0 > 0 && s.1 > 0)
        .map_or((1.0, 1.0), |s| (s.0 as f32, s.1 as f32))
}

impl App {
    pub(super) fn open_assets(&mut self) -> Next {
        self.assets = Assets { from: Some(self.screen), ..Default::default() };
        Some(Some(Screen::Assets))
    }

    pub(super) async fn assets_screen(&mut self) -> Next {
        let kind = self.ui.look.kind;
        let full = kind == Kind::TilDeath;
        if !full {
            if let Wheel::Played = self.wheel_frame(false).await {
                return None;
            }
            self.draw_wheel_side();
        }
        let a = &mut self.assets;
        if a.read != Some(a.kind) {
            let (_, folder, key) = KINDS[a.kind];
            a.files = scan(&self.cfg.game_dir.join("Assets").join(folder), key == "toasty");
            let now = self.cfg.asset(key);
            a.cursor = a.files.iter().position(|f| Some(f) == now.as_ref()).unwrap_or(0);
            a.read = Some(a.kind);
        }
        let (x, w, top, bottom) = if full { (22.0, self.ui.w() - 44.0, 45.0, 1020.0) } else { let (x, w) = self.side_box(); (x, w, 109.0, 1080.0) };
        let rows = if full { 3 } else { 4 };
        let (cell_w, cell_h) = ((w - 40.0) / PER_ROW as f32, if full { 250.0 } else { 150.0 });
        let grid_y = top + if full { 110.0 } else { 140.0 };
        let km = self.cfg.keymap.clone();
        let n = self.assets.files.len();
        let by = |p: &Self, k, m: &[KeyCode]| repeat(&p.keys(k, m)) as i32;
        let step = by(self, KeyCode::Right, &km.menu_right) - by(self, KeyCode::Left, &km.menu_left) + PER_ROW as i32 * (by(self, KeyCode::Down, &km.menu_down) - by(self, KeyCode::Up, &km.menu_up));
        if step != 0 && n > 0 {
            self.assets.cursor = (self.assets.cursor as i32 + step).clamp(0, n as i32 - 1) as usize;
        }
        let per_page = rows * PER_ROW;
        if self.ui.hover(x, grid_y, w, cell_h * rows as f32) && mouse_wheel().1 != 0.0 && n > 0 {
            let p = self.assets.cursor as i32 - mouse_wheel().1.signum() as i32 * per_page as i32;
            self.assets.cursor = p.clamp(0, n as i32 - 1) as usize;
        }
        let page = self.assets.cursor / per_page;
        let mut ok = self.ok_pressed();
        for i in page * per_page..((page + 1) * per_page).min(n) {
            let (c, r) = ((i % per_page % PER_ROW) as f32, (i % per_page / PER_ROW) as f32);
            if self.ui.hover(x + 20.0 + c * cell_w, grid_y + r * cell_h, cell_w, cell_h) {
                let click = is_mouse_button_pressed(MouseButton::Left);
                if click || mouse_delta_position().length() > 0.0 {
                    self.assets.cursor = i;
                }
                ok |= click;
            }
        }
        let (name, _, key) = KINDS[self.assets.kind];
        if ok {
            if let Some(f) = self.assets.files.get(self.assets.cursor).cloned() {
                self.cfg.set_asset(key, &f);
                self.profiles = crate::config::profile::list_profiles(&self.cfg.save_dir, &self.cfg.prefs.current_game);
                self.toast(format!("{name} saved"), false);
            }
        }
        let saved = self.cfg.asset(key);
        // what to draw for each: a toasty's picture is inside its folder
        let pics: Vec<(usize, Option<Texture2D>)> = (page * per_page..((page + 1) * per_page).min(n))
            .map(|i| {
                let f = &self.assets.files[i];
                let file = if f.is_dir() { scan(f, false).into_iter().next() } else { Some(f.clone()) };
                (i, file.and_then(|p| self.ui.images.get(&p)))
            })
            .collect();
        let ui = &self.ui;
        ui.rect(x, top, w, bottom - top, if full { ui::hex(0x1d1026) } else { alpha(ui::hex(0x111111), 0.75) });
        let file_name = |p: Option<&PathBuf>| p.and_then(|p| p.file_name()).map_or("-".to_string(), |n| n.to_string_lossy().into_owned());
        let (hovered, selected) = (file_name(self.assets.files.get(self.assets.cursor)), file_name(saved.as_ref()));
        let count = if n == 0 { "0/0".to_string() } else { format!("{}/{n}", self.assets.cursor + 1) };
        if full {
            ui.text_ex("Asset Settings", x + 32.0, top + 45.0, 54.0, WHITE, Align::Left, None, false);
            ui.text_ex(name, x + w / 2.0, top + 45.0, 54.0, WHITE, Align::Center, None, false);
            ui.text_ex(&count, x + w - 60.0, top + 45.0, 54.0, WHITE, Align::Right, None, false);
            ui.text_ex(&format!("Saved: {selected}"), x + w * 0.48, bottom - 78.0, 40.0, WHITE, Align::Left, Some(w * 0.5), false);
            ui.text_ex(&format!("Hovered: {hovered}"), x + w * 0.48, bottom - 34.0, 40.0, WHITE, Align::Left, Some(w * 0.5), false);
        } else {
            ui.rect(x, top, w, 46.0, alpha(ui::hex(0x111111), 0.75));
            ui.text_ex("Asset Settings", x + 14.0, top + 22.0, 25.0, WHITE, Align::Left, None, false);
            ui.text_ex(&format!("Hovered: {hovered}"), x + 14.0, top + 92.0, 21.0, WHITE, Align::Left, Some(w - 130.0), false);
            ui.text_ex(&format!("Selected: {selected}"), x + 14.0, top + 116.0, 21.0, WHITE, Align::Left, Some(w - 130.0), false);
            ui.text_ex(&count, x + w - 34.0, top + 98.0, 21.0, WHITE, Align::Right, None, false);
        }
        for (i, tex) in &pics {
            let (c, r) = ((i % per_page % PER_ROW) as f32, (i % per_page / PER_ROW) as f32);
            let (cx, cy) = (x + 20.0 + (c + 0.5) * cell_w, grid_y + (r + 0.5) * cell_h);
            let size = if full { 140.0 } else { 94.0f32.min(cell_w - 16.0) };
            let file = &self.assets.files[*i];
            let on = *i == self.assets.cursor;
            if on || saved.as_ref() == Some(file) {
                let c = if on { alpha(WHITE, 0.75) } else { alpha(ui.accent, 0.75) };
                ui.rect(cx - size / 2.0 - 6.0, cy - size / 2.0 - 6.0, size + 12.0, size + 12.0, c);
                ui.rect(cx - size / 2.0, cy - size / 2.0, size, size, ui::hex(0x1a1a1a));
            }
            match tex {
                Some(t) if key == "judgment" => {
                    // the first judgment of the sheet
                    let (cols, lines) = sheet(&file.file_name().unwrap_or_default().to_string_lossy());
                    let (sw, sh) = (t.width() / cols, t.height() / lines);
                    let f = (size / sw.max(1.0)).min(size / sh.max(1.0));
                    let (dw, dh, s) = (sw * f, sh * f, ui.s);
                    let source = Some(Rect::new(0.0, 0.0, sw, sh));
                    draw_texture_ex(t, (cx - dw / 2.0) * s, (cy - dh / 2.0) * s, WHITE, DrawTextureParams { dest_size: Some(vec2(dw * s, dh * s)), source, ..Default::default() });
                }
                Some(t) => {
                    let f = (size / t.width().max(1.0)).min(size / t.height().max(1.0));
                    ui.image(t, cx - t.width() * f / 2.0, cy - t.height() * f / 2.0, t.width() * f, t.height() * f, WHITE);
                }
                None => ui.text_ex(&file.file_stem().unwrap_or_default().to_string_lossy(), cx, cy, 18.0, WHITE, Align::Center, Some(size), false),
            }
        }
        if key == "toasty" {
            ui.text_ex("Kept for comp's C++ version: toasties don't show in this one yet.", x + 20.0, grid_y + cell_h * rows as f32 - 10.0, 20.0, alpha(WHITE, 0.6), Align::Left, Some(w - 40.0), false);
        }
        // the tabs along the bottom, and the folder to put new files in
        let (ty, tw) = (bottom - 28.0, if full { 225.0 } else { w / 4.0 });
        let tx = x + if full { 60.0 } else { 0.0 };
        let mut pick = None;
        for (i, (label, _, _)) in KINDS.iter().enumerate() {
            let bx = tx + i as f32 * tw;
            let on = i == self.assets.kind;
            if full {
                ui.rect(bx, ty - 20.0, tw, 40.0, if on { alpha(ui.accent, 0.6) } else { ui.accent });
            }
            if ui.link(label, bx + tw / 2.0, ty, if full { 34.0 } else { 28.0 }, WHITE, Align::Center, Some(tw - 10.0), on) {
                pick = Some(i);
            }
        }
        let add = ui.link("+ Add from file", if full { tx + 3.6 * tw } else { tx + 3.5 * tw }, ty, if full { 34.0 } else { 26.0 }, WHITE, Align::Center, Some(tw - 10.0), false);
        if is_key_pressed(KeyCode::Tab) {
            pick = Some((self.assets.kind + 1) % KINDS.len());
        }
        if let Some(k) = pick {
            self.assets.kind = k;
        }
        if add {
            let dir = self.cfg.game_dir.join("Assets").join(KINDS[self.assets.kind].1);
            // read again when the player comes back with a file in it
            self.assets.read = None;
            match std::process::Command::new("explorer").arg(&dir).spawn() {
                Ok(_) => self.toast("Put the file in this folder, then open the tab again", false),
                Err(e) => self.toast(format!("{}: {e}", dir.display()), true),
            }
        }
        let next = if full { None } else { self.top_bar(Screen::Assets) };
        if self.back_pressed() {
            return Some(Some(self.assets.from.take().unwrap_or(Screen::Select)));
        }
        next
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_sheet_says_its_size() {
        assert_eq!(super::sheet("Judgment Normal 2x6 (Doubleres).png"), (2.0, 6.0));
        assert_eq!(super::sheet("default 1x6 (doubleres).png"), (1.0, 6.0));
        assert_eq!(super::sheet("fox.png"), (1.0, 1.0));
    }
}
