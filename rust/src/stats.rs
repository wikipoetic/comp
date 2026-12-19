//! comp's stats store (Scripts/30 comp_stats.lua), the insights page
//! (42 comp_insights.lua), the player dan estimate (31 comp_dans.lua) and
//! Etterna's player rating (ScoreManager::CalcPlayerRating), built from
//! every score the port can read: Etterna.xml of comp's profile and of the
//! Etterna install next to it, the port's own scores.xml, and the plays comp
//! recorded in Save/LocalProfiles/<id>/comp_stats.db (read-only).
//!
//! Scores without calc-527 SSRs are rated with the port's MinaCalc on a
//! worker thread (as Etterna's RecalculateSSRs does on load); the results
//! are kept in %LOCALAPPDATA%\etterna-rs\ssr527.tsv so it happens once.

use crate::config::GameConfig;
use crate::library::Library;
use crate::scores::{Score, ScoreDb};
use chrono::{Datelike, Local, NaiveDateTime, TimeZone};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const SKILLS: [&str; 8] = ["overall", "stream", "jumpstream", "handstream", "stamina", "jackspeed", "chordjack", "technical"];
pub const SKILL_NAMES: [&str; 8] = ["Overall", "Stream", "Jumpstream", "Handstream", "Stamina", "JackSpeed", "Chordjack", "Technical"];
/// S.PERIODS: name and strftime label
pub const PERIODS: [(&str, &str); 3] = [("Day", "%Y-%m-%d"), ("Week", "%Y-W%W"), ("Month", "%Y-%m")];
/// a session ends after 30 idle minutes
const SESSION_GAP: i64 = 30 * 60;
const XML_SKILLS: [&str; 8] = ["Overall", "Stream", "Jumpstream", "Handstream", "Stamina", "JackSpeed", "Chordjack", "Technical"];

extern "C" {
    fn erfc(x: f64) -> f64;
}

/// A chart the library knows, for titles, key counts and rating scores.
#[derive(Debug, Clone)]
pub struct ChartRef {
    pub dir: PathBuf,
    pub steps_type: String,
    pub difficulty: String,
    pub title: String,
    pub artist: String,
    pub pack: String,
}

/// Every loaded chart by chartkey.
pub fn chart_index(lib: &Library) -> HashMap<String, ChartRef> {
    let mut out = HashMap::new();
    for s in &lib.songs {
        if let Some(Ok(m)) = &s.meta {
            for c in &m.charts {
                out.entry(c.key.clone()).or_insert_with(|| ChartRef {
                    dir: s.dir.clone(),
                    steps_type: c.steps_type.clone(),
                    difficulty: c.difficulty.clone(),
                    title: m.title.clone(),
                    artist: m.artist.clone(),
                    pack: s.pack.clone(),
                });
            }
        }
    }
    out
}

/// One play, the shape of comp_stats.db's `plays` row.
#[derive(Debug, Clone)]
pub struct Play {
    pub scorekey: String,
    pub chartkey: String,
    pub title: String,
    pub artist: String,
    pub pack: String,
    pub difficulty: String,
    /// 0 = unknown (chart not loaded)
    pub keys: u32,
    pub rate: f32,
    pub wife_j4: f32,
    pub judge: f32,
    pub grade: String,
    pub failed: bool,
    pub valid: bool,
    pub cc: bool,
    /// the chart's overall MSD at the play's rate
    pub msd: Option<f32>,
    pub ssr: Option<[f32; 8]>,
    /// SSRs from the current calc: they count toward the rating
    pub ssr_current: bool,
    /// marv perf great good bad miss
    pub judgments: [u32; 6],
    pub mines: u32,
    pub max_combo: u32,
    pub played_at: String,
    pub unix: i64,
    pub seconds: f32,
}

#[derive(Debug, Clone, Default)]
pub struct ColStat {
    pub col: usize,
    pub hits: u32,
    /// ms, + = late
    pub mean: f32,
    pub sd: f32,
    pub early: u32,
    pub late: u32,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub start: i64,
    pub finish: i64,
    pub plays: usize,
    pub seconds: f32,
    pub mean_wife: Option<f32>,
    pub gain: Option<f32>,
    /// index into plays
    pub best: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub plays: usize,
    pub seconds: f64,
    pub mean_wife: Option<f32>,
    pub best_ssr: Option<f32>,
    pub charts: usize,
}

#[derive(Default)]
pub struct Data {
    /// oldest first
    pub plays: Vec<Play>,
    /// rating after each session (unix of its last play)
    pub ratings: Vec<(i64, [f32; 8])>,
    /// CalcPlayerRating over everything
    pub rating: [f32; 8],
    pub summary: Summary,
    /// newest first
    pub sessions: Vec<Session>,
    /// last 200 4K plays with offsets
    pub columns: Vec<ColStat>,
    /// local day number (days from CE) -> plays
    pub days: HashMap<i32, u32>,
    /// SSRs worked out with MinaCalc this load
    pub computed: usize,
}

// ---------------------------------------------------------------- loading

#[derive(Default)]
struct Shared {
    data: Option<Arc<Data>>,
    /// (done, total) of SSRs being worked out
    progress: (usize, usize),
    loading: bool,
}

/// The stats, built on a worker thread and rebuilt when scores change.
#[derive(Default)]
pub struct Store {
    shared: Arc<Mutex<Shared>>,
    /// (score count, library still loading) of the last build
    built_for: Option<(usize, bool)>,
}

impl Store {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start (re)building when there's nothing yet, the score count moved, or
    /// the library finished loading since (charts it knows count toward the
    /// rating).
    pub fn ensure(&mut self, cfg: &GameConfig, scores: &ScoreDb, lib: &Library) {
        let n = scores.count();
        let lib_loading = lib.loading();
        match self.built_for {
            Some((m, was_loading)) if m == n && (was_loading == lib_loading || lib_loading) => return,
            _ => {}
        }
        if self.shared.lock().unwrap().loading {
            return;
        }
        self.built_for = Some((n, lib_loading));
        let all: Vec<Score> = scores.all().cloned().collect();
        let charts = chart_index(lib);
        let cfg = cfg.clone();
        let shared = self.shared.clone();
        shared.lock().unwrap().loading = true;
        let _ = std::thread::Builder::new().name("stats".into()).spawn(move || {
            let data = build(&cfg, all, &charts, &shared);
            let mut s = shared.lock().unwrap();
            s.data = Some(Arc::new(data));
            s.loading = false;
        });
    }

    pub fn data(&self) -> Option<Arc<Data>> {
        self.shared.lock().unwrap().data.clone()
    }

    pub fn loading(&self) -> bool {
        self.shared.lock().unwrap().loading
    }

    pub fn progress(&self) -> (usize, usize) {
        self.shared.lock().unwrap().progress
    }
}

fn open_comp_db(cfg: &GameConfig) -> Option<rusqlite::Connection> {
    let path = cfg.save_dir.join("LocalProfiles").join(&cfg.profile.id).join("comp_stats.db");
    if !path.exists() {
        return None;
    }
    let uri = format!("file:{}?mode=ro", path.display().to_string().replace('\\', "/"));
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    rusqlite::Connection::open_with_flags(&uri, flags).ok()
}

