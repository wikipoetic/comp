// Work in progress port: some fields are read now and used later.

mod accuracy;
mod arrow_effects;
mod audio;
mod chart;
mod collections;
mod comp_theme;
mod config;
mod dancalc;
mod customize;
mod dans;
mod dans_screen;
mod discord;
mod discord_screen;
mod downloads;
mod elements;
mod files;
mod filter;
mod frame_limit;
mod raw_input;
mod game;
mod import;
mod import_screen;
mod judge;
mod keybinds;
mod library;
mod look;
mod looks;
mod lookup;
mod lua;
mod media;
mod menu;
mod minacalc;
mod note_model;
mod noteskin;
mod noteskin_lua;
mod osk;
mod nps;
mod online;
mod palette;
mod play;
mod plugins;
mod profile_screen;
mod replay;
mod results;
mod sandbox;
mod scores;
mod settings;
mod skin_editor;
mod skin_preview;
mod sm_font;
mod stats;
mod stats_screen;
mod style;
mod transform;
mod ui;
mod upload;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "etterna-rs", about = "Etterna gameplay in Rust, using your existing Etterna/comp install")]
struct Cli {
    /// Etterna/comp install folder (default: $ETTERNA_DIR, next to the exe, C:\Games\comp, C:\Games\Etterna)
    #[arg(long, global = true)]
    game_dir: Option<PathBuf>,
    /// No command opens the menus (title, song select, gameplay)
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Open the menus (the default)
    Menu {
        /// Windowed, overriding Preferences.ini
        #[arg(long)]
        windowed: bool,
    },
    /// Show the settings read from the install
    Config,
    /// Find songs by title, artist or pack
    Search { query: String },
    /// Show a song's charts, timing and chartkeys
    Info { song: String },
    /// Play a chart
    Play {
        /// Song folder, .sm/.ssc file, or a search term
        song: String,
        /// Difficulty (Beginner, Easy, Medium, Hard, Challenge, Edit)
        #[arg(short, long)]
        diff: Option<String>,
        /// Music rate
        #[arg(short, long, default_value_t = 1.0)]
        rate: f32,
        /// Extra modifiers on top of the profile's, e.g. "C900, Reverse"
        #[arg(short, long)]
        mods: Option<String>,
        /// Let the computer play
        #[arg(long)]
        autoplay: bool,
        /// Start this many seconds into the song
        #[arg(long, default_value_t = 0.0)]
        start: f32,
        /// Windowed, overriding Preferences.ini
        #[arg(long)]
        windowed: bool,
    },
    /// Print every chart in the library as TSV (file, type, difficulty,
    /// chartkey, first second, last second) for checking against Etterna's cache
    #[command(hide = true)]
    Dump,
    /// Search EtternaOnline's pack list (no query: most played)
    Packs {
        query: Option<String>,
        #[arg(short, long, default_value_t = 0)]
        page: u32,
    },
    /// Download and install a pack by name (exact name from `packs`)
    Download {
        name: String,
        /// Unzip here instead of the songs folder comp downloads to
        #[arg(long)]
        to: Option<PathBuf>,
    },
    /// Check EtternaOnline: server, saved login, profile, and a chart's leaderboard
    Online {
        /// Song to show the leaderboard of (optional)
        song: Option<String>,
        #[arg(short, long)]
        diff: Option<String>,
        /// Leaderboard rows to show
        #[arg(short, long, default_value_t = 10)]
        top: usize,
    },
    /// Load the song library like song select does (fills the cache) and report
    #[command(hide = true)]
    Scan,
    /// Check audio output and decoding of a song's music without playing it
    #[command(hide = true)]
    Audiotest { song: String },
    /// Your scores: totals, or a song's charts with every score (J4 percent)
    Scores { song: Option<String> },
    /// A score's replay (ReplaysV2), rescored at every judge
    Replay {
        /// Score key (S + 40 hex), "check" to compare every replay
        /// against the J4 percent its score has saved, or "sim" to play
        /// every InputData back and compare
        key: String,
    },
    /// A chart's MSD (MinaCalc) at rates 0.7x..2.0x, or "check" to compare
    /// with the cache's saved MSD and scores' SSRs
    Msd {
        /// Song folder/file or search, or "check" (then optionally a chart
        /// key or steps type to check only those)
        target: String,
        filter: Option<String>,
    },
    /// Run autoplay without a window and print the result (tests the engine)
    Simulate {
        song: String,
        #[arg(short, long)]
        diff: Option<String>,
        #[arg(short, long, default_value_t = 1.0)]
        rate: f32,
    },
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

/// Started by double-click, Windows opens a console just for us: close it.
/// One we share (a terminal) stays.
fn drop_own_console() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
            fn FreeConsole() -> i32;
        }
        let mut ids = [0u32; 2];
        // SAFETY: the list has room for `count` ids; FreeConsole takes nothing
        unsafe {
            if GetConsoleProcessList(ids.as_mut_ptr(), 2) == 1 {
                FreeConsole();
            }
        }
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    let cfg = config::GameConfig::load(cli.game_dir.as_deref())?;
    let cmd = cli.cmd.unwrap_or(Cmd::Menu { windowed: false });
    match cmd {
        Cmd::Menu { windowed } => {
            drop_own_console();
            let mut cfg = cfg;
            if windowed {
                cfg.prefs.windowed = true;
            }
            menu::run(cfg)
        }
        Cmd::Config => {
            for l in config_lines(&cfg) {
                println!("{l}");
            }
            Ok(())
        }
        Cmd::Search { query } => {
            for (i, d) in search_songs(&cfg, &query).iter().take(50).enumerate() {
                println!("{:>3}  {}", i + 1, d.display());
            }
            Ok(())
        }
        Cmd::Info { song } => {
            let s = chart::Song::load(&resolve_song(&cfg, &song)?)?;
            println!("{} - {}", s.artist, s.display_title());
            println!("file:  {}", s.file.display());
            println!("music: {}", s.music.as_ref().map(|p| p.display().to_string()).unwrap_or("-".into()));
            let (lo, hi) = s.timing.min_max_bpm();
            println!("offset {:.3}  bpm {lo:.1}-{hi:.1}  stops {}  delays {}  warps {}",
                s.timing.offset, s.timing.stops.len(), s.timing.delays.len(), s.timing.warps.len());
            for c in &s.charts {
                let notes = c.notes();
                let taps = notes.iter().filter(|n| n.kind.is_scored_tap()).count();
                let len = c.timing(&s).time_at_row(notes.last().map(|n| n.row).unwrap_or(0));
                println!("  {:<14} {:<10} {:>3}  {:>5} notes  {:>4.0}s  {}",
                    c.steps_type, c.difficulty, c.meter, taps, len, c.chart_key(&s));
            }
            Ok(())
        }
        Cmd::Play { song, diff, rate, mods, autoplay, start, windowed } => {
            let s = chart::Song::load(&resolve_song(&cfg, &song)?)?;
            let diff = diff.or_else(|| cfg.profile.last_difficulty.clone());
            let Some(ci) = s.pick_chart(diff.as_deref(), "dance-single") else {
                bail!("{} has no dance-single chart", s.display_title());
            };
            let mut cfg = cfg;
            if let Some(m) = mods {
                let base = cfg.modifiers.to_mod_string();
                cfg.modifiers = config::Modifiers::parse(&format!("{base}, {m}"), &cfg.noteskins);
            }
            if windowed {
                cfg.prefs.windowed = true;
            }
            let result = game::run(game::PlayArgs { cfg, song: s, chart: ci, rate, autoplay, start })?;
            if let Some(r) = result {
                println!("{r}");
            }
            Ok(())
        }
        Cmd::Scores { song } => {
            let db = scores::ScoreDb::load(&cfg);
            for f in scores::profile_files(&cfg) {
                println!("from  {}", f.display());
            }
            println!("{} scores on {} charts", db.count(), db.charts());
            if let Some(q) = song {
                let s = chart::Song::load(&resolve_song(&cfg, &q)?)?;
                println!("{} - {}", s.artist, s.display_title());
                for c in &s.charts {
                    let key = c.chart_key(&s);
                    let list = db.for_chart(&key);
                    println!("  {:<10} {:>3}  {}  {} scores", c.difficulty, c.meter, key, list.len());
                    for sc in list {
                        println!(
                            "    {:>6.2}%  {:>5.2}x  {:<6} {}  {:?}  {}",
                            sc.wife_j4 * 100.0,
                            sc.rate,
                            judge::grade(sc.wife_j4, cfg.prefs.use_mid_grades).1,
                            sc.datetime,
                            sc.source,
                            sc.modifiers
                        );
                    }
                }
            }
            Ok(())
        }
        Cmd::Replay { key } => {
            let db = scores::ScoreDb::load(&cfg);
            if key == "sim" {
                replay::sim_check(&cfg, &db);
                return Ok(());
            }
            if key == "check" {
                let (mut n, mut close, mut worst) = (0, 0, (0.0f32, String::new()));
                for sc in db.all() {
                    let Some(r) = replay::load(&cfg, &sc.key) else { continue };
                    // the chart's note count, from the score's own percent
                    let total = r.points_at(sc.judge_scale) / (2.0 * sc.wife);
                    let total = (total.is_finite() && total > 0.0).then(|| total.round() as usize);
                    let d = (r.wife_at(1.0, total) - sc.wife_j4).abs();
                    n += 1;
                    if d < 0.0005 {
                        close += 1;
                    }
                    if d >= 0.0005 && std::env::var_os("REPLAY_DEBUG").is_some() {
                        let judged: u32 = sc.tns[..6].iter().sum();
                        println!("  {} {:.3}% vs {:.3}%  taps {} judged {} misses {} holds {}+{} mines {} wife {:.4}", sc.key, r.wife_at(1.0, total) * 100.0, sc.wife_j4 * 100.0, r.taps.len(), judged, r.misses(), r.holds.len(), sc.let_go + sc.missed_hold, sc.tns[6], sc.wife);
                    }
                    if d > worst.0 {
                        worst = (d, sc.key.clone());
                    }
                }
                println!("{n} replays, {close} within 0.05% of their saved J4; worst {:.3}% ({})", worst.0 * 100.0, worst.1);
                return Ok(());
            }
            let r = replay::load(&cfg, &key).with_context(|| format!("no replay {key} in {:?}", replay::dirs(&cfg)))?;
            let sc = db.by_key(&key);
            println!("{} taps, {} misses, {} dropped holds", r.taps.len(), r.misses(), r.holds.len());
            if let Some(sc) = sc {
                println!("score  {:.2}% J4 at {:.2}x, {}", sc.wife_j4 * 100.0, sc.rate, sc.datetime);
            }
            let total = sc.map(|s| r.points_at(s.judge_scale) / (2.0 * s.wife)).filter(|t| t.is_finite() && *t > 0.0).map(|t| t.round() as usize);
            for (scale, name) in judge::JUDGES {
                let j = r.judgments_at(scale);
                println!("  {name:<8} {:>7.3}%   {:?}", r.wife_at(scale, total) * 100.0, j);
            }
            Ok(())
        }
        Cmd::Msd { target, filter } => {
            if target == "check" {
                return minacalc::cli::check(&cfg, filter.as_deref());
            }
            minacalc::cli::print_chart(&cfg, &resolve_song(&cfg, &target)?)
        }
        Cmd::Dump => {
            for root in cfg.song_dirs() {
                for pack in config::list_dirs(&root) {
                    for sd in config::list_dirs(&root.join(&pack)) {
                        let dir = root.join(&pack).join(&sd);
                        let s = match chart::Song::load(&dir) {
                            Ok(s) => s,
                            Err(e) => {
                                eprintln!("skip {}: {e:#}", dir.display());
                                continue;
                            }
                        };
                        for c in &s.charts {
                            let notes = c.notes();
                            let td = c.timing(&s);
                            let first = notes.first().map(|n| td.time_at_row(n.row)).unwrap_or(0.0);
                            let last = notes
                                .iter()
                                .map(|n| match n.kind {
                                    chart::NoteKind::Hold { end_row, .. } => end_row,
                                    _ => n.row,
                                })
                                .max()
                                .map(|r| td.time_at_row(r))
                                .unwrap_or(0.0);
                            println!("{}\t{}\t{}\t{}\t{:.4}\t{:.4}", s.file.display(), c.steps_type, c.difficulty, c.chart_key(&s), first, last);
                        }
                    }
                }
            }
            Ok(())
        }
        Cmd::Audiotest { song } if song == "--all" => {
            let mut bad: std::collections::BTreeMap<String, Vec<String>> = Default::default();
            let mut n = 0;
            for root in cfg.song_dirs() {
                for pack in config::list_dirs(&root) {
                    for sd in config::list_dirs(&root.join(&pack)) {
                        let Ok(s) = chart::Song::load(&root.join(&pack).join(&sd)) else { continue };
                        let Some(m) = s.music else { bad.entry("no music file".into()).or_default().push(s.dir.display().to_string()); continue };
                        n += 1;
                        let ok = audio::open_decoder(&m).is_ok();
                        if !ok {
                            let ext = m.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                            bad.entry(format!("cannot decode .{ext}")).or_default().push(m.display().to_string());
                        }
                    }
                }
            }
            println!("{n} music files checked");
            for (k, v) in bad {
                println!("{k}: {}", v.len());
                for x in v.iter().take(3) { println!("    {x}"); }
            }
            Ok(())
        }
        Cmd::Audiotest { song } => {
            use rodio::{Source, DeviceTrait};
            use rodio::cpal::traits::HostTrait;
            let host = rodio::cpal::default_host();
            match host.default_output_device() {
                Some(d) => println!("device {:?} config {:?}", d.name().ok(), d.default_output_config().ok()),
                None => println!("no default output device"),
            }
            match rodio::OutputStream::try_default() {
                Ok(_) => println!("output stream ok"),
                Err(e) => println!("output stream FAILED: {e}"),
            }
            let s = chart::Song::load(&resolve_song(&cfg, &song)?)?;
            let m = s.music.clone().ok_or_else(|| anyhow::anyhow!("no music file"))?;
            println!("music {}", m.display());
            let dec = audio::open_decoder(&m)?;
            println!("channels {} rate {} total {:?}", dec.channels(), dec.sample_rate(), dec.total_duration());
            let src = dec.skip_duration(std::time::Duration::from_secs(10)).convert_samples::<f32>();
            let v: Vec<f32> = src.take(44100).collect();
            let peak = v.iter().fold(0.0f32, |a, b| a.max(b.abs()));
            println!("decoded {} samples after 10s, peak {peak:.3}", v.len());
            Ok(())
        }
        Cmd::Scan => {
            let t = std::time::Instant::now();
            let mut lib = library::Library::scan(&cfg);
            println!("{} packs, {} song folders listed in {:.2}s", lib.packs.len(), lib.songs.len(), t.elapsed().as_secs_f32());
            while lib.loading() {
                lib.poll();
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let ok = lib.songs.iter().filter(|e| matches!(e.meta, Some(Ok(_)))).count();
            let playable = (0..lib.songs.len()).filter(|&i| lib.visible(i, &["dance-single"])).count();
            println!("loaded {ok}, {playable} with dance-single, {} failed, in {:.2}s", lib.songs.len() - ok, t.elapsed().as_secs_f32());
            Ok(())
        }
        Cmd::Packs { query, page } => {
            let prefs = downloads::DownloadPrefs::from_cfg(&cfg);
            let (found, packs) = downloads::search(&prefs, query.as_deref().unwrap_or(""), page, 25)?;
            println!("{found} packs (page {})  ·  installs to {}", page + 1, prefs.dest.display());
            for p in packs {
                let have = downloads::installed_dir(&prefs.dest, &p.name).is_some();
                println!("{:>6.2}  {:>9}  {:>4} songs  {:>6} plays  {}{}", p.overall, p.size_text, p.songs, p.plays, p.name, if have { "  [installed]" } else { "" });
            }
            Ok(())
        }
        Cmd::Download { name, to } => {
            let mut prefs = downloads::DownloadPrefs::from_cfg(&cfg);
            if let Some(t) = to {
                prefs.dest = t;
            }
            let (_, packs) = downloads::search(&prefs, &name, 0, 50)?;
            let Some(pack) = packs.into_iter().find(|p| p.name.eq_ignore_ascii_case(name.trim())) else {
                bail!("no pack named exactly '{name}' (try `packs {name}`)");
            };
            if downloads::installed_dir(&prefs.dest, &pack.name).is_some() {
                bail!("already have {} in {}", pack.name, prefs.dest.display());
            }
            println!("{} ({}) -> {}", pack.name, pack.size_text, prefs.dest.display());
            let job = std::sync::Arc::new(downloads::Downloader::new_job(pack));
            let j2 = job.clone();
            let t = std::time::Instant::now();
            let h = std::thread::spawn(move || downloads::Downloader::run_now(&prefs, &j2));
            while !h.is_finished() {
                std::thread::sleep(std::time::Duration::from_millis(500));
                eprint!("\r{:>5.1}%  {:>6.1} MB/s  {:?}        ", job.progress() * 100.0, job.speed() / 1e6, job.state());
            }
            eprintln!();
            let (dir, files) = h.join().map_err(|_| anyhow::anyhow!("download thread panicked"))??;
            println!("installed {files} files into {} in {:.1}s", dir.display(), t.elapsed().as_secs_f32());
            Ok(())
        }
        Cmd::Online { song, diff, top } => online_check(&cfg, song, diff, top),
        Cmd::Simulate { song, diff, rate } => {
            let s = chart::Song::load(&resolve_song(&cfg, &song)?)?;
            let Some(ci) = s.pick_chart(diff.as_deref(), "dance-single") else {
                bail!("no dance-single chart");
            };
            let c = &s.charts[ci];
            let td = c.timing(&s);
            let windows = judge::Windows::from_prefs(&cfg.prefs);
            let mut st = play::PlayState::new(&c.notes(), td, c.columns(), rate, windows, cfg.prefs.global_offset_seconds, false);
            let mut t = st.first_time - 1.0;
            let dt = 0.001;
            while !st.finished(t) {
                st.autoplay(t);
                st.update(t, dt / rate);
                t += dt * rate;
            }
            println!("{}", game::summary(&s, c, rate, &st.stats, &cfg));
            Ok(())
        }
    }
}

