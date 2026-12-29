//! comp's chart dans (Scripts/31 comp_dans.lua) and the dan index
//! (CompDanIndex.cpp). Chart dans come from mania-tracker's dan-calc on
//! worker threads (dancalc.rs). Known dans are read from comp's
//! Save/LocalProfiles/<id>/comp_stats.db first (read-only), then from the
//! port's own %LOCALAPPDATA%\etterna-rs\comp_stats.db (same chart_dan table),
//! where the port stores the dans it works out.

use crate::config::GameConfig;
use crate::library::Library;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Instant;

/// bump in step with comp's CHART_DAN_VERSION
const CHART_DAN_VERSION: i64 = 2;

#[derive(Debug, Clone)]
pub struct ChartDan {
    pub dan: f32,
    /// "rice" or "ln"
    pub family: String,
    /// primary first: jack, tech, speed, stamina (or the LN ones)
    pub tiles: Vec<String>,
}

fn rate_key(rate: f32) -> i32 {
    (rate * 100.0).round() as i32
}

fn data_dir() -> PathBuf {
    crate::config::overrides::data_dir()
}

fn open_ro(path: &Path) -> Option<rusqlite::Connection> {
    if !path.exists() {
        return None;
    }
    let uri = format!("file:{}?mode=ro", path.display().to_string().replace('\\', "/"));
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    rusqlite::Connection::open_with_flags(&uri, flags).ok()
}

fn open_own(name: &str) -> Option<rusqlite::Connection> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let db = rusqlite::Connection::open(dir.join(name)).ok()?;
    let _ = db.busy_timeout(std::time::Duration::from_secs(2));
    // WAL with synchronous NORMAL: commits on the render thread don't wait
    // for the disk; else the defaults stay
    if db.query_row("PRAGMA journal_mode=WAL", [], |r| r.get::<_, String>(0)).is_ok_and(|m| m.eq_ignore_ascii_case("wal")) {
        let _ = db.execute_batch("PRAGMA synchronous=NORMAL");
    }
    Some(db)
}

// ---------------------------------------------------------------- chart dans

/// D.chartDan's memo and the request bookkeeping, shared with gameplay's
/// results screen.
#[derive(Default)]
struct Store {
    /// (chartkey, rate in hundredths) -> dan, None = no dan
    by_key: HashMap<(String, i32), Option<ChartDan>>,
    /// bumped on every new dan
    gen: u64,
    /// asked of dan-calc, not back yet
    pending: HashSet<(String, i32)>,
    requests: HashMap<u64, (String, i32)>,
    next_id: u64,
    /// the player's 4K clears for D.estimate (keys = 4, not failed, valid, no CC)
    plays: Vec<(PlayIn, i64)>,
    plays_gen: u64,
    /// D.estimate over `plays`, for (plays_gen, gen)
    estimate: Option<(u64, u64, Estimate)>,
    /// resultsText for (chartkey, rate, wife bits, plays_gen, gen)
    results: Option<((String, i32, u64, u64, u64), Option<(String, bool)>)>,
}

fn store() -> MutexGuard<'static, Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    STORE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// The port's comp_stats.db, under its own lock: a commit never holds up the
/// store (never take both at once).
fn own_db() -> MutexGuard<'static, Option<rusqlite::Connection>> {
    static OWN: Mutex<Option<rusqlite::Connection>> = Mutex::new(None);
    OWN.lock().unwrap_or_else(|e| e.into_inner())
}

fn parse_skill(dan: f64, skill: &str) -> Option<ChartDan> {
    let (family, tiles) = skill.split_once('|').unwrap_or(("none", ""));
    (family != "none").then(|| ChartDan { dan: dan as f32, family: family.to_string(), tiles: tiles.split(',').filter(|t| !t.is_empty()).map(str::to_string).collect() })
}

fn read_chart_dans(db: &rusqlite::Connection, into: &mut HashMap<(String, i32), Option<ChartDan>>) {
    let Ok(mut st) = db.prepare("SELECT chartkey, rate, dan, skill FROM chart_dan WHERE version = ?1") else { return };
    let rows = st.query_map([CHART_DAN_VERSION], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?, r.get::<_, f64>(2)?, r.get::<_, String>(3)?)));
    if let Ok(rows) = rows {
        for (key, rate, dan, skill) in rows.flatten() {
            into.insert((key, rate_key(rate as f32)), parse_skill(dan, &skill));
        }
    }
}

/// D.poll: takes in finished estimates (any thread that draws dans may call it).
pub fn pump() -> bool {
    let done = crate::dancalc::poll();
    if done.is_empty() {
        return false;
    }
    let mut rows = Vec::new();
    let mut st = store();
    for (id, r) in done {
        let Some((key, rk)) = st.requests.remove(&id) else { continue };
        st.pending.remove(&(key.clone(), rk));
        // CHART_DAN_VERSION rows: "family|tile,tile", "none|" for no dan
        let (dan, skill) = if r.ok { (r.raw_dan, format!("{}|{}", if r.ln { "ln" } else { "rice" }, r.tiles)) } else { (0.0, "none|".to_string()) };
        st.by_key.insert((key.clone(), rk), parse_skill(dan, &skill));
        st.gen += 1;
        // a failure is remembered for this session only, not saved
        if !r.failed() {
            rows.push((key, rk, dan, skill));
        }
    }
    drop(st);
    if let Some(db) = own_db().as_mut() {
        if let Ok(tx) = db.transaction() {
            for (key, rk, dan, skill) in rows {
                let _ = tx.execute("INSERT OR REPLACE INTO chart_dan VALUES (?1, ?2, ?3, ?4, ?5)", rusqlite::params![key, rk as f64 / 100.0, dan, skill, CHART_DAN_VERSION]);
            }
            let _ = tx.commit();
        }
    }
    true
}

