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
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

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
}

impl Screen {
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
        }
    }
}

/// comp's nav: label and the screen it opens (None: handled in top_bar)
const NAV: [(&str, Option<Screen>); 9] = [
    ("Play", Some(Screen::Select)),
    ("Search", None),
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
}

#[derive(Default)]
struct PackSearch {
    query: String,
    page: u32,
    found: u64,
    packs: Vec<PackInfo>,
    loading: bool,
    error: Option<String>,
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
    search: String,
    open_pack: Option<usize>,
    rows: Vec<Row>,
    cursor: usize,
    /// smoothed wheel position (rows), follows `cursor`
    wheel_pos: f32,
    rows_built_at: f64,
    diff_pref: Option<String>,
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
    pack_query: String,
    pack_query_at: f64,
    packs: Arc<Mutex<PackSearch>>,
    pack_cursor: usize,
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
            _ => Screen::Title,
        },
        search: String::new(),
        open_pack: None,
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
        pack_query: String::new(),
        pack_query_at: -1.0,
        packs: Arc::new(Mutex::new(PackSearch::default())),
        pack_cursor: 0,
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
    };
    app.set_panel.set_plugins(&app.plugins.list);
    app.build_rows();
    app.search_packs(0);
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
        app.dans.tick(&app.lib, app.stats.data());
        clear_background(app.ui.color(BASE));
        // the skin's snow, above the background and below every panel
        if crate::comp_theme::snow_on(&app.cfg, false) {
            app.snow.draw(1.0);
        }
        let next = match app.screen {
            Screen::Title => app.title(),
            Screen::Select => app.select().await?,
            Screen::Downloads => app.downloads(),
            Screen::Settings => app.settings(),
            Screen::Dans => app.dans_view(),
            Screen::Lookup => app.lookup_view(),
            Screen::Stats | Screen::Profile => app.comp_page(app.screen),
            Screen::Keybinds => app.keybinds_view(),
            Screen::Theme => app.theme_screen(),
            Screen::Import => app.import_screen(),
            Screen::Discord => app.discord_screen(),
            Screen::SkinEditor => app.skin_screen(),
            Screen::Customize => app.customize().await,
            Screen::Plugin => app.plugin_page(),
        };
        app.discord_tick();
        app.plugins_tick();
        app.draw_toasts();
        match next {
            Some(None) => break,
            Some(Some(s)) => {
                if s != Screen::Select {
                    app.stop_preview();
                }
                if app.screen == Screen::Import && s != Screen::Import {
                    app.import_view.leave();
                }
                app.screen = s;
            }
            None => {}
        }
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
                None if *label == "Search" => {
                    next = Some(Some(Screen::Select));
                    self.search_typing = true;
                }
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
            looks::bar(ui, title, &looks::Player { name: &name, rating: &rating, status: &status, profile: &self.cfg.profile, avatar: avatar.as_ref() }, TOP);
        }
        for (i, (label, s)) in NAV.iter().enumerate() {
            let x = nav.x + i as f32 * nav_w;
            let on = match s {
                Some(s) => *s == active && !(self.search_typing && active == Screen::Select),
                None => *label == "Search" && self.search_typing && active == Screen::Select,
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
        ui.text_ex(&sub, x + tx, y + 0.68 * h, 16.0, DIM, Align::Left, Some(w - tx - pad), false);
    }

    // ------------------------------------------------------------ title

    fn title(&mut self) -> Next {
        const ITEMS: [&str; 4] = ["Game Start", "Options", "Downloads", "Exit"];
        let n = ITEMS.len();
        if repeat(&self.keys(KeyCode::Up, &self.cfg.keymap.menu_up.clone())) {
            self.title_sel = (self.title_sel + n - 1) % n;
        }
        if repeat(&self.keys(KeyCode::Down, &self.cfg.keymap.menu_down.clone())) {
            self.title_sel = (self.title_sel + 1) % n;
        }
        let w = self.ui.w();
        let h = self.ui.h();
        let panel_w = (w * 0.34).max(360.0);
        let margin = h * 0.06;
        let logo = h * 0.13;
        let looks::TitleBox { x: sx, y: sy, step: sep, right } = looks::title_box(&self.ui);
        let mut ok = self.ok_pressed();
        for i in 0..n {
            let y = sy + i as f32 * sep;
            if self.ui.hover(sx - 14.0, y - 17.0, right - sx + 14.0, 34.0) {
                if (mouse_delta_position().length()) > 0.0 {
                    self.title_sel = i;
                }
                if is_mouse_button_pressed(MouseButton::Left) {
                    self.title_sel = i;
                    ok = true;
                }
            }
        }
        let avatars: Vec<Option<Texture2D>> = self.profiles.iter().map(|p| p.avatar.clone()).collect::<Vec<_>>().iter().map(|a| a.as_ref().and_then(|p| self.ui.images.get(p))).collect();

        let ui = &self.ui;
        let version = format!("comp v{COMP_VERSION} (Rust port)  ·  based on Etterna {}", crate::online::CLIENT_VERSION);
        if ui.look.kind != Kind::Comp {
            looks::title(ui, self.title_sel, &ITEMS, &version);
        } else {
            ui.rect(0.0, 0.0, w, h, BASE);
            // left panel
            ui.rect(0.0, 0.0, panel_w, h, alpha(SURFACE, 0.92));
            ui.rect(panel_w - 2.0, 0.0, 2.0, h, alpha(ui.accent, 0.85));
            ui.image(&ui.logo, margin, margin, logo, logo, WHITE);
            // Menu Bold zoom 1.1 / Menu Normal zoom 0.42, in Rebirth's 720 space
            ui.text_ex("comp", margin + logo + margin * 0.4, margin + logo * 0.42, 1.1 * 48.0 * 1.5, ui::hex(0xe6e6e8), Align::Left, None, true);
            ui.text_ex("4K stats and dans, offline", margin + logo + margin * 0.4, margin + logo * 0.78, 0.42 * 48.0 * 1.5, ui::hex(0x9a9aa2), Align::Left, Some(panel_w - logo - margin * 2.0), false);
            ui.text_ex(
                &version,
                margin,
                h - margin * 0.6 - 12.0,
                0.36 * 48.0 * 1.5,
                ui::hex(0x9a9aa2),
                Align::Left,
                Some(panel_w - margin * 2.0),
                false,
            );
            // highlight + choices
            let hy = sy + self.title_sel as f32 * sep;
            ui.rect(sx - 14.0, hy - 17.0, panel_w - sx - margin * 0.5 + 14.0, 34.0, alpha(ui::hex(0xe6e6e8), 0.06));
            ui.rect(sx - 14.0, hy - 17.0, 4.0, 34.0, ui.accent);
            for (i, item) in ITEMS.iter().enumerate() {
                let c = if i == self.title_sel { ui::hex(0xe6e6e8) } else { ui::hex(0x9a9aa2) };
                ui.text_ex(item, sx, sy + i as f32 * sep, 0.5 * 48.0 * 1.5, c, Align::Left, None, false);
            }
        }

        // profiles (Rebirth's profileSelect, comp colours)
        let (lx, ly) = (1303.0f32.min(w - 555.0 - 62.0), 50.0);
        let st = self.online.state.lock().unwrap();
        for (i, p) in self.profiles.iter().enumerate().take(6) {
            let y = ly + i as f32 * (109.0 + 57.0);
            let current = p.id == self.cfg.profile.id;
            if current {
                ui.rect(lx - 6.0, y - 6.0, 555.0 + 12.0, 109.0 + 12.0, alpha(ui.accent, 0.25));
            }
            ui.rect(lx, y, 555.0, 109.0, SURFACE);
            match &avatars[i] {
                Some(t) => ui.image_cover(t, lx, y, 109.0, 109.0, WHITE),
                None => ui.rect(lx, y, 109.0, 109.0, SURFACE2),
            }
            let online = if current { st.user.clone() } else { Fetch::Idle };
            let (name, rating_line) = match (&online, current && st.session.is_some()) {
                (Fetch::Done(Some(u)), true) => (format!("{} (#{})", p.display_name, u.ranks[0]), format!("Online - {:5.2}", u.ratings[0])),
                _ => (p.display_name.clone(), format!("Offline - {:5.2}", p.player_rating.unwrap_or(0.0))),
            };
            let top = |yy: f32, size: f32| y + yy + size * 0.6;
            ui.text_ex(&name, lx + 117.0, top(11.0, 27.0), 27.0, ui::hex(0xe6e6e8), Align::Left, Some(393.0 - 117.0 - 25.0), false);
            ui.text_ex(&format!("{} plays", p.plays), lx + 118.0, top(39.0, 18.0), 18.0, ui::hex(0x9a9aa2), Align::Left, None, false);
            ui.text_ex(&format!("{} arrows smashed", p.taps), lx + 118.0, top(62.0, 18.0), 18.0, ui::hex(0x9a9aa2), Align::Left, None, false);
            let g = p.gameplay_seconds;
            ui.text_ex(&format!("{:02}:{:02}:{:02} playtime", g / 3600, g / 60 % 60, g % 60), lx + 118.0, top(85.0, 18.0), 18.0, ui::hex(0x9a9aa2), Align::Left, None, false);
            ui.text_ex("Player Ratings:", lx + 393.0, top(11.0, 27.0), 27.0, ui::hex(0xe6e6e8), Align::Left, Some(555.0 - 393.0 - 8.0), false);
            ui.text_ex(&rating_line, lx + 393.0, top(79.0, 21.6), 21.6, ui::hex(0xe6e6e8), Align::Left, Some(555.0 - 393.0 - 8.0), false);
        }
        drop(st);
        ui.text_ex(&format!("GameMode: {}", self.cfg.prefs.current_game), 1858.0f32.min(w - 62.0), h * 0.99 - 14.0, 0.35 * 48.0 * 1.5, ui::hex(0xe6e6e8), Align::Right, None, false);

        if self.back_pressed() {
            return Some(None);
        }
        if ok {
            return match self.title_sel {
                0 => Some(Some(Screen::Select)),
                1 => Some(Some(Screen::Settings)),
                2 => Some(Some(Screen::Downloads)),
                _ => Some(None),
            };
        }
        None
    }

    // ------------------------------------------------------------ settings

    /// comp's settings panel over song select (wheel left, panel right).
    fn settings(&mut self) -> Next {
        let km = self.cfg.keymap.clone();
        let up = repeat(&self.keys(KeyCode::Up, &km.menu_up));
        let down = repeat(&self.keys(KeyCode::Down, &km.menu_down));
        let left = repeat(&self.keys(KeyCode::Left, &km.menu_left));
        let right = repeat(&self.keys(KeyCode::Right, &km.menu_right));
        let ok = self.ok_pressed();
        let back = self.back_pressed();

        let banners = self.wheel_banners();
        let badges = self.dan_badges();
        self.draw_wheel(&banners, &badges);
        let out = self.set_panel.frame(&self.ui, &mut self.cfg, up, down, left, right, ok, back);
        for k in &out.changed {
            match *k {
                // a theme comes with its own colour, until the player picks one
                "Theme" => {
                    self.cfg.set_comp(crate::look::OWN_COLORS, "true");
                    self.ui.set_theme(&self.cfg);
                }
                "AccentColor" | "reset" | "Skin" | "Font" | "ChristmasInDecember" | crate::look::OWN_COLORS => self.ui.set_theme(&self.cfg),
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
                _ => {}
            }
            if matches!(*k, "plugins" | "reset") {
                self.plugins.apply(&self.cfg);
            }
            if *k == "reset" {
                self.current = None;
                self.build_rows();
                self.toast("Port settings reset to comp's", false);
            }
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

    /// Banner textures for the wheel rows around the cursor.
    fn wheel_banners(&mut self) -> std::collections::HashMap<usize, Texture2D> {
        let first = self.cursor.saturating_sub(8);
        let mut banners = std::collections::HashMap::new();
        for r in self.rows.iter().skip(first).take(17) {
            if let Row::Song(si) = r {
                if let Some(Ok(m)) = &self.lib.songs[*si].meta {
                    if let Some(b) = &m.banner {
                        if let Some(t) = self.ui.images.get(b) {
                            banners.insert(*si, t);
                        }
                    }
                }
            }
        }
        banners
    }

    // ------------------------------------------------------------ song select: rows

    fn build_rows(&mut self) {
        let shown = self.cfg.shown_steps_types();
        let keep = self.rows.get(self.cursor).copied();
        let terms: Vec<String> = self.search.to_lowercase().split_whitespace().map(str::to_string).collect();
        let mut rows = Vec::new();
        if terms.is_empty() {
            for (pi, songs) in self.lib.by_pack.iter().enumerate() {
                let vis: Vec<usize> = songs.iter().copied().filter(|&si| self.lib.visible(si, &shown)).collect();
                if vis.is_empty() {
                    continue;
                }
                rows.push(Row::Pack(pi));
                if self.open_pack == Some(pi) {
                    rows.extend(vis.into_iter().map(Row::Song));
                }
            }
        } else {
            for songs in &self.lib.by_pack {
                for &si in songs {
                    let e = &self.lib.songs[si];
                    if self.lib.visible(si, &shown) && terms.iter().all(|t| e.hay.contains(t.as_str())) {
                        rows.push(Row::Song(si));
                    }
                }
            }
        }
        // a pack index can move when a download is added: match by name
        let keep = keep.map(|k| match k {
            Row::Pack(pi) => Row::Pack(pi),
            r => r,
        });
        self.rows = rows;
        let before = self.cursor;
        self.cursor = keep.and_then(|k| self.rows.iter().position(|r| *r == k)).unwrap_or(self.cursor.min(self.rows.len().saturating_sub(1)));
        if self.cursor != before {
            self.wheel_pos = self.cursor as f32;
        }
        self.rows_built_at = get_time();
    }

    fn current_song_index(&self) -> Option<usize> {
        match self.rows.get(self.cursor) {
            Some(Row::Song(si)) => Some(*si),
            _ => None,
        }
    }

    /// Parse the song under the cursor once the wheel has settled.
    fn load_current(&mut self) {
        let shown = self.cfg.shown_steps_types();
        let Some(si) = self.current_song_index() else {
            self.current = None;
            return;
        };
        let dir = self.lib.songs[si].dir.clone();
        if self.current.as_ref().map(|c| c.dir == dir).unwrap_or(false) || self.load_failed.as_ref().map(|f| f.0 == dir).unwrap_or(false) {
            return;
        }
        if get_time() - self.moved_at < 0.12 {
            return;
        }
        match Song::load(&dir) {
            Ok(song) => {
                let known: Vec<(String, Vec<[f32; 8]>)> = match &self.lib.songs[si].meta {
                    Some(Ok(m)) => m.charts.iter().filter(|c| !c.msd.is_empty()).map(|c| (c.key.clone(), c.msd.clone())).collect(),
                    _ => Vec::new(),
                };
                let mut charts: Vec<ChartInfo> = Vec::new();
                for i in (0..song.charts.len()).filter(|&i| is_shown(&shown, &song.charts[i].steps_type)) {
                    let c = &song.charts[i];
                    let notes = c.notes();
                    let td = c.timing(&song);
                    let times: Vec<f32> = notes.iter().filter(|n| n.kind.is_scored_tap()).map(|n| td.time_at_row(n.row)).collect();
                    let first = times.first().copied().unwrap_or(0.0);
                    let last = times.last().copied().unwrap_or(0.0);
                    let density = crate::nps::NoteRows::new(&notes, td);
                    let key = c.chart_key(&song);
                    let msd = match known.iter().find(|k| k.0 == key) {
                        Some(k) => k.1.clone(),
                        None => self.msd_src.table(&song, c, &key),
                    };
                    charts.push(ChartInfo { index: i, key, length: last - first, notes: times.len(), density, msd });
                }
                charts.sort_by_key(|c| (shown.iter().position(|st| song.charts[c.index].steps_type.eq_ignore_ascii_case(st)).unwrap_or(9), DIFFICULTY_ORDER.iter().position(|d| *d == song.charts[c.index].difficulty).unwrap_or(9), song.charts[c.index].meter));
                self.current = Some(Current { dir, song, charts });
                self.load_failed = None;
            }
            Err(e) => {
                self.current = None;
                self.load_failed = Some((dir, format!("{e:#}")));
            }
        }
    }

    /// Index into `current.charts` matching the preferred difficulty.
    fn chart_slot(&self) -> Option<usize> {
        let c = self.current.as_ref()?;
        if c.charts.is_empty() {
            return None;
        }
        let want = self.diff_pref.as_deref().map(crate::chart::normalize_difficulty);
        let rank = |d: &str| DIFFICULTY_ORDER.iter().position(|x| *x == d).unwrap_or(9) as i32;
        Some(match want {
            Some(w) => (0..c.charts.len()).min_by_key(|&i| (rank(&c.song.charts[c.charts[i].index].difficulty) - rank(&w)).abs()).unwrap_or(c.charts.len() - 1),
            None => c.charts.len() - 1,
        })
    }

    fn stop_preview(&mut self) {
        if let Some(a) = self.audio.as_mut() {
            a.stop();
        }
        self.preview_for = None;
    }

    fn update_preview(&mut self) {
        let Some(c) = &self.current else {
            if self.preview_for.is_some() {
                self.stop_preview();
            }
            return;
        };
        let now = get_time();
        let same = self.preview_for.as_ref() == Some(&c.dir);
        if same && now < self.preview_until {
            return;
        }
        if !same && now - self.moved_at < 0.35 {
            return;
        }
        let Some(music) = c.song.music.clone() else { return };
        let len = if c.song.sample_length > 0.5 { c.song.sample_length } else { 12.0 };
        let start = c.song.sample_start.max(0.0);
        let vol = self.cfg.prefs.menu_music_volume();
        let rate = self.rate;
        let dir = c.dir.clone();
        if let Some(a) = self.audio.as_mut() {
            match a.play(&music, rate, 0.0, start, vol) {
                Ok(_) => {
                    self.preview_for = Some(dir);
                    self.preview_until = now + (len / rate) as f64;
                }
                Err(e) => {
                    self.preview_for = Some(dir);
                    self.preview_until = f64::MAX;
                    eprintln!("preview: {e:#}");
                }
            }
        }
    }

    fn set_rate(&mut self, r: f32) {
        let r = (r * 100.0).round() / 100.0;
        if (0.3..=3.0).contains(&r) && (r - self.rate).abs() > 1e-4 {
            self.rate = r;
            self.preview_until = 0.0;
        }
    }

    // ------------------------------------------------------------ song select

    /// The wheel's left edge and width. Til Death has it on the right, but
    /// the settings panel covers that side.
    fn wheel_box(&self) -> (f32, f32) {
        let w = self.ui.w();
        match self.ui.look.kind {
            Kind::Comp => (PAD, 0.43 * w),
            Kind::TilDeath if self.screen == Screen::Select => (0.57 * w, 0.43 * w),
            Kind::TilDeath => (0.0, 0.43 * w),
            Kind::Rebirth => (0.0, 0.46 * w),
        }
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

    async fn select(&mut self) -> Result<Next> {
        let km = self.cfg.keymap.clone();
        let ctrl = ctrl();
        let effect_key = pressed(&km.effect_up) || pressed(&km.effect_down);

        // comp's wheel keys: Left/Right songs, Up Up / Down Down difficulty.
        // Game buttons work as menu buttons (dance: Left Down Up Right).
        let lane = |i: usize| km.lanes.get(i).cloned().unwrap_or_default();
        let (k_left, k_down, k_up, k_right) = ([lane(0), km.menu_left.clone()].concat(), [lane(1), km.menu_down.clone()].concat(), [lane(2), km.menu_up.clone()].concat(), [lane(3), km.menu_right.clone()].concat());
        let bound: Vec<KeyCode> = [k_left.clone(), k_down.clone(), k_up.clone(), k_right.clone(), km.start.clone(), km.back.clone()].concat();
        let bound_pressed = pressed(&bound);

        // typing: a key that isn't a game/menu button starts a search; once
        // typing, everything types until Enter (keeps the search) or Esc
        let mut typed = false;
        while let Some(ch) = get_char_pressed() {
            if ch.is_control() || ctrl || effect_key {
                continue;
            }
            if !self.search_typing && (bound_pressed || ch == ' ') {
                continue;
            }
            self.search_typing = true;
            self.search.push(ch);
            typed = true;
        }
        if repeat(&[KeyCode::Backspace]) && !self.search.is_empty() {
            self.search.pop();
            self.search_typing = !self.search.is_empty();
            typed = true;
        }
        if typed {
            self.cursor = 0;
            self.wheel_pos = 0.0;
            self.build_rows();
            self.moved_at = get_time();
        }
        // while typing only the arrow keys and the mouse move
        let nav = |keys: &[KeyCode], arrow: KeyCode| if self.search_typing { repeat(&[arrow]) } else { repeat(&[keys, &[arrow]].concat()) };

        let n = self.rows.len().max(1);
        let mut moved = false;
        let wheel_y = mouse_wheel().1;
        let (wheel_x, wheel_w) = self.wheel_box();
        let mx = mouse_position().0 / self.ui.s;
        let over_wheel = mx >= wheel_x - PAD && mx < wheel_x + wheel_w + 24.0;
        if (nav(&k_left, KeyCode::Left) && !ctrl) || (wheel_y > 0.0 && over_wheel) {
            self.cursor = (self.cursor + n - 1) % n;
            moved = true;
        }
        if (nav(&k_right, KeyCode::Right) && !ctrl) || (wheel_y < 0.0 && over_wheel) {
            self.cursor = (self.cursor + 1) % n;
            moved = true;
        }
        if repeat(&[KeyCode::PageUp]) {
            self.cursor = self.cursor.saturating_sub(12);
            moved = true;
        }
        if repeat(&[KeyCode::PageDown]) {
            self.cursor = (self.cursor + 12).min(n - 1);
            moved = true;
        }
        if is_key_pressed(KeyCode::Home) {
            self.cursor = 0;
            moved = true;
        }
        if is_key_pressed(KeyCode::End) {
            self.cursor = n - 1;
            moved = true;
        }
        // click a wheel item: select it; click the current one: open/play
        let mut ok = if self.search_typing && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)) {
            self.search_typing = false;
            false
        } else {
            self.ok_pressed()
        };
        let cy = TOP + (1080.0 - TOP) / 2.0 - ITEM_H;
        if is_mouse_button_pressed(MouseButton::Left) && self.ui.hover(wheel_x, TOP, wheel_w, 1080.0 - TOP) {
            let (_, my) = mouse_position();
            let d = ((my / self.ui.s - cy) / ITEM_H).round() as i64;
            let idx = self.cursor as i64 + d;
            if d == 0 {
                ok = true;
            } else if idx >= 0 && (idx as usize) < self.rows.len() {
                self.cursor = idx as usize;
                moved = true;
            }
        }
        // right click on the wheel side: pause/resume the music
        if is_mouse_button_pressed(MouseButton::Right) && over_wheel {
            let here = self.current.as_ref().map(|c| c.dir.clone());
            if self.preview_until.is_infinite() && self.preview_for == here {
                self.preview_until = 0.0; // resume (from the sample start)
            } else if let Some(a) = self.audio.as_mut() {
                a.stop();
                self.preview_for = here;
                self.preview_until = f64::INFINITY;
            }
        }
        if moved {
            self.moved_at = get_time();
        }
        // the wheel glides to the cursor; long jumps snap
        let target = self.cursor as f32;
        if (target - self.wheel_pos).abs() > 8.0 {
            self.wheel_pos = target;
        }
        self.wheel_pos += (target - self.wheel_pos) * (1.0 - (-get_frame_time() * 18.0).exp());

        // difficulty: Up Up / Down Down within 0.4 s, or a click on a chip
        let mut dir = 0;
        if !ctrl && (if self.search_typing { is_key_pressed(KeyCode::Up) } else { pressed(&k_up) || is_key_pressed(KeyCode::Up) }) {
            dir = -1;
        }
        if !ctrl && (if self.search_typing { is_key_pressed(KeyCode::Down) } else { pressed(&k_down) || is_key_pressed(KeyCode::Down) }) {
            dir = 1;
        }
        let mut step = 0;
        if dir != 0 {
            let now = get_time();
            match self.diff_tap {
                Some((d, t)) if d == dir && now - t < 0.4 => {
                    step = dir;
                    self.diff_tap = None;
                }
                _ => self.diff_tap = Some((dir, now)),
            }
        }
        let chip = self.chip_req.take();
        if let (Some(slot), Some(c)) = (self.chart_slot(), self.current.as_ref()) {
            let s = match chip {
                Some(k) => k.min(c.charts.len() - 1),
                None => (slot as i32 + step).clamp(0, c.charts.len() as i32 - 1) as usize,
            };
            if s != slot {
                self.diff_pref = Some(c.song.charts[c.charts[s].index].difficulty.clone());
            }
        }
        // rate: EffectUp/Down 0.05, Ctrl+[ / Ctrl+] 0.01, clicks on it
        if let Some(r) = self.rate_req.take() {
            self.set_rate(r);
        }
        if ctrl && is_key_pressed(KeyCode::RightBracket) {
            self.set_rate(self.rate + 0.01);
        }
        if ctrl && is_key_pressed(KeyCode::LeftBracket) {
            self.set_rate(self.rate - 0.01);
        }
        if pressed(&km.effect_up) || ctrl && is_key_pressed(KeyCode::Up) {
            self.set_rate(self.rate + 0.05);
        }
        if pressed(&km.effect_down) || ctrl && is_key_pressed(KeyCode::Down) {
            self.set_rate(self.rate - 0.05);
        }
        if is_key_pressed(KeyCode::F8) {
            self.autoplay = !self.autoplay;
            self.toast(if self.autoplay { "Autoplay on" } else { "Autoplay off" }, false);
        }
        if is_key_pressed(KeyCode::F7) {
            self.practice = !self.practice;
            self.toast(if self.practice { "Practice mode on" } else { "Practice mode off" }, false);
        }

        if self.back_pressed() {
            if !self.search.is_empty() {
                self.search.clear();
                self.search_typing = false;
                self.build_rows();
            } else if let Some(pi) = self.open_pack.take() {
                self.build_rows();
                self.cursor = self.rows.iter().position(|r| *r == Row::Pack(pi)).unwrap_or(0);
                self.wheel_pos = self.cursor as f32;
            } else {
                return Ok(Some(Some(Screen::Title)));
            }
            self.moved_at = get_time();
        }

        self.load_current();
        self.update_preview();
        if let (Some(c), Some(slot)) = (&self.current, self.chart_slot()) {
            if get_time() - self.moved_at > 0.3 {
                self.online.request_board(&c.charts[slot].key);
            }
        }

        if let Some(key) = self.watch_req.take() {
            if let (Some(slot), Some(sc)) = (self.chart_slot(), self.scores.by_key(&key).cloned()) {
                match game::Watch::load(&self.cfg, &sc) {
                    Some(w) => {
                        self.stop_preview();
                        let c = self.current.as_ref().unwrap();
                        let ci = c.charts[slot].index;
                        let mut rate = sc.rate;
                        self.plugins.set_chart(self.selected_facts());
                        crate::discord::set_chart(self.selected_facts());
                        let r = game::gameplay(&self.cfg, &c.song, ci, &mut rate, false, 0.0, &mut self.ui, &mut self.scores, &mut self.plugins, Some(w), false, None).await;
                        clear_input_queue();
                        if let Err(e) = r {
                            self.toast(format!("replay: {e:#}"), true);
                        }
                        self.moved_at = get_time();
                        self.preview_until = 0.0;
                        return Ok(None);
                    }
                    None => self.toast("No replay saved for this score", true),
                }
            }
        }

        if ok {
            match self.rows.get(self.cursor).copied() {
                Some(Row::Pack(pi)) => {
                    self.open_pack = if self.open_pack == Some(pi) { None } else { Some(pi) };
                    self.build_rows();
                    self.cursor = self.rows.iter().position(|r| *r == Row::Pack(pi)).unwrap_or(0);
                    self.wheel_pos = self.cursor as f32;
                    self.moved_at = get_time();
                }
                Some(Row::Song(_)) => {
                    if let Some(slot) = self.chart_slot() {
                        self.stop_preview();
                        let c = self.current.as_ref().unwrap();
                        let ci = c.charts[slot].index;
                        let mut rate = self.rate;
                        self.plugins.set_chart(self.selected_facts());
                        crate::discord::set_chart(self.selected_facts());
                        let r = game::gameplay(&self.cfg, &c.song, ci, &mut rate, self.autoplay, 0.0, &mut self.ui, &mut self.scores, &mut self.plugins, None, self.practice, None).await;
                        // keys pressed in gameplay must not type into the search
                        clear_input_queue();
                        self.rate = rate;
                        if let Err(e) = r {
                            self.toast(format!("gameplay: {e:#}"), true);
                        }
                        self.moved_at = get_time();
                        self.preview_until = 0.0;
                        return Ok(None);
                    }
                }
                None => {}
            }
        }

        // textures the frame needs (decoded off-thread)
        let bg = self.current.as_ref().and_then(|c| c.song.background.clone()).and_then(|p| self.ui.images.get(&p));
        let banner = self.current.as_ref().and_then(|c| c.song.banner.clone().or(c.song.background.clone())).and_then(|p| self.ui.images.get(&p));
        let banners = self.wheel_banners();
        let badges = self.dan_badges();

        if let Some(t) = &bg {
            self.ui.image_cover(t, 0.0, 0.0, self.ui.w(), 1080.0, alpha(WHITE, self.ui.look.background));
        }
        self.draw_wheel(&banners, &badges);
        self.draw_song_panel(banner.as_ref(), &badges);
        let next = self.top_bar(Screen::Select);
        if !self.search.is_empty() {
            let ui = &self.ui;
            let (x, w) = self.wheel_box();
            ui.rect(x, TOP + 12.0, w, 40.0, alpha(SURFACE2, 0.97));
            ui.rect(x, TOP + 12.0, 4.0, 40.0, ui.accent);
            ui.text_ex(&format!("search  ·  {}{}", self.search, if self.search_typing { "_" } else { "" }), x + 18.0, TOP + 32.0, 16.0, TEXT, Align::Left, Some(w - 140.0), false);
            ui.text_ex(&format!("{} songs", self.rows.len()), x + w - 14.0, TOP + 32.0, 13.0, DIM, Align::Right, None, false);
        }
        Ok(next)
    }

    fn pref_chart<'a>(&self, m: &'a crate::library::SongMeta) -> Option<&'a crate::library::ChartMeta> {
        let shown = self.cfg.shown_steps_types();
        let rank = |d: &str| DIFFICULTY_ORDER.iter().position(|x| *x == d).unwrap_or(9) as i32;
        let want = self.diff_pref.as_deref().map(|d| rank(&crate::chart::normalize_difficulty(d))).unwrap_or(9);
        m.charts.iter().filter(|c| is_shown(&shown, &c.steps_type)).min_by_key(|c| (rank(&c.difficulty) - want).abs())
    }

    /// The best grade on any of the song's shown charts (Song::GetHighestGrade).
    fn song_grade(&self, m: &crate::library::SongMeta) -> Option<&'static str> {
        let shown = self.cfg.shown_steps_types();
        let best = m.charts.iter().filter(|c| is_shown(&shown, &c.steps_type)).filter_map(|c| self.scores.best(&c.key)).map(|b| b.wife_j4).fold(None, |a: Option<f32>, w| Some(a.map_or(w, |a| a.max(w))))?;
        Some(crate::judge::grade(best, self.cfg.prefs.use_mid_grades).1)
    }

    /// Dan badge textures the frame needs: the wheel's charts and the panel's.
    fn dan_badges(&mut self) -> std::collections::HashMap<PathBuf, Texture2D> {
        let mut want: Vec<PathBuf> = Vec::new();
        let base = self.wheel_pos.round() as i64;
        for d in -8i64..=8 {
            let idx = base + d;
            if let Some(Row::Song(si)) = (idx >= 0).then(|| self.rows.get(idx as usize)).flatten() {
                let e = &self.lib.songs[*si];
                if let Some(Ok(m)) = &e.meta {
                    // D.chartDan: worked out in the background when missing
                    if let Some(cd) = self.pref_chart(m).and_then(|c| self.dans.want(&c.key, self.rate, &e.dir)) {
                        want.push(self.dans.badge(&cd));
                    }
                }
            }
        }
        if let (Some(c), Some(slot)) = (&self.current, self.chart_slot()) {
            for (k, ch) in c.charts.iter().enumerate() {
                let cd = self.dans.want(&ch.key, self.rate, &c.dir);
                if let Some(cd) = cd.filter(|_| k == slot) {
                    want.push(self.dans.badge(&cd));
                }
            }
        }
        want.into_iter().filter_map(|p| self.ui.images.get(&p).map(|t| (p, t))).collect()
    }

    /// WHEELDATA:GetFolderAverageDifficulty: the songs' hardest MSD, averaged.
    fn pack_average(&self, pi: usize, shown: &[&str]) -> Option<f32> {
        let mut sum = (0.0f32, 0u32);
        for &si in &self.lib.by_pack[pi] {
            if let Some(Ok(m)) = &self.lib.songs[si].meta {
                let top = m.charts.iter().filter(|c| is_shown(shown, &c.steps_type)).map(|c| c.msd_at(1.0, 0)).fold(0.0f32, f32::max);
                if top > 0.0 {
                    sum = (sum.0 + top, sum.1 + 1);
                }
            }
        }
        (sum.1 > 0).then(|| sum.0 / sum.1 as f32)
    }

    /// A wheel row for the looks that draw their own.
    fn row_item<'a>(&'a self, row: Row, current: bool, banners: &'a std::collections::HashMap<usize, Texture2D>, badges: &'a std::collections::HashMap<PathBuf, Texture2D>, shown: &[&str]) -> looks::Item<'a> {
        let mut it = looks::Item { current, ..Default::default() };
        match row {
            Row::Pack(pi) => {
                let count = self.lib.by_pack[pi].iter().filter(|&&si| self.lib.visible(si, shown)).count();
                it.title = &self.lib.packs[pi];
                it.sub = format!("{count} Songs");
                it.msd = self.pack_average(pi, shown);
                it.pack = true;
            }
            Row::Song(si) => {
                let e = &self.lib.songs[si];
                it.title = e.title();
                it.sub = e.artist().to_string();
                it.banner = banners.get(&si);
                let Some(Ok(m)) = &e.meta else { return it };
                let Some(c) = self.pref_chart(m) else { return it };
                let dan = self.dans.chart(&c.key, self.rate);
                it.badge = dan.as_ref().and_then(|cd| badges.get(&self.dans.badge(cd)));
                it.chart = Some(match &dan {
                    Some(cd) => (crate::dans::name(cd), TEXT),
                    None => (diff_short(&c.difficulty).to_string(), diff_color(&c.difficulty)),
                });
                it.msd = (!c.msd.is_empty()).then(|| c.msd_at(self.rate, 0));
                it.grade = self.song_grade(m);
            }
        }
        it
    }

    fn draw_wheel(&self, banners: &std::collections::HashMap<usize, Texture2D>, badges: &std::collections::HashMap<PathBuf, Texture2D>) {
        let shown = self.cfg.shown_steps_types();
        let ui = &self.ui;
        let (left, wheel_w) = self.wheel_box();
        let cx = left + wheel_w / 2.0;
        let own_rows = ui.look.kind != Kind::Comp;
        if own_rows {
            looks::wheel_back(ui, left, wheel_w, TOP);
        }
        let cy = TOP + (1080.0 - TOP) / 2.0 - ITEM_H;
        let base = self.wheel_pos.round() as i64;
        for d in -8i64..=8 {
            let idx = base + d;
            if idx < 0 || idx as usize >= self.rows.len() {
                continue;
            }
            let off = idx as f32 - self.wheel_pos;
            let y = cy + off * ITEM_H;
            if y < TOP - ITEM_H || y > 1080.0 + ITEM_H {
                continue;
            }
            let a = (1.0 - (off.abs() - 4.0).max(0.0) * 0.35).max(0.0);
            if a <= 0.0 {
                continue;
            }
            let current = idx as usize == self.cursor;
            match self.rows[idx as usize] {
                row if own_rows => {
                    let item = self.row_item(row, current, banners, badges, &shown);
                    looks::row(ui, &item, looks::RowBox { x: left, w: wheel_w, y, h: ITEM_H, a });
                }
                Row::Pack(pi) => {
                    ui.rect(left, y - 39.0, wheel_w, 78.0, if current { alpha(ui.accent, 0.16 * a) } else { alpha(SURFACE2, 0.95 * a) });
                    ui.rect(left, y - 39.0, 4.0, 78.0, alpha(if current { ui.accent } else { FAINT }, a));
                    let count = self.lib.by_pack[pi].iter().filter(|&&si| self.lib.visible(si, &shown)).count();
                    ui.text_ex(&self.lib.packs[pi], cx - 384.8 * wheel_w / 825.6, y - 12.0, 21.0, alpha(TEXT, a), Align::Left, Some(wheel_w * 0.7), false);
                    ui.text_ex(&format!("{count} songs"), cx - 384.8 * wheel_w / 825.6, y + 18.0, 15.0, alpha(DIM, a), Align::Left, None, false);
                    if let Some(avg) = self.pack_average(pi, &shown).filter(|_| self.open_pack != Some(pi)) {
                        ui.text_ex(&format!("{avg:.1} avg"), left + wheel_w - 18.0, y, 18.0, alpha(ui.accent, a), Align::Right, None, false);
                    }
                    if self.open_pack == Some(pi) {
                        ui.text_ex("open", left + wheel_w - 18.0, y, 18.0, alpha(ui.accent, a), Align::Right, None, false);
                    }
                }
                Row::Song(si) => {
                    let e = &self.lib.songs[si];
                    let meta = match &e.meta {
                        Some(Ok(m)) => Some(m),
                        _ => None,
                    };
                    let chart = meta.and_then(|m| self.pref_chart(m));
                    ui.rect(left, y - 39.0, wheel_w, 78.0, if current { alpha(ui.accent, 0.14 * a) } else { alpha(SURFACE, 0.92 * a) });
                    let stripe = if current { ui.accent } else { chart.map(|c| diff_color(&c.difficulty)).unwrap_or(FAINT) };
                    ui.rect(left, y - 39.0, 4.0, 78.0, alpha(stripe, a));
                    let bx = left + 14.0;
                    match banners.get(&si) {
                        Some(t) => ui.image_cover(t, bx, y - 22.0, 140.0, 44.0, alpha(WHITE, a)),
                        None => ui.rect(bx, y - 22.0, 140.0, 44.0, alpha(SURFACE2, a)),
                    }
                    let tx = left + 170.0;
                    let right_col = left + wheel_w - 110.0;
                    let tmax = (wheel_w * 0.5).min(left + wheel_w - 186.0 - tx);
                    ui.text_ex(e.title(), tx, y - 13.0, 19.0, alpha(TEXT, a), Align::Left, Some(tmax), false);
                    ui.text_ex(e.artist(), tx, y + 15.0, 14.0, alpha(DIM, a), Align::Left, Some(tmax), false);
                    if let (Some(c), Some(m)) = (chart, meta) {
                        // dan badge and name, MSD under it, grade on the right
                        let dan = self.dans.chart(&c.key, self.rate);
                        if let Some(t) = dan.as_ref().and_then(|cd| badges.get(&self.dans.badge(cd))) {
                            let bh = ITEM_H * 0.5;
                            let bw = bh * t.width() / t.height().max(1.0);
                            ui.image(t, left + wheel_w - 150.0 - bw / 2.0, y - bh / 2.0, bw, bh, alpha(WHITE, a));
                        }
                        let dan_name = match &dan {
                            Some(cd) => crate::dans::name(cd),
                            None => diff_short(&c.difficulty).to_string(),
                        };
                        ui.text_ex(&dan_name, right_col, y - 12.0, 17.0, alpha(if dan.is_some() { TEXT } else { diff_color(&c.difficulty) }, a), Align::Left, None, false);
                        let msd = if c.msd.is_empty() { "…".to_string() } else { format!("{:.2}", c.msd_at(self.rate, 0)) };
                        ui.text_ex(&msd, right_col, y + 14.0, 15.0, alpha(DIM, a), Align::Left, None, false);
                        if let Some(g) = self.song_grade(m) {
                            ui.text_ex(g, left + wheel_w - 18.0, y, 17.0, alpha(TEXT, a), Align::Right, None, false);
                        }
                    }
                }
            }
        }
        if self.rows.is_empty() {
            ui.text_ex(if self.lib.loading() { "loading songs…" } else { "no songs match" }, left + 24.0, cy, 19.0, DIM, Align::Left, None, false);
        }
    }

    fn draw_song_panel(&self, banner: Option<&Texture2D>, badges: &std::collections::HashMap<PathBuf, Texture2D>) {
        let shown = self.cfg.shown_steps_types();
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
                ui.large(&self.lib.packs[*pi], x, py + 36.0, 28.0, TEXT, Align::Left, Some(inner));
                let songs = &self.lib.by_pack[*pi];
                let vis = songs.iter().filter(|&&si| self.lib.visible(si, &shown)).count();
                ui.text_ex(&format!("{vis} songs"), x, py + 84.0, 16.0, DIM, Align::Left, None, false);
                // the first few songs as a peek
                for (k, &si) in songs.iter().filter(|&&si| self.lib.visible(si, &shown)).take(20).enumerate() {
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
        let out = self.keybinds.frame(&self.ui, &mut self.cfg, TOP);
        let next = self.top_bar(Screen::Settings);
        match out {
            crate::keybinds::Out::Back => Some(Some(Screen::Settings)),
            crate::keybinds::Out::Toast(m, bad) => {
                self.toast(m, bad);
                next
            }
            crate::keybinds::Out::Stay => next,
        }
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
    fn plugin_page(&mut self) -> Next {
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
        let banners = self.wheel_banners();
        let badges = self.dan_badges();
        self.draw_wheel(&banners, &badges);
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
        self.open_pack = self.lib.by_pack.iter().position(|songs| songs.contains(&si));
        self.build_rows();
        if let Some(i) = self.rows.iter().position(|r| *r == Row::Song(si)) {
            self.cursor = i;
            self.wheel_pos = i as f32;
        }
        self.diff_pref = Some(difficulty.to_string());
        if let Some(r) = rate {
            self.set_rate(r);
        }
        self.moved_at = get_time();
    }

    // ------------------------------------------------------------ downloads

    /// Search EtternaOnline's packs on a thread (page 0 replaces, later pages append).
    fn search_packs(&mut self, page: u32) {
        let q = self.pack_query.clone();
        {
            let mut ps = self.packs.lock().unwrap();
            if ps.loading && ps.query == q && ps.page == page {
                return;
            }
            ps.loading = true;
            ps.query = q.clone();
            ps.page = page;
            ps.error = None;
        }
        let prefs = self.dl.prefs().clone();
        let out = self.packs.clone();
        std::thread::spawn(move || {
            let r = downloads::search(&prefs, &q, page, 40);
            let mut ps = out.lock().unwrap();
            if ps.query != q || ps.page != page {
                return; // a newer search took over
            }
            ps.loading = false;
            match r {
                Ok((found, packs)) => {
                    ps.found = found;
                    if page == 0 {
                        ps.packs = packs;
                    } else {
                        ps.packs.extend(packs);
                    }
                }
                Err(e) => ps.error = Some(format!("{e:#}")),
            }
        });
    }

    fn downloads(&mut self) -> Next {
        // typing searches after a short pause
        let mut typed = false;
        while let Some(ch) = get_char_pressed() {
            if !ch.is_control() && !ctrl() {
                self.pack_query.push(ch);
                typed = true;
            }
        }
        if repeat(&[KeyCode::Backspace]) && !self.pack_query.is_empty() {
            self.pack_query.pop();
            typed = true;
        }
        if typed {
            self.pack_query_at = get_time();
            self.pack_cursor = 0;
        }
        if self.pack_query_at > 0.0 && get_time() - self.pack_query_at > 0.35 {
            self.pack_query_at = -1.0;
            self.search_packs(0);
        }
        let (count, found, loading, page) = {
            let ps = self.packs.lock().unwrap();
            (ps.packs.len(), ps.found, ps.loading, ps.page)
        };
        let n = count.max(1);
        let wy = mouse_wheel().1;
        if repeat(&[KeyCode::Up]) || wy > 0.0 {
            self.pack_cursor = self.pack_cursor.saturating_sub(1);
        }
        if repeat(&[KeyCode::Down]) || wy < 0.0 {
            self.pack_cursor = (self.pack_cursor + 1).min(n - 1);
        }
        if repeat(&[KeyCode::PageUp]) {
            self.pack_cursor = self.pack_cursor.saturating_sub(10);
        }
        if repeat(&[KeyCode::PageDown]) {
            self.pack_cursor = (self.pack_cursor + 10).min(n - 1);
        }
        // near the end: fetch the next page
        if count > 0 && self.pack_cursor + 6 >= count && (count as u64) < found && !loading {
            self.search_packs(page + 1);
        }
        let list_w = 0.43 * self.ui.w();
        let list_top = TOP + PAD + 64.0;
        let rh = 84.0;
        let first = self.pack_cursor.saturating_sub(4);
        let mut ok = self.ok_pressed();
        if is_mouse_button_pressed(MouseButton::Left) && self.ui.hover(PAD, list_top, list_w, 1080.0 - list_top) {
            let (_, my) = mouse_position();
            let k = ((my / self.ui.s - list_top) / rh) as usize + first;
            if k < count {
                if k == self.pack_cursor {
                    ok = true;
                }
                self.pack_cursor = k;
            }
        }
        if ok {
            let pack = self.packs.lock().unwrap().packs.get(self.pack_cursor).cloned();
            if let Some(p) = pack {
                match self.dl.enqueue(p.clone()) {
                    Ok(_) => self.toast(format!("Downloading {}", p.name), false),
                    Err(e) => self.toast(format!("{e:#}"), true),
                }
            }
        }
        if is_key_pressed(KeyCode::Delete) {
            // cancel the selected job, or the newest running one
            if let Some(j) = self.dl.jobs().into_iter().rev().find(|j| matches!(j.state(), JobState::Queued | JobState::Downloading)) {
                j.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                self.toast(format!("Cancelled {}", j.pack.name), false);
            }
        }
        if self.back_pressed() {
            if !self.pack_query.is_empty() {
                self.pack_query.clear();
                self.search_packs(0);
                self.pack_cursor = 0;
            } else {
                return Some(Some(Screen::Select));
            }
        }

        let dest = self.dl.prefs().dest.clone();
        let ui = &self.ui;
        let w = ui.w();
        // search field
        ui.rect(PAD, TOP + PAD, list_w, 50.0, SURFACE2);
        ui.rect(PAD, TOP + PAD, 4.0, 50.0, ui.accent);
        if self.pack_query.is_empty() {
            ui.text_ex("type to search EtternaOnline packs  ·  most played first", PAD + 18.0, TOP + PAD + 25.0, 16.0, DIM, Align::Left, Some(list_w - 150.0), false);
        } else {
            ui.text_ex(&format!("{}_", self.pack_query), PAD + 18.0, TOP + PAD + 25.0, 17.0, TEXT, Align::Left, Some(list_w - 150.0), false);
        }
        ui.text_ex(&if loading { "searching…".to_string() } else { format!("{found} packs") }, PAD + list_w - 14.0, TOP + PAD + 25.0, 13.0, DIM, Align::Right, None, false);
        let ps = self.packs.lock().unwrap();
        if let Some(e) = &ps.error {
            ui.text_ex(e, PAD + 18.0, list_top + 30.0, 15.0, BAD, Align::Left, Some(list_w - 36.0), false);
        }
        let visible = ((1080.0 - list_top - PAD) / rh) as usize;
        for (k, p) in ps.packs.iter().enumerate().skip(first).take(visible) {
            let y = list_top + (k - first) as f32 * rh;
            let cur = k == self.pack_cursor;
            let installed = downloads::installed_dir(&dest, &p.name).is_some() || self.lib.packs.iter().any(|x| x.eq_ignore_ascii_case(&p.name));
            ui.rect(PAD, y, list_w, rh - 6.0, if cur { alpha(ui.accent, 0.14) } else { alpha(SURFACE, 0.92) });
            ui.rect(PAD, y, 4.0, rh - 6.0, if cur { ui.accent } else if installed { GOOD } else { FAINT });
            let tx = PAD + 24.0;
            ui.text_ex(&p.name, tx, y + 26.0, 19.0, TEXT, Align::Left, Some(list_w - 200.0), false);
            let tags = if p.tags.is_empty() { String::new() } else { format!("  ·  {}", p.tags.join(", ")) };
            ui.text_ex(&format!("{} songs  ·  {}{tags}", p.songs, p.size_text), tx, y + 54.0, 14.0, DIM, Align::Left, Some(list_w - 200.0), false);
            ui.text_ex(&format!("{:.2}", p.overall), PAD + list_w - 16.0, y + 26.0, 17.0, ui.accent, Align::Right, None, false);
            if installed {
                ui.text_ex("installed", PAD + list_w - 16.0, y + 54.0, 14.0, GOOD, Align::Right, None, false);
            } else {
                ui.text_ex(&format!("{} plays", p.plays), PAD + list_w - 16.0, y + 54.0, 14.0, DIM, Align::Right, None, false);
            }
        }

        // right panel: the selected pack and the queue
        let px = PAD + list_w + 24.0;
        let pw = w - px - PAD;
        let py = TOP + PAD;
        let ph = 1080.0 - TOP - 2.0 * PAD;
        let inner = pw - 48.0;
        let x = px + 24.0;
        ui.rect(px, py, pw, ph, alpha(SURFACE, 0.94));
        ui.rect(px, py, 48.0, 3.0, ui.accent);
        if let Some(p) = ps.packs.get(self.pack_cursor) {
            ui.large(&p.name, x, py + 40.0, 28.0, TEXT, Align::Left, Some(inner));
            ui.text_ex(&if p.tags.is_empty() { "no tags".to_string() } else { p.tags.join("  ·  ") }, x, py + 88.0, 16.0, DIM, Align::Left, Some(inner), false);
            let by = py + 136.0;
            let cols = [(x, "avg msd", format!("{:.2}", p.overall)), (x + inner * 0.33, "songs", p.songs.to_string()), (x + inner * 0.62, "size", p.size_text.clone())];
            for (cx, label, val) in cols {
                ui.text_ex(&spaced(label), cx, by, 12.0, DIM, Align::Left, None, false);
                ui.large(&val, cx, by + 42.0, 34.0, TEXT, Align::Left, Some(inner * 0.3));
            }
            ui.rect(x, by + 92.0, inner, 1.0, LINE);
            let installed = downloads::installed_dir(&dest, &p.name).is_some();
            let line = if installed { "Already installed.".to_string() } else { format!("Enter to download  ·  {} plays on EtternaOnline", p.plays) };
            ui.text_ex(&line, x, by + 116.0, 15.0, if installed { GOOD } else { TEXT }, Align::Left, Some(inner), false);
        } else if !loading && ps.error.is_none() {
            ui.large("No packs found", x, py + 40.0, 28.0, DIM, Align::Left, None);
        }
        drop(ps);

        let qy = py + 300.0;
        ui.text_ex(&spaced("downloads"), x, qy, 12.0, DIM, Align::Left, None, false);
        let jobs = self.dl.jobs();
        if jobs.is_empty() {
            ui.text_ex("Nothing downloading.", x, qy + 34.0, 15.0, DIM, Align::Left, None, false);
        }
        for (k, j) in jobs.iter().rev().take(9).enumerate() {
            let y = qy + 30.0 + k as f32 * 62.0;
            let st = j.state();
            let (status, col) = match &st {
                JobState::Queued => ("queued".to_string(), DIM),
                JobState::Downloading => (format!("{:.0}%  ·  {:.1} MB/s", j.progress() * 100.0, j.speed() / 1e6), TEXT),
                JobState::Extracting => ("unzipping…".to_string(), TEXT),
                JobState::Done { files, .. } => (format!("installed  ·  {files} files"), GOOD),
                JobState::Failed(e) => (e.clone(), BAD),
                JobState::Cancelled => ("cancelled".to_string(), DIM),
            };
            ui.text_ex(&j.pack.name, x, y + 10.0, 16.0, TEXT, Align::Left, Some(inner * 0.55), false);
            ui.text_ex(&status, x + inner, y + 10.0, 14.0, col, Align::Right, Some(inner * 0.42), false);
            ui.rect(x, y + 28.0, inner, 6.0, SURFACE2);
            let frac = match st {
                JobState::Extracting | JobState::Done { .. } => 1.0,
                _ => j.progress(),
            };
            ui.rect(x, y + 28.0, inner * frac, 6.0, if matches!(st, JobState::Failed(_)) { BAD } else { ui.accent });
        }
        ui.text_ex(&format!("Packs install to {}", dest.display()), x, py + 860.0, 13.0, FAINT, Align::Left, Some(inner), false);
        ui.text_ex("Enter download   ·   Del cancel   ·   type to search   ·   Esc back", x, py + 892.0, 13.0, FAINT, Align::Left, Some(inner), false);
        self.top_bar(Screen::Downloads)
    }
}