pub fn unix_of(dt: &str) -> i64 {
    NaiveDateTime::parse_from_str(dt.trim(), "%Y-%m-%d %H:%M:%S")
        .ok()
        .and_then(|n| Local.from_local_datetime(&n).earliest())
        .map(|t| t.timestamp())
        .unwrap_or(0)
}

pub fn local(unix: i64) -> chrono::DateTime<Local> {
    Local.timestamp_opt(unix, 0).single().unwrap_or_else(Local::now)
}

/// S.formatDate: "2026-12-19 17:36"
pub fn format_date(unix: i64) -> String {
    local(unix).format("%Y-%m-%d %H:%M").to_string()
}

// ---------------------------------------------------------------- time in game

/// S.RUNTIME_SAVE: seconds between writes, so a crash loses at most that much
const RUNTIME_SAVE: u64 = 15;

/// (seconds comp and the port ran before this run, when this run started)
static RUNTIME: std::sync::OnceLock<(f64, f64, std::time::Instant)> = std::sync::OnceLock::new();

fn runtime_file() -> PathBuf {
    crate::config::overrides::data_dir().join("comp_runtime.txt")
}

fn read_seconds(path: &std::path::Path) -> f64 {
    let t = std::fs::read_to_string(path).unwrap_or_default();
    let n: String = t.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    n.parse().unwrap_or(0.0)
}

/// Starts counting this run and writes the total every RUNTIME_SAVE
/// seconds (S.runtimeTick). Once per run.
pub fn start_runtime(save_dir: &std::path::Path) {
    let comp = read_seconds(&save_dir.join("comp_runtime.txt"));
    if RUNTIME.set((comp, read_seconds(&runtime_file()), std::time::Instant::now())).is_err() {
        return;
    }
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(RUNTIME_SAVE));
        let path = runtime_file();
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(path, format!("{}\n", port_runtime().floor() as u64));
    });
}

fn port_runtime() -> f64 {
    RUNTIME.get().map(|(_, base, at)| base + at.elapsed().as_secs_f64()).unwrap_or(0.0)
}

/// S.totalRuntime: seconds comp has been running over every session: comp's
/// own Save/comp_runtime.txt (read, never written) plus the port's.
pub fn total_runtime() -> f64 {
    RUNTIME.get().map(|r| r.0).unwrap_or(0.0) + port_runtime()
}

/// S.formatDuration
pub fn format_duration(seconds: f64) -> String {
    let s = seconds.max(0.0) as i64;
    let (h, m) = (s / 3600, (s % 3600) / 60);
    if h > 0 {
        format!("{h}h {m:02}m")
    } else {
        format!("{m}m {:02}s", s % 60)
    }
}

pub fn format_percent(w: Option<f32>) -> String {
    w.map(|w| format!("{:.2}%", w * 100.0)).unwrap_or_else(|| "-".into())
}

/// P.fmtCount: 1.2k, 3M
pub fn fmt_count(n: f64) -> String {
    let trim = |s: String| s.strip_suffix(".0").map(str::to_string).unwrap_or(s);
    if n >= 1_000_000.0 {
        format!("{}M", trim(format!("{:.1}", n / 1_000_000.0)))
    } else if n >= 1000.0 {
        format!("{}k", trim(format!("{:.1}", n / 1000.0)))
    } else {
        format!("{}", n.max(0.0).floor() as i64)
    }
}

pub fn day_number(unix: i64) -> i32 {
    local(unix).date_naive().num_days_from_ce()
}

/// Per-score bits of an Etterna.xml-shaped file the ScoreDb doesn't keep.
struct XmlExtra {
    ssr: Option<[f32; 8]>,
    calc: i32,
    valid: bool,
    cc: bool,
}

fn xml_extras(cfg: &GameConfig) -> HashMap<String, XmlExtra> {
    let tag = |s: &str, name: &str| -> Option<String> {
        let open = format!("<{name}>");
        let a = s.find(&open)? + open.len();
        let b = s[a..].find(&format!("</{name}>"))?;
        Some(s[a..a + b].trim().to_string())
    };
    let mut out = HashMap::new();
    for f in crate::scores::profile_files(cfg) {
        let Ok(xml) = crate::config::read_text(&f) else { continue };
        let mut i = 0;
        while let Some(a) = xml[i..].find("<Score Key=") {
            let a = i + a;
            let Some(b) = xml[a..].find("</Score>") else { break };
            let block = &xml[a..a + b];
            i = a + b + 8;
            let q = block.as_bytes().get(11).copied().unwrap_or(b'\'') as char;
            let Some(key) = block[12..].split(q).next().map(str::to_string) else { continue };
            let ssr = tag(block, "SkillsetSSRs").and_then(|s| {
                let mut v = [0f32; 8];
                for (k, name) in XML_SKILLS.iter().enumerate() {
                    v[k] = tag(&s, name)?.parse().ok()?;
                }
                Some(v)
            });
            out.insert(
                key,
                XmlExtra {
                    ssr,
                    calc: tag(block, "SSRCalcVersion").and_then(|v| v.parse().ok()).unwrap_or(0),
                    valid: tag(block, "EtternaValid").map(|v| v != "0").unwrap_or(true),
                    cc: tag(block, "NoChordCohesion").map(|v| v == "0").unwrap_or(false),
                },
            );
        }
    }
    out
}

struct DbPlay {
    play: Play,
}

fn db_plays(db: &rusqlite::Connection) -> Vec<DbPlay> {
    let sql = "SELECT scorekey, chartkey, title, artist, pack, difficulty, keys, rate, wife_j4, judge, grade, failed, valid, cc, msd, \
               ssr_overall, ssr_stream, ssr_jumpstream, ssr_handstream, ssr_stamina, ssr_jackspeed, ssr_chordjack, ssr_technical, \
               marv, perf, great, good, bad, miss, mines, max_combo, played_at, unix, seconds FROM plays";
    let Ok(mut st) = db.prepare(sql) else { return Vec::new() };
    let rows = st.query_map([], |r| {
        let s = |i: usize| r.get::<_, Option<String>>(i).map(|v| v.unwrap_or_default());
        let f = |i: usize| r.get::<_, Option<f64>>(i);
        let n = |i: usize| r.get::<_, Option<i64>>(i).map(|v| v.unwrap_or(0));
        let mut ssr = [0f32; 8];
        let mut has = true;
        for k in 0..8 {
            match f(15 + k)? {
                Some(v) => ssr[k] = v as f32,
                None => has = false,
            }
        }
        Ok(DbPlay {
            play: Play {
                scorekey: s(0)?,
                chartkey: s(1)?,
                title: s(2)?,
                artist: s(3)?,
                pack: s(4)?,
                difficulty: s(5)?,
                keys: n(6)? as u32,
                rate: f(7)?.unwrap_or(1.0) as f32,
                wife_j4: f(8)?.unwrap_or(0.0) as f32,
                judge: f(9)?.unwrap_or(1.0) as f32,
                grade: s(10)?,
                failed: n(11)? != 0,
                valid: n(12)? != 0,
                cc: n(13)? != 0,
                msd: f(14)?.map(|v| v as f32),
                ssr: has.then_some(ssr),
                ssr_current: has,
                judgments: [n(23)? as u32, n(24)? as u32, n(25)? as u32, n(26)? as u32, n(27)? as u32, n(28)? as u32],
                mines: n(29)? as u32,
                max_combo: n(30)? as u32,
                played_at: s(31)?,
                unix: n(32)?,
                seconds: f(33)?.unwrap_or(0.0) as f32,
            },
        })
    });
    match rows {
        Ok(r) => r.flatten().collect(),
        Err(_) => Vec::new(),
    }
}