/// A chart's dan at a rate, if known.
pub fn cached(key: &str, rate: f32) -> Option<ChartDan> {
    store().by_key.get(&(key.to_string(), rate_key(rate))).cloned().flatten()
}

/// D.chartDan: the known dan, else asks dan-calc for it (the chart `key` of
/// the song at `dir`) and returns None until it is in. This one is for the
/// chart being played: it is worked out first, also during gameplay.
pub fn want(key: &str, rate: f32, dir: &Path) -> Option<ChartDan> {
    ask(key, rate, dir, true)
}

/// `want`, or (not `urgent`) a background request that waits out gameplay.
fn ask(key: &str, rate: f32, dir: &Path, urgent: bool) -> Option<ChartDan> {
    if key.is_empty() {
        return None;
    }
    let slot = (key.to_string(), rate_key(rate));
    let mut st = store();
    if let Some(v) = st.by_key.get(&slot) {
        return v.clone();
    }
    if st.pending.insert(slot.clone()) {
        st.next_id += 1;
        let id = st.next_id;
        st.requests.insert(id, slot.clone());
        // requests pushed out of the queue can be asked again
        for old in crate::dancalc::request(id, key, dir, slot.1 as f64 / 100.0, urgent) {
            if let Some(s) = st.requests.remove(&old) {
                st.pending.remove(&s);
            }
        }
    } else if urgent {
        // already asked in the background: move it up
        if let Some((&id, _)) = st.requests.iter().find(|(_, s)| **s == slot) {
            crate::dancalc::promote(id);
        }
    }
    None
}

/// dan-calc was asked about this one (it may have found no dan)
pub fn known(key: &str, rate: f32) -> bool {
    store().by_key.contains_key(&(key.to_string(), rate_key(rate)))
}

fn estimate_locked(st: &mut Store) -> &Estimate {
    if !st.estimate.as_ref().is_some_and(|(pg, g, _)| *pg == st.plays_gen && *g == st.gen) {
        let plays: Vec<PlayIn> = st.plays.iter().map(|p| p.0.clone()).collect();
        let by_key = &st.by_key;
        let e = estimate_from(&plays, |i| by_key.get(&(plays[i].chartkey.clone(), rate_key(plays[i].rate))).cloned().flatten().map(|cd| (cd, false)));
        st.estimate = Some((st.plays_gen, st.gen, e));
    }
    &st.estimate.as_ref().unwrap().2
}

/// The player's dan and whether it is the LN one.
pub fn player_dan() -> Option<(f32, bool)> {
    let mut st = store();
    let e = estimate_locked(&mut st);
    e.dan.map(|d| (d as f32, e.dan_ln))
}

/// D.resultsText for a play just saved (not among the plays yet): "7th+
/// (+0.12)" and whether it went up. Asks for the chart's dan when missing.
pub fn results_text(key: &str, rate: f32, wife_j4: f64, dir: &Path) -> Option<(String, bool)> {
    pump();
    want(key, rate, dir);
    let mut st = store();
    let memo_key = (key.to_string(), rate_key(rate), wife_j4.to_bits(), st.plays_gen, st.gen);
    if let Some((k, v)) = &st.results {
        if *k == memo_key {
            return v.clone();
        }
    }
    let before = estimate_locked(&mut st).dan;
    let mut plays: Vec<PlayIn> = st.plays.iter().map(|p| p.0.clone()).collect();
    plays.push(PlayIn { chartkey: key.to_string(), rate, wife_j4 });
    let by_key = &st.by_key;
    let after = estimate_from(&plays, |i| by_key.get(&(plays[i].chartkey.clone(), rate_key(plays[i].rate))).cloned().flatten().map(|cd| (cd, false)));
    let text = after.dan.map(|a| {
        let ln = after.dan_ln;
        match before {
            None => (name_at(a as f32, ln), true),
            Some(b) if (a - b).abs() < 0.005 => (format!("{} (no change)", name_at(a as f32, ln)), false),
            Some(b) => (format!("{} ({:+.2})", name_at(a as f32, ln), a - b), a > b),
        }
    });
    st.results = Some((memo_key, text.clone()));
    text
}

/// What the Dans tab shows of the index.
#[derive(Debug, Clone, Copy, Default)]
pub struct IndexProgress {
    pub indexed: usize,
    pub total: usize,
    pub workers: usize,
    /// the port is rating charts itself (off after a cancel)
    pub enabled: bool,
}

pub struct Dans {
    badges: PathBuf,
    /// comp's Cache/comp_dan_index.db (read-only seed)
    comp_index: PathBuf,
    index: DanIndex,
    builder: Builder,
    /// the stats data the plays were taken from
    plays_from: Option<Arc<crate::stats::Data>>,
    /// D.warmupStep: played (chartkey, rate) without a dan
    warm: Vec<(String, f32)>,
    warm_done: bool,
    warm_at: Instant,
    index_at: Instant,
}

