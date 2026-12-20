//! Help (Rebirth's ScreenHelpMenu, which comp uses too): a list of topics by
//! category on the left and the picked one's text on the right. The words are
//! the themes' own (lang.rs), the pattern pictures Rebirth's.

use super::options::wrap;
use super::*;

/// Category, and its topics: the key of their texts and their picture.
const TOPICS: &[(&str, &[(&str, &str)])] = &[
    (
        "Common Pattern Terminology",
        &[
            ("RollAscending", "1234 roll"),
            ("RollInward", "1243 roll"),
            ("RollSplit", "1423 roll"),
            ("Gluts", "gluts"),
            ("Chordjack", "chordjacks"),
            ("DenseChordjack", "dense chordjack"),
            ("Stream", "streams"),
            ("Jumpstream", "jumpstream"),
            ("Handstream", "handstream"),
            ("Quadstream", "quadstream"),
            ("Trill", "trill"),
            ("Jumptrill", "jumptrill"),
            ("SplitJumptrill", "13 split jt"),
            ("SplitJumptrillTrainTrack", "14 split jt"),
            ("Minijacks", "minijacks"),
            ("Longjack", "longjack"),
            ("Anchor", "anchor"),
            ("Minedodge", "minedodge"),
            ("Hold", "hold"),
            ("Rolld", "rolld"),
            ("Burst", "burst"),
            ("Polyrhythm", "polyrhythms"),
            ("Graces", "graces"),
            ("Runningman", "runningman"),
        ],
    ),
    (
        "Hotkeys",
        &[("GlobalHotkeys", ""), ("SelectMusicHotkeys", ""), ("GameplayHotkeys", ""), ("CustomizeGameplayHotkeys", ""), ("PracticeHotkeys", ""), ("ReplayHotkeys", ""), ("EvaluationHotkeys", ""), ("MultiplayerHotkeys", "")],
    ),
    (
        "How-To",
        &[
            ("HowToCreateCharts", ""),
            ("HowToManualSongInstall", ""),
            ("HowToDownloadPacks", ""),
            ("HowToSongSearch", ""),
            ("HowToSongFilter", ""),
            ("HowToSortmode", ""),
            ("HowToCustomizeGameplay", ""),
            ("HowToUpdate", ""),
            ("HowToSetSync", ""),
            ("HowToChangeTheme", ""),
            ("HowToChangeLanguage", ""),
            ("HowToToggleMenuSound", ""),
            ("HowToTogglePitchRates", ""),
            ("HowToSwapWheelSide", ""),
            ("HowToLogin", ""),
            ("HowToUpload", ""),
            ("HowToFavoriteSongs", ""),
            ("HowToPermamirror", ""),
            ("HowToPlayOsuCharts", ""),
        ],
    ),
    (
        "Information",
        &[
            ("AboutKeymodes", ""),
            ("AboutCleartypes", ""),
            ("LegacyKeyConfig", ""),
            ("ReplayInfo", ""),
            ("SelectMusicTips", ""),
            ("ProfileTab", ""),
            ("GoalsTab", ""),
            ("PlaylistsTab", ""),
            ("TagsTab", ""),
            ("GettingSupport", ""),
        ],
    ),
    (
        "Troubleshooting",
        &[("Softlocked", ""), ("InputBroke", ""), ("GeneralTips", ""), ("SongDoesntLoad", ""), ("SongDoesntUpdate", ""), ("ScoresDontSave", ""), ("ScoresWorth0", ""), ("RandomCrashes", "")],
    ),
];

/// Lines shown at once.
const ROWS: usize = 20;

#[derive(Default)]
pub(super) struct Help {
    cursor: usize,
    first: usize,
    /// the topic shown: category and place in it
    open: Option<(usize, usize)>,
    from: Option<Screen>,
}

/// A line of the list: a category, or a topic in it.
#[derive(Clone, Copy, PartialEq)]
struct Line(usize, Option<usize>);

fn lines() -> Vec<Line> {
    TOPICS.iter().enumerate().flat_map(|(c, t)| std::iter::once(Line(c, None)).chain((0..t.1.len()).map(move |i| Line(c, Some(i))))).collect()
}

impl App {
    /// Open Help; leaving it goes back to this screen.
    pub(super) fn open_help(&mut self) -> Next {
        self.help.from = Some(self.screen);
        Some(Some(Screen::Help))
    }