fn db_columns(db: &rusqlite::Connection) -> HashMap<String, Vec<ColStat>> {
    let mut out: HashMap<String, Vec<ColStat>> = HashMap::new();
    let Ok(mut st) = db.prepare("SELECT scorekey, col, hits, mean, sd, early, late FROM columns") else { return out };
    let rows = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            ColStat {
                col: r.get::<_, i64>(1)? as usize,
                hits: r.get::<_, Option<i64>>(2)?.unwrap_or(0) as u32,
                mean: r.get::<_, Option<f64>>(3)?.unwrap_or(0.0) as f32,
                sd: r.get::<_, Option<f64>>(4)?.unwrap_or(0.0) as f32,
                early: r.get::<_, Option<i64>>(5)?.unwrap_or(0) as u32,
                late: r.get::<_, Option<i64>>(6)?.unwrap_or(0) as u32,
            },
        ))
    });
    if let Ok(rows) = rows {
        for (k, c) in rows.flatten() {
            out.entry(k).or_default().push(c);
        }
    }
    out
}

fn play_of(s: &Score, chart: Option<&ChartRef>, x: Option<&XmlExtra>) -> Play {
    let t = &s.tns;
    let calc = x.map(|x| x.calc).unwrap_or(0);
    Play {
        scorekey: s.key.clone(),
        chartkey: s.chartkey.clone(),
        title: chart.map(|c| c.title.clone()).unwrap_or_else(|| s.song.clone()),
        artist: chart.map(|c| c.artist.clone()).unwrap_or_default(),
        pack: chart.map(|c| c.pack.clone()).unwrap_or_else(|| s.pack.clone()),
        difficulty: chart.map(|c| c.difficulty.clone()).unwrap_or_else(|| s.steps.clone()),
        keys: chart.and_then(|c| crate::chart::columns_for(&c.steps_type)).unwrap_or(0) as u32,
        rate: s.rate,
        wife_j4: s.wife_j4,
        judge: s.judge_scale,
        grade: s.grade.clone(),
        failed: s.grade == "Failed",
        valid: x.map(|x| x.valid).unwrap_or(true),
        cc: x.map(|x| x.cc).unwrap_or(false),
        msd: None,
        ssr: x.and_then(|x| x.ssr).filter(|v| v[0] > 0.0),
        ssr_current: calc == crate::minacalc::CALC_VERSION,
        judgments: [t[0], t[1], t[2], t[3], t[4], t[5]],
        mines: t[6],
        max_combo: s.max_combo,
        played_at: s.datetime.clone(),
        unix: unix_of(&s.datetime),
        seconds: s.played_seconds,
    }
}

fn ssr_cache_path() -> PathBuf {
    crate::config::overrides::data_dir().join(format!("ssr{}.tsv", crate::minacalc::CALC_VERSION))
}

/// scorekey -> (SSRs, overall MSD at the play's rate)
fn read_ssr_cache() -> HashMap<String, ([f32; 8], f32)> {
    let mut out = HashMap::new();
    let Ok(text) = std::fs::read_to_string(ssr_cache_path()) else { return out };
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 10 {
            continue;
        }
        let v: Vec<f32> = f[1..].iter().filter_map(|v| v.parse().ok()).collect();
        if v.len() == 9 {
            out.insert(f[0].to_string(), (v[..8].try_into().unwrap(), v[8]));
        }
    }
    out
}

/// Work out SSRs for plays whose chart is loaded but have none from calc 527.
fn compute_ssrs(plays: &mut [Play], charts: &HashMap<String, ChartRef>, shared: &Mutex<Shared>) -> usize {
    let mut cache = read_ssr_cache();
    let mut todo: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, p) in plays.iter_mut().enumerate() {
        if p.ssr_current && p.msd.is_some() {
            continue;
        }
        if let Some((ssr, msd)) = cache.get(&p.scorekey) {
            if !p.ssr_current {
                p.ssr = Some(*ssr);
                p.ssr_current = true;
            }
            p.msd.get_or_insert(*msd);
            continue;
        }
        if p.wife_j4 > 0.0 && charts.contains_key(&p.chartkey) {
            todo.entry(p.chartkey.clone()).or_default().push(i);
        }
    }
    let total: usize = todo.values().map(Vec::len).sum();
    shared.lock().unwrap().progress = (0, total);
    let mut done = 0;
    let mut new_lines = String::new();
    for (key, idx) in todo {
        let r = &charts[&key];
        let song = crate::chart::Song::load(&r.dir).ok();
        let found = song.as_ref().and_then(|song| {
            let c = song.charts.iter().find(|c| c.steps_type.eq_ignore_ascii_case(&r.steps_type) && c.difficulty == r.difficulty && c.chart_key(song) == key);
            let c = c.or_else(|| song.charts.iter().find(|c| c.chart_key(song) == key))?;
            let kc = crate::chart::columns_for(&c.steps_type)? as u32;
            Some((crate::minacalc::note_rows(c, song), kc))
        });
        for i in idx {
            done += 1;
            let Some((rows, kc)) = &found else { continue };
            let p = &mut plays[i];
            // a fresh calc each time: pattern state must not carry over
            let ssr8: [f32; 8] = crate::minacalc::Calc::new().ssr(rows, p.rate, p.wife_j4, *kc)[..8].try_into().unwrap();
            let msd = crate::minacalc::Calc::new().msd(rows, p.rate, *kc)[0];
            if !p.ssr_current {
                p.ssr = Some(ssr8);
                p.ssr_current = true;
            }
            p.msd.get_or_insert(msd);
            let vals: Vec<String> = ssr8.iter().chain([msd].iter()).map(|v| format!("{v:.4}")).collect();
            new_lines += &format!("{}\t{}\n", p.scorekey, vals.join("\t"));
            cache.insert(p.scorekey.clone(), (ssr8, msd));
            shared.lock().unwrap().progress = (done, total);
        }
    }
    if !new_lines.is_empty() {
        use std::io::Write;
        let path = ssr_cache_path();
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = f.write_all(new_lines.as_bytes());
        }
    }
    total
}

