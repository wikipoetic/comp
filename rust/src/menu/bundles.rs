//! Bundle Downloader (ScreenCoreBundleSelect): five sets of packs by skill,
//! each downloaded with one click.

use super::options::wrap;
use super::packs::TagGroups;
use super::*;
use crate::downloads::TagFilter;

/// Easiest first, with 'Til Death's colours. The names are the tags'.
const LEVELS: [(&str, u32); 5] = [("Beginner", 0x66ccff), ("Novice", 0x099948), ("Intermediate", 0xddaa00), ("Advanced", 0xff6666), ("Expert", 0xc97bff)];

#[derive(Default)]
pub(super) struct Bundles {
    cursor: usize,
    /// each level's packs, once its tag is known
    packs: Option<Vec<Arc<Mutex<Fetch<Vec<PackInfo>>>>>>,
}

/// A level's tag among the server's bundle tags ("Novice", "novice-bundle"…).
fn tag_for<'a>(groups: &'a TagGroups, level: &str) -> Option<&'a String> {
    let tags = &groups.iter().find(|g| g.0 == "pack_bundle")?.1;
    let level = level.to_lowercase();
    tags.iter().find(|t| t.to_lowercase() == level).or_else(|| tags.iter().find(|t| t.to_lowercase().contains(&level)))
}