impl Dans {
    pub fn load(cfg: &GameConfig) -> Dans {
        let mut by_key = HashMap::new();
        let own = open_own("comp_stats.db");
        if let Some(db) = &own {
            let _ = db.execute("CREATE TABLE IF NOT EXISTS chart_dan (chartkey TEXT, rate REAL, dan REAL, skill TEXT, version INTEGER, PRIMARY KEY (chartkey, rate))", []);
            read_chart_dans(db, &mut by_key);
        }
        // comp's first: its dans win over the port's
        let comp = cfg.save_dir.join("LocalProfiles").join(&cfg.profile.id).join("comp_stats.db");
        if let Some(db) = open_ro(&comp) {
            read_chart_dans(&db, &mut by_key);
        }
        {
            let mut st = store();
            st.by_key = by_key;
            st.gen += 1;
        }
        *own_db() = own;
        Dans {
            badges: badge_dir(cfg),
            comp_index: cfg.game_dir.join("Cache").join("comp_dan_index.db"),
            index: DanIndex::default(),
            builder: Builder { enabled: true, ..Default::default() },
            plays_from: None,
            warm: Vec::new(),
            warm_done: false,
            warm_at: Instant::now(),
            index_at: Instant::now(),
        }
    }

    /// A chart's dan at a rate, if known.
    pub fn chart(&self, key: &str, rate: f32) -> Option<ChartDan> {
        cached(key, rate)
    }

    /// D.chartDan: known, else worked out in the background (not during
    /// gameplay).
    pub fn want(&self, key: &str, rate: f32, dir: &Path) -> Option<ChartDan> {
        ask(key, rate, dir, false)
    }

    /// Rice charts with a dan, (chartkey, rate, dan), by chartkey: what
    /// comp's lookup calibrates MSD against.
    pub fn rice_rated(&self) -> Vec<(String, f32, f32)> {
        let st = store();
        let mut v: Vec<(String, f32, f32)> = st
            .by_key
            .iter()
            .filter_map(|((k, r), cd)| cd.as_ref().filter(|cd| cd.family == "rice" && cd.dan > 0.0).map(|cd| (k.clone(), *r as f32 / 100.0, cd.dan)))
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        v
    }

    /// The dan index: comp's, plus what the port rated (empty until the first tick).
    pub fn index(&self) -> &DanIndex {
        &self.index
    }

    pub fn index_progress(&self) -> IndexProgress {
        let b = &self.builder;
        IndexProgress { indexed: b.indexed, total: b.library.len(), workers: crate::dancalc::index_workers(), enabled: b.enabled }
    }

    /// Stops rating the library (what is done stays); `resume` goes on.
    pub fn index_cancel(&mut self) {
        self.builder.enabled = false;
        crate::dancalc::index_cancel();
        self.builder.in_flight.clear();
        self.builder.lib_seen = (usize::MAX, 0);
    }

    pub fn index_resume(&mut self) {
        self.builder.enabled = true;
    }

    /// The system layer's update on menu screens: finished dans come in,
    /// the player's plays follow the stats, the profile's played charts get
    /// rated (warmup) and the library's index fills.
    pub fn tick(&mut self, lib: &Library, stats: Option<Arc<crate::stats::Data>>) {
        pump();
        if let Some(d) = stats {
            if self.plays_from.as_ref().map_or(true, |p| !Arc::ptr_eq(p, &d)) {
                let plays: Vec<(PlayIn, i64)> = d
                    .plays
                    .iter()
                    .filter(|p| p.keys == 4 && !p.failed && p.valid && !p.cc)
                    .map(|p| (PlayIn { chartkey: p.chartkey.clone(), rate: p.rate, wife_j4: p.wife_j4 as f64 }, p.unix))
                    .collect();
                {
                    let mut st = store();
                    st.plays = plays;
                    st.plays_gen += 1;
                }
                self.plays_from = Some(d);
                // new plays can need new chart dans: look again
                self.warm.clear();
                self.warm_done = false;
            }
        }
        if self.index_at.elapsed().as_secs_f32() >= 0.1 {
            self.index_at = Instant::now();
            if !self.builder.opened {
                self.builder.open(&self.comp_index, &mut self.index);
            }
            self.builder.step(lib, &mut self.index);
        }
        if self.warm_at.elapsed().as_secs_f32() >= 0.3 {
            self.warm_at = Instant::now();
            self.warmup_step(lib);
        }
    }

    /// D.warmupStep: four of the played charts without a dan at a time.
    fn warmup_step(&mut self, lib: &Library) {
        if self.warm.is_empty() {
            if self.warm_done || lib.loading() {
                return;
            }
            let st = store();
            let mut seen = HashSet::new();
            for (p, _) in &st.plays {
                let slot = (p.chartkey.clone(), rate_key(p.rate));
                if !st.by_key.contains_key(&slot) && !st.pending.contains(&slot) && seen.insert(slot) {
                    self.warm.push((p.chartkey.clone(), p.rate));
                }
            }
            drop(st);
            if self.warm.is_empty() {
                self.warm_done = true;
                return;
            }
            self.builder.ensure_dirs(lib);
        }
        for _ in 0..4 {
            let Some((key, rate)) = self.warm.pop() else { break };
            if let Some(dir) = self.builder.dirs.get(&key) {
                ask(&key, rate, dir, false);
            }
        }
        if self.warm.is_empty() {
            self.warm_done = true;
        }
    }

    /// D.badgePath
    pub fn badge(&self, cd: &ChartDan) -> PathBuf {
        self.badge_at(cd.dan, cd.family == "ln")
    }

    /// D.badgePath for any dan value
    pub fn badge_at(&self, dan: f32, ln: bool) -> PathBuf {
        badge_in(&self.badges, dan, ln)
    }

}


const LABELS: [&str; 20] = ["1st", "2nd", "3rd", "4th", "5th", "6th", "7th", "8th", "9th", "10th", "Alpha", "Beta", "Gamma", "Delta", "Epsilon", "Zeta", "Eta", "Theta", "Iota", "Kappa"];
const BADGE_LEVELS: [&str; 20] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa"];