fn build(cfg: &GameConfig, scores: Vec<Score>, charts: &HashMap<String, ChartRef>, shared: &Mutex<Shared>) -> Data {
    let db = open_comp_db(cfg);
    let mut from_db: HashMap<String, Play> = db.as_ref().map(db_plays).unwrap_or_default().into_iter().map(|d| (d.play.scorekey.clone(), d.play)).collect();
    let db_cols = db.as_ref().map(db_columns).unwrap_or_default();
    drop(db);
    let extras = xml_extras(cfg);
    let mut plays: Vec<Play> = Vec::with_capacity(scores.len());
    for s in &scores {
        let chart = charts.get(&s.chartkey);
        let mut p = play_of(s, chart, extras.get(&s.key));
        if let Some(d) = from_db.remove(&s.key) {
            // comp recorded it: its row has the chart's MSD and calc-527 SSRs
            p.title = d.title;
            p.artist = d.artist;
            p.pack = d.pack;
            p.difficulty = d.difficulty;
            if d.keys > 0 {
                p.keys = d.keys;
            }
            p.msd = d.msd;
            if d.ssr.is_some() {
                p.ssr = d.ssr;
                p.ssr_current = true;
            }
            p.cc = d.cc;
            p.valid = d.valid;
            if d.seconds > 0.0 {
                p.seconds = d.seconds;
            }
        }
        plays.push(p);
    }
    plays.extend(from_db.into_values());
    let computed = compute_ssrs(&mut plays, charts, shared);
    plays.sort_by(|a, b| a.unix.cmp(&b.unix).then(a.scorekey.cmp(&b.scorekey)));

    let mut d = Data { computed, ..Default::default() };
    // summary
    let ok: Vec<&Play> = plays.iter().filter(|p| !p.failed).collect();
    d.summary = Summary {
        plays: plays.len(),
        seconds: plays.iter().map(|p| p.seconds as f64).sum(),
        mean_wife: (!ok.is_empty()).then(|| ok.iter().map(|p| p.wife_j4).sum::<f32>() / ok.len() as f32),
        best_ssr: ok.iter().filter(|p| p.valid).filter_map(|p| p.ssr.map(|s| s[0])).fold(None, |a: Option<f32>, v| Some(a.map_or(v, |a| a.max(v)))),
        charts: plays.iter().map(|p| p.chartkey.as_str()).collect::<std::collections::HashSet<_>>().len(),
    };
    for p in &plays {
        *d.days.entry(day_number(p.unix)).or_default() += 1;
    }

    // rating after each session, and the sessions themselves
    let mut rs = RatingState::default();
    let mut dirty = false;
    let mut sessions: Vec<Session> = Vec::new();
    let mut acc: Option<(Session, f32, usize)> = None;
    for (i, p) in plays.iter().enumerate() {
        let finish = p.unix + p.seconds as i64;
        let new_session = match &acc {
            None => true,
            Some((s, _, _)) => p.unix - s.finish > SESSION_GAP,
        };
        if new_session {
            if let Some((s, sum, n)) = acc.take() {
                if dirty {
                    d.ratings.push((plays[i - 1].unix, rs.rating(&plays)));
                    dirty = false;
                }
                sessions.push(Session { mean_wife: (n > 0).then(|| sum / n as f32), ..s });
            }
            acc = Some((Session { start: p.unix, finish, plays: 0, seconds: 0.0, mean_wife: None, gain: None, best: None }, 0.0, 0));
        }
        let (s, sum, n) = acc.as_mut().unwrap();
        s.finish = s.finish.max(finish);
        s.plays += 1;
        s.seconds += p.seconds;
        if !p.failed {
            *sum += p.wife_j4;
            *n += 1;
            let better = match s.best {
                None => true,
                Some(b) => p.ssr.map(|v| v[0]).unwrap_or(0.0) > plays[b].ssr.map(|v| v[0]).unwrap_or(0.0),
            };
            if better {
                s.best = Some(i);
            }
        }
        if rs.add(&plays, i) {
            dirty = true;
        }
    }
    if let Some((s, sum, n)) = acc.take() {
        if dirty {
            d.ratings.push((plays.last().map(|p| p.unix).unwrap_or(0), rs.rating(&plays)));
        }
        sessions.push(Session { mean_wife: (n > 0).then(|| sum / n as f32), ..s });
    }
    d.rating = d.ratings.last().map(|r| r.1).unwrap_or_default();
    for s in &mut sessions {
        let at = |t: i64| d.ratings.iter().rev().find(|r| r.0 <= t).map(|r| r.1[0]);
        if let Some(after) = at(s.finish) {
            s.gain = Some(after - at(s.start - 1).unwrap_or(0.0));
        }
    }
    sessions.reverse();
    d.sessions = sessions;

    // early/late per column over the last 200 4K plays with offsets
    let mut cols = [(0u32, 0f64, 0f64, 0u32, 0u32, 0usize, 0f64); 4];
    let mut used = 0;
    for p in plays.iter().rev().filter(|p| p.keys == 4) {
        if used >= 200 {
            break;
        }
        if let Some(cs) = db_cols.get(&p.scorekey) {
            for c in cs.iter().filter(|c| c.col < 4) {
                let e = &mut cols[c.col];
                e.0 += c.hits;
                e.1 += c.mean as f64 * c.hits as f64;
                e.3 += c.early;
                e.4 += c.late;
                e.5 += 1;
                e.6 += c.sd as f64;
            }
            used += 1;
        } else if let Some(r) = crate::replay::load(cfg, &p.scorekey) {
            let mut per = [(0u32, 0f64, 0f64, 0u32, 0u32); 4];
            for t in r.notes().filter(|t| t.offset.abs() < 1.0 && t.col < 4) {
                let ms = t.offset as f64 * 1000.0;
                let e = &mut per[t.col];
                e.0 += 1;
                e.1 += ms;
                e.2 += ms * ms;
                if ms < 0.0 {
                    e.3 += 1;
                } else if ms > 0.0 {
                    e.4 += 1;
                }
            }
            if per.iter().all(|e| e.0 == 0) {
                continue;
            }
            for (c, e) in per.iter().enumerate() {
                if e.0 == 0 {
                    continue;
                }
                let n = e.0 as f64;
                let mean = e.1 / n;
                let sd = (e.2 / n - mean * mean).max(0.0).sqrt();
                let t = &mut cols[c];
                t.0 += e.0;
                t.1 += e.1;
                t.3 += e.3;
                t.4 += e.4;
                t.5 += 1;
                t.6 += sd;
            }
            used += 1;
        }
    }
    if used > 0 {
        d.columns = cols
            .iter()
            .enumerate()
            .filter(|(_, e)| e.0 > 0)
            .map(|(c, e)| ColStat { col: c, hits: e.0, mean: (e.1 / e.0 as f64) as f32, sd: (e.6 / e.5.max(1) as f64) as f32, early: e.3, late: e.4 })
            .collect();
    }
    d.plays = plays;
    d
}

// ---------------------------------------------------------------- rating

/// aggregate_skill (MinaCalcHelpers.h) with Etterna's player-rating numbers:
/// delta 0.1, result x1.05. Only values above the running rating add to
/// the sum, so they're walked best first and the walk stops early.
pub fn aggregate_skill(sorted_desc: &[f32], result_multiplier: f32) -> f32 {
    let mut rating = 0f32;
    let mut res = 10.24f32;
    for _ in 0..11 {
        loop {
            rating += res;
            let mut sum = 0f64;
            for &v in sorted_desc {
                if v <= rating {
                    break;
                }
                sum += (2.0 / unsafe { erfc(0.1 * (v - rating) as f64) } - 2.0).max(0.0);
            }
            if 2f64.powf(rating as f64 * 0.1) >= sum {
                break;
            }
        }
        rating -= res;
        res /= 2.0;
    }
    rating += res * 2.0;
    rating * result_multiplier
}

