//! A small field playing the noteskin just picked, beside the settings that
//! change it.

use crate::config::GameConfig;
use crate::game::{draw_preview, Skin};
use crate::ui::{alpha, Ui};
use macroquad::prelude::*;

pub const W: f32 = 200.0;
pub const H: f32 = 380.0;
const COLUMN: f32 = 44.0;
/// A skin is read once the choice has rested this long, so that going
/// through the list stays quick.
const REST: f64 = 0.15;

#[derive(Default)]
pub struct SkinPreview {
    /// the skin asked for (name, downscroll), and since when
    want: Option<((String, bool), f64)>,
    skin: Option<((String, bool), Option<Skin>)>,
}

impl SkinPreview {
    /// Nothing to show: forgets the skin, so one edited meanwhile is read
    /// again.
    pub fn hide(&mut self) {
        *self = Self::default();
    }

    /// Noteskin `name` with its top left corner at (x, y), 1080p units.
    pub fn draw(&mut self, ui: &Ui, cfg: &GameConfig, name: &str, x: f32, y: f32) {
        let reverse = cfg.modifiers.reverse >= 0.5;
        let key = (name.to_string(), reverse);
        let now = get_time();
        if self.want.as_ref().map(|w| &w.0) != Some(&key) {
            // the first one comes at once
            let since = if self.want.is_none() { now - REST } else { now };
            self.want = Some((key.clone(), since));
        }
        let rested = self.want.as_ref().is_some_and(|w| now - w.1 >= REST);
        if rested && self.skin.as_ref().map(|s| &s.0) != Some(&key) {
            let mut cfg = cfg.for_keymode("4K");
            cfg.modifiers.noteskin = Some(name.to_string());
            let skin = Skin::for_cfg(&cfg, "dance", &["Left", "Down", "Up", "Right"]);
            self.skin = Some((key, skin));
        }
        let Some((_, Some(skin))) = &self.skin else { return };
        ui.rect(x, y, W, H, alpha(BLACK, 0.45));
        let s = ui.s;
        // clipped to the box
        let mut gl = unsafe { get_internal_gl() };
        gl.flush();
        gl.quad_gl.scissor(Some(((x * s) as i32, (y * s) as i32, (W * s) as i32, (H * s) as i32)));
        draw_preview(skin, 4, (x + W / 2.0) * s, y * s, H * s, COLUMN * s, now as f32, reverse);
        gl.flush();
        gl.quad_gl.scissor(None);
    }
}