impl App {
    pub(super) fn bundles_screen(&mut self) -> Next {
        let groups = self.packs.tag_groups(&OnlineConfig::from_cfg(&self.cfg).base_url);
        if let (Fetch::Done(g), true) = (&groups, self.bundles.packs.is_none()) {
            let lists = LEVELS.iter().map(|(level, _)| {
                let out = Arc::new(Mutex::new(Fetch::Failed));
                if let Some(tag) = tag_for(g, level) {
                    *out.lock().unwrap() = Fetch::Loading;
                    let (prefs, slot, filter) = (self.dl.prefs().clone(), out.clone(), TagFilter { tags: vec![tag.clone()], any: false });
                    std::thread::spawn(move || {
                        let r = downloads::search_tagged(&prefs, "", &filter, 0, 100).map_or(Fetch::Failed, |r| Fetch::Done(r.1));
                        *slot.lock().unwrap() = r;
                    });
                }
                out
            });
            self.bundles.packs = Some(lists.collect());
        }
        let lists: Vec<Fetch<Vec<PackInfo>>> = match &self.bundles.packs {
            Some(v) => v.iter().map(|l| l.lock().unwrap().clone()).collect(),
            None => Vec::new(),
        };
        let bytes = |i: usize| match lists.get(i) {
            Some(Fetch::Done(p)) => p.iter().map(|p| p.bytes).sum::<u64>(),
            _ => 0,
        };
        let til_death = self.ui.look.kind == Kind::TilDeath;
        // what stands where the buttons go until there are some
        let empty = matches!(groups, Fetch::Failed) || !lists.is_empty() && lists.iter().all(|l| matches!(l, Fetch::Failed)) || matches!(&groups, Fetch::Done(_)) && lists.iter().all(|l| matches!(l, Fetch::Done(p) if p.is_empty()) || matches!(l, Fetch::Failed));
        let waiting = !empty && (lists.is_empty() || lists.iter().any(|l| matches!(l, Fetch::Loading)));

        let km = self.cfg.keymap.clone();
        let c = &self.bundles.cursor;
        let step = repeat(&self.keys(KeyCode::Down, &km.menu_down)) as usize + 4 * repeat(&self.keys(KeyCode::Up, &km.menu_up)) as usize;
        self.bundles.cursor = (c + step) % LEVELS.len();
        if til_death {
            self.ui.rect(0.0, 0.0, self.ui.w(), 1080.0, BLACK);
        } else {
            self.backdrop();
        }
        let w = self.ui.w();
        let k = w / 1920.0;
        let bar = |i: usize| if til_death { (w / 2.0 - 446.0, 207.0 + i as f32 * 120.5, 892.0, 104.0) } else { (525.0 * k, 262.0 + i as f32 * 106.0, 870.0 * k, 92.0) };
        let mut ok = self.ok_pressed();
        for i in 0..LEVELS.len() {
            let (x, y, bw, h) = bar(i);
            if self.ui.hover(x, y, bw, h) {
                if mouse_delta_position().length() > 0.0 || is_mouse_button_pressed(MouseButton::Left) {
                    self.bundles.cursor = i;
                }
                ok |= is_mouse_button_pressed(MouseButton::Left);
            }
        }
        let l = |key: &str, d: &str| self.lang.get("ScreenCoreBundleSelect", key, d).to_string();
        let ui = &self.ui;
        let mb = |i: usize| format!("({}MB)", bytes(i) / 1_000_000);
        let mut leave = self.back_pressed();
        let mut refresh = false;
        if til_death {
            ui.rect(w / 2.0 - 560.0, 0.0, 1120.0, 1080.0, looks::frames());
            let title = if self.lib.songs.is_empty() { "You have no songs!" } else { "Bundle Downloader" };
            ui.text_ex(title, w / 2.0, 114.0, 60.0, WHITE, Align::Center, None, false);
            ui.text_ex("Select a skill range to begin downloading some", w / 2.0, 166.0, 32.0, WHITE, Align::Center, None, false);
        } else {
            ui.rect(384.0 * k, 36.0, 1153.0 * k, 150.0, alpha(ui::hex(0x111111), 0.75));
            let comp = ui.look.kind == Kind::Comp;
            let text = l("Welcome", if comp { "Welcome to comp!\nLet's start by installing some songs. Click the button that corresponds to your skill level and the installation will proceed automatically." } else { "Welcome to Etterna!\nLet's start by installing some songs. Click the button that corresponds to your skill level and the installation will proceed automatically." });
            for (i, t) in wrap(ui, &text, 24.0, 1080.0 * k, 4).iter().enumerate() {
                ui.text_ex(t, 422.0 * k, 72.0 + i as f32 * 34.0, 24.0, WHITE, Align::Left, None, false);
            }
            ui.rect(225.0 * k, 216.0, 1471.0 * k, 648.0, alpha(ui::hex(0x111111), 0.75));
            let ex = 1640.0 * k;
            if let Some(t) = ui.pic("Rebirth/exit.png") {
                ui.image(&t, ex, 224.0, 44.0, 44.0 * t.height() / t.width().max(1.0), alpha(WHITE, if ui.hover(ex - 6.0, 218.0, 56.0, 52.0) { 0.6 } else { 1.0 }));
            }
            leave |= ui.clicked(ex - 6.0, 218.0, 56.0, 52.0);
        }
        if empty && !til_death {
            for (i, t) in ["Server pack listing is empty.", "Is the API down?", "Is your network connection down?", "You may have to install songs manually."].iter().enumerate() {
                ui.text_ex(t, w / 2.0, 432.0 + i as f32 * 67.0, 43.0, WHITE, Align::Center, None, false);
            }
            ok = false;
        } else if waiting && !til_death {
            ui.text_ex("Loading the bundles…", w / 2.0, 540.0, 43.0, WHITE, Align::Center, None, false);
            ok = false;
        } else {
            for (i, (name, color)) in LEVELS.iter().enumerate() {
                let (x, y, bw, h) = bar(i);
                let on = i == self.bundles.cursor;
                let c = ui::hex(*color);
                if til_death {
                    ui.rect(x, y, bw, h, Color { r: c.r * 0.5, g: c.g * 0.5, b: c.b * 0.5, a: if on { 1.0 } else { 0.85 } });
                } else {
                    ui.rect(x, y, bw, h, alpha(WHITE, if on { 0.22 } else { 0.1 }));
                }
                ui.text_ex(name, w / 2.0, y + h * 0.36, 54.0, WHITE, Align::Center, None, false);
                ui.text_ex(&mb(i), w / 2.0, y + h * 0.8, 27.0, WHITE, Align::Center, None, false);
            }
        }
        if til_death {
            let text = "Core bundles are diverse selections of packs that span a skill range. They are chosen based on quality and popularity and are intended to span a variety of music and chart types. They will always be available for download in the Packs tab in case you misjudge your level or wish for an easy step up. If you have installed packs manually, press the corresponding button below or restart the game.";
            for (i, t) in wrap(ui, text, 25.0, 1090.0, 6).iter().enumerate() {
                ui.text_ex(t, w / 2.0, 822.0 + i as f32 * 27.0, 25.0, WHITE, Align::Center, None, false);
            }
            refresh = ui.link("Refresh Songs", w / 2.0, 1008.0, 59.0, ui.accent, Align::Center, None, false);
        }
        // what is coming down
        let jobs = self.dl.jobs();
        let live: Vec<_> = jobs.iter().filter(|j| matches!(j.state(), JobState::Queued | JobState::Downloading | JobState::Extracting)).collect();
        if let Some(j) = live.iter().find(|j| !matches!(j.state(), JobState::Queued)) {
            let y = if til_death { 950.0 } else { 900.0 };
            let (x, bw) = (w / 2.0 - 446.0, 892.0);
            ui.text_ex(&format!("{}  ·  {:.0}%  ·  {} left", j.pack.name, j.progress() * 100.0, live.len()), w / 2.0, y, 27.0, WHITE, Align::Center, Some(bw), false);
            ui.rect(x, y + 18.0, bw, 10.0, alpha(WHITE, 0.2));
            ui.rect(x, y + 18.0, bw * j.progress(), 10.0, ui.accent);
        }
        if refresh {
            self.refresh_songs();
        }
        if ok {
            let i = self.bundles.cursor;
            match lists.get(i) {
                Some(Fetch::Done(p)) if !p.is_empty() => {
                    // the small ones first, so there is something to play soon
                    let mut p = p.clone();
                    p.sort_by_key(|p| p.bytes);
                    let new: Vec<PackInfo> = p.into_iter().filter(|p| downloads::installed_dir(&self.dl.prefs().dest, &p.name).is_none()).collect();
                    let n = new.len();
                    let failed = new.into_iter().filter_map(|p| self.dl.enqueue(p).err()).count();
                    let msg = if n == 0 { "You have all of these packs".to_string() } else { format!("Downloading {} packs", n - failed) };
                    self.toast(msg, failed > 0);
                }
                _ => self.toast("This bundle couldn't be loaded", true),
            }
        }
        leave.then_some(Some(Screen::Title))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_level_finds_its_tag() {
        let g = vec![("pack_bundle".to_string(), vec!["Expert Bundle".to_string(), "novice".to_string()])];
        assert_eq!(super::tag_for(&g, "Novice").map(String::as_str), Some("novice"));
        assert_eq!(super::tag_for(&g, "Expert").map(String::as_str), Some("Expert Bundle"));
        assert_eq!(super::tag_for(&g, "Beginner"), None);
    }
}