/// ScoresForChart / ScoresAtRate PBs, enough for SetTopScores.
#[derive(Default)]
struct RatingState {
    /// chartkey -> rate (hundredths) -> (best, best without CC) play index
    charts: HashMap<String, HashMap<i32, (Option<usize>, Option<usize>)>>,
}

impl RatingState {
    /// Take in play `i`; true when it became a PB (and can move the rating).
    fn add(&mut self, plays: &[Play], i: usize) -> bool {
        let p = &plays[i];
        if p.keys != 4 || !p.ssr_current || p.ssr.is_none() {
            return false;
        }
        let e = self.charts.entry(p.chartkey.clone()).or_default().entry((p.rate * 100.0).round() as i32).or_default();
        let better = |slot: Option<usize>| slot.map(|s| p.wife_j4 > plays[s].wife_j4).unwrap_or(true);
        let mut changed = false;
        if better(e.0) {
            e.0 = Some(i);
            changed = true;
        }
        if !p.cc && better(e.1) {
            e.1 = Some(i);
            changed = true;
        }
        changed
    }

    /// CalcPlayerRating: per chart the two best eligible PBs (top scores),
    /// each skillset aggregated over them, overall = their mean.
    fn rating(&self, plays: &[Play]) -> [f32; 8] {
        let mut per: [Vec<f32>; 8] = Default::default();
        let ok = |i: usize| {
            let p = &plays[i];
            p.valid && !p.failed && p.ssr.is_some()
        };
        for rates in self.charts.values() {
            let mut el: Vec<usize> = rates.values().filter_map(|r| r.1).filter(|&i| ok(i) && !plays[i].cc).collect();
            if el.len() < 2 {
                el.extend(rates.values().filter_map(|r| r.0).filter(|&i| ok(i) && plays[i].cc));
            }
            el.sort_by(|&a, &b| plays[b].ssr.unwrap()[0].total_cmp(&plays[a].ssr.unwrap()[0]));
            for &i in el.iter().take(2) {
                let s = plays[i].ssr.unwrap();
                for k in 1..8 {
                    per[k].push(s[k]);
                }
            }
        }
        let mut out = [0f32; 8];
        for k in 1..8 {
            per[k].sort_by(|a, b| b.total_cmp(a));
            out[k] = aggregate_skill(&per[k], 1.05).clamp(0.0, 100.0);
        }
        out[0] = out[1..].iter().sum::<f32>() / 7.0;
        out
    }
}

impl Data {
    /// S.ratingSeries: the rating at the end of each day/week/month.
    pub fn rating_series(&self, period: usize, skill: usize) -> Vec<(String, f32)> {
        let fmt = PERIODS[period.min(2)].1;
        let mut out: Vec<(String, f32)> = Vec::new();
        for (t, r) in &self.ratings {
            let label = local(*t).format(fmt).to_string();
            match out.last_mut() {
                Some(l) if l.0 == label => l.1 = r[skill],
                _ => out.push((label, r[skill])),
            }
        }
        out
    }
}

// ---------------------------------------------------------------- dans

pub use crate::dans::{TILES, TILE_NAMES};

/// osu! stable accuracy (OD 8) and the Wife3 J4 the same hits score
pub const OSU_TO_WIFE3: [(f32, f32); 6] = [(0.95, 0.922), (0.96, 0.941), (0.97, 0.956), (0.98, 0.973), (0.99, 0.984), (1.00, 1.000)];

pub fn tile_name(t: &str) -> &'static str {
    TILES.iter().position(|x| *x == t).map(|i| TILE_NAMES[i]).unwrap_or("")
}

/// D.wifeToOsu
pub fn wife_to_osu(wife: f32) -> f32 {
    crate::dans::wife_to_osu(wife as f64) as f32
}

pub fn bar_for(family: &str) -> f32 {
    if family == "ln" {
        0.97
    } else {
        0.96
    }
}

/// the clear bar (96% osu!) as Wife3 J4
pub fn bar_wife() -> f32 {
    OSU_TO_WIFE3.iter().find(|r| (r.0 - bar_for("rice")).abs() < 1e-6).map(|r| r.1).unwrap_or(0.941)
}

/// D.credit for 4K: None when the play is too far under the bar
pub fn credit(chart_dan: f32, family: &str, primary: Option<&str>, wife: f32) -> Option<f32> {
    crate::dans::credit(chart_dan as f64, family == "ln", primary, wife as f64).map(|c| c as f32)
}

#[derive(Debug, Clone)]
pub struct Clear {
    pub credit: f32,
    pub family: String,
    pub tiles: Vec<String>,
    /// index into Data::plays
    pub play: usize,
    pub chart_dan: f32,
}

#[derive(Debug, Clone, Default)]
pub struct TileVerdict {
    pub clears: usize,
    pub value: Option<f32>,
}

#[derive(Debug, Clone, Default)]
pub struct Estimate {
    pub dan: Option<f32>,
    pub family: Option<String>,
    pub rice: Option<f32>,
    pub ln: Option<f32>,
    /// rice tiles in TILES order
    pub tiles: [TileVerdict; 4],
    pub clears: usize,
    /// best credit first
    pub list: Vec<Clear>,
    /// index into TILES
    pub weakest: Option<usize>,
    /// 4K plays with no chart dan yet
    pub pending: usize,
}

/// D.estimate over the 4K plays (up to `until`, a unix time): dans.rs's
/// estimate with the chart dans known so far.
pub fn estimate(plays: &[Play], dans: &crate::dans::Dans, until: Option<i64>) -> Estimate {
    let picked: Vec<usize> = (0..plays.len()).filter(|&i| {
        let p = &plays[i];
        p.keys == 4 && !p.failed && p.valid && !p.cc && until.map_or(true, |u| p.unix <= u)
    }).collect();
    let input: Vec<crate::dans::PlayIn> = picked.iter().map(|&i| crate::dans::PlayIn { chartkey: plays[i].chartkey.clone(), rate: plays[i].rate, wife_j4: plays[i].wife_j4 as f64 }).collect();
    let mut pending = 0;
    let d = crate::dans::estimate_from(&input, |k| match dans.chart(&input[k].chartkey, input[k].rate) {
        Some(cd) => Some((cd, false)),
        None => {
            pending += 1;
            None
        }
    });
    let f = |v: Option<f64>| v.map(|v| v as f32);
    Estimate {
        dan: f(d.dan),
        family: d.dan.map(|_| if d.dan_ln { "ln" } else { "rice" }.to_string()),
        rice: f(d.rice),
        ln: f(d.ln),
        tiles: d.tiles.map(|t| TileVerdict { clears: t.clears, value: f(t.value) }),
        clears: d.clears,
        list: d.list.into_iter().map(|c| Clear { credit: c.credit as f32, family: if c.ln { "ln" } else { "rice" }.to_string(), tiles: c.tiles, play: picked[c.play], chart_dan: c.chart_dan }).collect(),
        weakest: d.weakest,
        pending,
    }
}

/// D.name for any dan value
pub fn dan_name(dan: f32, family: &str) -> String {
    crate::dans::name(&crate::dans::ChartDan { dan, family: family.to_string(), tiles: Vec::new() })
}

