//! The title screen: each look's own choices and where they lead.

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Choice {
    Go(Screen),
    Site,
    Exit,
}

const COMP: &[(&str, &str, Choice)] = &[
    ("Start", "Game Start", Choice::Go(Screen::Select)),
    ("Options", "Options", Choice::Go(Screen::Options(options::Page::Service))),
    ("CoreBundles", "Bundle Downloader", Choice::Go(Screen::Bundles)),
    ("HelpMenu", "Help", Choice::Go(Screen::Help)),
    ("Exit", "Exit", Choice::Exit),
];
const TIL_DEATH: &[(&str, &str, Choice)] = &[
    ("Start", "Game Start", Choice::Go(Screen::Select)),
    ("Options", "Options", Choice::Go(Screen::Options(options::Page::Service))),
    ("PackDownloader", "Pack Downloader", Choice::Go(Screen::Downloads)),
    ("Editor", "Editor", Choice::Site),
    ("ColorChange", "Color Config", Choice::Go(Screen::Colors)),
    ("GitHub", "GitHub", Choice::Site),
    ("ReportABug", "Report a Bug", Choice::Site),
    ("Exit", "Exit", Choice::Exit),
];
const REBIRTH: &[(&str, &str, Choice)] = &[
    ("Start", "Game Start", Choice::Go(Screen::Select)),
    ("Options", "Options", Choice::Go(Screen::Options(options::Page::Service))),
    ("Editor", "Editor", Choice::Site),
    ("CoreBundles", "Bundle Downloader", Choice::Go(Screen::Bundles)),
    ("HelpMenu", "Help", Choice::Go(Screen::Help)),
    ("GitHub", "Github", Choice::Site),
    ("ReportABug", "Report a bug", Choice::Site),
    ("Exit", "Exit", Choice::Exit),
];

/// comp's own page: the one public link there is (its C++ version leaves
/// the project, bug and editor links empty).
const SITE: &str = "https://homicidal.cc";