fn level(dan: f32, ln: bool) -> usize {
    let max = if ln { 17 } else { LABELS.len() };
    ((dan + 0.5).floor() as i64).clamp(1, max as i64) as usize
}

fn variant(dan: f32, ln: bool) -> &'static str {
    let off = ((dan as f64 - level(dan, ln) as f64) * 1e6).round() / 1e6;
    if off < -0.3 {
        "--"
    } else if off < -0.1 {
        "-"
    } else if off < 0.1 {
        ""
    } else if off < 0.3 {
        "+"
    } else {
        "++"
    }
}

/// comp's dan badge folder (Themes/comp/Graphics/dans)
pub fn badge_dir(cfg: &GameConfig) -> PathBuf {
    cfg.game_dir.join("Themes").join("comp").join("Graphics").join("dans")
}

/// D.badgePath: the badge for `dan` in the badge folder `dir`
pub fn badge_in(dir: &Path, dan: f32, ln: bool) -> PathBuf {
    let level = level(dan, ln);
    let tier = match variant(dan, ln) {
        "--" => "-low",
        "-" => "-mid-low",
        "+" => "-mid-high",
        "++" => "-high",
        _ => "",
    };
    if ln {
        dir.join("ln").join(format!("{level}{tier}.png"))
    } else {
        dir.join("reform").join(format!("{}{tier}.png", BADGE_LEVELS[level - 1]))
    }
}

/// "Stream (7.23)": the chart's main skillset tile, then its exact dan
/// (no "·": not every look's font has it).
pub fn detail(cd: &ChartDan) -> String {
    let tile = cd.tiles.first().map(|t| {
        let mut c = t.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    });
    match tile {
        Some(t) => format!("{t} ({:.2})", cd.dan),
        None => format!("{:.2}", cd.dan),
    }
}

/// The player's dan as the player bars show it, "7th+ (7.23)", and its
/// badge in the badge folder `dir`.
pub fn player_mark(dir: &Path) -> Option<(String, PathBuf)> {
    let (d, ln) = player_dan()?;
    Some((format!("{} ({d:.2})", name_at(d, ln)), badge_in(dir, d, ln)))
}

/// D.name: "7th+", "Alpha--", "LN 12"
pub fn name(cd: &ChartDan) -> String {
    name_at(cd.dan, cd.family == "ln")
}

/// D.name for any dan value
pub fn name_at(dan: f32, ln: bool) -> String {
    let l = level(dan, ln);
    if ln {
        format!("LN {l}{}", variant(dan, ln))
    } else {
        format!("{}{}", LABELS[l - 1], variant(dan, ln))
    }
}

// ---------------------------------------------------------------- player estimate
// D.credit / D.estimateFrom: mania-tracker's dan-credit.ts and dan-clears.ts for 4K.

pub const TILES: [&str; 4] = ["jack", "tech", "speed", "stamina"];
pub const TILE_NAMES: [&str; 4] = ["Jack", "Tech", "Speed", "Stamina"];
pub const LN_TILES: [&str; 4] = ["lnhybrid", "lntechnical", "lnwalls", "lnspeed"];
pub const LN_TILE_NAMES: [&str; 4] = ["LN Hybrid", "LN Tech", "LN Walls", "LN Speed"];

/// osu! stable accuracy (OD 8) and the Wife3 J4 the same hits score
const OSU_TO_WIFE3: [(f64, f64); 6] = [(0.95, 0.922), (0.96, 0.941), (0.97, 0.956), (0.98, 0.973), (0.99, 0.984), (1.00, 1.000)];
const QUORUM: usize = 4;
const WINDOW: usize = 20;
const STRAY_REFERENCE: usize = 5;
const STRAY_GAP: f64 = 5.0;
const MIN_TILES_FOR_HEADLINE: usize = 2;
const FLOOR_4K: f64 = 0.5;
const LN_CEILING_4K: f64 = 17.5;
const EDGE: f64 = 1e-9;
const ABOVE_BAR: &[(f64, f64)] = &[(0.0, 0.0), (0.25, 0.0), (0.675, 0.2), (0.75, 0.7), (0.875, 1.1), (1.0, 1.5)];
const BELOW_BAR: &[(f64, f64)] = &[(0.0, 0.0), (0.2, -0.5075), (0.8, -1.25), (1.0, -1.5)];
const LN4K_ABOVE_BAR: &[(f64, f64)] = &[(0.0, 0.0), (0.01, 0.0), (0.015, 0.15), (0.02, 0.3), (0.025, 0.5), (0.027, 0.7)];
const LN4K_BELOW_BAR: &[(f64, f64)] = &[(0.0, 0.0), (1.0 / 6.0, -0.5075), (4.0 / 6.0, -1.25), (5.0 / 6.0, -1.5), (1.0, -1.75)];
const BONUS_MIN_SPAN: f64 = 0.04;
const JACK_BONUS_SCALE: f64 = 0.5;

fn interpolate(anchors: &[(f64, f64)], at: f64) -> f64 {
    if at <= anchors[0].0 {
        return anchors[0].1;
    }
    for w in anchors.windows(2) {
        let (lower, upper) = (w[0], w[1]);
        if at <= upper.0 {
            let span = upper.0 - lower.0;
            let t = if span > 0.0 { (at - lower.0) / span } else { 1.0 };
            return lower.1 + (upper.1 - lower.1) * t;
        }
    }
    anchors[anchors.len() - 1].1
}

