//! Pack downloads, like comp's DownloadManager: search EtternaOnline's pack
//! index (search.etternaonline.com, Typesense), download the zip and unzip
//! it into the songs folder comp uses. Everything runs on worker threads;
//! the menus only read progress counters, so nothing waits on the network
//! or the disk inside a frame.
//!
//! Speed: a pack is fetched over several ranged connections at once when
//! the server allows it (downloads.etternaonline.com does). Limits follow
//! comp's preferences: maximumBytesDownloadedPerSecond (0 = no limit) and
//! maximumBytesDownloadedPerSecondDuringGameplay while a chart is playing.
//!
//! An existing pack folder is never overwritten.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Public key the game client ships for the read-only pack index.
const TYPESENSE_API_KEY: &str = "uNVBQbmgvnet2LTpT6sE3XYe7JeD8xej";
/// Connections per pack, and the size below which one is enough.
const SEGMENTS: u64 = 4;
const SEGMENT_MIN_BYTES: u64 = 8 << 20;
const BUF: usize = 256 << 10;
/// Songs one song search looks at, and so the most packs (the index's page limit).
const SONG_SEARCH_MAX: usize = 250;

/// Set while a chart is being played (switches to the gameplay speed limit).
pub static IN_GAMEPLAY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Default)]
pub struct PackInfo {
    pub id: String,
    pub name: String,
    pub url: String,
    pub mirror: String,
    pub bytes: u64,
    pub size_text: String,
    pub songs: u32,
    pub overall: f32,
    pub plays: u64,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DownloadPrefs {
    /// Where packs are unzipped.
    pub dest: PathBuf,
    /// Zips are kept here while downloading.
    pub temp: PathBuf,
    pub search_url: String,
    pub max_bps: u64,
    pub max_bps_gameplay: u64,
}

impl DownloadPrefs {
    pub fn from_cfg(cfg: &crate::config::GameConfig) -> Self {
        let raw = &cfg.prefs.raw;
        let num = |k: &str, d: u64| raw.get(k).and_then(|v| v.trim().parse().ok()).unwrap_or(d);
        // comp: the first AdditionalSongFolders entry when
        // downloadPacksToAdditionalSongs is on, else the install's Songs
        let to_additional = num("downloadPacksToAdditionalSongs", 1) != 0;
        let dest = match cfg.prefs.additional_song_folders.first() {
            Some(d) if to_additional => if d.is_absolute() { d.clone() } else { cfg.game_dir.join(d) },
            _ => cfg.game_dir.join("Songs"),
        };
        let temp = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("etterna-rs")
            .join("Downloads");
        let mut search_url = raw.get("BaseOnlineAPISearchUrl").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "https://search.etternaonline.com".into());
        if !search_url.starts_with("http") {
            search_url = format!("https://{search_url}");
        }
        DownloadPrefs {
            dest,
            temp,
            search_url: search_url.trim_end_matches('/').to_string(),
            max_bps: num("maximumBytesDownloadedPerSecond", 0),
            max_bps_gameplay: num("maximumBytesDownloadedPerSecondDuringGameplay", 1_000_000),
        }
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .user_agent(&format!("Etterna/{} (etterna-rs)", crate::online::CLIENT_VERSION))
        .build()
}

fn json_f32(v: &Value, k: &str) -> f32 {
    match v.get(k) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) as f32,
        Some(Value::String(s)) => s.parse().unwrap_or(0.0),
        _ => 0.0,
    }
}
fn json_u64(v: &Value, k: &str) -> u64 {
    match v.get(k) {
        Some(Value::Number(n)) => n.as_u64().or_else(|| n.as_f64().map(|f| f as u64)).unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}
fn json_str(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// jsonToDownloadablePack
fn pack_from_json(d: &Value) -> PackInfo {
    let mut p = PackInfo {
        id: json_str(d, "id"),
        name: json_str(d, "name"),
        url: json_str(d, "download"),
        mirror: json_str(d, "mirror"),
        bytes: json_u64(d, "bytes"),
        size_text: json_str(d, "size"),
        songs: json_u64(d, "song_count") as u32,
        overall: json_f32(d, "overall"),
        plays: json_u64(d, "play_count"),
        tags: d.get("tags").and_then(|t| t.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
    };
    if p.url.is_empty() {
        p.url = p.mirror.clone();
    }
    if p.mirror.is_empty() {
        p.mirror = p.url.clone();
    }
    p
}

/// Packs with these tags: any of them, or all.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TagFilter {
    pub tags: Vec<String>,
    pub any: bool,
}

impl TagFilter {
    /// Ticked a key mode ("7k").
    pub fn has_keys(&self) -> bool {
        self.tags.iter().any(|t| t.to_lowercase().strip_suffix('k').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
    }

    /// The index's filter_by, as DownloadManager builds it.
    fn expression(&self) -> Option<String> {
        if self.tags.is_empty() {
            return None;
        }
        let tags: Vec<String> = self.tags.iter().map(|t| format!("`{}`", t.replace('`', ""))).collect();
        Some(if self.any { format!("tags:=[{}]", tags.join(",")) } else { tags.iter().map(|t| format!("tags:={t}")).collect::<Vec<_>>().join(" && ") })
    }
}

/// Every pack tag by kind (DownloadManager::GetPackTags): "pack_bundle"
/// holds the core bundles.
pub fn pack_tags(base_url: &str) -> Result<Vec<(String, Vec<String>)>> {
    let v: Value = agent().get(&format!("{base_url}/api/client/tags")).set("Accept", "application/json").call().map_err(|e| anyhow!("pack tags: {e}"))?.into_json()?;
    let data = v.get("data").and_then(|d| d.as_object()).ok_or_else(|| anyhow!("pack tags: no data field"))?;
    Ok(data.iter().filter_map(|(k, v)| Some((k.clone(), v.as_array()?.iter().filter_map(|t| t.as_str().map(String::from)).collect()))).collect())
}

/// Search packs by name; an empty query lists the most played.
/// Returns (total found, this page).
pub fn search(prefs: &DownloadPrefs, query: &str, page: u32, per_page: u32) -> Result<(u64, Vec<PackInfo>)> {
    search_tagged(prefs, query, &TagFilter::default(), page, per_page)
}

pub fn search_tagged(prefs: &DownloadPrefs, query: &str, filter: &TagFilter, page: u32, per_page: u32) -> Result<(u64, Vec<PackInfo>)> {
    let q = query.trim();
    let mut s = json!({"collection": "packs", "q": if q.is_empty() { "*" } else { q }, "query_by": "name"});
    if q.is_empty() {
        s["sort_by"] = json!("play_count:desc");
    } else {
        s["num_typos"] = json!("1");
    }
    if let Some(f) = filter.expression() {
        s["filter_by"] = json!(f);
    }
    let r = first_result(prefs, s, page, per_page)?;
    Ok((json_u64(&r, "found"), documents(&r).map(pack_from_json).collect()))
}

/// Search packs by the name of a song in them, as comp's song search: the
/// index's "songs" collection says which packs each song is in, then those
/// packs are fetched in one more request. Every result comes at once, the
/// best matching song's pack first, each with its matching songs. Only songs
/// with a chart of `keys` keys count; 0: any.
pub fn search_songs(prefs: &DownloadPrefs, query: &str, filter: &TagFilter, keys: usize) -> Result<Vec<(PackInfo, Vec<String>)>> {
    let s = json!({
        "collection": "songs",
        "q": query.trim(),
        "query_by": "name,name_translit",
        "exclude_fields": "background,backgroundSrcSet,backgroundTinyThumb,banner,bannerSrcSet,bannerTinyThumb",
    });
    let mut songs = song_packs(&first_result(prefs, s, 0, SONG_SEARCH_MAX as u32)?, keys);
    songs.truncate(SONG_SEARCH_MAX);
    if songs.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<String> = songs.iter().map(|(id, _)| format!("`{id}`")).collect();
    let mut by = format!("id:=[{}]", ids.join(","));
    if let Some(f) = filter.expression() {
        by = format!("{by} && {f}");
    }
    let s = json!({"collection": "packs", "q": "*", "query_by": "name", "filter_by": by, "exclude_fields": "bannerSrcSet"});
    let r = first_result(prefs, s, 0, songs.len() as u32)?;
    Ok(in_song_order(&r, songs))
}

/// One search of the index; its result object.
fn first_result(prefs: &DownloadPrefs, search: Value, page: u32, per_page: u32) -> Result<Value> {
    let resp: Value = agent()
        .post(&format!("{}/multi_search", prefs.search_url))
        .query("page", &(page + 1).to_string())
        .query("per_page", &per_page.to_string())
        .set("X-TYPESENSE-API-KEY", TYPESENSE_API_KEY)
        .set("Accept", "application/json")
        .send_json(json!({"searches": [search]}))
        .map_err(|e| anyhow!("pack search failed: {e}"))?
        .into_json()?;
    result_of(&resp)
}

fn result_of(resp: &Value) -> Result<Value> {
    let r = resp.get("results").and_then(|r| r.get(0)).ok_or_else(|| anyhow!("pack search: no results field"))?;
    if let Some(err) = r.get("error").and_then(|e| e.as_str()) {
        bail!("pack search: {err}");
    }
    Ok(r.clone())
}

fn documents(result: &Value) -> impl Iterator<Item = &Value> {
    result.get("hits").and_then(|h| h.as_array()).into_iter().flatten().filter_map(|h| h.get("document"))
}

/// The packs (by id) holding the songs found, in the songs' order, each with
/// its "Title - Artist" lines.
fn song_packs(result: &Value, keys: usize) -> Vec<(String, Vec<String>)> {
    let mut packs: Vec<(String, Vec<String>)> = Vec::new();
    for song in documents(result) {
        // a song the index has no charts for stays in
        let charts = song.get("difficulties").and_then(|d| d.as_array()).filter(|d| !d.is_empty());
        if keys > 0 && charts.is_some_and(|d| d.iter().all(|c| json_u64(c, "keys") != keys as u64)) {
            continue;
        }
        let (mut line, artist) = (json_str(song, "name"), json_str(song, "artist"));
        if !artist.is_empty() {
            line = format!("{line} - {artist}");
        }
        for pack in song.get("packs").and_then(|p| p.as_array()).into_iter().flatten() {
            let id = json_str(pack, "id");
            if id.is_empty() || id == "0" {
                continue;
            }
            let i = packs.iter().position(|(p, _)| *p == id).unwrap_or_else(|| {
                packs.push((id, Vec::new()));
                packs.len() - 1
            });
            if !packs[i].1.contains(&line) {
                packs[i].1.push(line.clone());
            }
        }
    }
    packs
}

/// The pack documents in the order the songs matched; packs the index didn't
/// return (or with nothing to download) are left out.
fn in_song_order(result: &Value, songs: Vec<(String, Vec<String>)>) -> Vec<(PackInfo, Vec<String>)> {
    let found: Vec<PackInfo> = documents(result).map(pack_from_json).filter(|p| !p.url.is_empty()).collect();
    songs.into_iter().filter_map(|(id, lines)| Some((found.iter().find(|p| p.id == id)?.clone(), lines))).collect()
}

/// encodeDownloadUrl: re-encode the file name part of the URL.
pub fn encode_url(url: &str) -> String {
    let (base, file) = match url.rfind('/') {
        Some(i) => (&url[..=i], &url[i + 1..]),
        None => ("", url),
    };
    // unescape %XX first so already-encoded names don't get double encoded
    let bytes = file.as_bytes();
    let mut raw = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&file[i + 1..i + 3], 16) {
                raw.push(b);
                i += 3;
                continue;
            }
        }
        raw.push(bytes[i]);
        i += 1;
    }
    let mut out = String::from(base);
    for b in raw {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

// ---------------------------------------------------------------- jobs

#[derive(Debug, Clone, PartialEq)]
pub enum JobState {
    Queued,
    Downloading,
    Extracting,
    Done { dir: PathBuf, files: usize },
    Failed(String),
    Cancelled,
}

pub struct Job {
    pub pack: PackInfo,
    pub total: AtomicU64,
    pub got: AtomicU64,
    pub state: Mutex<JobState>,
    pub cancel: AtomicBool,
    started: Mutex<Option<Instant>>,
}

impl Job {
    pub fn state(&self) -> JobState {
        self.state.lock().unwrap().clone()
    }
    fn set(&self, s: JobState) {
        *self.state.lock().unwrap() = s;
    }
    /// Average bytes per second since the download started.
    pub fn speed(&self) -> f64 {
        match *self.started.lock().unwrap() {
            Some(t) => self.got.load(Ordering::Relaxed) as f64 / t.elapsed().as_secs_f64().max(0.001),
            None => 0.0,
        }
    }
    pub fn progress(&self) -> f32 {
        let t = self.total.load(Ordering::Relaxed).max(self.pack.bytes);
        if t == 0 {
            0.0
        } else {
            (self.got.load(Ordering::Relaxed) as f64 / t as f64).min(1.0) as f32
        }
    }
}

struct Shared {
    prefs: DownloadPrefs,
    queue: Mutex<VecDeque<Arc<Job>>>,
    wake: Condvar,
    jobs: Mutex<Vec<Arc<Job>>>,
    /// Pack folders installed since the last `take_installed`.
    installed: Mutex<Vec<PathBuf>>,
}

#[derive(Clone)]
pub struct Downloader {
    shared: Arc<Shared>,
}

impl Downloader {
    pub fn new(prefs: DownloadPrefs) -> Self {
        let shared = Arc::new(Shared {
            prefs,
            queue: Mutex::new(VecDeque::new()),
            wake: Condvar::new(),
            jobs: Mutex::new(Vec::new()),
            installed: Mutex::new(Vec::new()),
        });
        let s = shared.clone();
        std::thread::Builder::new().name("pack-downloads".into()).spawn(move || worker(s)).expect("spawn download thread");
        Downloader { shared }
    }

    pub fn prefs(&self) -> &DownloadPrefs {
        &self.shared.prefs
    }

    /// Queue a pack. Refused when it's already installed or queued.
    pub fn enqueue(&self, pack: PackInfo) -> Result<Arc<Job>> {
        if installed_dir(&self.shared.prefs.dest, &pack.name).is_some() {
            bail!("already have {}", pack.name);
        }
        let mut jobs = self.shared.jobs.lock().unwrap();
        if jobs.iter().any(|j| j.pack.name == pack.name && matches!(j.state(), JobState::Queued | JobState::Downloading | JobState::Extracting)) {
            bail!("{} is already downloading", pack.name);
        }
        let job = Arc::new(Job {
            pack,
            total: AtomicU64::new(0),
            got: AtomicU64::new(0),
            state: Mutex::new(JobState::Queued),
            cancel: AtomicBool::new(false),
            started: Mutex::new(None),
        });
        jobs.push(job.clone());
        self.shared.queue.lock().unwrap().push_back(job.clone());
        self.shared.wake.notify_one();
        Ok(job)
    }

    pub fn jobs(&self) -> Vec<Arc<Job>> {
        self.shared.jobs.lock().unwrap().clone()
    }

    pub fn active(&self) -> usize {
        self.jobs().iter().filter(|j| matches!(j.state(), JobState::Queued | JobState::Downloading | JobState::Extracting)).count()
    }

    /// Pack folders that finished installing since the last call.
    pub fn take_installed(&self) -> Vec<PathBuf> {
        std::mem::take(&mut *self.shared.installed.lock().unwrap())
    }

    /// Run one pack in this thread (CLI).
    pub fn run_now(prefs: &DownloadPrefs, job: &Job) -> Result<(PathBuf, usize)> {
        process(prefs, job)
    }

    pub fn new_job(pack: PackInfo) -> Job {
        Job {
            pack,
            total: AtomicU64::new(0),
            got: AtomicU64::new(0),
            state: Mutex::new(JobState::Queued),
            cancel: AtomicBool::new(false),
            started: Mutex::new(None),
        }
    }
}

/// The folder a pack with this name already has under `dest`, if any.
pub fn installed_dir(dest: &Path, name: &str) -> Option<PathBuf> {
    let want = name.trim().to_lowercase();
    fs::read_dir(dest).ok()?.filter_map(|e| e.ok()).find(|e| e.file_name().to_string_lossy().to_lowercase() == want).map(|e| e.path())
}

fn worker(s: Arc<Shared>) {
    loop {
        let job = {
            let mut q = s.queue.lock().unwrap();
            loop {
                if let Some(j) = q.pop_front() {
                    break j;
                }
                q = s.wake.wait(q).unwrap();
            }
        };
        if job.cancel.load(Ordering::Relaxed) {
            job.set(JobState::Cancelled);
            continue;
        }
        match process(&s.prefs, &job) {
            Ok((dir, files)) => {
                s.installed.lock().unwrap().push(dir.clone());
                job.set(JobState::Done { dir, files });
            }
            Err(e) if job.cancel.load(Ordering::Relaxed) => {
                let _ = e;
                job.set(JobState::Cancelled);
            }
            Err(e) => job.set(JobState::Failed(format!("{e:#}"))),
        }
    }
}

fn process(prefs: &DownloadPrefs, job: &Job) -> Result<(PathBuf, usize)> {
    fs::create_dir_all(&prefs.temp).with_context(|| format!("creating {}", prefs.temp.display()))?;
    let clean: String = job.pack.name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '.' { c } else { '_' }).collect();
    let zip_path = prefs.temp.join(format!("{}.zip", if clean.trim().is_empty() { job.pack.id.clone() } else { clean }));
    job.set(JobState::Downloading);
    *job.started.lock().unwrap() = Some(Instant::now());
    let mut last_err = None;
    for url in [&job.pack.url, &job.pack.mirror] {
        if url.is_empty() {
            continue;
        }
        match download(prefs, job, &encode_url(url), &zip_path) {
            Ok(()) => {
                last_err = None;
                break;
            }
            Err(e) => {
                if job.cancel.load(Ordering::Relaxed) {
                    let _ = fs::remove_file(&zip_path);
                    bail!("cancelled");
                }
                last_err = Some(e);
                job.got.store(0, Ordering::Relaxed);
            }
        }
        if job.pack.mirror == job.pack.url {
            break;
        }
    }
    if let Some(e) = last_err {
        let _ = fs::remove_file(&zip_path);
        return Err(e);
    }
    job.set(JobState::Extracting);
    let r = extract(&zip_path, &prefs.dest, &job.pack.name);
    let _ = fs::remove_file(&zip_path);
    r
}

/// Download `url` into `out`, over several ranged connections when the
/// server supports them.
fn download(prefs: &DownloadPrefs, job: &Job, url: &str, out: &Path) -> Result<()> {
    let ag = agent();
    // a 1-byte range tells us the size and whether ranges work
    let probe = ag.get(url).set("Range", "bytes=0-0").call().map_err(|e| anyhow!("{url}: {e}"))?;
    let ranged = probe.status() == 206;
    let total = if ranged {
        probe.header("Content-Range").and_then(|c| c.rsplit('/').next()).and_then(|n| n.trim().parse().ok()).unwrap_or(0u64)
    } else {
        probe.header("Content-Length").and_then(|n| n.parse().ok()).unwrap_or(0)
    };
    drop(probe);
    job.total.store(total, Ordering::Relaxed);

    let segments = if ranged && total >= SEGMENT_MIN_BYTES { SEGMENTS } else { 1 };
    {
        let f = File::create(out).with_context(|| format!("creating {}", out.display()))?;
        if total > 0 {
            f.set_len(total)?;
        }
    }
    if segments == 1 {
        return fetch_range(&ag, prefs, job, url, out, 0, if ranged && total > 0 { Some(total - 1) } else { None }, segments);
    }
    let size = total.div_ceil(segments);
    let errs: Vec<Result<()>> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..segments)
            .map(|i| {
                let (a, b) = (i * size, ((i + 1) * size).min(total) - 1);
                let ag = ag.clone();
                sc.spawn(move || fetch_range(&ag, prefs, job, url, out, a, Some(b), segments))
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(anyhow!("download thread panicked")))).collect()
    });
    for e in errs {
        e?;
    }
    Ok(())
}

