// Work in progress port: some fields are read now and used later.
#![allow(dead_code)]

mod audio;
mod chart;
mod config;
mod game;
mod judge;
mod lua;
mod noteskin;
mod play;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "etterna-rs", about = "Etterna gameplay in Rust, using your existing Etterna/comp install")]
struct Cli {
    /// Etterna/comp install folder (default: $ETTERNA_DIR, next to the exe, C:\Games\comp, C:\Games\Etterna)
    #[arg(long, global = true)]
    game_dir: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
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

fn run() -> Result<()> {
    let cli = Cli::parse();
    let cfg = config::GameConfig::load(cli.game_dir.as_deref())?;
    match cli.cmd {
        Cmd::Config => print_config(&cfg),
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

fn print_config(cfg: &config::GameConfig) -> Result<()> {
    let p = &cfg.prefs;
    println!("install     {}", cfg.game_dir.display());
    println!("save        {}", cfg.save_dir.display());
    println!("game        {}", p.current_game);
    println!("profile     {} ({}) rating {:.2}", cfg.profile.display_name, cfg.profile.id, cfg.profile.player_rating.unwrap_or(0.0));
    println!("modifiers   {}", cfg.modifiers.to_mod_string());
    if !cfg.modifiers.unhandled.is_empty() {
        println!("  not used yet: {}", cfg.modifiers.unhandled.join(", "));
    }
    println!("noteskin    {}", cfg.noteskin_dir().map(|d| d.display().to_string()).unwrap_or("-".into()));
    let w = judge::Windows::from_prefs(p);
    println!("judge       {} (scale {:.2}) windows ms {:?}", w.judge_name(), w.scale, w.w.map(|x| (x * 1000.0 * 10.0).round() / 10.0));
    println!("offsets     global {:+.3}s  visual {:+.3}s", p.global_offset_seconds, p.visual_delay_seconds);
    println!("volume      master {:.2}  bgm {:.2}", p.sound_volume_master, p.sound_volume_bgm);
    println!("display     {}x{} {}  vsync {}", p.display_width, p.display_height, if p.windowed { "windowed" } else { "fullscreen" }, p.vsync);
    println!("bg          show {} brightness {:.2}", p.show_backgrounds, p.bg_brightness);
    let lanes: Vec<String> = cfg.keymap.lanes.iter().map(|k| format!("{k:?}")).collect();
    println!("keys        {}", lanes.join("  "));
    println!("back/restart {:?} / {:?}", cfg.keymap.back, cfg.keymap.restart);
    if !cfg.keymap.unmapped.is_empty() {
        println!("  unmapped: {}", cfg.keymap.unmapped.join(", "));
    }
    let t = &cfg.profile.theme;
    println!("theme       receptor {}%  notefield ({:.1},{:.1})  filter {:.2}", t.receptor_size, t.notefield_x, t.notefield_y, t.screen_filter);
    println!("song dirs");
    for d in cfg.song_dirs() {
        println!("  {}", d.display());
    }
    Ok(())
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