    pub(super) fn help_screen(&mut self) -> Next {
        self.backdrop();
        let lines = lines();
        let n = lines.len();
        let (w, rebirth) = (self.ui.w(), self.ui.look.kind != Kind::Comp);
        let k = w / 1920.0;
        let (x, y, width) = (60.0 * k, 250.0, 1799.0 * k);
        let (list_x, list_w) = (x + 15.0 * k, 405.0 * k);
        let row = 800.0 / ROWS as f32;
        let km = self.cfg.keymap.clone();
        let mut ok = self.ok_pressed();
        {
            let wheel = mouse_wheel().1;
            let (up, down) = (repeat(&self.keys(KeyCode::Up, &km.menu_up)), repeat(&self.keys(KeyCode::Down, &km.menu_down)));
            let hits: Vec<usize> = (0..ROWS).filter(|i| self.ui.hover(list_x, y + *i as f32 * row, list_w, row)).collect();
            let h = &mut self.help;
            if up {
                h.cursor = (h.cursor + n - 1) % n;
            }
            if down {
                h.cursor = (h.cursor + 1) % n;
            }
            if repeat(&[KeyCode::PageUp]) {
                h.cursor = h.cursor.saturating_sub(ROWS);
            }
            if repeat(&[KeyCode::PageDown]) {
                h.cursor = (h.cursor + ROWS).min(n - 1);
            }
            h.first = h.first.clamp((h.cursor + 1).saturating_sub(ROWS), h.cursor);
            if wheel != 0.0 {
                h.first = if wheel > 0.0 { h.first.saturating_sub(2) } else { (h.first + 2).min(n - ROWS) };
                h.cursor = h.cursor.clamp(h.first, h.first + ROWS - 1);
            }
            if let Some(i) = hits.first().map(|i| h.first + i).filter(|i| *i < n) {
                let click = is_mouse_button_pressed(MouseButton::Left);
                if click || mouse_delta_position().length() > 0.0 {
                    h.cursor = i;
                }
                ok |= click;
            }
            if ok {
                let l = lines[h.cursor];
                h.open = l.1.map(|i| (l.0, i));
            }
        }
        let t = |key: &str| self.lang.get("ScreenHelpMenu", key, "").to_string();
        let ui = &self.ui;
        let glass = alpha(if rebirth { ui::hex(0x111111) } else { BLACK }, 0.8);
        ui.rect(x, 25.0, width, 198.0, glass);
        match ui.pic(if rebirth { "Rebirth/Logo-E.png" } else { "comp/Logo-E.png" }).or_else(|| Some(ui.logo.clone())) {
            Some(l) => ui.image(&l, x + 160.0 * k, 25.0 + 30.0, 138.0 * l.width() / l.height().max(1.0), 138.0, WHITE),
            None => {}
        }
        ui.text_ex(self.lang.get("ScreenHelpMenu", "Title", "Help"), x + width / 2.0 + 250.0 * k, 124.0, 51.0, WHITE, Align::Center, None, true);
        ui.rect(x, y, width, 800.0, glass);
        ui.rect(list_x, y, list_w, 800.0, alpha(BLACK, 0.35));
        // the scroller and the bar between list and text
        let frac = self.help.first as f32 / (n - ROWS) as f32;
        let thumb = 800.0 * ROWS as f32 / n as f32;
        ui.rect(x, y + frac * (800.0 - thumb), 15.0 * k, thumb, alpha(WHITE, 0.55));
        ui.rect(list_x + list_w, y, 82.0 * k, 800.0, alpha(WHITE, 0.14));
        for (i, l) in lines.iter().enumerate().skip(self.help.first).take(ROWS) {
            let cy = y + (i - self.help.first) as f32 * row + row / 2.0;
            if i == self.help.cursor {
                ui.rect(list_x, cy - row / 2.0 + 2.0, list_w - 8.0, row - 4.0, alpha(WHITE, 0.4));
            }
            let (name, indent) = match l.1 {
                None => (self.lang.get("ScreenHelpMenu", &format!("Category{}", TOPICS[l.0].0), TOPICS[l.0].0).to_string(), 10.0),
                Some(j) => (t(TOPICS[l.0].1[j].0), 38.0),
            };
            let open = l.1.is_some() && self.help.open == l.1.map(|j| (l.0, j));
            ui.text_ex(&name, list_x + indent * k, cy, 25.0, if open && i != self.help.cursor { ui.accent } else { WHITE }, Align::Left, Some(list_w - (indent + 12.0) * k), l.1.is_none());
        }
        let tx = list_x + list_w + 104.0 * k;
        let right = x + width;
        match self.help.open {
            None => {
                for (i, l) in self.lang.get("ScreenHelpMenu", "Instruction", "Select an item on the left to get info.\nScroll through the list for more categories.").lines().enumerate() {
                    ui.text_ex(l, tx, 460.0 + i as f32 * 54.0, 43.0, WHITE, Align::Left, Some(right - tx - 60.0), false);
                }
            }
            Some((c, i)) => {
                let (key, pic) = TOPICS[c].1[i];
                let tex = Some(pic).filter(|p| !p.is_empty()).and_then(|p| ui.pic(&format!("Rebirth/Patterns/{p}.jpg")));
                let mut tw = right - tx - 80.0 * k;
                if let Some(t) = &tex {
                    // the pattern at the right, as high as it goes
                    let ih = 700.0f32;
                    let iw = (ih * t.width() / t.height().max(1.0)).min(tw * 0.45);
                    let ih = iw * t.height() / t.width().max(1.0);
                    ui.image(t, right - 70.0 * k - iw, y + 75.0, iw, ih, WHITE);
                    tw -= iw + 20.0;
                }
                ui.text_ex(&t(key), tx, y + 65.0, 51.0, WHITE, Align::Left, Some(tw), true);
                ui.text_ex(&t(&format!("{key}ShortDescription")), tx, y + 130.0, 30.0, WHITE, Align::Left, Some(tw), false);
                let text = t(&format!("{key}Description"));
                // long ones shrink until they fit
                let mut size = 25.0;
                let mut out = wrap(ui, &text, size, tw, 200);
                while out.len() as f32 * size * 1.3 > 590.0 && size > 13.0 {
                    size -= 1.0;
                    out = wrap(ui, &text, size, tw, 200);
                }
                for (i, l) in out.iter().enumerate() {
                    ui.text_ex(l, tx, y + 210.0 + i as f32 * size * 1.3, size, WHITE, Align::Left, Some(tw), false);
                }
            }
        }
        let ex = right - 58.0 * k;
        if let Some(t) = ui.pic("Rebirth/exit.png") {
            ui.image(&t, ex, y + 10.0, 44.0, 44.0 * t.height() / t.width().max(1.0), alpha(WHITE, if ui.hover(ex - 6.0, y + 4.0, 56.0, 52.0) { 0.6 } else { 1.0 }));
        }
        if self.back_pressed() || self.ui.clicked(ex - 6.0, y + 4.0, 56.0, 52.0) {
            return Some(Some(self.help.from.take().unwrap_or(Screen::Title)));
        }
        None
    }