/// Fetch bytes a..=b (or everything) into `out` at offset a, resuming up to
/// three times after a dropped connection.
#[allow(clippy::too_many_arguments)]
fn fetch_range(ag: &ureq::Agent, prefs: &DownloadPrefs, job: &Job, url: &str, out: &Path, a: u64, b: Option<u64>, segments: u64) -> Result<()> {
    let mut pos = a;
    let mut tries = 0;
    let mut buf = vec![0u8; BUF];
    loop {
        let mut req = ag.get(url);
        if b.is_some() || pos > 0 {
            req = req.set("Range", &match b {
                Some(b) => format!("bytes={pos}-{b}"),
                None => format!("bytes={pos}-"),
            });
        }
        let attempt = (|| -> Result<bool> {
            let resp = req.call().map_err(|e| anyhow!("{e}"))?;
            if pos > a && resp.status() != 206 {
                bail!("server ignored the resume range");
            }
            let mut f = OpenOptions::new().write(true).open(out)?;
            f.seek(SeekFrom::Start(pos))?;
            let mut w = BufWriter::with_capacity(BUF, f);
            let mut rd = resp.into_reader();
            let mut window = (Instant::now(), 0u64);
            loop {
                if job.cancel.load(Ordering::Relaxed) {
                    bail!("cancelled");
                }
                let n = rd.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                w.write_all(&buf[..n])?;
                pos += n as u64;
                job.got.fetch_add(n as u64, Ordering::Relaxed);
                // speed limit, split across the connections
                let cap = if IN_GAMEPLAY.load(Ordering::Relaxed) { prefs.max_bps_gameplay } else { prefs.max_bps };
                if cap > 0 {
                    window.1 += n as u64;
                    let per = (cap / segments).max(1);
                    let should = Duration::from_secs_f64(window.1 as f64 / per as f64);
                    let el = window.0.elapsed();
                    if should > el {
                        std::thread::sleep(should - el);
                    }
                    if el > Duration::from_secs(2) {
                        window = (Instant::now(), 0);
                    }
                }
            }
            w.flush()?;
            Ok(b.map(|b| pos > b).unwrap_or(true))
        })();
        match attempt {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(e) if job.cancel.load(Ordering::Relaxed) => return Err(e),
            Err(e) if tries >= 3 => return Err(e.context(format!("downloading {url}"))),
            Err(_) => {}
        }
        tries += 1;
        std::thread::sleep(Duration::from_millis(500 * tries));
    }
}