/// D.wifeToOsu: Wife3 J4 -> osu! accuracy
pub fn wife_to_osu(wife: f64) -> f64 {
    let t = OSU_TO_WIFE3;
    let (a, b) = if wife <= t[0].1 {
        (t[0], t[1])
    } else if wife >= t[5].1 {
        return 1.0;
    } else {
        let i = (1..t.len()).find(|&i| wife <= t[i].1).unwrap_or(5);
        (t[i - 1], t[i])
    };
    (a.0 + (wife - a.1) * (b.0 - a.0) / (b.1 - a.1)).clamp(0.0, 1.0)
}

/// D.credit: the dan a clear is worth, None when too far under the bar
pub fn credit(chart_dan: f64, ln: bool, primary_tile: Option<&str>, wife: f64) -> Option<f64> {
    let accuracy = wife_to_osu(wife);
    let bar = if ln { 0.97 } else { 0.96 };
    let window = if ln { 0.06 } else { 0.05 };
    let delta = accuracy - bar;
    if delta < -window - EDGE {
        return None;
    }
    let offset = if delta < -EDGE {
        let s = (-delta / window).min(1.0);
        interpolate(if ln { LN4K_BELOW_BAR } else { BELOW_BAR }, s).min(0.0)
    } else if ln {
        interpolate(LN4K_ABOVE_BAR, delta.max(0.0))
    } else {
        let headroom = (1.0 - bar).max(BONUS_MIN_SPAN);
        let t = (delta.max(0.0) / headroom).clamp(0.0, 1.0);
        let o = interpolate(ABOVE_BAR, t);
        if primary_tile == Some("jack") {
            o * JACK_BONUS_SCALE
        } else {
            o
        }
    };
    let mut credited = chart_dan + offset;
    if ln {
        credited = credited.min(LN_CEILING_4K);
    }
    Some(credited.max(FLOOR_4K))
}

/// danFromClears: the verdict over some credits, None under the quorum
fn verdict(credits: &[f64]) -> Option<f64> {
    if credits.len() < QUORUM {
        return None;
    }
    let mut c = credits.to_vec();
    c.sort_by(|a, b| b.total_cmp(a));
    c.truncate(WINDOW);
    let nref = STRAY_REFERENCE.min(c.len());
    let cut = c[..nref].iter().sum::<f64>() / nref as f64 - STRAY_GAP;
    let mut ignored = 0;
    while ignored < c.len() - QUORUM && c[c.len() - 1 - ignored] < cut {
        ignored += 1;
    }
    let n = c.len() - ignored;
    Some((c[..n].iter().sum::<f64>() / n as f64 * 100.0).round() / 100.0)
}

/// A play to rate: Wife3 J4 in 0..1.
#[derive(Debug, Clone)]
pub struct PlayIn {
    pub chartkey: String,
    pub rate: f32,
    pub wife_j4: f64,
}

/// The best clear of a chart, as the estimate counts it.
#[derive(Debug, Clone)]
pub struct Clear {
    pub credit: f64,
    pub ln: bool,
    pub tiles: Vec<String>,
    /// index into the plays given
    pub play: usize,
    pub chart_dan: f32,
    /// the chart dan is a guess (from MSD)
    pub approx: bool,
}

