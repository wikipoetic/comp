//! The menus, laid out like comp (Themes/comp): the title screen with its
//! side panel and profile cards, song select with the top bar, the wheel and
//! the song panel, a pack downloader and a settings page. One window; it
//! hands off to gameplay and comes back to song select.
//!
//! Layout numbers are comp's, in 1080p units (see ui.rs).

use crate::audio::Audio;
use crate::chart::{Song, DIFFICULTY_ORDER};
use crate::config::{GameConfig, Profile};
use crate::downloads::{self, DownloadPrefs, Downloader, JobState, PackInfo};
use crate::game;
use crate::library::Library;
use crate::look::Kind;
use crate::looks;
use crate::online::{Fetch, Online, OnlineConfig};
use crate::plugins::{self, Hook, Plugins};
use crate::ui::{self, alpha, diff_color, diff_short, spaced, Align, Ui, BASE, DIM, FAINT, GOOD, BAD, LINE, SURFACE, SURFACE2, TEXT};
use anyhow::Result;
use macroquad::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

mod assets;
mod bundles;
mod colors;
mod help;
mod lang;
mod options;
mod packs;
mod search;
mod select;
mod tabs;
mod title;
mod wheel;

use select::{Ask, Popup};
pub use wheel::WheelBox;
use wheel::{Section, Sort, Wheel, SORTS};

const COMP_VERSION: &str = "0.1.0";

/// A chart of one of the steps types the wheel lists.
fn is_shown(shown: &[&str], steps_type: &str) -> bool {
    shown.iter().any(|st| steps_type.eq_ignore_ascii_case(st))
}

// song select (ScreenSelectMusic decorations/default.lua)
const TOP: f32 = 110.0;
const PAD: f32 = 28.0;
const ITEM_H: f32 = 84.0;

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Title,
    Select,
    Downloads,
    Settings,
    Dans,
    Lookup,
    Stats,
    Profile,
    Keybinds,
    Theme,
    Import,
    Discord,
    SkinEditor,
    Customize,
    /// a plugin's page (App::page)
    Plugin,
    /// search and filters beside the wheel
    Search,
    /// the title screen's options and their pages
    Options(options::Page),
    Bundles,
    Help,
    Colors,
    Assets,
}

impl Screen {
    /// The wheel stands beside it, so its music goes on.
    fn has_wheel(self) -> bool {
        matches!(self, Screen::Select | Screen::Settings | Screen::Downloads | Screen::Plugin | Screen::Search | Screen::Assets)
    }

    /// What plugins know it by.
    fn name(self) -> &'static str {
        match self {
            Screen::Title => "title",
            Screen::Select => "select",
            Screen::Downloads => "downloads",
            Screen::Settings => "settings",
            Screen::Dans => "dans",
            Screen::Lookup => "lookup",
            Screen::Stats => "stats",
            Screen::Profile => "profile",
            Screen::Keybinds => "keybinds",
            Screen::Theme => "theme",
            Screen::Import => "import",
            Screen::Discord => "discord",
            Screen::SkinEditor => "skin",
            Screen::Customize => "customize",
            Screen::Plugin => "plugin",
            Screen::Search => "search",
            Screen::Options(_) => "options",
            Screen::Bundles => "bundles",
            Screen::Help => "help",
            Screen::Colors => "colors",
            Screen::Assets => "assets",
        }
    }
}

/// comp's nav: label and the screen it opens (None: handled in top_bar)
const NAV: [(&str, Option<Screen>); 9] = [
    ("Play", Some(Screen::Select)),
    ("Search", Some(Screen::Search)),
    ("Dans", Some(Screen::Dans)),
    ("Stats", Some(Screen::Stats)),
    ("Profile", Some(Screen::Profile)),
    ("Lookup", Some(Screen::Lookup)),
    ("Downloads", Some(Screen::Downloads)),
    ("Settings", Some(Screen::Settings)),
    ("Exit", None),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Pack(usize),
    Song(usize),
}

/// One dance-single chart of the current song, worked out once.
struct ChartInfo {
    index: usize,
    radar: select::Radar,
    key: String,
    /// seconds at 1.0x, first to last note
    length: f32,
    notes: usize,
    /// rows for the density graph (GetCDGraphVectors)
    density: crate::nps::NoteRows,
    /// MSD at 0.7x..2.0x (library::msd_at)
    msd: Vec<[f32; 8]>,
}

/// The song under the cursor, parsed.
struct Current {
    dir: PathBuf,
    song: Song,
    /// easiest first
    charts: Vec<ChartInfo>,
    cdtitle: Option<PathBuf>,
}

/// Dan badges by file.
type Badges = HashMap<PathBuf, Texture2D>;

/// The wheel's pictures: by song, and by section.
#[derive(Default)]
struct Banners {
    songs: HashMap<usize, Texture2D>,
    packs: HashMap<usize, Texture2D>,
}

struct App {
    cfg: GameConfig,
    online: Online,
    lib: Library,
    dl: Downloader,
    ui: Ui,
    screen: Screen,
    profiles: Vec<Profile>,
    title_sel: usize,
    // song select
    search: crate::filter::Search,
    filters: crate::filter::Filters,
    /// tags a song needs, and ones that hide it
    tag_need: Vec<String>,
    tag_hide: Vec<String>,
    /// a playlist's name and its charts: only they are listed
    only_charts: Option<(String, HashSet<String>)>,
    sort: Sort,
    /// the wheel's folders, as sorted and filtered
    sections: Vec<Section>,
    /// the open folder's name
    open_pack: Option<String>,
    col: crate::collections::Collections,
    popup: Option<Popup>,
    /// each pack's own banner file, once looked for
    pack_pics: HashMap<String, Option<PathBuf>>,
    lang: lang::Lang,
    tabs: tabs::Tabs,
    rows: Vec<Row>,
    cursor: usize,
    /// smoothed wheel position (rows), follows `cursor`
    wheel_pos: f32,
    rows_built_at: f64,
    diff_pref: Option<String>,
    /// the song whose difficulty was picked by hand: the filters leave it
    picked_for: Option<PathBuf>,
    rate: f32,
    autoplay: bool,
    /// practice mode for the next play (F7)
    practice: bool,
    moved_at: f64,
    current: Option<Current>,
    load_failed: Option<(PathBuf, String)>,
    audio: Option<Audio>,
    preview_for: Option<PathBuf>,
    preview_until: f64,
    set_panel: crate::settings::Settings,
    scores: crate::scores::ScoreDb,
    // downloads
    packs: packs::Packs,
    /// where the pack downloader goes back to
    packs_from: Screen,
    keys_from: Screen,
    bundles: bundles::Bundles,
    help: help::Help,
    colors: colors::Colors,
    assets: assets::Assets,
    search_panel: search::SearchPanel,
    opts: options::Options,
    /// 'Til Death's help over song select (F12)
    tips_open: bool,
    toasts: Vec<(String, f64, bool)>,
    /// a score clicked in the list: watch its replay next frame
    watch_req: std::cell::Cell<Option<String>>,
    /// a difficulty chip clicked: pick that chart next frame
    chip_req: std::cell::Cell<Option<usize>>,
    /// the rate clicked: set it next frame
    rate_req: std::cell::Cell<Option<f32>>,
    msd_src: crate::library::MsdSource,
    dans: crate::dans::Dans,
    /// typing goes to the search (else bound keys move the wheel)
    search_typing: bool,
    /// Up Up / Down Down: the last direction and when
    diff_tap: Option<(i32, f64)>,
    /// the Dans and Lookup tabs (dans_screen.rs, lookup.rs)
    dan_view: crate::dans_screen::DanView,
    lookup: crate::lookup::LookupView,
    /// the Stats and Profile tabs (stats.rs, stats_screen.rs, profile_screen.rs)
    stats: crate::stats::Store,
    stats_view: crate::stats_screen::StatsScreen,
    profile_view: crate::profile_screen::ProfileScreen,
    keybinds: crate::keybinds::KeybindView,
    theme_view: crate::comp_theme::ThemeView,
    import_view: crate::import_screen::ImportView,
    discord_view: crate::discord_screen::DiscordView,
    skin_editor: crate::skin_editor::SkinEditor,
    /// when the Discord presence was last built (at most twice a second)
    discord_at: f64,
    snow: crate::comp_theme::Snow,
    plugins: Plugins,
    /// whose page Screen::Plugin shows
    page: usize,
    /// where Customize Playfield goes back to
    customize_from: Screen,
    /// this frame's player dan ("7th+ (7.23)") and the dan badges the
    /// bars and panels draw (the player's, the selected chart's)
    frame_dan: Option<(String, PathBuf)>,
    frame_badges: Badges,
}