fn online_check(cfg: &config::GameConfig, song: Option<String>, diff: Option<String>, top: usize) -> Result<()> {
    let oc = online::OnlineConfig::from_cfg(cfg);
    println!("server      {}", oc.base_url);
    println!("enabled     {} (CompOnlineEnabled)", oc.enabled);
    let c = online::Client::new(oc.clone());
    match c.server_version() {
        Ok(v) => println!("status      up, wants game version {v} (we send {})", online::CLIENT_VERSION),
        Err(e) => println!("status      DOWN: {e:#}"),
    }
    if !oc.enabled {
        println!("account     skipped: Etterna Online is off");
        return Ok(());
    }
    let sess = match c.session() {
        Ok(s) => s,
        Err(e) => {
            println!("account     {e:#}");
            return Ok(());
        }
    };
    let exp = match sess.expires {
        Some(t) => {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
            if t > now { format!("expires in {} days", (t - now) / 86400) } else { "EXPIRED".to_string() }
        }
        None => "no expiry".to_string(),
    };
    println!("account     {} (saved token, {exp})", sess.username);
    match c.user(&sess.username) {
        Ok(Some(u)) => {
            println!("profile     {} {}  overall {:.2}  rank #{}", u.username, u.country, u.ratings[0], u.ranks[0]);
            let parts: Vec<String> = online::SKILLSETS.iter().enumerate().skip(1)
                .map(|(i, n)| format!("{n} {:.2} (#{})", u.ratings[i], u.ranks[i])).collect();
            println!("            {}", parts.join("  "));
        }
        Ok(None) => println!("profile     user not found (404)"),
        Err(e) => println!("profile     failed: {e:#}"),
    }
    if let Some(song) = song {
        let s = chart::Song::load(&resolve_song(cfg, &song)?)?;
        let Some(ci) = s.pick_chart(diff.as_deref(), "dance-single") else { bail!("no dance-single chart") };
        let ck = s.charts[ci].chart_key(&s);
        println!("chart       {} - {} [{}] {ck}", s.artist, s.display_title(), s.charts[ci].difficulty);
        match c.chart_leaderboard(&ck) {
            Ok(None) => println!("            unranked on EtternaOnline"),
            Ok(Some(b)) => {
                println!("            {} scores", b.len());
                for (i, r) in b.iter().take(top).enumerate() {
                    println!("  {:>3}. {:<20} {:>6.2}  {:>6.2}%  {:.2}x  {}", i + 1, r.username, r.overall, r.wife * 100.0, r.rate, r.datetime);
                }
            }
            Err(e) => println!("            leaderboard failed: {e:#}"),
        }
    }
    Ok(())
}