/// Unzip like comp's ExtractSmzip: the zip's one top folder (or the one
/// named like the pack) goes into `dest`. Refuses to overwrite.
pub fn extract(zip_path: &Path, dest: &Path, pack_name: &str) -> Result<(PathBuf, usize)> {
    let f = File::open(zip_path).with_context(|| format!("opening {}", zip_path.display()))?;
    let mut z = zip::ZipArchive::new(std::io::BufReader::with_capacity(BUF, f)).context("the download is not a valid zip")?;
    let mut folders: Vec<String> = Vec::new();
    for i in 0..z.len() {
        let name = z.name_for_index(i).unwrap_or("").replace('\\', "/");
        if let Some((top, _)) = name.split_once('/') {
            if !top.is_empty() && !folders.contains(&top.to_string()) {
                folders.push(top.to_string());
            }
        }
    }
    folders.sort();
    let zip_stem = zip_path.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    let top = match folders.len() {
        0 => bail!("no song folders in the zip"),
        1 => folders[0].clone(),
        _ => folders
            .iter()
            .find(|f| f.to_lowercase() == zip_stem || f.to_lowercase() == pack_name.to_lowercase())
            .unwrap_or(&folders[0])
            .clone(),
    };
    let target = dest.join(&top);
    if target.exists() {
        bail!("{} already exists; not overwriting it", target.display());
    }
    fs::create_dir_all(dest)?;
    let prefix = format!("{top}/");
    let mut files = 0;
    let mut buf = vec![0u8; BUF];
    for i in 0..z.len() {
        let mut entry = z.by_index(i)?;
        let name = entry.name().replace('\\', "/");
        if !name.starts_with(&prefix) {
            continue;
        }
        // enclosed_name drops absolute paths and ".." tricks
        let Some(rel) = entry.enclosed_name() else { continue };
        let path = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(p) = path.parent() {
            fs::create_dir_all(p)?;
        }
        let mut w = BufWriter::with_capacity(BUF, File::create(&path).with_context(|| format!("writing {}", path.display()))?);
        loop {
            let n = entry.read(&mut buf)?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n])?;
        }
        w.flush()?;
        files += 1;
    }
    Ok((target, files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_like_the_client() {
        assert_eq!(
            encode_url("https://downloads.etternaonline.com/ranked/Keyboard Collaboration II.zip"),
            "https://downloads.etternaonline.com/ranked/Keyboard%20Collaboration%20II.zip"
        );
        assert_eq!(encode_url("https://x/a/B%20c (1).zip"), "https://x/a/B%20c%20%281%29.zip");
    }

    #[test]
    fn a_song_search_lists_packs_in_song_order() {
        let songs = json!({"found": 3, "hits": [
            {"document": {"name": "Freedom", "artist": "Be For U", "difficulties": [{"keys": 8}, {"keys": 4}], "packs": [{"id": 4748, "name": "B"}]}},
            {"document": {"name": "freedom", "artist": "", "packs": [{"id": 3364, "name": "A"}, {"id": 4748, "name": "B"}, {"id": 9, "name": "gone"}]}},
            {"document": {"name": "Freedom", "artist": "Be For U", "packs": [{"id": 4748, "name": "B"}]}},
            {"document": {"name": "no packs"}},
            {"document": {"name": "8K", "difficulties": [{"keys": 8}], "packs": [{"id": 5}]}},
        ]});
        let songs = song_packs(&songs, 4);
        assert_eq!(songs.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["4748", "3364", "9"]);
        assert_eq!(songs[0].1, ["Freedom - Be For U", "freedom"]);
        let packs = json!({"hits": [
            {"document": {"id": "3364", "name": "A", "download": "https://x/A.zip"}},
            {"document": {"id": "4748", "name": "B", "mirror": "https://x/B.zip"}},
        ]});
        let got = in_song_order(&packs, songs);
        assert_eq!(got.iter().map(|g| g.0.name.as_str()).collect::<Vec<_>>(), ["B", "A"]);
        assert_eq!(got[1].1, ["freedom"]);
        assert_eq!(got[0].0.url, "https://x/B.zip");
    }

    #[test]
    fn search_errors_and_empty_results() {
        assert!(result_of(&json!({})).is_err());
        assert!(result_of(&json!({"results": [{"error": "bad filter"}]})).is_err());
        let r = result_of(&json!({"results": [{"found": 0, "hits": []}]})).unwrap();
        assert!(song_packs(&r, 0).is_empty());
    }

    #[test]
    fn extracts_one_top_folder_and_refuses_overwrite() {
        let dir = std::env::temp_dir().join(format!("etterna-rs-zip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let zp = dir.join("Pack.zip");
        {
            let mut zw = zip::ZipWriter::new(File::create(&zp).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            zw.start_file("Pack/Song/a.sm", o).unwrap();
            zw.write_all(b"#TITLE:x;").unwrap();
            zw.start_file("readme.txt", o).unwrap();
            zw.write_all(b"hi").unwrap();
            zw.finish().unwrap();
        }
        let dest = dir.join("Songs");
        let (t, n) = extract(&zp, &dest, "Pack").unwrap();
        assert_eq!((t.file_name().unwrap().to_str().unwrap(), n), ("Pack", 1));
        assert!(dest.join("Pack/Song/a.sm").is_file());
        assert!(!dest.join("readme.txt").exists());
        assert!(extract(&zp, &dest, "Pack").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