pub fn dan_badge(dans: &crate::dans::Dans, dan: f32, family: &str) -> PathBuf {
    dans.badge(&crate::dans::ChartDan { dan, family: family.to_string(), tiles: Vec::new() })
}

// ---------------------------------------------------------------- insights

/// I.CATEGORIES: id, name, what it ranks by
pub enum Kind {
    Ssr(usize),
    Msd,
    Dan(usize),
}

pub const CATEGORIES: [(&str, &str); 13] = [
    ("overall", "Overall"),
    ("hardest", "Hardest"),
    ("stream", "Stream"),
    ("jumpstream", "JS"),
    ("handstream", "HS"),
    ("stamina", "Stamina"),
    ("jackspeed", "JackSpeed"),
    ("chordjack", "CJ"),
    ("technical", "Tech"),
    ("dan_speed", "Dan Speed"),
    ("dan_stamina", "Dan Stamina"),
    ("dan_tech", "Dan Tech"),
    ("dan_jack", "Dan Jack"),
];

pub fn category_kind(i: usize) -> Kind {
    match i {
        0 => Kind::Ssr(0),
        1 => Kind::Msd,
        2..=8 => Kind::Ssr(i - 1),
        9 => Kind::Dan(2),
        10 => Kind::Dan(3),
        11 => Kind::Dan(1),
        _ => Kind::Dan(0),
    }
}

pub struct TopRow {
    pub play: usize,
    pub value: f32,
    /// the chart's dan, for dan categories
    pub chart_dan: Option<f32>,
}

/// I.topPlays: best play per chart by the category's value.
pub fn top_plays(d: &Data, cat: usize, limit: usize, e: &Estimate) -> Vec<TopRow> {
    let best_by = |val: &dyn Fn(&Play) -> Option<f32>, min_wife: f32| {
        let mut best: HashMap<&str, TopRow> = HashMap::new();
        for (i, p) in d.plays.iter().enumerate() {
            if p.keys != 4 || p.failed || !p.valid || p.cc || p.wife_j4 < min_wife {
                continue;
            }
            let Some(v) = val(p) else { continue };
            if best.get(p.chartkey.as_str()).map(|b| v > b.value).unwrap_or(true) {
                best.insert(&p.chartkey, TopRow { play: i, value: v, chart_dan: None });
            }
        }
        let mut v: Vec<TopRow> = best.into_values().collect();
        v.sort_by(|a, b| b.value.total_cmp(&a.value));
        v.truncate(limit);
        v
    };
    match category_kind(cat) {
        Kind::Ssr(k) => best_by(&|p: &Play| p.ssr.map(|s| s[k]), 0.0),
        Kind::Msd => best_by(&|p: &Play| p.msd, bar_wife()),
        Kind::Dan(t) => e
            .list
            .iter()
            .filter(|c| c.family == "rice" && c.tiles.iter().any(|x| x == TILES[t]))
            .take(limit)
            .map(|c| TopRow { play: c.play, value: c.credit, chart_dan: Some(c.chart_dan) })
            .collect(),
    }
}

pub struct Tip {
    pub weight: f32,
    pub title: String,
    pub text: String,
}

/// I.tips: where to improve, most useful first.
pub fn tips(d: &Data, e: &Estimate) -> Vec<Tip> {
    let mut tips = Vec::new();
    let mut add = |weight: f32, title: String, text: String| tips.push(Tip { weight, title, text });
    let rice_name = |v: f32| dan_name(v, "rice");
    // 1. dan tiles
    if let Some(rice) = e.rice {
        if let Some(w) = e.weakest {
            let v = e.tiles[w].value.unwrap_or(0.0);
            let gap = rice - v;
            if gap > 0.25 {
                let tile = TILE_NAMES[w];
                add(
                    10.0 + gap * 10.0,
                    format!("{tile} holds your dan back"),
                    format!(
                        "{tile} is at {v:.2}, {gap:.2} under your {} ({rice:.2}). Clear {} charts around {} at 96%+ (osu!) to pull it up.",
                        rice_name(rice),
                        tile.to_lowercase(),
                        rice_name(v + 0.5)
                    ),
                );
            }
        }
        for (k, t) in e.tiles.iter().enumerate() {
            if t.value.is_none() {
                let name = TILE_NAMES[k];
                add(
                    8.0,
                    format!("No {name} verdict yet"),
                    format!(
                        "{} clears count toward {name}; a verdict needs 4 with {} as the chart's main skill. Play a few {} charts near {}.",
                        t.clears,
                        name.to_lowercase(),
                        name.to_lowercase(),
                        rice_name(rice)
                    ),
                );
            }
        }
    } else {
        add(
            20.0,
            "Get a dan".into(),
            format!(
                "{} of 4 clears counted so far. Clear 4K charts at 96% (osu! accuracy, about {:.1}% Wife3 J4) to get your first dan.",
                e.clears,
                bar_wife() * 100.0
            ),
        );
    }
    // 2. the lowest skillset against the best
    if !d.ratings.is_empty() {
        let r = d.rating;
        let best = r[1..].iter().cloned().fold(0.0, f32::max);
        let low = (1..8).min_by(|&a, &b| r[a].total_cmp(&r[b])).unwrap_or(1);
        if best > 0.0 {
            let v = r[low];
            let share = v / best;
            if share < 0.88 {
                add(
                    6.0 + (1.0 - share) * 20.0,
                    format!("{} is your lowest skillset", SKILL_NAMES[low]),
                    format!(
                        "{v:.2}, {}% of your best skillset ({best:.2}). Charts with {} around {:.0}-{:.0} MSD raise it fastest.",
                        (share * 100.0).round(),
                        SKILL_NAMES[low].to_lowercase(),
                        v + 0.5,
                        v + 1.5
                    ),
                );
            }
        }
    }
    // 3. accuracy on the hardest recent plays
    let now = chrono::Local::now().timestamp();
    let mut recent: Vec<&Play> = d.plays.iter().filter(|p| p.keys == 4 && !p.failed && p.valid && p.unix >= now - 30 * 86400 && p.msd.is_some()).collect();
    recent.sort_by(|a, b| b.msd.unwrap().total_cmp(&a.msd.unwrap()));
    recent.truncate(20);
    if recent.len() >= 8 {
        let mean = recent.iter().map(|p| p.wife_j4).sum::<f32>() / recent.len() as f32;
        let bar = bar_wife();
        if mean < bar - 0.01 {
            add(
                12.0 + (bar - mean) * 200.0,
                "Accuracy is what's missing".into(),
                format!(
                    "Your 20 hardest plays this month average {:.2}%, under the {:.1}% clear bar, so they barely count. Play half a dan lower and go for clean scores.",
                    mean * 100.0,
                    bar * 100.0
                ),
            );
        } else if mean > bar + 0.025 {
            add(
                9.0,
                "Ready to push".into(),
                format!("Your hardest plays this month average {:.2}%, well over the {:.1}% bar. A dan higher will move your estimate more.", mean * 100.0, bar * 100.0),
            );
        }
    }
    // 4. judgements over the last 100 plays
    let mut j = [0u64; 6];
    for p in d.plays.iter().rev().filter(|p| p.keys == 4 && !p.failed).take(100) {
        for k in 0..6 {
            j[k] += p.judgments[k] as u64;
        }
    }
    if j[0] > 0 {
        let total = j.iter().sum::<u64>() as f32;
        let miss = (j[5] + j[4]) as f32 / total;
        let great = (j[2] + j[3]) as f32 / total;
        if miss > 0.012 {
            add(
                7.0 + miss * 300.0,
                "Too many misses".into(),
                format!(
                    "{:.1}% of your notes in the last 100 plays were misses or bads. A miss costs about as much as ten greats: try 0.05x-0.1x slower until runs stay clean.",
                    miss * 100.0
                ),
            );
        } else if great > 0.06 {
            add(
                5.0 + great * 50.0,
                "Lots of greats".into(),
                format!(
                    "{:.1}% greats and goods in the last 100 plays. Timing, not reading, is the limit: play charts you can read easily and aim for marvelous.",
                    great * 100.0
                ),
            );
        }
    }
    // 5. timing
    if d.columns.len() >= 4 {
        let hits: u32 = d.columns.iter().map(|c| c.hits).sum();
        let mean = if hits > 0 { d.columns.iter().map(|c| c.mean * c.hits as f32).sum::<f32>() / hits as f32 } else { 0.0 };
        if mean.abs() > 3.0 {
            add(
                4.0 + mean.abs(),
                if mean > 0.0 { "You hit late" } else { "You hit early" }.into(),
                format!(
                    "On average {:.1} ms {} over your last 200 plays. Moving the global offset by {:+.0} ms puts you on the beat.",
                    mean.abs(),
                    if mean > 0.0 { "late" } else { "early" },
                    -mean
                ),
            );
        }
        let lo = d.columns.iter().min_by(|a, b| a.mean.total_cmp(&b.mean)).unwrap();
        let hi = d.columns.iter().max_by(|a, b| a.mean.total_cmp(&b.mean)).unwrap();
        if hi.mean - lo.mean > 5.0 {
            add(
                4.0 + (hi.mean - lo.mean) / 2.0,
                "One column is off".into(),
                format!(
                    "Column {} is {:.1} ms later than column {}. Usually a finger habit: slow, even-handed charts help.",
                    hi.col + 1,
                    hi.mean - lo.mean,
                    lo.col + 1
                ),
            );
        }
    }
    // 6. playing regularly
    let today = day_number(now);
    let days = (0..14).filter(|k| d.days.get(&(today - k)).copied().unwrap_or(0) > 0).count();
    if days < 4 && !d.plays.is_empty() {
        add(3.0, "Play more often".into(), format!("You played on {days} of the last 14 days. Short sessions most days improve faster than long ones now and then."));
    }
    tips.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    tips
}