#[derive(Debug, Clone, Default)]
pub struct TileResult {
    pub clears: usize,
    pub value: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct Estimate {
    /// in TILES order
    pub tiles: [TileResult; 4],
    /// in LN_TILES order
    pub ln_tiles: [TileResult; 4],
    pub clears: usize,
    /// best credit first
    pub list: Vec<Clear>,
    pub rice: Option<f64>,
    pub ln: Option<f64>,
    pub dan: Option<f64>,
    /// the headline is the LN one
    pub dan_ln: bool,
    /// index into TILES of the rated tile holding the headline back
    pub weakest: Option<usize>,
}

/// D.estimateFrom: `chart_dan_of(i)` gives play i's chart dan and whether
/// it is a guess.
pub fn estimate_from(plays: &[PlayIn], mut chart_dan_of: impl FnMut(usize) -> Option<(ChartDan, bool)>) -> Estimate {
    // best clear per chart and side (selectDanRatingClears)
    let mut best: HashMap<(bool, &str), Clear> = HashMap::new();
    for (i, p) in plays.iter().enumerate() {
        let Some((cd, approx)) = chart_dan_of(i) else { continue };
        let ln = cd.family == "ln";
        let Some(c) = credit(cd.dan as f64, ln, cd.tiles.first().map(String::as_str), p.wife_j4) else { continue };
        let slot = (ln, p.chartkey.as_str());
        if best.get(&slot).map_or(true, |b| c > b.credit) {
            best.insert(slot, Clear { credit: c, ln, tiles: cd.tiles, play: i, chart_dan: cd.dan, approx });
        }
    }
    let mut list: Vec<Clear> = best.into_values().collect();
    list.sort_by(|a, b| b.credit.total_cmp(&a.credit).then(a.play.cmp(&b.play)));
    let mut e = Estimate { clears: list.len(), ..Default::default() };

    fn side(list: &[&Clear], ids: &[&str; 4], out: &mut [TileResult; 4], headline_from_tiles: bool) -> Option<f64> {
        let mut tile_dans = Vec::new();
        for (k, id) in ids.iter().enumerate() {
            let on: Vec<&&Clear> = list.iter().filter(|c| c.tiles.iter().any(|t| t == id)).collect();
            let primary = on.iter().filter(|c| c.tiles.first().map(String::as_str) == Some(*id)).count();
            let credits: Vec<f64> = on.iter().map(|c| c.credit).collect();
            let v = if primary >= QUORUM { verdict(&credits) } else { None };
            out[k] = TileResult { clears: on.len(), value: v };
            tile_dans.extend(v);
        }
        let all: Vec<f64> = list.iter().map(|c| c.credit).collect();
        let quorum = verdict(&all)?;
        if headline_from_tiles && tile_dans.len() >= MIN_TILES_FOR_HEADLINE {
            return Some((tile_dans.iter().sum::<f64>() / tile_dans.len() as f64 * 100.0).round() / 100.0);
        }
        Some(quorum)
    }
    let rice: Vec<&Clear> = list.iter().filter(|c| !c.ln).collect();
    let lns: Vec<&Clear> = list.iter().filter(|c| c.ln).collect();
    e.rice = side(&rice, &TILES, &mut e.tiles, true);
    e.ln = side(&lns, &LN_TILES, &mut e.ln_tiles, false);
    e.dan = e.rice.or(e.ln);
    e.dan_ln = e.rice.is_none() && e.ln.is_some();
    e.weakest = (0..4).filter(|&k| e.tiles[k].value.is_some()).min_by(|&a, &b| e.tiles[a].value.unwrap().total_cmp(&e.tiles[b].value.unwrap()));
    e.list = list;
    e
}

// ---------------------------------------------------------------- dan index
// CompDanIndex.cpp: every 4K chart rated by dan-calc at a few anchor rates.
// comp's Cache/comp_dan_index.db is read as a seed; the port rates the rest
// into its own %LOCALAPPDATA%\etterna-rs\comp_dan_index.db (same schema). A
// search estimates a chart's dan between two anchors by its overall MSD.

/// bump when dan-calc or the anchors change: the index is built again
const INDEX_VERSION: i64 = 1;
pub const ANCHORS: [f32; 5] = [0.7, 1.0, 1.3, 1.6, 2.0];
pub const INDEX_TILES: [&str; 8] = ["jack", "tech", "speed", "stamina", "lnhybrid", "lntechnical", "lnwalls", "lnspeed"];

#[derive(Debug, Clone, Default)]
pub struct IndexEntry {
    /// -1 no dan, 0 rice, 1 LN
    pub family: i32,
    pub dan: [f32; 5],
    /// bit per INDEX_TILES entry
    pub tiles: [u8; 5],
    /// index into INDEX_TILES, -1 none
    pub primary: [i8; 5],
    pub ok: [bool; 5],
}

/// A chart's dan at a rate, estimated from the index.
#[derive(Debug, Clone, Copy)]
pub struct IndexDan {
    pub dan: f32,
    pub tiles: u8,
    pub primary: i8,
}

#[derive(Default)]
pub struct DanIndex {
    entries: HashMap<String, IndexEntry>,
}

pub fn tile_bit(name: &str) -> u8 {
    INDEX_TILES.iter().position(|t| *t == name).map(|i| 1u8 << i).unwrap_or(0)
}

/// TileBits: "speed,tech" -> bits and the first one's index
fn tile_bits(list: &str) -> (u8, i8) {
    let mut bits = 0u8;
    let mut primary = -1i8;
    for name in list.split(',') {
        if let Some(i) = INDEX_TILES.iter().position(|t| *t == name) {
            bits |= 1 << i;
            if primary < 0 {
                primary = i as i8;
            }
        }
    }
    (bits, primary)
}

fn read_index(db: &rusqlite::Connection, into: &mut HashMap<String, IndexEntry>) {
    let Ok(mut st) = db.prepare("SELECT chartkey, family, d0, t0, d1, t1, d2, t2, d3, t3, d4, t4 FROM dan_index WHERE version = ?1") else { return };
    let rows = st.query_map([INDEX_VERSION], |r| {
        let mut e = IndexEntry { family: r.get::<_, i64>(1)? as i32, ..Default::default() };
        for i in 0..5 {
            let d: Option<f64> = r.get(2 + i * 2)?;
            let t: i64 = r.get::<_, Option<i64>>(3 + i * 2)?.unwrap_or(0);
            e.ok[i] = d.is_some();
            e.dan[i] = d.unwrap_or(0.0) as f32;
            e.tiles[i] = (t & 0xFF) as u8;
            e.primary[i] = ((t >> 8) - 1) as i8;
        }
        Ok((r.get::<_, String>(0)?, e))
    });
    if let Ok(rows) = rows {
        into.extend(rows.flatten());
    }
}

impl DanIndex {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, key: &str) -> Option<&IndexEntry> {
        self.entries.get(key)
    }

    /// Estimate: the dan at `rate` from the anchors around it, following
    /// the chart's overall MSD (`msd`: library MSD table, may be empty).
    pub fn estimate(e: &IndexEntry, msd: &[[f32; 8]], rate: f32) -> Option<IndexDan> {
        let nr = ANCHORS.len();
        let mut i = 0;
        while i < nr - 2 && rate as f64 > ANCHORS[i + 1] as f64 + 1e-9 {
            i += 1;
        }
        if !e.ok[i] || !e.ok[i + 1] {
            return None;
        }
        let (m0, m1) = (crate::library::msd_at(msd, ANCHORS[i], 0), crate::library::msd_at(msd, ANCHORS[i + 1], 0));
        let span = m1 - m0;
        let t = if span.abs() > 0.01 {
            ((crate::library::msd_at(msd, rate, 0) - m0) / span) as f64
        } else {
            ((rate - ANCHORS[i]) / (ANCHORS[i + 1] - ANCHORS[i])) as f64
        }
        .clamp(0.0, 1.0);
        let near = if t < 0.5 { i } else { i + 1 };
        Some(IndexDan { dan: (e.dan[i] as f64 + (e.dan[i + 1] - e.dan[i]) as f64 * t) as f32, tiles: e.tiles[near], primary: e.primary[near] })
    }