/// The settings read from the install, one line each (`config`, Settings screen).
pub fn config_lines(cfg: &config::GameConfig) -> Vec<String> {
    let mut out = Vec::new();
    let p = &cfg.prefs;
    out.push(format!("install     {}", cfg.game_dir.display()));
    out.push(format!("save        {}", cfg.save_dir.display()));
    out.push(format!("game        {}", p.current_game));
    out.push(format!("profile     {} ({}) rating {:.2}", cfg.profile.display_name, cfg.profile.id, cfg.profile.player_rating.unwrap_or(0.0)));
    out.push(format!("stats       {} plays  {} arrows  {}s played  avatar {}", cfg.profile.plays, cfg.profile.taps, cfg.profile.gameplay_seconds,
        cfg.profile.avatar.as_ref().map(|p| p.display().to_string()).unwrap_or("-".into())));
    out.push(format!("modifiers   {}", cfg.modifiers.to_mod_string()));
    if !cfg.modifiers.unhandled.is_empty() {
        out.push(format!("  not used yet: {}", cfg.modifiers.unhandled.join(", ")));
    }
    out.push(format!("noteskin    {}", cfg.noteskin_dir().map(|d| d.display().to_string()).unwrap_or("-".into())));
    let w = judge::Windows::from_prefs(p);
    out.push(format!("judge       {} (scale {:.2}) windows ms {:?}", w.judge_name(), w.scale, w.w.map(|x| (x * 1000.0 * 10.0).round() / 10.0)));
    out.push(format!("offsets     global {:+.3}s  visual {:+.3}s", p.global_offset_seconds, p.visual_delay_seconds));
    out.push(format!("volume      master {:.2}  bgm {:.2}", p.sound_volume_master, p.sound_volume_bgm));
    out.push(format!("display     {}x{} {}  vsync {}", p.display_width, p.display_height, if p.windowed { "windowed" } else { "fullscreen" }, p.vsync));
    out.push(format!("bg          show {} brightness {:.2}", p.show_backgrounds, p.bg_brightness));
    let lanes: Vec<String> = cfg.keymap.lanes.iter().map(|k| format!("{k:?}")).collect();
    out.push(format!("keys        {}", lanes.join("  ")));
    out.push(format!("back/restart {:?} / {:?}", cfg.keymap.back, cfg.keymap.restart));
    if !cfg.keymap.unmapped.is_empty() {
        out.push(format!("  unmapped: {}", cfg.keymap.unmapped.join(", ")));
    }
    let t = &cfg.profile.theme;
    out.push(format!("theme       receptor {}%  notefield ({:.1},{:.1})  filter {:.2}", t.receptor_size, t.notefield_x, t.notefield_y, t.screen_filter));
    out.push(format!("song dirs"));
    for d in cfg.song_dirs() {
        out.push(format!("  {}", d.display()));
    }
    out
}

/// Song folders matching `query` across every songs dir ("pack/song" match).
fn search_songs(cfg: &config::GameConfig, query: &str) -> Vec<PathBuf> {
    let q = query.to_lowercase();
    let mut out = Vec::new();
    for root in cfg.song_dirs() {
        for pack in config::list_dirs(&root) {
            let pack_dir = root.join(&pack);
            for song in config::list_dirs(&pack_dir) {
                let hay = format!("{pack}/{song}").to_lowercase();
                if hay.contains(&q) {
                    out.push(pack_dir.join(song));
                }
            }
        }
    }
    out
}

fn resolve_song(cfg: &config::GameConfig, s: &str) -> Result<PathBuf> {
    let p = Path::new(s);
    if p.exists() {
        return Ok(p.to_path_buf());
    }
    let hits = search_songs(cfg, s);
    match hits.len() {
        0 => bail!("no song matches '{s}'"),
        1 => Ok(hits[0].clone()),
        n => {
            eprintln!("{n} songs match '{s}', using the first:");
            for h in hits.iter().take(5) {
                eprintln!("  {}", h.display());
            }
            Ok(hits[0].clone())
        }
    }
}