// ---------------------------------------------------------------- export

const PLAY_COLUMNS: [&str; 37] = [
    "played_at", "title", "artist", "pack", "difficulty", "keys", "rate", "wife_j4", "wife", "judge", "grade", "failed", "valid", "msd", "ssr_overall", "ssr_stream",
    "ssr_jumpstream", "ssr_handstream", "ssr_stamina", "ssr_jackspeed", "ssr_chordjack", "ssr_technical", "marv", "perf", "great", "good", "bad", "miss", "mines",
    "holds_ok", "holds_dropped", "max_combo", "seconds", "mean_offset", "sd_offset", "chartkey", "scorekey",
];

fn play_fields(p: &Play) -> Vec<String> {
    let o = |v: Option<f32>| v.map(|v| format!("{v}")).unwrap_or_default();
    let s = |k: usize| o(p.ssr.map(|s| s[k]));
    let j = |k: usize| p.judgments[k].to_string();
    vec![
        p.played_at.clone(),
        p.title.clone(),
        p.artist.clone(),
        p.pack.clone(),
        p.difficulty.clone(),
        p.keys.to_string(),
        format!("{}", p.rate),
        format!("{}", p.wife_j4),
        format!("{}", p.wife_j4),
        format!("{}", p.judge),
        p.grade.clone(),
        (p.failed as u8).to_string(),
        (p.valid as u8).to_string(),
        o(p.msd),
        s(0),
        s(1),
        s(2),
        s(3),
        s(4),
        s(5),
        s(6),
        s(7),
        j(0),
        j(1),
        j(2),
        j(3),
        j(4),
        j(5),
        p.mines.to_string(),
        String::new(),
        String::new(),
        p.max_combo.to_string(),
        format!("{}", p.seconds),
        String::new(),
        String::new(),
        p.chartkey.clone(),
        p.scorekey.clone(),
    ]
}

/// Save/comp_exports in comp; the port keeps its own folder.
pub fn export_dir() -> PathBuf {
    crate::config::overrides::data_dir().join("comp_exports")
}

fn safe_name(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    if s.is_empty() {
        "profile".into()
    } else {
        s
    }
}

fn write_export(name: &str, kind: &str, ext: &str, body: &str) -> anyhow::Result<PathBuf> {
    let dir = export_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}_{kind}_{}.{ext}", safe_name(name), Local::now().format("%Y-%m-%d_%H%M%S")));
    std::fs::write(&path, body)?;
    Ok(path)
}

pub fn export_csv(d: &Data, profile: &str) -> anyhow::Result<PathBuf> {
    let field = |v: &str| if v.contains([',', '"', '\n']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v.to_string() };
    let mut out = PLAY_COLUMNS.join(",") + "\n";
    for p in &d.plays {
        out += &play_fields(p).iter().map(|v| field(v)).collect::<Vec<_>>().join(",");
        out.push('\n');
    }
    write_export(profile, "scores", "csv", &out)
}

pub fn export_json(d: &Data, profile: &str) -> anyhow::Result<PathBuf> {
    use serde_json::{json, Map, Value};
    let plays: Vec<Value> = d
        .plays
        .iter()
        .map(|p| {
            let mut m = Map::new();
            for (k, v) in PLAY_COLUMNS.iter().zip(play_fields(p)) {
                let val = v.parse::<f64>().ok().filter(|_| !matches!(*k, "title" | "artist" | "pack" | "difficulty" | "grade" | "chartkey" | "scorekey" | "played_at")).map(|n| json!(n)).unwrap_or_else(|| if v.is_empty() { Value::Null } else { json!(v) });
                m.insert(k.to_string(), val);
            }
            m.insert("unix".into(), json!(p.unix));
            Value::Object(m)
        })
        .collect();
    let ratings: Vec<Value> = d.ratings.iter().map(|(t, r)| json!({"unix": t, "overall": r[0], "stream": r[1], "jumpstream": r[2], "handstream": r[3], "stamina": r[4], "jackspeed": r[5], "chordjack": r[6], "technical": r[7]})).collect();
    let sessions: Vec<Value> = d.sessions.iter().map(|s| json!({"start": s.start, "finish": s.finish, "plays": s.plays, "seconds": s.seconds, "mean_wife": s.mean_wife, "rating_gain": s.gain})).collect();
    let v = json!({"exported": Local::now().format("%Y-%m-%d_%H%M%S").to_string(), "profile": profile, "plays": plays, "ratings": ratings, "sessions": sessions, "seconds_in_game": total_runtime().floor() as u64});
    write_export(profile, "stats", "json", &serde_json::to_string_pretty(&v)?)
}