impl App {
    fn title_items(&self) -> &'static [(&'static str, &'static str, Choice)] {
        match self.ui.look.kind {
            Kind::Comp => COMP,
            Kind::TilDeath => TIL_DEATH,
            Kind::Rebirth => REBIRTH,
        }
    }

    pub(super) fn title(&mut self) -> Next {
        let items = self.title_items();
        let n = items.len();
        self.title_sel = self.title_sel.min(n - 1);
        if repeat(&self.keys(KeyCode::Up, &self.cfg.keymap.menu_up.clone())) {
            self.title_sel = (self.title_sel + n - 1) % n;
        }
        if repeat(&self.keys(KeyCode::Down, &self.cfg.keymap.menu_down.clone())) {
            self.title_sel = (self.title_sel + 1) % n;
        }
        let (w, h) = (self.ui.w(), self.ui.h());
        let looks::TitleBox { x: sx, y: sy, step, right } = looks::title_box(&self.ui);
        let mut ok = self.ok_pressed();
        let half = step / 2.0;
        for i in 0..n {
            if self.ui.hover(sx - 14.0, sy + i as f32 * step - half, right - sx + 14.0, step) {
                let click = is_mouse_button_pressed(MouseButton::Left);
                if click || mouse_delta_position().length() > 0.0 {
                    self.title_sel = i;
                }
                ok |= click;
            }
        }
        // the logo plays a random song's music
        let logo = match self.ui.look.kind {
            Kind::Comp => (h * 0.06, h * 0.06, h * 0.13, h * 0.13),
            Kind::TilDeath => (60.0, 420.0, 440.0, 200.0),
            Kind::Rebirth => (48.0, 32.0, 460.0, 150.0),
        };
        if self.ui.clicked(logo.0, logo.1, logo.2, logo.3) {
            self.title_music();
        }
        let avatars: Vec<Option<Texture2D>> = self.profiles.iter().map(|p| if p.id == self.cfg.profile.id { self.cfg.profile.avatar.clone() } else { p.avatar.clone() }).collect::<Vec<_>>().into_iter().map(|a| a.and_then(|p| self.ui.images.get(&p))).collect();

        let names: Vec<String> = items.iter().map(|i| self.lang.get("ScreenTitleMenu", i.0, i.1).to_string()).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let ui = &self.ui;
        let version = format!("comp v{COMP_VERSION} (Rust port)  ·  based on Etterna {}", crate::online::CLIENT_VERSION);
        if ui.look.kind == Kind::Comp {
            let panel_w = (w * 0.34).max(360.0);
            let (margin, logo) = (h * 0.06, h * 0.13);
            ui.rect(0.0, 0.0, w, h, BASE);
            ui.rect(0.0, 0.0, panel_w, h, alpha(SURFACE, 0.92));
            ui.rect(panel_w - 2.0, 0.0, 2.0, h, alpha(ui.accent, 0.85));
            ui.image(&ui.logo, margin, margin, logo, logo, WHITE);
            let tx = margin + logo + margin * 0.4;
            // Menu Bold zoom 1.1 / Menu Normal zoom 0.42, in Rebirth's 720 space
            ui.text_ex("comp", tx, margin + logo * 0.42, 99.0, ui::hex(0xe6e6e8), Align::Left, None, true);
            ui.text_ex("4K stats and dans, offline", tx, margin + logo * 0.78, 34.5, ui::hex(0x9a9aa2), Align::Left, Some(panel_w - logo - margin * 2.0), false);
            ui.text_ex(&version, margin, h - margin * 0.6 - 12.0, 28.0, ui::hex(0x9a9aa2), Align::Left, Some(panel_w - margin * 2.0), false);
            let hy = sy + self.title_sel as f32 * step;
            ui.rect(sx - 14.0, hy - 17.0, panel_w - sx - margin * 0.5 + 14.0, 34.0, alpha(ui::hex(0xe6e6e8), 0.06));
            ui.rect(sx - 14.0, hy - 17.0, 4.0, 34.0, ui.accent);
            for (i, item) in names.iter().enumerate() {
                let c = if i == self.title_sel { ui::hex(0xe6e6e8) } else { ui::hex(0x9a9aa2) };
                ui.text_ex(item, sx, sy + i as f32 * step, 34.0, c, Align::Left, None, false);
            }
        } else {
            looks::title(ui, self.title_sel, &names, &version);
        }

        // 'Til Death has no profiles here
        let mut picked = None;
        if ui.look.kind != Kind::TilDeath {
            picked = self.title_profiles(&avatars);
            ui.text_ex(&format!("{}: {}", self.lang.get("ScreenTitleMenu", "GameMode", "GameMode"), self.cfg.prefs.current_game), 1858.0f32.min(w - 62.0), h * 0.99 - 14.0, 25.2, ui::hex(0xe6e6e8), Align::Right, None, false);
        }
        if let Some(id) = picked {
            self.cfg.set_profile(&id);
            self.reload_profile();
        }
        if self.back_pressed() {
            return Some(None);
        }
        if !ok {
            return None;
        }
        match items[self.title_sel].2 {
            Choice::Go(s) => Some(Some(s)),
            Choice::Exit => Some(None),
            Choice::Site => {
                self.open_site();
                None
            }
        }
    }

    fn open_site(&mut self) {
        if let Err(e) = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", SITE]).spawn() {
            self.toast(format!("{SITE}: {e}"), true);
        }
    }

    /// Music from a song picked at random; again: another one.
    fn title_music(&mut self) {
        let shown = self.cfg.shown_steps_types();
        let songs: Vec<usize> = (0..self.lib.songs.len()).filter(|&i| matches!(self.lib.songs[i].meta, Some(Ok(_))) && self.lib.visible(i, &shown)).collect();
        if songs.is_empty() {
            return;
        }
        let e = &self.lib.songs[songs[macroquad::rand::gen_range(0, songs.len())]];
        let name = format!("{} - {}", e.title(), e.artist());
        let music = Song::load(&e.dir).ok().and_then(|s| s.music.clone());
        let vol = self.cfg.prefs.menu_music_volume();
        let played = music.zip(self.audio.as_mut()).is_some_and(|(m, a)| a.play(&m, 1.0, 0.0, 0.0, vol).is_ok());
        if played {
            self.toast(name, false);
        }
    }

    /// The profile cards (Rebirth's profileSelect). The one clicked, if it
    /// isn't the current one.
    fn title_profiles(&self, avatars: &[Option<Texture2D>]) -> Option<String> {
        let ui = &self.ui;
        let (lx, ly) = (1303.0f32.min(ui.w() - 555.0 - 62.0), 50.0);
        let (cw, ch) = (555.0, 109.0);
        let rebirth = ui.look.kind == Kind::Rebirth;
        let (text, sub) = if rebirth { (WHITE, WHITE) } else { (ui::hex(0xe6e6e8), ui::hex(0x9a9aa2)) };
        let mut picked = None;
        let st = self.online.state.lock().unwrap();
        for (i, p) in self.profiles.iter().enumerate().take(6) {
            let y = ly + i as f32 * (ch + 57.0);
            let current = p.id == self.cfg.profile.id;
            ui.rect(lx - 5.0, y - 5.0, cw + 10.0, ch + 10.0, if current { ui::hex(0x8c8c8c) } else { ui::hex(0x3a3a3a) });
            ui.rect(lx, y, cw, ch, if rebirth { BLACK } else { SURFACE });
            match avatars.get(i).and_then(|a| a.as_ref()) {
                Some(t) => ui.image_cover(t, lx, y, ch, ch, WHITE),
                None => ui.rect(lx, y, ch, ch, SURFACE2),
            }
            let online = if current { st.user.clone() } else { Fetch::Idle };
            let (name, rating) = match (&online, current && st.session.is_some()) {
                (Fetch::Done(Some(u)), true) => (format!("{} (#{})", p.display_name, u.ranks[0]), format!("{} - {:5.2}", self.lang.get("ScreenTitleMenu", "OnlineRating", "Online"), u.ratings[0])),
                _ => (p.display_name.clone(), format!("{} - {:5.2}", self.lang.get("ScreenTitleMenu", "OfflineRating", "Offline"), p.player_rating.unwrap_or(0.0))),
            };
            let l = |k, d| self.lang.get("ScreenTitleMenu", k, d);
            ui.text_ex(&name, lx + 117.0, y + 27.0, 27.0, text, Align::Left, Some(250.0), false);
            let g = p.gameplay_seconds;
            for (k, line) in [format!("{} {}", p.plays, l("Plays", "plays")), format!("{} {}", p.taps, l("ArrowsSmashed", "arrows smashed")), format!("{:02}:{:02}:{:02} {}", g / 3600, g / 60 % 60, g % 60, l("Playtime", "playtime"))].iter().enumerate() {
                ui.text_ex(line, lx + 118.0, y + 50.0 + k as f32 * 23.0, 18.0, sub, Align::Left, None, false);
            }
            ui.text_ex(&format!("{}:", l("PlayerRatings", "Player Ratings")), lx + 393.0, y + 27.0, 27.0, text, Align::Left, Some(154.0), false);
            ui.text_ex(&rating, lx + 393.0, y + 92.0, 21.6, text, Align::Left, Some(154.0), false);
            if ui.clicked(lx, y, cw, ch) && !current {
                picked = Some(p.id.clone());
            }
        }
        picked
    }
}