pub fn run(cfg: GameConfig) -> Result<()> {
    crate::stats::start_runtime(&cfg.save_dir);
    let conf = game::window_conf(&cfg, "comp \u{2014} until failure".to_string());
    macroquad::Window::from_config(conf, async move {
        if let Err(e) = main_loop(cfg).await {
            eprintln!("error: {e:#}");
        }
    });
    Ok(())
}

async fn main_loop(cfg: GameConfig) -> Result<()> {
    let online = Online::new(OnlineConfig::from_cfg(&cfg));
    online.start();
    let lib = Library::scan(&cfg);
    let dl = Downloader::new(DownloadPrefs::from_cfg(&cfg));
    let mut ui = Ui::new(crate::settings::accent_of(&cfg).unwrap_or_else(|| ui::accent_from_save(&cfg.save_dir)));
    ui.set_theme(&cfg);
    let profiles = crate::config::profile::list_profiles(&cfg.save_dir, &cfg.prefs.current_game);
    let scores = crate::scores::ScoreDb::load(&cfg);
    let cfg_for_app = cfg.clone();
    let mut app = App {
        scores,
        diff_pref: cfg.profile.last_difficulty.clone(),
        picked_for: None,
        title_sel: 0,
        profiles,
        cfg,
        online,
        lib,
        dl,
        ui,
        // ETTERNA_RS_SCREEN=select|settings|downloads opens straight on that screen (for checks)
        screen: match std::env::var("ETTERNA_RS_SCREEN").unwrap_or_default().as_str() {
            "select" => Screen::Select,
            "settings" => Screen::Settings,
            "downloads" => Screen::Downloads,
            "dans" => Screen::Dans,
            "lookup" => Screen::Lookup,
            "stats" => Screen::Stats,
            "profile" => Screen::Profile,
            "keybinds" => Screen::Keybinds,
            "theme" => Screen::Theme,
            "import" => Screen::Import,
            "discord" => Screen::Discord,
            "skin" => Screen::SkinEditor,
            "customize" => Screen::Customize,
            "plugin" => Screen::Plugin,
            "search" => Screen::Search,
            "options" => Screen::Options(options::Page::from_env()),
            "bundles" => Screen::Bundles,
            "help" => Screen::Help,
            "colors" => Screen::Colors,
            "assets" => Screen::Assets,
            _ => Screen::Title,
        },
        search: Default::default(),
        filters: Default::default(),
        tag_need: Vec::new(),
        tag_hide: Vec::new(),
        only_charts: None,
        sort: Sort::Group,
        sections: Vec::new(),
        open_pack: None,
        col: crate::collections::Collections::load(&cfg_for_app),
        popup: None,
        pack_pics: HashMap::new(),
        lang: Default::default(),
        tabs: Default::default(),
        rows: Vec::new(),
        cursor: 0,
        wheel_pos: 0.0,
        rows_built_at: -1.0,
        rate: 1.0,
        autoplay: false,
        practice: false,
        moved_at: 0.0,
        current: None,
        load_failed: None,
        audio: Audio::new().ok(),
        preview_for: None,
        preview_until: 0.0,
        set_panel: crate::settings::Settings::new(),
        packs: Default::default(),
        packs_from: Screen::Select,
        keys_from: Screen::Settings,
        bundles: Default::default(),
        help: Default::default(),
        colors: Default::default(),
        assets: Default::default(),
        search_panel: Default::default(),
        opts: Default::default(),
        tips_open: false,
        toasts: Vec::new(),
        watch_req: Default::default(),
        chip_req: Default::default(),
        rate_req: Default::default(),
        msd_src: crate::library::MsdSource::new(&cfg_for_app),
        dans: crate::dans::Dans::load(&cfg_for_app),
        search_typing: false,
        diff_tap: None,
        dan_view: crate::dans_screen::DanView::new(),
        lookup: crate::lookup::LookupView::new(),
        stats: crate::stats::Store::new(),
        stats_view: crate::stats_screen::StatsScreen::new(),
        profile_view: crate::profile_screen::ProfileScreen::new(),
        keybinds: crate::keybinds::KeybindView::new(),
        theme_view: crate::comp_theme::ThemeView::new(),
        import_view: crate::import_screen::ImportView::new(),
        discord_view: crate::discord_screen::DiscordView::new(),
        skin_editor: crate::skin_editor::SkinEditor::new(),
        discord_at: -1.0,
        snow: crate::comp_theme::Snow::new(),
        plugins: Plugins::load(&cfg_for_app),
        page: 0,
        customize_from: Screen::Settings,
        frame_dan: None,
        frame_badges: Badges::new(),
    };
    app.set_panel.set_plugins(&app.plugins.list);
    app.lang.update(&app.cfg);
    app.col.check_goals(&app.scores);
    app.build_rows();
    loop {
        app.ui.begin();
        let loaded_more = app.lib.poll();
        if loaded_more && (get_time() - app.rows_built_at > 0.5 || !app.lib.loading()) {
            app.build_rows();
        }
        app.take_installed();
        // comp's system layer: chart dans come in, played charts and the
        // library get rated (gameplay runs inside select, so menus only)
        app.stats.ensure(&app.cfg, &app.scores, &app.lib);
        let stats = app.stats.data();
        // Etterna.xml's PlayerRating is only what the game saved last: every
        // screen shows the one the stats work out from the scores
        if let Some(r) = stats.as_ref().map(|d| d.rating[0]).filter(|r| *r > 0.0) {
            if app.cfg.profile.player_rating != Some(r) {
                app.cfg.profile.player_rating = Some(r);
            }
        }
        // its play counts too: they miss Etterna's scores and the port's own
        if let Some(s) = stats.as_ref().map(|d| &d.summary) {
            let id = app.cfg.profile.id.clone();
            for p in app.profiles.iter_mut().filter(|p| p.id == id).chain([&mut app.cfg.profile]) {
                (p.plays, p.taps, p.gameplay_seconds) = (s.plays as u64, s.arrows, s.seconds as u64);
            }
        }
        app.dans.tick(&app.lib, stats);
        app.load_frame_badges();
        clear_background(app.ui.color(BASE));
        // the skin's snow, above the background and below every panel
        if crate::comp_theme::snow_on(&app.cfg, false) {
            app.snow.draw(1.0);
        }
        let next = match app.screen {
            Screen::Title => app.title(),
            Screen::Select => app.select().await?,
            Screen::Downloads => app.downloads().await,
            Screen::Settings => app.settings().await,
            Screen::Dans => app.dans_view(),
            Screen::Lookup => app.lookup_view(),
            Screen::Stats | Screen::Profile => app.comp_page(app.screen),
            Screen::Keybinds => app.keybinds_view(),
            Screen::Theme => app.theme_screen(),
            Screen::Import => app.import_screen(),
            Screen::Discord => app.discord_screen(),
            Screen::SkinEditor => app.skin_screen(),
            Screen::Customize => app.customize().await,
            Screen::Plugin => app.plugin_page().await,
            Screen::Search => app.search_screen().await,
            Screen::Options(p) => app.options(p),
            Screen::Bundles => app.bundles_screen(),
            Screen::Help => app.help_screen(),
            Screen::Colors => app.colors_screen(),
            Screen::Assets => app.assets_screen().await,
        };
        // the volume options are heard as they change; the sync clicks have
        // their own volume
        if let Some(a) = app.audio.as_ref().filter(|_| app.screen != Screen::Options(options::Page::Sync)) {
            a.set_volume(app.cfg.prefs.menu_music_volume());
        }
        app.discord_tick();
        app.plugins_tick();
        app.draw_toasts();
        match next {
            Some(None) => break,
            Some(Some(s)) => {
                if !s.has_wheel() {
                    app.stop_preview();
                }
                if app.screen == Screen::Import && s != Screen::Import {
                    app.import_view.leave();
                }
                // what was typed on the last screen isn't for this one
                clear_input_queue();
                if s == Screen::Downloads && app.screen != s {
                    app.packs_from = app.screen;
                }
                if s == Screen::Keybinds {
                    app.keys_from = app.screen;
                }
                app.screen = s;
            }
            None => {}
        }
        crate::ui::check_shot();
        crate::frame_limit::wait_menu(app.cfg.prefs.frame_limit);
        next_frame().await;
    }
    app.stop_preview();
    Ok(())
}