pub fn export_html(d: &Data, profile: &str, accent: &str, e: &Estimate) -> anyhow::Result<PathBuf> {
    let h = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let r = d.rating;
    let mut o = String::new();
    o += "<!DOCTYPE html><html><head><meta charset=utf-8><title>comp stats</title><style>";
    o += "body{background:#0b0b0c;color:#e6e6e8;font-family:system-ui,sans-serif;margin:32px auto;max-width:1100px;padding:0 16px}";
    o += "h1,h2{font-weight:600}h2{margin-top:36px;border-bottom:1px solid #2a2a2e;padding-bottom:6px}";
    o += ".tiles{display:flex;flex-wrap:wrap;gap:12px}.tile{background:#141416;padding:12px 16px;min-width:140px}";
    o += &format!(".tile b{{display:block;font-size:22px;color:{accent}}}.dim{{color:#9a9aa2}}");
    o += "table{border-collapse:collapse;width:100%}td,th{padding:4px 8px;text-align:left;border-bottom:1px solid #1c1c1f}th{color:#9a9aa2;font-weight:500}";
    o += "</style></head><body>";
    o += &format!("<h1>comp stats: {}</h1>", h(profile));
    o += &format!("<p class=dim>Exported {}. Wife3 percentages are normalised to J4.</p>", Local::now().format("%Y-%m-%d_%H%M%S"));
    o += "<div class=tiles>";
    o += &format!("<div class=tile><b>{:.2}</b>Overall rating</div>", r[0]);
    o += &format!("<div class=tile><b>{}</b>Plays</div>", d.summary.plays);
    o += &format!("<div class=tile><b>{}</b>Time in songs</div>", format_duration(d.summary.seconds));
    o += &format!("<div class=tile><b>{}</b>Time in game</div>", format_duration(total_runtime()));
    o += &format!("<div class=tile><b>{}</b>Mean Wife3</div>", format_percent(d.summary.mean_wife));
    o += &format!("<div class=tile><b>{}</b>Charts</div></div>", d.summary.charts);
    o += "<h2>Rating over time</h2>";
    let pts = d.rating_series(0, 0);
    if pts.len() < 2 {
        o += "<p class=dim>Not enough data yet.</p>";
    } else {
        let (w, ht) = (1000.0, 220.0);
        let lo = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        let mut hi = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        if hi - lo < 0.5 {
            hi = lo + 0.5;
        }
        let coords: Vec<String> = pts
            .iter()
            .enumerate()
            .map(|(i, p)| format!("{:.1},{:.1}", i as f32 / (pts.len() - 1) as f32 * (w - 20.0) + 10.0, ht - 10.0 - (p.1 - lo) / (hi - lo) * (ht - 20.0)))
            .collect();
        o += &format!(
            "<svg viewBox=\"0 0 {w} {ht}\" width=\"100%\"><polyline fill=\"none\" stroke=\"{accent}\" stroke-width=\"2\" points=\"{}\"/><text x=\"10\" y=\"14\" fill=\"#9a9aa2\" font-size=\"11\">{hi:.2}</text><text x=\"10\" y=\"{}\" fill=\"#9a9aa2\" font-size=\"11\">{lo:.2}</text></svg>",
            coords.join(" "),
            ht - 2.0
        );
    }
    o += "<table><tr><th>Skillset</th><th>Rating</th></tr>";
    for k in 0..8 {
        o += &format!("<tr><td>{}</td><td>{:.2}</td></tr>", SKILL_NAMES[k], r[k]);
    }
    o += "</table><h2>Dan estimate (4K)</h2>";
    match e.dan {
        None => o += "<p class=dim>Not enough clears yet.</p>",
        Some(dan) => {
            o += &format!("<div class=tiles><div class=tile><b>{}</b>Estimate ({dan:.2})</div>", dan_name(dan, e.family.as_deref().unwrap_or("rice")));
            for k in 0..4 {
                let t = &e.tiles[k];
                o += &format!("<div class=tile><b>{}</b>{} ({} clears)</div>", t.value.map(|v| format!("{v:.2}")).unwrap_or("-".into()), TILE_NAMES[k], t.clears);
            }
            o += "</div><p class=dim>Estimate only. Chart dans by mania-tracker's dan-calc; Wife3 converted to osu! accuracy.</p>";
        }
    }
    o += "<h2>Sessions</h2><table><tr><th>Start</th><th>Plays</th><th>Time</th><th>Mean Wife3</th><th>Rating gained</th><th>Best</th></tr>";
    for s in d.sessions.iter().take(50) {
        let best = s.best.map(|b| &d.plays[b]).map(|p| format!("{} ({:.2})", h(&p.title), p.ssr.map(|v| v[0]).unwrap_or(0.0))).unwrap_or("-".into());
        o += &format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{:+.2}</td><td>{best}</td></tr>",
            format_date(s.start),
            s.plays,
            format_duration(s.seconds as f64),
            format_percent(s.mean_wife),
            s.gain.unwrap_or(0.0)
        );
    }
    o += "</table><h2>Timing by column (last 200 4K plays)</h2><table><tr><th>Column</th><th>Mean</th><th>SD</th><th>Early</th><th>Late</th></tr>";
    for c in &d.columns {
        o += &format!("<tr><td>{}</td><td>{:+.1} ms</td><td>{:.1} ms</td><td>{}</td><td>{}</td></tr>", c.col + 1, c.mean, c.sd, c.early, c.late);
    }
    o += "</table><h2>Recent plays</h2><table><tr><th>Date</th><th>Chart</th><th>Rate</th><th>Wife3</th><th>SSR</th></tr>";
    for p in d.plays.iter().rev().take(100) {
        o += &format!(
            "<tr><td>{}</td><td>{}</td><td>{:.2}x</td><td>{}</td><td>{:.2}</td></tr>",
            h(&p.played_at),
            h(&p.title),
            p.rate,
            format_percent(Some(p.wife_j4)),
            p.ssr.map(|v| v[0]).unwrap_or(0.0)
        );
    }
    o += "</table><p class=dim>Made by comp. This file works offline.</p></body></html>";
    write_export(profile, "report", "html", &o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregate_matches_single_value() {
        // one value: the rating settles well under it (one 20 gives about 14.4)
        let r = aggregate_skill(&[20.0], 1.0);
        assert!(r > 13.0 && r < 20.0, "{r}");
        assert!(aggregate_skill(&[], 1.05) < 0.1);
        let more = aggregate_skill(&[20.0, 20.0, 20.0, 20.0], 1.0);
        assert!(more > r);
    }

    #[test]
    fn credit_and_osu() {
        assert!((wife_to_osu(0.941) - 0.96).abs() < 1e-5);
        assert_eq!(wife_to_osu(1.0), 1.0);
        // at the bar: the chart's dan
        assert!((credit(7.0, "rice", Some("speed"), 0.941).unwrap() - 7.0).abs() < 1e-4);
        assert!(credit(7.0, "rice", Some("speed"), 0.80).is_none());
    }

    #[test]
    fn counts() {
        assert_eq!(fmt_count(1500.0), "1.5k");
        assert_eq!(fmt_count(2000.0), "2k");
        assert_eq!(fmt_count(12.0), "12");
        assert_eq!(format_duration(3700.0), "1h 01m");
    }
}