    /// The estimate as a ChartDan (primary tile first).
    pub fn chart_dan(&self, key: &str, msd: &[[f32; 8]], rate: f32) -> Option<ChartDan> {
        let e = self.get(key).filter(|e| e.family >= 0)?;
        let d = Self::estimate(e, msd, rate)?;
        let mut tiles: Vec<String> = Vec::new();
        if d.primary >= 0 {
            tiles.push(INDEX_TILES[d.primary as usize].to_string());
        }
        for (k, t) in INDEX_TILES.iter().enumerate() {
            if d.tiles & (1 << k) != 0 && k as i8 != d.primary {
                tiles.push(t.to_string());
            }
        }
        Some(ChartDan { dan: d.dan, family: if e.family == 1 { "ln" } else { "rice" }.into(), tiles })
    }

    /// CompDanIndexSearch for one chart: the rate in rmin..rmax (by step)
    /// whose dan is in [lo, hi) and closest to the middle, then to 1.0x.
    /// `want`: tile bits (0 = any). Returns (rate, dan, tile).
    #[allow(clippy::too_many_arguments)]
    pub fn search_chart(&self, key: &str, msd: &[[f32; 8]], ln: bool, lo: f32, hi: f32, want: u8, rmin: f32, rmax: f32, step: f32) -> Option<(f32, f32, Option<&'static str>)> {
        let e = self.get(key)?;
        if e.family != ln as i32 {
            return None;
        }
        let (rmin, rmax, step) = (rmin.clamp(0.7, 2.0) as f64, rmax.clamp(rmin.clamp(0.7, 2.0), 2.0) as f64, step.max(0.01) as f64);
        let center = (lo + hi) as f64 / 2.0;
        let mut best: Option<(f64, f32, f32, i8)> = None;
        let mut r = rmin;
        while r <= rmax + 1e-9 {
            let rate = (r * 100.0).round() / 100.0;
            r += step;
            let Some(d) = Self::estimate(e, msd, rate as f32) else { continue };
            if d.dan < lo || d.dan >= hi || (want != 0 && d.tiles & want == 0) {
                continue;
            }
            let score = (d.dan as f64 - center).abs() + (rate - 1.0).abs() * 1e-3;
            if best.map_or(true, |b| score < b.0) {
                let mut tile = d.primary;
                if want != 0 && tile >= 0 && (1u8 << tile) & want == 0 {
                    // the tile asked for, not the chart's first one
                    tile = (0..8).find(|t| (d.tiles & want) & (1 << t) != 0).map(|t| t as i8).unwrap_or(tile);
                }
                best = Some((score, rate as f32, d.dan, tile));
            }
        }
        best.map(|(_, rate, dan, tile)| (rate, dan, (tile >= 0).then(|| INDEX_TILES[tile as usize])))
    }
}

/// CompDanIndexStep's state: the library's 4K charts, the songs still to
/// rate and the charts out with the workers.
#[derive(Default)]
struct Builder {
    opened: bool,
    enabled: bool,
    /// the port's comp_dan_index.db
    own: Option<rusqlite::Connection>,
    /// the library's 4K chartkeys
    library: Vec<String>,
    /// charts of `library` in the index
    indexed: usize,
    /// songs and their charts not indexed yet, taken from the back
    todo: Vec<(PathBuf, Vec<String>)>,
    in_flight: HashSet<String>,
    /// (songs, loaded) the library had at the last refresh
    lib_seen: (usize, usize),
    refreshed_at: Option<Instant>,
    /// every loaded chart's song folder (for the warmup)
    dirs: HashMap<String, PathBuf>,
    dirs_for: usize,
}

impl Builder {
    fn open(&mut self, comp: &Path, index: &mut DanIndex) {
        self.opened = true;
        if let Some(db) = open_ro(comp) {
            read_index(&db, &mut index.entries);
        }
        let own = open_own("comp_dan_index.db");
        if let Some(db) = &own {
            let cols: String = (0..ANCHORS.len()).map(|i| format!(", d{i} REAL, t{i} INTEGER")).collect();
            let _ = db.execute(&format!("CREATE TABLE IF NOT EXISTS dan_index (chartkey TEXT PRIMARY KEY, version INTEGER, family INTEGER{cols})"), []);
            read_index(db, &mut index.entries);
        }
        self.own = own;
    }

    fn ensure_dirs(&mut self, lib: &Library) {
        if self.dirs_for == lib.loaded && !self.dirs.is_empty() {
            return;
        }
        self.dirs_for = lib.loaded;
        self.dirs.clear();
        for s in &lib.songs {
            if let Some(Ok(m)) = &s.meta {
                for c in &m.charts {
                    self.dirs.entry(c.key.clone()).or_insert_with(|| s.dir.clone());
                }
            }
        }
    }