/// Some(None) = quit, Some(Some(s)) = go to s, None = stay.
type Next = Option<Option<Screen>>;

fn pressed(keys: &[KeyCode]) -> bool {
    keys.iter().any(|k| is_key_pressed(*k))
}

/// Pressed, or held past the repeat delay (one step every 40 ms).
pub fn repeat(keys: &[KeyCode]) -> bool {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local!(static HELD: RefCell<HashMap<KeyCode, (f64, f64)>> = RefCell::new(HashMap::new()));
    let now = get_time();
    HELD.with(|h| {
        let mut h = h.borrow_mut();
        let mut fire = false;
        for &k in keys {
            if is_key_pressed(k) {
                h.insert(k, (now, now));
                fire = true;
            } else if is_key_down(k) {
                if let Some((since, last)) = h.get_mut(&k) {
                    if now - *since > 0.35 && now - *last > 0.04 {
                        *last = now;
                        fire = true;
                    }
                }
            } else {
                h.remove(&k);
            }
        }
        fire
    })
}

fn ctrl() -> bool {
    is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl)
}

fn mmss(secs: f32) -> String {
    let s = secs.max(0.0) as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

impl App {
    fn ok_pressed(&self) -> bool {
        is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) || pressed(&self.cfg.keymap.start)
    }
    fn back_pressed(&self) -> bool {
        is_key_pressed(KeyCode::Escape) || pressed(&self.cfg.keymap.back)
    }
    fn keys(&self, base: KeyCode, extra: &[KeyCode]) -> Vec<KeyCode> {
        let mut k = vec![base];
        k.extend(extra.iter().copied());
        k
    }

    fn toast(&mut self, msg: impl Into<String>, bad: bool) {
        self.toasts.push((msg.into(), get_time(), bad));
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    /// SCREENMAN:SystemMessage-style notes, top right under the bar.
    fn draw_toasts(&mut self) {
        let now = get_time();
        self.toasts.retain(|t| now - t.1 < 4.0);
        let ui = &self.ui;
        let (w, x) = (430.0, ui.w() - PAD - 430.0);
        for (i, (msg, t, bad)) in self.toasts.iter().enumerate() {
            let a = ((4.0 - (now - t)) / 0.4).clamp(0.0, 1.0) as f32;
            let y = TOP + 14.0 + i as f32 * 52.0;
            ui.rect(x, y, w, 44.0, alpha(SURFACE2, 0.97 * a));
            ui.rect(x, y, 3.0, 44.0, alpha(if *bad { BAD } else { ui.accent }, a));
            ui.text_ex(msg, x + 16.0, y + 22.0, 15.0, alpha(TEXT, a), Align::Left, Some(w - 28.0), false);
        }
        // a running map import: comp's progress bar and first status line
        if let Some(p) = crate::import::status().filter(|p| p.running) {
            let y = TOP + 14.0 + self.toasts.len() as f32 * 52.0;
            let f = if p.sets_total > 0 { p.sets_done as f32 / p.sets_total as f32 } else { 0.0 };
            ui.rect(x, y, w, 44.0, alpha(SURFACE2, 0.97));
            ui.rect(x, y + 40.0, w * f, 4.0, ui.accent);
            ui.text_ex(&p.lines()[0], x + 16.0, y + 20.0, 15.0, TEXT, Align::Left, Some(w - 28.0), false);
        }
    }

    /// Finished downloads join the song list right away.
    fn take_installed(&mut self) {
        for dir in self.dl.take_installed() {
            let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if self.lib.add_pack(&self.cfg, &dir).is_some() {
                self.build_rows();
            }
            self.toast(format!("Installed {name}"), false);
        }
        // a finished map import: its new songs join the list
        if let Some(p) = crate::import::take_finished() {
            let root = crate::import::songs_dir();
            let added: usize = crate::import::GAMES.iter().map(|(pack, _)| self.lib.add_new_songs(&self.cfg, &root.join(pack))).sum();
            if added > 0 {
                self.build_rows();
            }
            let lines = p.lines();
            self.toast(format!("Imported {} sets ({} charts)", p.sets_imported, p.charts), false);
            for l in lines.iter().skip(2) {
                self.toast(l.clone(), l.contains("problems"));
            }
        }
    }

    // ------------------------------------------------------------ shared chrome

    /// comp's top bar: logo, wordmark, online status, nav tabs, profile card.
    fn top_bar(&mut self, active: Screen) -> Next {
        if active.has_wheel() && self.ui.look.kind != Kind::Comp {
            return self.wheel_bar(active);
        }
        let w = self.ui.w();
        let mut next = None;
        let nav = looks::nav_box(&self.ui, NAV.len(), TOP);
        let nav_w = nav.w;
        for (i, (label, _)) in NAV.iter().enumerate() {
            let x = nav.x + i as f32 * nav_w;
            if !self.ui.clicked(x, nav.y, nav_w, nav.h) {
                continue;
            }
            match NAV[i].1 {
                Some(s) => next = Some(Some(s)),
                None if *label == "Exit" => next = Some(Some(Screen::Title)),
                None => self.toast(format!("{label} isn't ported yet"), true),
            }
        }
        // Ctrl+1..3: Play, Downloads, Settings
        for (key, s) in [(KeyCode::Key1, Screen::Select), (KeyCode::Key2, Screen::Downloads), (KeyCode::Key3, Screen::Settings)] {
            if ctrl() && is_key_pressed(key) {
                next = Some(Some(s));
            }
        }
        let avatar = self.cfg.profile.avatar.clone().and_then(|p| self.ui.images.get(&p));

        let ui = &self.ui;
        let (status, on) = match &self.online.state.lock().unwrap().session {
            Some(s) => (format!("online · {}", s.username), true),
            None if self.online.cfg().enabled => ("online · not logged in".to_string(), false),
            None => ("offline".to_string(), false),
        };
        let comp = ui.look.kind == Kind::Comp;
        if comp {
            ui.rect(0.0, 0.0, w, TOP, alpha(SURFACE, 0.97));
            ui.rect(0.0, TOP - 1.0, w, 1.0, LINE);
            ui.image(&ui.logo, PAD, 55.0 - 29.0, 58.0, 58.0, WHITE);
            ui.large("comp", 98.0, 55.0, 30.0, ui.accent, Align::Left, None);
            ui.text_ex(&status, 100.0, 85.0, 12.0, if on { TEXT } else { DIM }, Align::Left, Some(150.0), false);
        } else {
            let title = match active {
                Screen::Select => "Select Music",
                a => NAV.iter().find(|n| n.1 == Some(a)).map_or("comp", |n| n.0),
            };
            let (name, rating) = self.player();
            let (dan, badge) = self.player_dan();
            let dan = dan.as_deref().map(|d| (d, badge.as_ref()));
            looks::bar(ui, title, &looks::Player { name: &name, rating: &rating, status: &status, profile: &self.cfg.profile, avatar: avatar.as_ref(), online: on, dan }, TOP);
        }
        for (i, (label, s)) in NAV.iter().enumerate() {
            let x = nav.x + i as f32 * nav_w;
            let on = match s {
                Some(s) => *s == active,
                None => false,
            };
            if !comp {
                looks::tab(ui, label, &nav, i, on);
                if *label == "Downloads" && self.dl.active() > 0 {
                    ui.text_ex(&format!("{}", self.dl.active()), x + nav_w - 12.0, nav.y + nav.h / 2.0 - 8.0, 12.0, ui.accent, Align::Center, None, false);
                }
                continue;
            }
            let hot = on || ui.hover(x, 0.0, nav_w, TOP);
            ui.text_ex(label, x + nav_w / 2.0, 55.0, 17.0, if hot { TEXT } else { DIM }, Align::Center, Some(nav_w - 8.0), false);
            if on {
                ui.rect(x + 0.2 * nav_w, TOP - 4.0, 0.6 * nav_w, 3.0, ui.accent);
            }
            if *label == "Downloads" && self.dl.active() > 0 {
                ui.text_ex(&format!("{}", self.dl.active()), x + nav_w - 14.0, 38.0, 12.0, ui.accent, Align::Center, None, false);
            }
        }
        if comp {
            self.profile_card(w - PAD - 430.0, 8.0, 430.0, 94.0, avatar.as_ref());
        }
        next
    }

    /// The other looks' own frames around the wheel: 'Til Death's header and
    /// footer, Rebirth's player bar with its buttons.
    fn wheel_bar(&mut self, active: Screen) -> Next {
        let avatar = self.cfg.profile.avatar.clone().and_then(|p| self.ui.images.get(&p));
        let (status, online) = match &self.online.state.lock().unwrap().session {
            Some(s) => (format!("Logged in as {}", s.username), true),
            None if self.online.cfg().enabled => ("Not logged in".to_string(), false),
            None => ("Offline".to_string(), false),
        };
        let (name, rating) = self.player();
        let at = self.current_section().map(|s| s.name.clone()).unwrap_or_default();
        let judge = tabs::judge_name(self.cfg.prefs.timing_window_scale);
        let head = match active {
            Screen::Settings => "Player Options",
            Screen::Plugin => "Plugin",
            _ => &at,
        };
        let (dan, badge) = self.player_dan();
        let dan = dan.as_deref().map(|d| (d, badge.as_ref()));
        let player = looks::Player { name: &name, rating: &rating, status: &status, profile: &self.cfg.profile, avatar: avatar.as_ref(), online, dan };
        let f = looks::Frame { section: head, player, judge: &judge, songs: self.lib.songs.len(), results: None, session: get_time() };
        if self.ui.look.kind == Kind::TilDeath {
            let refresh = looks::til_death_frame(&self.ui, &f);
            // the avatar opens Asset Settings
            let picture = self.ui.clicked(0.0, 968.0, 112.0, 112.0);
            if refresh {
                self.refresh_songs();
            }
            return if picture { self.open_assets() } else { None };
        }
        const SCREENS: [Option<Screen>; 6] = [Some(Screen::Search), None, Some(Screen::Downloads), None, Some(Screen::Settings), None];
        let on = SCREENS.iter().position(|s| *s == Some(active));
        let hit = looks::rebirth_frame(&self.ui, &f, on);
        let shown = self.cfg.shown_steps_types();
        let pi = self.sections.iter().position(|s| s.name == at);
        let banner = pi.and_then(|i| self.section_banner(i));
        if let Some(s) = pi.map(|i| &self.sections[i]) {
            let b = self.wheel_box();
            if looks::rebirth_header(&self.ui, &b, &s.name, s.songs.len(), self.section_average(s, &shown), banner.as_ref()) {
                // closes the open pack, or opens the one the cursor is on
                self.open_pack = if self.open_pack.as_deref() == Some(&at) { None } else { Some(at) };
                self.build_rows();
            }
        }
        match hit? {
            // a button again goes back to the song
            i if on == Some(i) => Some(Some(Screen::Select)),
            1 => {
                self.random_song();
                None
            }
            3 => self.open_help(),
            5 => Some(Some(Screen::Title)),
            i if i == looks::ICONS.len() => self.open_assets(),
            i => SCREENS[i].map(Some),
        }
    }

    /// Read the Songs folders again.
    fn refresh_songs(&mut self) {
        self.lib = Library::scan(&self.cfg);
        self.current = None;
        self.pack_pics.clear();
        self.build_rows();
        self.toast("Reading the songs again", false);
    }

    /// The player's name and rating: the online ones while logged in.
    fn player(&self) -> (String, String) {
        let p = &self.cfg.profile;
        let own = format!("{:.2}", p.player_rating.unwrap_or(0.0));
        let st = self.online.state.lock().unwrap();
        match (&st.session, &st.user) {
            (Some(_), Fetch::Done(Some(u))) => (u.username.clone(), format!("#{}   {:.2}", u.ranks[0], u.ratings[0])),
            (Some(s), _) => (s.username.clone(), own),
            _ => (p.display_name.clone(), own),
        }
    }

    /// The player's dan and the selected chart's: badges to load this frame.
    fn load_frame_badges(&mut self) {
        self.frame_dan = crate::dans::player_mark(&crate::dans::badge_dir(&self.cfg));
        let mut want: Vec<PathBuf> = self.frame_dan.iter().map(|d| d.1.clone()).collect();
        if let (Some(c), Some(slot)) = (&self.current, self.chart_slot()) {
            if let Some(cd) = c.charts.get(slot).and_then(|ch| self.dans.chart(&ch.key, self.rate)) {
                want.push(self.dans.badge(&cd));
            }
        }
        self.frame_badges.clear();
        for p in want {
            if let Some(t) = self.ui.images.get(&p) {
                self.frame_badges.insert(p, t);
            }
        }
    }

    /// The player's dan ("7th+ (7.23)") and its badge, once there is one.
    fn player_dan(&self) -> (Option<String>, Option<Texture2D>) {
        match &self.frame_dan {
            Some((name, badge)) => (Some(name.clone()), self.frame_badges.get(badge).cloned()),
            None => (None, None),
        }
    }

    /// COMP.profile.cardActor in its small form.
    fn profile_card(&self, x: f32, y: f32, w: f32, h: f32, avatar: Option<&Texture2D>) {
        let ui = &self.ui;
        let pad = 0.09 * h;
        let av = h - 2.0 * pad;
        let tx = 2.0 * pad + av;
        ui.rect(x, y, w, h, SURFACE);
        ui.rect(x, y, 3.0, h, ui.accent);
        match avatar {
            Some(t) => ui.image_cover(t, x + pad, y + pad, av, av, WHITE),
            None => ui.rect(x + pad, y + pad, av, av, SURFACE2),
        }
        let p = &self.cfg.profile;
        let (name, rating) = self.player();
        let ny = y + pad + 0.09 * h;
        let rw = ui.measure(&rating, 0.2 * h, false);
        ui.text_ex(&rating, x + w - pad, ny, 0.2 * h, ui.accent, Align::Right, None, false);
        ui.text_ex(&name, x + tx, ny, 0.2 * h, TEXT, Align::Left, Some(w - tx - pad - rw - 12.0), false);
        let sub = format!("{} plays  ·  {} arrows", p.plays, p.taps);
        let (dan, badge) = self.player_dan();
        let dw = dan.as_deref().map_or(0.0, |d| looks::dan_mark(ui, d, badge.as_ref(), x + w - pad, y + 0.68 * h, 0.36 * h, 16.0, ui.accent, Align::Right, 190.0) + 12.0);
        ui.text_ex(&sub, x + tx, y + 0.68 * h, 16.0, DIM, Align::Left, Some(w - tx - pad - dw), false);
    }

    // ------------------------------------------------------------ settings

    /// What follows from a changed setting.
    fn setting_changed(&mut self, key: &str) {
        match key {
            // a theme comes with its own colour, until the player picks one
            "Theme" => {
                self.cfg.set_comp(crate::look::OWN_COLORS, "true");
                self.ui.set_theme(&self.cfg);
                self.lang.update(&self.cfg);
            }
            "Language" => self.lang.update(&self.cfg),
            "AccentColor" | "Skin" | "Font" | "ChristmasInDecember" | crate::look::OWN_COLORS => self.ui.set_theme(&self.cfg),
            "CompOnlineEnabled" => {
                self.online = Online::new(OnlineConfig::from_cfg(&self.cfg));
                self.online.start();
            }
            "Windowed" => set_fullscreen(!self.cfg.prefs.windowed),
            "ShowBackgrounds" | "mods" => self.preview_until = 0.0,
            "Comp4KOnly" => {
                // other keymodes leave (or rejoin) the wheel and chart list
                self.current = None;
                self.build_rows();
            }
            "plugins" => self.plugins.apply(&self.cfg),
            "reset" => {
                self.plugins.apply(&self.cfg);
                self.ui.set_theme(&self.cfg);
                self.lang.update(&self.cfg);
                self.reload_profile();
                self.toast("Port settings reset to comp's", false);
            }
            _ => {}
        }
    }

    /// comp's settings panel over song select (wheel left, panel right).
    async fn settings(&mut self) -> Next {
        let km = self.cfg.keymap.clone();
        let up = repeat(&self.keys(KeyCode::Up, &km.menu_up));
        let down = repeat(&self.keys(KeyCode::Down, &km.menu_down));
        let left = repeat(&self.keys(KeyCode::Left, &km.menu_left));
        let right = repeat(&self.keys(KeyCode::Right, &km.menu_right));
        let ok = self.ok_pressed();
        let back = self.back_pressed();

        if let Wheel::Played = self.wheel_frame(false).await {
            return None;
        }
        self.draw_wheel_side();
        let out = self.set_panel.frame(&self.ui, &mut self.cfg, up, down, left, right, ok, back);
        for k in &out.changed {
            self.setting_changed(k);
        }
        let next = self.top_bar(Screen::Settings);
        if let Some(i) = out.page {
            self.page = i;
            return Some(Some(Screen::Plugin));
        }
        match out.open {
            Some("customize") => {
                self.customize_from = Screen::Settings;
                return Some(Some(Screen::Customize));
            }
            Some("practice") => {
                self.practice = true;
                self.toast("Practice mode on: pick a chart", false);
                return Some(Some(Screen::Select));
            }
            Some("lookup") => return Some(Some(Screen::Lookup)),
            Some("dans") => return Some(Some(Screen::Dans)),
            Some("stats") => return Some(Some(Screen::Stats)),
            Some("profile-page") => return Some(Some(Screen::Profile)),
            Some("profiles") => return Some(Some(Screen::Options(options::Page::Profiles))),
            Some("colorconfig") => return self.open_colors(),
            Some("assets") => return self.open_assets(),
            Some("calibrate") => return Some(Some(Screen::Options(options::Page::Sync))),
            Some("testinput") => return Some(Some(Screen::Options(options::Page::TestInput))),
            Some("keybinds") => return Some(Some(Screen::Keybinds)),
            Some("theme") => return Some(Some(Screen::Theme)),
            Some("import-maps") => return Some(Some(Screen::Import)),
            Some("discord") => return Some(Some(Screen::Discord)),
            Some("skin") => return Some(Some(Screen::SkinEditor)),
            Some("upload") => self.upload_all(),
            Some("plugins-folder") => {
                let d = plugins::dir(&self.cfg);
                let opened = std::fs::create_dir_all(&d).and_then(|_| std::process::Command::new("explorer").arg(&d).spawn());
                if let Err(e) = opened {
                    self.toast(format!("{}: {e}", d.display()), true);
                }
            }
            Some("plugins-reload") => {
                // the old ones write what they saved as they go
                self.plugins = Plugins::default();
                self.plugins = Plugins::load(&self.cfg);
                self.set_panel.set_plugins(&self.plugins.list);
                self.toast(format!("Plugins found: {}", self.plugins.list.len()), false);
            }
            Some(other) => self.toast(format!("{other} isn't ported yet"), true),
            None => {}
        }
        if out.close {
            return Some(Some(Screen::Select));
        }
        next
    }

    /// The song panel's left edge and width.
    fn panel_box(&self) -> (f32, f32) {
        let w = self.ui.w();
        match self.ui.look.kind {
            Kind::Comp => (PAD + 0.43 * w + 24.0, 0.57 * w - 24.0 - 2.0 * PAD),
            Kind::TilDeath => (PAD, 0.57 * w - 8.0 - 2.0 * PAD),
            Kind::Rebirth => (0.46 * w + 24.0, 0.54 * w - 24.0),
        }
    }

    fn draw_song_panel(&self, banner: Option<&Texture2D>, badges: &Badges) {
        let ui = &self.ui;
        let (px, pw) = self.panel_box();
        let py = TOP + PAD;
        let ph = 1080.0 - TOP - 2.0 * PAD;
        let inner = pw - 48.0;
        let back = alpha(SURFACE, ui.look.panel);
        match ui.look.kind {
            Kind::Comp => {
                ui.rect(px, py, pw, ph, back);
                ui.rect(px, py, 48.0, 3.0, ui.accent);
            }
            Kind::TilDeath => {
                ui.rect(px, py, pw, ph, back);
                ui.rect(px, py, 8.0, ph, LINE);
            }
            Kind::Rebirth => ui.rect(px, TOP, pw, 1080.0 - TOP, back),
        }
        let x = px + 24.0;
        let footer = |hint: &str| ui.text_ex(hint, x, py + 892.0, 13.0, FAINT, Align::Left, Some(inner), false);

        let c = match (&self.current, self.rows.get(self.cursor)) {
            (Some(c), Some(Row::Song(_))) => c,
            (_, Some(Row::Pack(pi))) => {
                let section = &self.sections[*pi];
                ui.large(&section.name, x, py + 36.0, 28.0, TEXT, Align::Left, Some(inner));
                ui.text_ex(&format!("{} songs", section.songs.len()), x, py + 84.0, 16.0, DIM, Align::Left, None, false);
                // the first few songs as a peek
                for (k, &si) in section.songs.iter().take(20).enumerate() {
                    let e = &self.lib.songs[si];
                    ui.text_ex(e.title(), x, py + 130.0 + k as f32 * 34.0, 15.0, TEXT, Align::Left, Some(inner * 0.6), false);
                    ui.text_ex(e.artist(), x + inner, py + 130.0 + k as f32 * 34.0, 14.0, DIM, Align::Right, Some(inner * 0.35), false);
                }
                footer("Enter open pack   ·   type to search   ·   Ctrl+2 downloads   ·   Esc back");
                return;
            }
            (None, Some(Row::Song(_))) => {
                let msg = self.load_failed.as_ref().map(|f| f.1.clone()).unwrap_or_else(|| "loading…".into());
                ui.text_ex(&msg, x, py + 40.0, 16.0, DIM, Align::Left, Some(inner), false);
                return;
            }
            _ => {
                footer("type to search   ·   Ctrl+2 downloads   ·   Esc back");
                return;
            }
        };
        let s = &c.song;
        let slot = self.chart_slot();
        let ch = slot.map(|sl| &c.charts[sl]);

        // banner and title block
        let bw = (inner * 0.34).floor();
        let bh = (bw / 3.2).floor();
        let y0 = py + 24.0;
        ui.rect(x, y0, bw, bh, SURFACE2);
        if let Some(t) = banner {
            ui.image_cover(t, x, y0, bw, bh, WHITE);
        }
        let tx = x + bw + 20.0;
        let tw = inner - bw - 20.0;
        ui.large(&s.title, tx, y0 + 0.24 * bh, 28.0, TEXT, Align::Left, Some(tw));
        let pack = self.current_song_index().map(|si| self.lib.songs[si].pack.clone()).unwrap_or_default();
        let artist = if s.subtitle.is_empty() { s.artist.clone() } else { format!("{}  ·  {}", s.artist, s.subtitle) };
        ui.text_ex(&format!("{artist}   ·   {pack}"), tx, py + 83.2, 16.0, DIM, Align::Left, Some(tw), false);
        if let Some(ch) = ch {
            let chart = &s.charts[ch.index];
            let credit = if chart.credit.is_empty() { s.credit.clone() } else { chart.credit.clone() };
            let mut diff = chart.difficulty.clone();
            if let Some(st) = crate::style::Style::for_steps_type(&chart.steps_type).filter(|st| st.keymode != "4K") {
                diff = format!("{} {diff}", st.keymode);
            }
            let line = if credit.is_empty() { diff } else { format!("{diff}  ·  {credit}") };
            ui.text_ex(&line, tx, py + 111.7, 16.0, ui.accent, Align::Left, Some(tw), false);
        }

        // difficulty chips (click one to pick it)
        let r = self.rate;
        let chip_y = y0 + bh + 18.0;
        let (chip_w, chip_h) = (112.0, 50.0);
        let max_chips = (inner / (chip_w + 8.0)).floor() as usize;
        for (k, info) in c.charts.iter().enumerate().take(max_chips) {
            let chart = &s.charts[info.index];
            let cx = x + k as f32 * (chip_w + 8.0);
            let on = Some(k) == slot;
            let hot = ui.hover(cx, chip_y, chip_w, chip_h);
            ui.rect(cx, chip_y, chip_w, chip_h, if on { alpha(ui.accent, 0.18) } else if hot { alpha(SURFACE2, 0.7) } else { SURFACE2 });
            ui.rect(cx, chip_y, chip_w, 3.0, diff_color(&chart.difficulty));
            ui.text_ex(&format!("{:.2}", crate::library::msd_at(&info.msd, r, 0)), cx + 10.0, chip_y + 20.0, 17.0, ui.msd_color(crate::library::msd_at(&info.msd, r, 0)), Align::Left, None, false);
            let mut label = diff_short(&chart.difficulty).to_string();
            if let Some(st) = crate::style::Style::for_steps_type(&chart.steps_type).filter(|st| st.keymode != "4K") {
                label = format!("{label} {}", st.keymode);
            }
            if let Some(cd) = self.dans.chart(&info.key, r) {
                label = format!("{} · {label}", crate::dans::name(&cd));
            }
            ui.text_ex(&label, cx + 10.0, chip_y + 38.0, 12.0, DIM, Align::Left, Some(chip_w - 20.0), false);
            if ui.clicked(cx, chip_y, chip_w, chip_h) {
                self.chip_req.set(Some(k));
            }
        }

        // the big numbers: MSD, chart dan, rate
        let big_y = chip_y + chip_h + 22.0;
        let col2 = x + inner * 0.33;
        let col3 = x + inner * 0.72;
        ui.text_ex(&spaced("MSD"), x, big_y, 12.0, DIM, Align::Left, None, false);
        ui.text_ex(&spaced("Chart dan"), col2, big_y, 12.0, DIM, Align::Left, None, false);
        ui.text_ex(&spaced("Rate"), col3, big_y, 12.0, DIM, Align::Left, None, false);
        const SKILLS: [&str; 7] = ["Stream", "Jumpstream", "Handstream", "Stamina", "JackSpeed", "Chordjack", "Technical"];
        let msd_of = |ss: usize| ch.map(|ch| crate::library::msd_at(&ch.msd, r, ss)).unwrap_or(0.0);
        if let Some(ch) = ch {
            let msd = msd_of(0);
            ui.large(&format!("{msd:.2}"), x, big_y + 42.0, 40.0, ui.msd_color(msd), Align::Left, None);
            let top = (1..8).max_by(|&a, &b| msd_of(a).total_cmp(&msd_of(b))).unwrap_or(1);
            if !ch.msd.is_empty() {
                ui.text_ex(&format!("top skill: {}", SKILLS[top - 1]), x, big_y + 80.0, 14.0, DIM, Align::Left, None, false);
            }
            match self.dans.chart(&ch.key, r) {
                Some(cd) => {
                    let mut dx = col2;
                    if let Some(t) = badges.get(&self.dans.badge(&cd)) {
                        let bh = 72.0;
                        let bw = bh * t.width() / t.height().max(1.0);
                        ui.image(t, col2, big_y + 52.0 - bh / 2.0, bw, bh, WHITE);
                        dx = col2 + bw + 12.0;
                    }
                    ui.large(&format!("{} dan", crate::dans::name(&cd)), dx, big_y + 40.0, 24.0, ui.accent, Align::Left, Some(col3 - dx - 12.0));
                    let tile = cd.tiles.first().map(|t| {
                        let mut c = t.chars();
                        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() + "  ·  "
                    });
                    ui.text_ex(&format!("{}{:.2}", tile.unwrap_or_default(), cd.dan), dx, big_y + 70.0, 14.0, DIM, Align::Left, None, false);
                }
                None => {
                    let dance = s.charts[ch.index].steps_type.eq_ignore_ascii_case("dance-single");
                    ui.large(if dance { "-" } else { "-" }, col2, big_y + 40.0, 24.0, ui.accent, Align::Left, None);
                    let why = if !dance {
                        "4K only"
                    } else if !crate::dans::known(&ch.key, r) {
                        "working it out…"
                    } else {
                        "no dan for this chart"
                    };
                    ui.text_ex(why, col2, big_y + 70.0, 14.0, DIM, Align::Left, None, false);
                }
            }
        }
        ui.large(&ui::rate_text(r), col3, big_y + 42.0, 40.0, TEXT, Align::Left, None);
        let (note, bad) = if self.practice { ("practice", true) } else if self.autoplay { ("autoplay", true) } else if r < 0.5 { ("not saved under 0.5x", true) } else { ("ranked", false) };
        ui.text_ex(note, col3, big_y + 80.0, 14.0, if bad { BAD } else { DIM }, Align::Left, None, false);
        // the rate is a button: left click up, right click down, wheel both ways
        if ui.hover(col3 - 8.0, big_y - 10.0, inner * 0.28, 104.0) {
            if is_mouse_button_pressed(MouseButton::Left) {
                self.rate_req.set(Some(r + 0.05));
            } else if is_mouse_button_pressed(MouseButton::Right) {
                self.rate_req.set(Some(r - 0.05));
            } else if mouse_wheel().1 != 0.0 {
                self.rate_req.set(Some(r + 0.05 * mouse_wheel().1.signum()));
            }
        }

        // facts
        let facts_y = big_y + 112.0;
        ui.rect(x, facts_y - 14.0, inner, 1.0, LINE);
        if let Some(ch) = ch {
            let (lo, hi) = s.timing.min_max_bpm();
            let bpm = if (hi - lo).abs() < 0.5 { format!("{:.0}", hi * r) } else { format!("{:.0}-{:.0}", lo * r, hi * r) };
            let len = ch.length / r;
            let nps = if len > 0.0 { ch.notes as f32 / len } else { 0.0 };
            ui.text_ex(&format!("{}   ·   {bpm} BPM   ·   {} notes   ·   {nps:.1} NPS average", mmss(len), ch.notes), x, facts_y + 8.0, 15.0, TEXT, Align::Left, Some(inner), false);
            // density graph: the notes-per-second vector at the rate, doubled
            let gy = facts_y + 30.0;
            let gh = 96.0;
            ui.rect(x, gy, inner, gh, alpha(SURFACE2, 0.6));
            let nps: Vec<f32> = ch.density.nps(r.max(0.05)).iter().map(|&v| v as f32 * 2.0).collect();
            let peak = nps.iter().cloned().fold(1.0f32, f32::max);
            let n = nps.len();
            if n > 1 {
                let acc = ui.accent;
                for i in 0..n - 1 {
                    let x0 = x + i as f32 / (n - 1) as f32 * inner;
                    let x1 = x + (i + 1) as f32 / (n - 1) as f32 * inner;
                    let h0 = (nps[i] / peak) * (gh - 8.0);
                    let h1 = (nps[i + 1] / peak) * (gh - 8.0);
                    let sc = ui.s;
                    let (b, t0, t1) = (gy + gh, gy + gh - h0, gy + gh - h1);
                    let top = alpha(acc, 0.85);
                    let bot = alpha(acc, 0.12);
                    let mesh = Mesh {
                        vertices: vec![
                            macroquad::models::Vertex::new2(vec3(x0 * sc, t0 * sc, 0.0), vec2(0.0, 0.0), top),
                            macroquad::models::Vertex::new2(vec3(x1 * sc, t1 * sc, 0.0), vec2(0.0, 0.0), top),
                            macroquad::models::Vertex::new2(vec3(x1 * sc, b * sc, 0.0), vec2(0.0, 0.0), bot),
                            macroquad::models::Vertex::new2(vec3(x0 * sc, b * sc, 0.0), vec2(0.0, 0.0), bot),
                        ],
                        indices: vec![0, 1, 2, 0, 2, 3],
                        texture: None,
                    };
                    draw_mesh(&mesh);
                }
            }
            ui.text_ex(&format!("peak {} NPS", (peak + 0.5).floor()), x + inner - 8.0, gy + 12.0, 12.0, DIM, Align::Right, None, false);

            // skillset bars, two columns
            let sk_y = gy + gh + 26.0;
            let col_w = (inner - 24.0) / 2.0;
            let msd = msd_of(0);
            for (i, name) in SKILLS.iter().enumerate() {
                let (col, row) = ((i % 2) as f32, (i / 2) as f32);
                let (bx, by) = (x + col * (col_w + 24.0), sk_y + row * 36.0);
                let v = msd_of(i + 1);
                ui.text_ex(name, bx, by, 14.0, DIM, Align::Left, None, false);
                ui.text_ex(&format!("{v:.2}"), bx + col_w, by, 14.0, ui.msd_color(v), Align::Right, None, false);
                ui.rect(bx, by + 11.0, col_w, 4.0, SURFACE2);
                ui.rect(bx, by + 11.0, col_w * (v / (msd * 1.15).max(1.0)).clamp(0.0, 1.0), 4.0, ui.accent);
            }

            // your scores on this chart
            let sc_y = sk_y + 4.0 * 36.0 + 10.0;
            self.draw_local_scores(&ch.key, x, sc_y, inner, py + ph - 40.0);
        }
        footer("Left/Right songs  ·  Enter play  ·  Up Up / Down Down difficulty  ·  rate: click it, EffectUp/Down, Ctrl+{ Ctrl+} for 0.01  ·  right click: pause music");
    }

    /// The player's own scores on this chart (Etterna.xml and the port's), best first.
    /// comp's "your scores": best first, the current rate's in the accent;
    /// click one to watch its replay.
    fn draw_local_scores(&self, chartkey: &str, x: f32, y: f32, w: f32, bottom: f32) {
        let ui = &self.ui;
        let mut all: Vec<&crate::scores::Score> = self.scores.for_chart(chartkey).iter().collect();
        all.sort_by(|a, b| b.wife.total_cmp(&a.wife));
        ui.text_ex(&spaced("Your scores"), x, y, 12.0, DIM, Align::Left, None, false);
        let rh = 30.0;
        let fit = (((bottom - y - 8.0) / rh).max(1.0)) as usize;
        if all.is_empty() {
            ui.text_ex("Not played yet", x, y + 38.0, 15.0, DIM, Align::Left, None, false);
        }
        for (k, s) in all.iter().take(fit).enumerate() {
            let yy = y + 38.0 + k as f32 * rh;
            let here = crate::scores::same_rate(s.rate, self.rate);
            if ui.hover(x - 6.0, yy - rh / 2.0, w + 12.0, rh) {
                ui.rect(x - 6.0, yy - rh / 2.0, w + 12.0, rh, alpha(SURFACE2, 0.8));
                if ui.clicked(x - 6.0, yy - rh / 2.0, w + 12.0, rh) {
                    self.watch_req.set(Some(s.key.clone()));
                }
            }
            ui.text_ex(&format!("{:.2}%", s.wife * 100.0), x, yy, 15.0, if here { ui.accent } else { TEXT }, Align::Left, None, false);
            ui.text_ex(&ui::rate_text(s.rate), x + 120.0, yy, 14.0, DIM, Align::Left, None, false);
            let ssr = s.overall.map(|o| format!("{o:.2}")).unwrap_or_else(|| "-".into());
            ui.text_ex(&ssr, x + 200.0, yy, 14.0, DIM, Align::Left, None, false);
            let t = &s.tns;
            ui.text_ex(&format!("{} / {} / {} / {} / {} / {}", t[0], t[1], t[2], t[3], t[4], t[5]), x + 300.0, yy, 13.0, FAINT, Align::Left, Some(w - 300.0 - 110.0), false);
            ui.text_ex(s.datetime.get(..10).unwrap_or(""), x + w, yy, 13.0, FAINT, Align::Right, None, false);
        }
    }

    // ------------------------------------------------------------ dans, lookup

    fn keybinds_view(&mut self) -> Next {
        self.backdrop();
        match self.keybinds.frame(&self.ui, &mut self.cfg) {
            crate::keybinds::Out::Back => return Some(Some(self.keys_from)),
            crate::keybinds::Out::Toast(m, bad) => self.toast(m, bad),
            crate::keybinds::Out::Stay => {}
        }
        None
    }

    fn theme_screen(&mut self) -> Next {
        let out = self.theme_view.frame(&self.ui, &mut self.cfg, TOP);
        let next = self.top_bar(Screen::Settings);
        match out {
            crate::comp_theme::Out::Back => return Some(Some(Screen::Settings)),
            crate::comp_theme::Out::Changed => self.ui.set_theme(&self.cfg),
            crate::comp_theme::Out::Toast(m, bad) => self.toast(m, bad),
            crate::comp_theme::Out::Stay => {}
        }
        next
    }

    fn skin_screen(&mut self) -> Next {
        let out = self.skin_editor.frame(&self.ui, &mut self.cfg, TOP);
        let next = self.top_bar(Screen::Settings);
        match out {
            crate::skin_editor::Out::Back => return Some(Some(Screen::Settings)),
            crate::skin_editor::Out::Toast(m, bad) => self.toast(m, bad),
            crate::skin_editor::Out::Stay => {}
        }
        next
    }

    fn discord_screen(&mut self) -> Next {
        let sel = self.selected_facts();
        let out = self.discord_view.frame(&self.ui, &mut self.cfg, TOP, sel, self.rate);
        let next = self.top_bar(Screen::Settings);
        match out {
            crate::discord_screen::Out::Back => Some(Some(Screen::Settings)),
            crate::discord_screen::Out::Stay => next,
        }
    }

    /// The selected chart as Discord facts.
    fn selected_facts(&self) -> Option<crate::discord::ChartFacts> {
        let (c, slot) = (self.current.as_ref()?, self.chart_slot()?);
        let ch = &c.charts[slot];
        Some(crate::discord::ChartFacts::of(&c.song, ch.index, &ch.key, &ch.msd))
    }

    /// GameState::updateDiscordPresenceMenu, at most twice a second: song
    /// select, the menus, or the editor's preview situation.
    fn discord_tick(&mut self) {
        let now = get_time();
        if now - self.discord_at < 0.5 || !crate::discord::enabled(&self.cfg) {
            return;
        }
        self.discord_at = now;
        // the online name and rating while logged in
        let p = &self.cfg.profile;
        let (name, rating) = {
            let st = self.online.state.lock().unwrap();
            match (&st.session, &st.user) {
                (Some(_), Fetch::Done(Some(u))) => (u.username.clone(), u.ratings[0]),
                (Some(s), _) => (s.username.clone(), p.player_rating.unwrap_or(0.0)),
                _ => (p.display_name.clone(), p.player_rating.unwrap_or(0.0)),
            }
        };
        crate::discord::set_identity(&name, rating);
        let info = match self.screen {
            Screen::Discord => crate::discord::preview_info(self.discord_view.context(), self.selected_facts(), self.rate),
            Screen::Select => crate::discord::Info { context: "select", details: "Choosing a song".into(), chart: self.selected_facts(), rate: self.rate, wife: None },
            Screen::Settings => crate::discord::Info { context: "menu", details: "In the options".into(), ..Default::default() },
            _ => crate::discord::Info { context: "menu", details: "In the menus".into(), ..Default::default() },
        };
        crate::discord::menu(&self.cfg, &info);
    }

    /// Customize Playfield, over the selected song or else any that can be
    /// played.
    async fn customize(&mut self) -> Next {
        let back = Some(Some(self.customize_from));
        let shown = self.cfg.shown_steps_types();
        let selected = self.chart_slot().and_then(|s| self.current.as_ref().map(|c| (c.dir.clone(), Some(c.charts[s].index))));
        let dirs = selected.into_iter().chain(self.lib.songs.iter().filter(|e| matches!(&e.meta, Some(Ok(m)) if m.playable(&shown))).map(|e| (e.dir.clone(), None)));
        let found = dirs.take(20).find_map(|(dir, chart)| {
            let song = crate::chart::Song::load(&dir).ok()?;
            let ci = chart.or_else(|| song.charts.iter().position(|c| shown.contains(&c.steps_type.as_str())))?;
            Some((song, ci))
        });
        let Some((song, ci)) = found else {
            if self.lib.loading() {
                // the songs are still being read
                self.ui.text_ex("Loading songs…", self.ui.w() / 2.0, 540.0, 24.0, DIM, Align::Center, None, false);
                return if self.back_pressed() { back } else { None };
            }
            self.toast("Customize Playfield needs a song to play", true);
            return back;
        };
        self.stop_preview();
        let mut ed = crate::customize::Editor::new(&self.cfg);
        let mut rate = self.rate;
        self.plugins.set_chart(self.selected_facts());
        let r = game::gameplay(&self.cfg, &song, ci, &mut rate, true, 0.0, &mut self.ui, &mut self.scores, &mut self.plugins, None, false, Some(&mut ed)).await;
        clear_input_queue();
        self.cfg = ed.cfg;
        self.preview_until = 0.0;
        if let Err(e) = r {
            self.toast(format!("gameplay: {e:#}"), true);
            return back;
        }
        match ed.exit {
            crate::customize::Exit::Done => back,
            crate::customize::Exit::Page(i) => {
                self.page = i;
                Some(Some(Screen::Plugin))
            }
        }
    }

    /// A plugin's own page, beside the wheel like the settings.
    async fn plugin_page(&mut self) -> Next {
        use plugins::Val;
        if !self.plugins.list.get(self.page).is_some_and(|p| p.page.is_some() && p.running()) {
            return Some(Some(Screen::Settings));
        }
        let km = self.cfg.keymap.clone();
        let held = |base, extra: &[KeyCode]| Val::On(repeat(&self.keys(base, extra)));
        let keys: plugins::Facts = vec![
            ("up", held(KeyCode::Up, &km.menu_up)),
            ("down", held(KeyCode::Down, &km.menu_down)),
            ("left", held(KeyCode::Left, &km.menu_left)),
            ("right", held(KeyCode::Right, &km.menu_right)),
            ("ok", self.ok_pressed().into()),
            ("delete", is_key_pressed(KeyCode::Delete).into()),
            ("next", pressed(&km.effect_up).into()),
            ("previous", pressed(&km.effect_down).into()),
        ];
        let (mx, my) = mouse_position();
        let s = self.ui.s;
        let mouse: plugins::Facts = vec![
            ("x", (mx / s).into()),
            ("y", (my / s).into()),
            ("pressed", is_mouse_button_pressed(MouseButton::Left).into()),
            ("down", is_mouse_button_down(MouseButton::Left).into()),
            ("right", is_mouse_button_pressed(MouseButton::Right).into()),
            ("wheel", mouse_wheel().1.into()),
        ];
        let back = self.back_pressed();
        if let Wheel::Played = self.wheel_frame(false).await {
            return None;
        }
        self.draw_wheel_side();
        let facts = vec![("w", self.ui.w().into()), ("h", 1080.0f32.into()), ("top", TOP.into()), ("time", Val::Num(get_time())), ("keys", keys.into()), ("mouse", mouse.into())];
        let goes = self.plugins.page(self.page, facts, &mut self.ui);
        let next = self.top_bar(Screen::Settings);
        match goes.as_deref() {
            Some("customize") => {
                self.customize_from = Screen::Plugin;
                Some(Some(Screen::Customize))
            }
            Some("settings") => Some(Some(Screen::Settings)),
            _ if back => Some(Some(Screen::Settings)),
            _ => next,
        }
    }

    /// The plugins' menu hook, and word of those that failed.
    fn plugins_tick(&mut self) {
        self.plugins.tick(&mut self.ui);
        if self.plugins.wants(Hook::Menu) {
            let facts = match self.selected_facts() {
                Some(c) if self.screen == Screen::Select => {
                    self.plugins.set_chart(Some(c));
                    self.plugins.chart(self.rate)
                }
                _ => Vec::new(),
            };
            let mut facts: plugins::Facts = if facts.is_empty() { facts } else { vec![("chart", facts.into())] };
            facts.extend([
                ("screen", self.screen.name().into()),
                ("time", plugins::Val::Num(get_time())),
                ("rate", self.rate.into()),
                ("player", self.cfg.profile.display_name.clone().into()),
            ]);
            self.plugins.call(Hook::Menu, facts, Some(&mut self.ui));
        }
        let news = self.plugins.take_news();
        if !news.is_empty() {
            self.set_panel.set_plugins(&self.plugins.list);
        }
        for n in news {
            self.toast(n, true);
        }
    }

    /// DLMAN:UploadAllScores for the port's own scores: each personal best
    /// (per chart and rate) EtternaOnline hasn't had, with its replay.
    fn upload_all(&mut self) {
        let oc = OnlineConfig::from_cfg(&self.cfg);
        if !oc.enabled {
            return self.toast("Turn Etterna Online on first", true);
        }
        if oc.token.is_none() {
            return self.toast("Log in to EtternaOnline in comp first", true);
        }
        let todo: Vec<crate::scores::Score> = self
            .scores
            .all()
            .filter(|s| s.source == crate::scores::Source::Local && s.valid && crate::upload::status(&s.key).is_none())
            .filter(|s| self.scores.pb_at(&s.chartkey, s.rate).is_some_and(|p| p.key == s.key))
            .cloned()
            .collect();
        let (mut queued, mut missing) = (0, 0);
        for score in todo {
            let Some(replay) = crate::replay::load(&self.cfg, &score.key) else {
                missing += 1;
                continue;
            };
            // the chart, for the replay's timestamps and note count
            let dir = self.lib.songs.iter().find(|e| matches!(&e.meta, Some(Ok(m)) if m.charts.iter().any(|c| c.key == score.chartkey))).map(|e| e.dir.clone());
            let Some(song) = dir.and_then(|d| crate::chart::Song::load(&d).ok()) else {
                missing += 1;
                continue;
            };
            let Some(chart) = song.charts.iter().find(|c| c.chart_key(&song) == score.chartkey) else {
                missing += 1;
                continue;
            };
            let td = chart.timing(&song);
            let timestamps = replay.taps.iter().map(|t| td.time_at_row(t.row) / score.rate).collect();
            let notes = chart.notes().iter().filter(|n| n.kind.is_scored_tap()).count();
            let top_score = crate::upload::top_score(&self.scores, &score.chartkey, &score.key);
            let input = crate::replay::load_input(&self.cfg, &score.key);
            if crate::upload::submit(&self.cfg, crate::upload::Job { score, replay, timestamps, input, notes, top_score }) {
                queued += 1;
            }
        }
        match (queued, missing) {
            (0, 0) => self.toast("EtternaOnline has all your personal bests", false),
            (0, m) => self.toast(format!("Nothing to upload: {m} scores have no replay or chart here"), true),
            (q, 0) => self.toast(format!("Uploading {q} scores to EtternaOnline…"), false),
            (q, m) => self.toast(format!("Uploading {q} scores; {m} skipped (no replay or chart here)"), false),
        }
    }

    fn import_screen(&mut self) -> Next {
        let out = self.import_view.frame(&self.ui, &self.cfg, TOP);
        let next = self.top_bar(Screen::Settings);
        match out {
            crate::import_screen::Out::Back => return Some(Some(Screen::Settings)),
            crate::import_screen::Out::Toast(m, bad) => self.toast(m, bad),
            crate::import_screen::Out::Stay => {}
        }
        next
    }

    fn dans_view(&mut self) -> Next {
        let out = self.dan_view.frame(&mut self.ui, &self.cfg, &self.lib, &self.dans, self.rate);
        self.view_out(out, Screen::Dans)
    }

    fn lookup_view(&mut self) -> Next {
        let out = self.lookup.frame(&mut self.ui, &self.cfg, &self.lib, &self.dans);
        self.view_out(out, Screen::Lookup)
    }

    fn view_out(&mut self, out: crate::dans_screen::ViewOut, active: Screen) -> Next {
        if let Some((msg, bad)) = out.toast {
            self.toast(msg, bad);
        }
        let next = self.top_bar(active);
        if out.index_toggle {
            if self.dans.index_progress().enabled {
                self.dans.index_cancel();
            } else {
                self.dans.index_resume();
            }
        }
        if let Some(p) = out.pick {
            self.jump_to(p.song, &p.difficulty, p.rate);
            return Some(Some(Screen::Select));
        }
        if out.back {
            return Some(Some(Screen::Select));
        }
        next
    }

    // ------------------------------------------------------------ stats, profile

    fn comp_page(&mut self, which: Screen) -> Next {
        self.stats.ensure(&self.cfg, &self.scores, &self.lib);
        let (name, online_rating) = {
            let st = self.online.state.lock().unwrap();
            match (&st.session, &st.user) {
                (Some(_), Fetch::Done(Some(u))) => (u.username.clone(), Some(format!("#{}   {:.2}", u.ranks[0], u.ratings[0]))),
                (Some(s), _) => (s.username.clone(), None),
                _ => (self.cfg.profile.display_name.clone(), None),
            }
        };
        let ctx = crate::stats_screen::Ctx { cfg: &self.cfg, dans: &self.dans, store: &self.stats, name, online_rating, top: TOP };
        let out = if which == Screen::Stats { self.stats_view.frame(&mut self.ui, &ctx) } else { self.profile_view.frame(&mut self.ui, &ctx) };
        let next = self.top_bar(which);
        use crate::stats_screen::Out;
        match out {
            Out::Back => Some(Some(Screen::Select)),
            Out::Stats => Some(Some(Screen::Stats)),
            Out::Profile => Some(Some(Screen::Profile)),
            Out::Toast(m, bad) => {
                self.toast(m, bad);
                next
            }
            Out::Stay => next,
        }
    }

    /// Song select on this song and difficulty (and rate).
    fn jump_to(&mut self, si: usize, difficulty: &str, rate: Option<f32>) {
        self.search.clear();
        self.search_typing = false;
        self.build_rows();
        // filtered or sorted away: list everything again
        if !self.show_song(si) {
            self.filters = Default::default();
            self.tag_need.clear();
            self.tag_hide.clear();
            self.only_charts = None;
            self.set_sort(Sort::Group);
            self.show_song(si);
        }
        self.diff_pref = Some(difficulty.to_string());
        self.picked_for = Some(self.lib.songs[si].dir.clone());
        if let Some(r) = rate {
            self.set_rate(r);
        }
        self.moved_at = get_time();
    }
}