    /// 'Til Death's help overlay: what the keys do, over song select.
    pub(super) fn tips(&self) {
        const TIPS: [&str; 18] = ["Tab", "Assets", "Help", "Favorite", "Goal", "Mirror", "Playlist", "Practice", "Preview", "Rate", "Restart", "", "", "", "", "", "", ""];
        let ui = &self.ui;
        let w = ui.w();
        ui.rect(0.0, 0.0, w, 1080.0, alpha(BLACK, 0.85));
        ui.text_ex(self.lang.get("Tips", "Title", "Help Menu"), w / 2.0, 80.0, 60.0, ui.accent, Align::Center, None, false);
        for (i, t) in TIPS.iter().filter(|t| !t.is_empty()).enumerate() {
            let y = 190.0 + i as f32 * 62.0;
            ui.text_ex(self.lang.get("Tips", &format!("HowTo{t}"), t), w * 0.1, y, 32.0, ui.accent, Align::Left, Some(w * 0.36), false);
            ui.text_ex(self.lang.get("Tips", &format!("Describe{t}"), ""), w * 0.5, y, 32.0, WHITE, Align::Left, Some(w * 0.45), false);
        }
        ui.text_ex(self.lang.get("Tips", "HowToHideThis", "Press any key to hide this overlay."), w / 2.0, 1000.0, 32.0, WHITE, Align::Center, None, false);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_category_has_a_line_and_its_topics() {
        let l = super::lines();
        assert_eq!(l.len(), super::TOPICS.len() + super::TOPICS.iter().map(|t| t.1.len()).sum::<usize>());
        assert!(l.len() > super::ROWS && l[0].1.is_none() && l[1] == super::Line(0, Some(0)));
    }
}