    /// RefreshLibrary: the library's 4K charts, again when songs came in
    fn refresh(&mut self, lib: &Library, index: &DanIndex) {
        let seen = (lib.songs.len(), lib.loaded);
        if seen == self.lib_seen {
            return;
        }
        // while the library loads, every two seconds is enough
        if lib.loading() && self.refreshed_at.is_some_and(|t| t.elapsed().as_secs_f32() < 2.0) {
            return;
        }
        self.lib_seen = seen;
        self.refreshed_at = Some(Instant::now());
        self.library.clear();
        self.todo.clear();
        let mut known = HashSet::new();
        for songs in &lib.by_pack {
            for &si in songs {
                let s = &lib.songs[si];
                let Some(Ok(m)) = &s.meta else { continue };
                let mut keys = Vec::new();
                for c in m.charts.iter().filter(|c| c.steps_type.eq_ignore_ascii_case("dance-single")) {
                    if c.key.is_empty() || !known.insert(c.key.clone()) {
                        continue;
                    }
                    self.library.push(c.key.clone());
                    if index.get(&c.key).is_none() && !self.in_flight.contains(&c.key) {
                        keys.push(c.key.clone());
                    }
                }
                if !keys.is_empty() {
                    self.todo.push((s.dir.clone(), keys));
                }
            }
        }
        // popped from the back: index in library order
        self.todo.reverse();
    }

    /// Collect: finished charts into the index and the port's db
    fn collect(&mut self, index: &mut DanIndex) {
        let done = crate::dancalc::index_poll();
        if done.is_empty() {
            return;
        }
        let tx = self.own.as_mut().and_then(|db| db.transaction().ok());
        for (key, outs) in done {
            self.in_flight.remove(&key);
            // chart not found, or cancelled part way
            let Some(outs) = outs.filter(|o| o.len() == ANCHORS.len()) else { continue };
            let mut e = IndexEntry { family: -1, ..Default::default() };
            for (k, r) in outs.iter().enumerate() {
                if r.ok {
                    e.ok[k] = true;
                    e.dan[k] = r.raw_dan as f32;
                    (e.tiles[k], e.primary[k]) = tile_bits(&r.tiles);
                    // the family at 1.0x, else the first one found
                    if e.family < 0 || ANCHORS[k] == 1.0 {
                        e.family = r.ln as i32;
                    }
                } else {
                    e.primary[k] = -1;
                }
            }
            if let Some(tx) = &tx {
                let mut vals: Vec<rusqlite::types::Value> = vec![key.clone().into(), INDEX_VERSION.into(), (e.family as i64).into()];
                for i in 0..ANCHORS.len() {
                    vals.push(if e.ok[i] { (e.dan[i] as f64).into() } else { rusqlite::types::Value::Null });
                    vals.push((e.tiles[i] as i64 | ((e.primary[i] as i64 + 1) << 8)).into());
                }
                let marks = vec!["?"; vals.len()].join(",");
                let _ = tx.execute(&format!("INSERT OR REPLACE INTO dan_index VALUES ({marks})"), rusqlite::params_from_iter(vals));
            }
            index.entries.insert(key, e);
        }
        if let Some(tx) = tx {
            let _ = tx.commit();
        }
    }

    /// Feed: a couple of songs per worker queued, enough to keep them busy
    /// and little enough to stop soon after a cancel
    fn feed(&mut self, index: &DanIndex) {
        let keep = crate::dancalc::index_workers() * 2;
        let rates: Vec<f64> = ANCHORS.iter().map(|&r| r as f64).collect();
        while crate::dancalc::index_pending() < keep {
            let Some((dir, keys)) = self.todo.pop() else { break };
            let keys: Vec<String> = keys.into_iter().filter(|k| index.get(k).is_none() && !self.in_flight.contains(k)).collect();
            if keys.is_empty() {
                continue;
            }
            self.in_flight.extend(keys.iter().cloned());
            crate::dancalc::index_request(&dir, keys, &rates);
        }
    }

    /// CompDanIndexStep
    fn step(&mut self, lib: &Library, index: &mut DanIndex) {
        self.collect(index);
        if !self.enabled {
            return;
        }
        self.refresh(lib, index);
        self.feed(index);
        self.indexed = self.library.iter().filter(|k| index.get(k).is_some()).count();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        let cd = |dan: f32, family: &str| ChartDan { dan, family: family.into(), tiles: vec![] };
        assert_eq!(name(&cd(4.69, "rice")), "5th--");
        assert_eq!(name(&cd(5.83, "rice")), "6th-");
        assert_eq!(name(&cd(11.0, "rice")), "Alpha");
        assert_eq!(name(&cd(12.35, "ln")), "LN 12++");
    }

    #[test]
    fn credit_and_verdict() {
        // at the bar: the chart's own dan; far under it: nothing
        assert!((wife_to_osu(0.941) - 0.96).abs() < 1e-9);
        assert!((credit(7.0, false, Some("speed"), 0.941).unwrap() - 7.0).abs() < 1e-9);
        assert!(credit(7.0, false, None, 0.80).is_none());
        // a perfect score: +1.5, half for jack
        assert!((credit(7.0, false, Some("speed"), 1.0).unwrap() - 8.5).abs() < 1e-9);
        assert!((credit(7.0, false, Some("jack"), 1.0).unwrap() - 7.75).abs() < 1e-9);
        assert_eq!(verdict(&[5.0, 5.0, 5.0]), None);
        // the stray far below the top five is left out
        assert_eq!(verdict(&[8.0, 8.0, 8.0, 8.0, 8.0, 1.0]), Some(8.0));
        let plays: Vec<PlayIn> = (0..5).map(|i| PlayIn { chartkey: format!("X{i}"), rate: 1.0, wife_j4: 0.941 }).collect();
        let e = estimate_from(&plays, |_| Some((ChartDan { dan: 6.0, family: "rice".into(), tiles: vec!["speed".into()] }, false)));
        assert_eq!(e.dan, Some(6.0));
        assert_eq!(e.tiles[2].value, Some(6.0));
        assert_eq!(e.weakest, Some(2));
    }
}
