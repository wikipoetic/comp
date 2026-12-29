//! The title screen's Options (ScreenOptionsService and what it leads to):
//! pages of rows over the look's backdrop. Pages are data: a row either
//! opens something or holds a preference and its choices. Titles and
//! explanations are the themes' own words (lang.rs).

use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Page {
    Service,
    Game,
    GraphicsSound,
    Theme,
    InputMenu,
    Input,
    TestInput,
    Sync,
    DisplayMenu,
    BgFit,
    Appearance,
    Interface,
    Overscan,
    Advanced,
    Profiles,
}

impl Page {
    /// ETTERNA_RS_PAGE opens straight on that page (for checks).
    pub(super) fn from_env() -> Page {
        const ALL: [Page; 15] = [Page::Service, Page::Game, Page::GraphicsSound, Page::Theme, Page::InputMenu, Page::Input, Page::TestInput, Page::Sync, Page::DisplayMenu, Page::BgFit, Page::Appearance, Page::Interface, Page::Overscan, Page::Advanced, Page::Profiles];
        let name = std::env::var("ETTERNA_RS_PAGE").unwrap_or_default();
        ALL.into_iter().find(|p| format!("{p:?}").eq_ignore_ascii_case(&name)).unwrap_or(Page::Service)
    }

    fn parent(self) -> Screen {
        match self {
            Page::Service => Screen::Title,
            Page::TestInput | Page::Input | Page::Sync => Screen::Options(Page::InputMenu),
            Page::BgFit | Page::Appearance | Page::Interface | Page::Overscan => Screen::Options(Page::DisplayMenu),
            _ => Screen::Options(Page::Service),
        }
    }
}

/// Where a value is kept.
#[derive(Clone, Copy, PartialEq)]
enum Store {
    Pref,
    /// themeConfig.lua
    Theme,
    /// DisplayWidth and DisplayHeight from "1920x1080"
    Resolution,
    Game,
}

enum Kind {
    Go(Screen),
    /// key, (label, value) choices, what it is when never set
    Value(Store, &'static str, Vec<(String, String)>, &'static str),
    Profile(String),
}

struct Row {
    title: String,
    explain: String,
    kind: Kind,
}

#[derive(Default)]
pub(super) struct Options {
    /// the page the cursor belongs to
    of: Option<Page>,
    cursor: usize,
    scroll: usize,
    /// the noteskin, while its row is selected
    preview: crate::skin_preview::SkinPreview,
    /// Calibrate Audio Sync: when the clicks began, and how late each tap was
    sync: Option<(std::time::Instant, Vec<f32>)>,
}

/// Preferences the Rust version reads. A row for any other is kept (comp
/// reads it) but its explanation says that nothing changes here.
const READ: &[&str] = &[
    "BGBrightness", "Center1Player", "CurrentGame", "DefaultNoteSkin", "DisplayWidth", "EnableDiscord", "EnablePitchRates", "FrameLimitGameplay", "FullTapExplosions", "GlobalOffsetSeconds", "InputDebounceTime", "Language", "LifeDifficultyScale",
    "MinTNSToHideNotes", "NoGlow", "ShowBackgrounds", "SoundVolumeBGM", "SoundVolumeMaster", "Theme", "TimingWindowScale", "UseMidGrades", "VisualDelaySeconds", "Vsync", "Windowed", "MeasureLines",
];

const GAMES: [(&str, &str); 6] = [("dance", "dance"), ("solo", "solo"), ("kb7", "kb7"), ("pump", "pump"), ("popn", "popn"), ("beat", "beat")];
/// Clicks of the calibration, seconds apart.
const BEAT: f32 = 0.5;

fn same(v: &[&str]) -> Vec<(String, String)> {
    v.iter().map(|s| (s.to_string(), s.to_string())).collect()
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// Numbers from `lo` to `hi`: `text` shows them.
fn numbers(lo: i32, hi: i32, step: f32, text: impl Fn(f32) -> String) -> Vec<(String, String)> {
    (lo..=hi).map(|i| i as f32 * step).map(|v| (text(v), format!("{v:.6}"))).collect()
}

impl App {
    /// A page's rows.
    fn option_rows(&self, page: Page) -> Vec<Row> {
        let go = |name: &str, to: Screen| Row { title: self.lang.get("OptionTitles", name, name).into(), explain: self.lang.get("OptionExplanations", name, "").into(), kind: Kind::Go(to) };
        // `name`: the key of its texts, when it isn't the preference's
        let named = |name: &str, key: &'static str, choices: Vec<(String, String)>, d: &'static str, store: Store| {
            let mut explain = self.lang.get("OptionExplanations", name, "").replace('\n', " ");
            if !READ.contains(&key) {
                explain = format!("{explain} Only comp's C++ version uses this one.").trim().to_string();
            }
            Row { title: self.lang.get("OptionTitles", name, name).replace('\n', " "), explain, kind: Kind::Value(store, key, choices, d) }
        };
        let pref = |key: &'static str, choices: Vec<(String, String)>, d: &'static str| named(key, key, choices, d, Store::Pref);
        let off_on = || pairs(&[("Off", "0"), ("On", "1")]);
        let on = |key: &'static str, d: &'static str| pref(key, off_on(), d);
        let theme = |name: &str, key: &'static str, d: &'static str| named(name, key, pairs(&[("Off", "false"), ("On", "true")]), d, Store::Theme);
        let depth = || pairs(&[("16bit", "16"), ("32bit", "32")]);
        let volume = || numbers(0, 20, 0.05, |v| format!("{:.0}%", v * 100.0));
        let offset = || numbers(-300, 300, 0.001, |v| format!("{v:.3}"));
        let rate = || std::iter::once(("Unlimited".to_string(), "0".to_string())).chain([60, 120, 144, 165, 240, 360, 480, 720, 1000].iter().map(|n| (n.to_string(), n.to_string()))).collect::<Vec<_>>();
        match page {
            Page::Service => {
                let mut v = vec![go("Select Game", Screen::Options(Page::Game)), go("Graphics/Sound Options", Screen::Options(Page::GraphicsSound)), go("Key Joy Mappings", Screen::Keybinds)];
                if self.ui.look.kind == Kind_::TilDeath {
                    v.push(go("Theme Options", Screen::Options(Page::Theme)));
                }
                v.extend([go("InputOptions", Screen::Options(Page::InputMenu)), go("Display Options", Screen::Options(Page::DisplayMenu)), go("Profiles", Screen::Options(Page::Profiles)), go("Advanced Options", Screen::Options(Page::Advanced))]);
                v
            }
            Page::Game => vec![named("Game", "CurrentGame", pairs(&GAMES), "dance", Store::Game)],
            Page::InputMenu => vec![go("Test Input", Screen::Options(Page::TestInput)), go("Input Options", Screen::Options(Page::Input)), go("Calibrate Machine Sync", Screen::Options(Page::Sync))],
            Page::DisplayMenu => vec![go("Set BG Fit Mode", Screen::Options(Page::BgFit)), go("Appearance Options", Screen::Options(Page::Appearance)), go("UI Options", Screen::Options(Page::Interface)), go("Overscan Correction", Screen::Options(Page::Overscan))],
            Page::GraphicsSound => vec![
                pref("Windowed", pairs(&[("Fullscreen", "0"), ("Windowed", "1")]), "1"),
                pref("DisplayAspectRatio", pairs(&[("3:4", "0.750000"), ("1:1", "1.000000"), ("5:4", "1.250000"), ("4:3", "1.333333"), ("16:10", "1.600000"), ("16:9", "1.777778"), ("21:9", "2.333333"), ("8:3", "2.666667")]), "1.777778"),
                named("DisplayResolution", "DisplayWidth", same(&["1280x720", "1600x900", "1920x1080", "2560x1440", "3840x2160"]), "1280x720", Store::Resolution),
                pref("RefreshRate", std::iter::once(("Default".to_string(), "0".to_string())).chain(same(&["60", "75", "120", "144", "165", "240", "360"])).collect(), "0"),
                named("FullscreenType", "FullscreenIsBorderlessWindow", pairs(&[("Exclusive", "0"), ("Borderless Window", "1")]), "0", Store::Pref),
                pref("DisplayColorDepth", depth(), "32"),
                pref("HighResolutionTextures", pairs(&[("Auto", "Auto"), ("Force Off", "ForceOff"), ("Force On", "ForceOn")]), "Auto"),
                pref("MaxTextureResolution", pairs(&[("256", "256"), ("512", "512"), ("1024", "1024"), ("2048", "2048"), ("4096", "4096"), ("8192", "8192"), ("Unlimited", "1048576")]), "1024"),
                pref("TextureColorDepth", depth(), "32"),
                pref("MovieColorDepth", depth(), "32"),
                on("SmoothLines", "1"),
                on("DelayedTextureDeletion", "1"),
                on("Vsync", "0"),
                on("FastNoteRendering", "0"),
                on("ShowStats", "0"),
                pref("SoundVolumeMaster", volume(), "1.0"),
                pref("SoundVolumeBGM", volume(), "1.0"),
                pref("SoundVolumeActions", volume(), "1.0"),
                named("FrameLimitGlobal", "FrameLimit", rate(), "0", Store::Pref),
                pref("FrameLimitGameplay", rate(), "0"),
                on("EnableMineHitSound", "1"),
                pref("VisualDelaySeconds", offset(), "0"),
                pref("GlobalOffsetSeconds", offset(), "0"),
            ],
            Page::Theme => vec![
                on("ShowBackgrounds", "1"),
                theme("ShowBanners", "ShowBanners", "true"),
                theme("RateSort", "RateSort", "true"),
                theme("HelpMenu", "HelpMenu", "true"),
                named("NPSWindow", "NPSWindow", same(&["1", "2", "3", "4", "5"]), "2", Store::Theme),
                theme("MeasureLines", "MeasureLines", "false"),
                theme("ShowVisualizer", "ShowVisualizer", "true"),
                theme("InstantSearch", "InstantSearch", "true"),
                theme("JudgmentTween", "JudgmentTween", "false"),
                theme("ComboTween", "ComboTween", "false"),
                theme("CenteredCombo", "CenteredCombo", "false"),
                named("IgnoreTabInput", "IgnoreTabInput", pairs(&[("Off", "1"), ("Search", "2"), ("On", "3")]), "1", Store::Theme),
                theme("FadeNoteFieldInSyncMachine", "FadeNoteFieldInSyncMachine", "true"),
                theme("ShowPlayerOptionsHint", "ShowPlayerOptionsHint", "true"),
                theme("PlayTitleMusicOption", "PlayTitleMusic", "true"),
                theme("PlaySongSelectBGMOption", "PlaySongSelectBGM", "true"),
            ],
            Page::Input => vec![
                on("AutoMapOnJoyChange", "1"),
                pref("OnlyDedicatedMenuButtons", pairs(&[("Use Gameplay Buttons", "0"), ("Only Dedicated Buttons", "1")]), "0"),
                pref("DelayedBack", pairs(&[("Instant", "0"), ("Hold", "1")]), "1"),
                on("AllowHoldForOptions", "1"),
                pref("ThreeKeyNavigation", pairs(&[("Five Key Menu", "0"), ("Three Key Menu", "1")]), "0"),
                pref("MusicWheelSwitchSpeed", pairs(&[("Slow", "5"), ("Normal", "15"), ("Fast", "25"), ("Really Fast", "30")]), "15"),
                pref("InputDebounceTime", numbers(0, 50, 0.001, |v| format!("{:.0}ms", v * 1000.0)), "0"),
                pref("ScrollDebounceTime", numbers(0, 50, 0.001, |v| format!("{:.0}ms", v * 1000.0)), "0"),
                on("AxisFix", "0"),
                on("AllowStartToGiveUp", "1"),
                on("ForceNoDoubleSetup", "0"),
                on("DisableWindowsKey", "1"),
                on("FixKeyboardLayout", "0"),
            ],
            Page::BgFit => vec![pref("BackgroundFitMode", pairs(BG_FIT), "CoverPreserve")],
            Page::Appearance => {
                let languages = crate::settings::language_list(&self.cfg).to_vec();
                let skins = self.cfg.noteskins.iter().map(|n| (n.clone(), n.clone())).collect();
                vec![
                    pref("Language", languages, "en"),
                    pref("Announcer", std::iter::once(("Off".to_string(), String::new())).chain(crate::config::list_dirs(&self.cfg.game_dir.join("Announcers")).into_iter().map(|n| (n.clone(), n))).collect(), ""),
                    pref("Theme", crate::look::LOOKS.iter().map(|l| (l.name.to_string(), l.name.to_string())).collect(), "comp"),
                    pref("DefaultNoteSkin", skins, "default"),
                    on("FullTapExplosions", "1"),
                    pref("NoGlow", pairs(&[("Off", "1"), ("On", "0")]), "0"),
                    pref("BGBrightness", numbers(0, 10, 0.1, |v| format!("{:.0}%", v * 100.0)), "0.2"),
                    pref("BackgroundFitMode", pairs(BG_FIT), "CoverPreserve"),
                ]
            }
            Page::Interface => vec![on("Center1Player", "1"), pref("MusicWheelUsesSections", pairs(&[("Never", "0"), ("Always", "1"), ("Title Only", "2")]), "1"), on("ShowLyrics", "1"), pref("ShowNativeLanguage", pairs(&[("Romanization", "0"), ("Native Language", "1")]), "1"), on("UseMidGrades", "0")],
            Page::Overscan => {
                let px = || numbers(-100, 100, 1.0, |v| format!("{v:.0}"));
                vec![pref("CenterImageTranslateX", px(), "0"), pref("CenterImageTranslateY", px(), "0"), pref("CenterImageAddWidth", px(), "0"), pref("CenterImageAddHeight", px(), "0")]
            }
            Page::Advanced => vec![
                pref("TimingWindowScale", pairs(&[("4", "1.000000"), ("5", "0.840000"), ("6", "0.660000"), ("7", "0.500000"), ("8", "0.330000"), ("JUSTICE", "0.200000")]), "1.0"),
                named("LifeDifficulty", "LifeDifficultyScale", pairs(&[("1", "1.600000"), ("2", "1.400000"), ("3", "1.200000"), ("4", "1.000000"), ("5", "0.800000"), ("6", "0.600000"), ("7", "0.330000")]), "1.0", Store::Pref),
                pref("MinTNSToHideNotes", pairs(&[("Miss", "Miss"), ("Bad", "W5"), ("Good", "W4"), ("Great", "W3"), ("Perfect", "W2"), ("Marvelous", "W1")]), "W3"),
                on("SortBySSRNormPercent", "0"),
                on("EasterEggs", "1"),
                on("MultiToasty", "1"),
                on("FastLoad", "1"),
                on("LiftsOnOsuHolds", "0"),
                on("ReplaysUseScoreMods", "1"),
                on("ReplaysShowOffsets", "0"),
                on("EnablePitchRates", "1"),
                on("PackProgressInWheel", "1"),
                on("EnableMinidumpUpload", "0"),
                on("AllowSongDeletion", "0"),
                named("DiscordRPC", "EnableDiscord", off_on(), "1", Store::Pref),
            ],
            Page::Profiles => self.profiles.iter().map(|p| Row { title: p.display_name.clone(), explain: format!("{} plays. Enter plays with this profile.", p.plays), kind: Kind::Profile(p.id.clone()) }).collect(),
            Page::TestInput | Page::Sync => Vec::new(),
        }
    }

    /// The choice a value row is on.
    fn option_at(&self, store: Store, key: &str, choices: &[(String, String)], d: &str) -> usize {
        let now = match store {
            Store::Resolution => format!("{}x{}", self.cfg.prefs.display_width, self.cfg.prefs.display_height),
            Store::Theme => match self.cfg.overrides.theme.get(key) {
                Some(v) => v.clone(),
                None => match crate::config::THEME_DEFAULTS.iter().find(|t| t.0 == key).map(|_| self.cfg.theme_num(key)) {
                    Some(v) => if v != 0.0 { "true" } else { "false" }.into(),
                    None => d.into(),
                },
            },
            _ => self.cfg.prefs.raw.get(key).map(|v| v.trim().to_string()).unwrap_or_else(|| d.into()),
        };
        choice_of(choices, &now)
    }

    fn set_option(&mut self, store: Store, key: &'static str, value: &str) {
        match store {
            Store::Pref => self.cfg.set_pref(key, value),
            Store::Theme => self.cfg.set_theme(key, value),
            Store::Resolution => {
                if let Some((w, h)) = value.split_once('x') {
                    self.cfg.set_pref("DisplayWidth", w);
                    self.cfg.set_pref("DisplayHeight", h);
                }
            }
            Store::Game => {
                self.cfg.set_game(value);
                self.reload_profile();
            }
        }
        self.setting_changed(key);
    }

    /// The profile or the game changed: its scores, ratings and lists.
    pub(super) fn reload_profile(&mut self) {
        self.profiles = crate::config::profile::list_profiles(&self.cfg.save_dir, &self.cfg.prefs.current_game);
        self.scores = crate::scores::ScoreDb::load(&self.cfg);
        self.col = crate::collections::Collections::load(&self.cfg);
        self.stats = crate::stats::Store::new();
        self.online = Online::new(OnlineConfig::from_cfg(&self.cfg));
        self.online.start();
        self.current = None;
        self.load_failed = None;
        self.build_rows();
    }

    pub(super) fn options(&mut self, page: Page) -> Next {
        if self.opts.of != Some(page) {
            self.opts = Options { of: Some(page), ..Default::default() };
            self.stop_preview();
        }
        self.backdrop();
        let next = match page {
            Page::TestInput => self.test_input(),
            Page::Sync => self.calibrate(),
            _ => self.option_page(page),
        };
        if next.is_some() {
            self.opts.of = None;
        }
        next
    }

    /// What lies behind the options, help and downloader screens.
    pub(super) fn backdrop(&self) {
        let ui = &self.ui;
        let (back, arrows) = match ui.look.kind {
            Kind_::Comp => (ui::hex(0x0b0b0c), ui::hex(0x1c1c1d)),
            Kind_::Rebirth => (ui::hex(0x333333), ui::hex(0x262626)),
            Kind_::TilDeath => return ui.rect(0.0, 0.0, ui.w(), 1080.0, ui::hex(0x0a0a0a)),
        };
        ui.rect(0.0, 0.0, ui.w(), 1080.0, back);
        looks::arrows(ui, 0.0, arrows);
    }

    fn option_page(&mut self, page: Page) -> Next {
        let rows = self.option_rows(page);
        // below the rows comes Exit
        let n = rows.len() + 1;
        let menu = rows.iter().all(|r| matches!(r.kind, Kind::Go(_) | Kind::Profile(_)));
        let visible = if menu { 10 } else { 8 };
        let w = self.ui.w();
        let k = w / 1920.0;
        let (top, step) = if menu { (209.0, 62.0) } else { (209.0, 79.5) };
        let km = self.cfg.keymap.clone();
        let o = &mut self.opts;
        let wheel = mouse_wheel().1;
        if repeat(&[vec![KeyCode::Up], km.menu_up.clone()].concat()) || wheel > 0.0 {
            o.cursor = if wheel > 0.0 { o.cursor.saturating_sub(1) } else { (o.cursor + n - 1) % n };
        }
        if repeat(&[vec![KeyCode::Down], km.menu_down.clone()].concat()) || wheel < 0.0 {
            o.cursor = if wheel < 0.0 { (o.cursor + 1).min(n - 1) } else { (o.cursor + 1) % n };
        }
        o.cursor = o.cursor.min(n - 1);
        let turn = repeat(&[vec![KeyCode::Right], km.menu_right.clone()].concat()) as i32 - repeat(&[vec![KeyCode::Left], km.menu_left.clone()].concat()) as i32;
        let last_row = o.cursor.min(rows.len().saturating_sub(1));
        o.scroll = o.scroll.clamp((last_row + 1).saturating_sub(visible), last_row);
        let scroll = o.scroll;
        let shown = rows.len().min(visible);
        let exit_y = top + step * if menu { shown as f32 } else { 7.95f32.min(shown as f32 + 0.2) };
        // what each row's line shows: (text, x, width, choice)
        let td = self.ui.look.kind == Kind_::TilDeath;
        let size = if td { 41.0 } else { 30.0 };
        let vs = if td { 32.0 } else { 26.0 };
        let mut pick: Option<(usize, i32, Option<usize>)> = None;
        let moved = mouse_delta_position().length() > 0.0;
        let click = is_mouse_button_pressed(MouseButton::Left);
        for slot in 0..shown {
            let i = slot + scroll;
            let y = top + slot as f32 * step;
            if self.ui.hover(if menu { w * 0.25 } else { 280.0 * k }, y - step / 2.0, if menu { w * 0.5 } else { w - 300.0 * k }, step) {
                if moved || click {
                    self.opts.cursor = i;
                }
                if click && menu {
                    pick = Some((i, 1, None));
                }
            }
        }
        if self.ui.hover(w / 2.0 - 70.0, exit_y - 20.0, 140.0, 40.0) {
            if moved || click {
                self.opts.cursor = n - 1;
            }
            if click {
                return Some(Some(page.parent()));
            }
        }
        let cursor = self.opts.cursor;
        let ui = &self.ui;
        let grey = ui::hex(0x8a8a8a);
        for slot in 0..shown {
            let i = slot + scroll;
            let (r, y, on) = (&rows[i], top + slot as f32 * step, i == cursor);
            let color = if on { WHITE } else { grey };
            let title = r.title.to_uppercase();
            let Kind::Value(store, key, choices, d) = &r.kind else {
                let mine = matches!(&r.kind, Kind::Profile(id) if *id == self.cfg.profile.id);
                ui.text_ex(&title, w / 2.0, y, size, if mine && !on { ui.accent } else { color }, Align::Center, Some(w * 0.7), false);
                continue;
            };
            let (tx, tw) = (457.0 * k, 260.0 * k);
            for (li, line) in wrap(ui, &title, size * 0.85, tw, 2).iter().enumerate() {
                let dy = if ui.measure(&title, size * 0.85, false) > tw { (li as f32 - 0.5) * size * 0.85 } else { 0.0 };
                ui.text_ex(line, tx, y + dy, size * 0.85, color, Align::Center, Some(tw), false);
            }
            let at = self.option_at(*store, key, choices, d);
            let x0 = 640.0 * k;
            let gap = 34.0;
            let total: f32 = choices.iter().map(|c| ui.measure(&c.0, vs, false) + gap).sum();
            // all of them if they fit, else the one it's on
            let list: Vec<(usize, &str)> = if total < w - x0 - 40.0 { choices.iter().enumerate().map(|(i, c)| (i, c.0.as_str())).collect() } else { vec![(at, choices[at].0.as_str())] };
            let alone = list.len() == 1 && choices.len() > 1;
            let mut x = x0 + if alone { 30.0 } else { 0.0 };
            for (ci, label) in list {
                let cw = ui.measure(label, vs, false).max(12.0);
                let hot = ui.hover(x - gap / 2.0, y - step / 2.0, cw + gap, step);
                if ci == at {
                    if on {
                        ui.rect(x - 10.0, y - 22.0, cw + 20.0, 42.0, ui::hex(0x0aa8d4));
                    }
                    ui.rect(x - 10.0, y + 20.0, cw + 20.0, 6.0, ui::hex(0x0aa8d4));
                }
                ui.text_ex(label, x, y, vs, if on || hot { WHITE } else { grey }, Align::Left, None, false);
                if alone {
                    let a = if on { WHITE } else { grey };
                    ui.text_ex("<", x - 34.0, y, vs, a, Align::Left, None, false);
                    ui.text_ex(">", x + cw + 20.0, y, vs, a, Align::Left, None, false);
                    if ui.clicked(x - 60.0, y - step / 2.0, 52.0, step) {
                        pick = Some((i, -1, None));
                    } else if ui.clicked(x - 8.0, y - step / 2.0, cw + 80.0, step) {
                        pick = Some((i, 1, None));
                    }
                } else if hot && click {
                    pick = Some((i, 0, Some(ci)));
                }
                x += cw + gap;
            }
        }
        if rows.len() > shown {
            let h = step * shown as f32;
            let a = scroll as f32 / (rows.len() - shown) as f32;
            ui.rect(w - 24.0, top - step / 2.0 + a * (h - 70.0), 6.0, 70.0, alpha(WHITE, 0.4));
        }
        ui.text_ex("Exit", w / 2.0, exit_y, size * 0.75, if cursor == n - 1 { WHITE } else { grey }, Align::Center, None, false);
        if let Some(r) = rows.get(cursor) {
            let (y, s) = (if menu { 914.0 } else { 905.0 }, if td { 41.0 } else { 33.0 });
            for (i, l) in wrap(ui, &r.explain, s, w * 0.68, 4).iter().enumerate() {
                ui.text_ex(l, w / 2.0, y + i as f32 * s * 1.1, s, WHITE, Align::Center, None, false);
            }
        }
        match rows.get(cursor).map(|r| &r.kind) {
            Some(Kind::Value(store, key @ "DefaultNoteSkin", choices, d)) if !choices.is_empty() => {
                let name = choices[self.option_at(*store, key, choices, d)].1.clone();
                use crate::skin_preview::{H, W};
                self.opts.preview.draw(&self.ui, &self.cfg, &name, w - W - 40.0, 1080.0 - H - 30.0);
            }
            _ => self.opts.preview.hide(),
        }
        if self.back_pressed() {
            return Some(Some(page.parent()));
        }
        if self.ok_pressed() {
            if cursor == n - 1 {
                return Some(Some(page.parent()));
            }
            pick = Some((cursor, 1, None));
        } else if turn != 0 && cursor < rows.len() && !menu {
            pick = Some((cursor, turn, None));
        }
        let (i, by, choice) = pick?;
        match &rows[i].kind {
            Kind::Go(s) => Some(Some(*s)),
            Kind::Profile(id) => {
                self.cfg.set_profile(id);
                self.reload_profile();
                self.toast(format!("Playing as {}", self.cfg.profile.display_name), false);
                None
            }
            Kind::Value(store, key, choices, d) => {
                let at = self.option_at(*store, key, choices, d);
                let to = choice.unwrap_or((at as i32 + by * if ctrl() { 10 } else { 1 }).rem_euclid(choices.len() as i32) as usize);
                if to != at {
                    self.set_option(*store, key, &choices[to].1.clone());
                }
                None
            }
        }
    }

    /// ScreenTestInput: what is held, and what it's bound to.
    fn test_input(&mut self) -> Next {
        let ui = &self.ui;
        let w = ui.w();
        ui.text_ex(self.lang.get("OptionTitles", "Test Input", "Test Input"), w / 2.0, 90.0, 60.0, WHITE, Align::Center, None, false);
        let km = &self.cfg.keymap;
        let mut held: Vec<KeyCode> = get_keys_down().into_iter().collect();
        held.sort_by_key(|k| *k as u32);
        let names = ["Left", "Down", "Up", "Right"];
        let bound = |k: KeyCode| {
            let mut v: Vec<String> = km.lanes.iter().enumerate().filter(|(_, l)| l.contains(&k)).map(|(i, _)| names.get(i).filter(|_| km.lanes.len() == 4).map_or(format!("Column {}", i + 1), |n| n.to_string())).collect();
            for (n, keys) in [("Start", &km.start), ("Back", &km.back), ("MenuUp", &km.menu_up), ("MenuDown", &km.menu_down), ("MenuLeft", &km.menu_left), ("MenuRight", &km.menu_right), ("EffectUp", &km.effect_up), ("EffectDown", &km.effect_down), ("RestartGameplay", &km.restart)] {
                if keys.contains(&k) {
                    v.push(n.into());
                }
            }
            if v.is_empty() { "not mapped".into() } else { v.join(", ") }
        };
        let mut lines: Vec<String> = held.iter().map(|k| format!("Key {k:?}  -  {}", bound(*k))).collect();
        for (n, b) in [("left", MouseButton::Left), ("right", MouseButton::Right), ("middle", MouseButton::Middle)] {
            if is_mouse_button_down(b) {
                lines.push(format!("Mouse {n} button"));
            }
        }
        if lines.is_empty() {
            lines.push("Press any key".into());
        }
        for (i, l) in lines.iter().take(14).enumerate() {
            ui.text_ex(l, w / 2.0, 220.0 + i as f32 * 48.0, 36.0, WHITE, Align::Center, None, false);
        }
        // the lanes light up
        let n = km.lanes.len().max(1);
        for (i, l) in km.lanes.iter().enumerate() {
            let x = w / 2.0 + (i as f32 - n as f32 / 2.0) * 110.0;
            ui.rect(x + 5.0, 900.0, 100.0, 40.0, if l.iter().any(|k| is_key_down(*k)) { ui.accent } else { alpha(WHITE, 0.12) });
        }
        ui.text_ex("Escape goes back", w / 2.0, 1000.0, 30.0, ui::hex(0x8a8a8a), Align::Center, None, false);
        // Back is also a key to test, so only Escape leaves
        is_key_pressed(KeyCode::Escape).then(|| Some(Page::TestInput.parent()))
    }

    /// Calibrate Audio Sync: tap along to clicks; the average is the offset.
    fn calibrate(&mut self) -> Next {
        if self.opts.sync.is_none() {
            let file = crate::config::overrides::data_dir().join("sync.wav");
            let vol = self.cfg.prefs.menu_music_volume().max(0.1);
            let started = std::fs::create_dir_all(crate::config::overrides::data_dir()).and_then(|_| std::fs::write(&file, click_track())).map_err(anyhow::Error::from).and_then(|_| match self.audio.as_mut() {
                Some(a) => a.play(&file, 1.0, 0.0, 0.0, vol),
                None => anyhow::bail!("no audio output"),
            });
            match started {
                Ok(t) => self.opts.sync = Some((t, Vec::new())),
                Err(e) => {
                    self.toast(format!("{e:#}"), true);
                    return Some(Some(Page::Sync.parent()));
                }
            }
        }
        let over = self.audio.as_ref().is_some_and(|a| a.finished());
        let tapped = self.cfg.keymap.lanes.iter().any(|l| pressed(l)) || is_key_pressed(KeyCode::Space);
        let restart = is_key_pressed(KeyCode::Delete);
        let save = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
        let leave = is_key_pressed(KeyCode::Escape);
        let Some((t0, taps)) = self.opts.sync.as_mut() else { return None };
        let now = t0.elapsed().as_secs_f32();
        if tapped && !over {
            taps.push(now - (now / BEAT).round() * BEAT);
        }
        let found = sync_offset(taps);
        let count = taps.len();
        let last = taps.last().copied();
        let ui = &self.ui;
        let w = ui.w();
        ui.text_ex(self.lang.get("OptionTitles", "Calibrate Machine Sync", "Calibrate Audio Sync"), w / 2.0, 110.0, 60.0, WHITE, Align::Center, None, false);
        let beat = (now / BEAT).fract();
        ui.rect(w / 2.0 - 60.0, 250.0, 120.0, 120.0, alpha(ui.accent, (1.0 - beat).clamp(0.1, 1.0)));
        let off = self.cfg.prefs.global_offset_seconds;
        let mut lines = vec!["Tap any lane key or Space along with the clicks, by ear.".to_string(), format!("Global offset now: {off:.3}"), format!("Taps: {count}")];
        if let Some(l) = last {
            lines.push(format!("Last tap: {:+.0} ms", l * 1000.0));
        }
        lines.push(match found {
            Some((m, spread)) => format!("New offset: {m:.3}  (spread {:.0} ms)", spread * 1000.0),
            None => "Eight taps or more are needed.".into(),
        });
        if over {
            lines.push("The clicks are over.".into());
        }
        for (i, l) in lines.iter().enumerate() {
            ui.text_ex(l, w / 2.0, 470.0 + i as f32 * 56.0, 38.0, WHITE, Align::Center, None, false);
        }
        ui.text_ex("Enter saves the new offset  ·  Delete starts again  ·  Escape goes back", w / 2.0, 1000.0, 30.0, ui::hex(0x8a8a8a), Align::Center, None, false);
        if restart {
            self.opts.sync = None;
        }
        let done = save && found.is_some();
        if let (true, Some((m, _))) = (done, found) {
            self.cfg.set_pref("GlobalOffsetSeconds", format!("{m:.3}"));
            self.toast(format!("Global offset set to {m:.3}"), false);
        }
        if done || leave {
            self.stop_preview();
            return Some(Some(Page::Sync.parent()));
        }
        None
    }
}

use crate::look::Kind as Kind_;

const BG_FIT: &[(&str, &str)] = &[("Stretch", "CoverDistort"), ("Crop", "CoverPreserve"), ("Letterbox", "FitInside"), ("Avoid Letter", "FitInsideAvoidLetter"), ("Avoid Pillar", "FitInsideAvoidPillar")];

/// The choice with this value: the same text, else the nearest number, else
/// the first.
fn choice_of(choices: &[(String, String)], now: &str) -> usize {
    if let Some(i) = choices.iter().position(|c| c.1.eq_ignore_ascii_case(now)) {
        return i;
    }
    let Ok(v) = now.parse::<f32>() else { return 0 };
    let far = |c: &(String, String)| c.1.parse::<f32>().map_or(f32::MAX, |x| (x - v).abs());
    (0..choices.len()).min_by(|&a, &b| far(&choices[a]).total_cmp(&far(&choices[b]))).unwrap_or(0)
}

/// Mean and spread of the taps without the stray ones; None: too few.
fn sync_offset(taps: &[f32]) -> Option<(f32, f32)> {
    if taps.len() < 8 {
        return None;
    }
    let mut v = taps.to_vec();
    v.sort_by(f32::total_cmp);
    let mid = v[v.len() / 2];
    v.retain(|t| (t - mid).abs() < 0.06);
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    let var = v.iter().map(|t| (t - mean).powi(2)).sum::<f32>() / v.len() as f32;
    Some((mean, var.sqrt()))
}

/// Two minutes of clicks BEAT apart, the first at 0, as a WAV file.
fn click_track() -> Vec<u8> {
    const RATE: u32 = 22050;
    let n = RATE as usize * 120;
    let per = (RATE as f32 * BEAT) as usize;
    let mut pcm = Vec::with_capacity(n * 2);
    for i in 0..n {
        let t = (i % per) as f32 / RATE as f32;
        // every fourth one higher
        let f = if (i / per) % 4 == 0 { 1600.0 } else { 1000.0 };
        let v = (t * f * std::f32::consts::TAU).sin() * (-t * 90.0).exp();
        pcm.extend(((v * 24000.0) as i16).to_le_bytes());
    }
    let mut out = Vec::with_capacity(pcm.len() + 44);
    out.extend(b"RIFF");
    out.extend((36 + pcm.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend((pcm.len() as u32).to_le_bytes());
    out.extend(pcm);
    out
}

/// Text in lines of at most `w` units, `max` of them.
pub(super) fn wrap(ui: &Ui, text: &str, size: f32, w: f32, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && ui.measure(&longer, size, false) > w {
                out.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = longer;
            }
        }
        out.push(line);
    }
    out.truncate(max);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_finds_its_choice() {
        let c = pairs(&[("4", "1.000000"), ("5", "0.840000"), ("6", "0.660000")]);
        assert_eq!([choice_of(&c, "0.84"), choice_of(&c, "0.840000"), choice_of(&c, "x")], [1, 1, 0]);
        assert_eq!(choice_of(&same(&["a", "B"]), "b"), 1);
    }

    #[test]
    fn taps_give_an_offset_without_strays() {
        assert_eq!(sync_offset(&[0.02; 7]), None);
        let mut t = vec![0.02; 12];
        t.push(0.2);
        let (m, spread) = sync_offset(&t).unwrap();
        assert!((m - 0.02).abs() < 1e-4 && spread < 1e-3);
        let wav = click_track();
        assert_eq!((&wav[..4], wav.len()), (&b"RIFF"[..], 44 + 22050 * 120 * 2));
    }
}
