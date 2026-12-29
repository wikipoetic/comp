//! comp's dan calculator (CompNative.cpp and extern/comp-native): a chart
//! becomes minimal .osu text (OD 8, its notes, one timing point) and goes to
//! mania-tracker's dan-calc (MIT) at a rate. dan-calc takes a good part of a
//! second per chart and rate, so it runs on worker threads:
//!
//! - the live queue: two workers, urgent requests first (the chart being
//!   played), then newest first (what is on screen), at most 200 waiting;
//!   background requests wait out gameplay;
//! - the index queue: a quarter of the cores, a song's charts at the index
//!   anchors, oldest first, idle during gameplay.

use crate::chart::{NoteKind, Song};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

/// the spec's OD
pub const DAN_OD: f64 = 8.0;

/// One estimate (CompDanResult).
#[derive(Debug, Clone, Default)]
pub struct DanOut {
    /// the chart has a dan
    pub ok: bool,
    /// false for keymodes dan-calc doesn't rate
    pub supported: bool,
    pub ln: bool,
    pub raw_dan: f64,
    pub confidence: f64,
    /// e.g. "7th"
    pub name: String,
    /// primary first, comma-separated
    pub tiles: String,
    /// why there is no dan
    pub error: String,
}

const NOT_LOADED: &str = "chart not loaded";
const PANICKED: &str = "dan-calc panicked";

impl DanOut {
    /// no verdict on the chart itself: worth asking again another time
    pub fn failed(&self) -> bool {
        self.error == NOT_LOADED || self.error == PANICKED
    }
}

/// C++ ostream's default formatting (%g, 6 significant digits).
fn g6(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0".into();
    }
    let exp = v.abs().log10().floor() as i32;
    if !(-4..6).contains(&exp) {
        return format!("{v:.5e}");
    }
    let s = format!("{:.*}", (5 - exp).max(0) as usize, v);
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// ChartToOsu: the chart as Etterna plays it, note times from its timing.
pub fn chart_to_osu(song: &Song, ci: usize, key: &str) -> String {
    let chart = &song.charts[ci];
    let td = chart.timing(song);
    let keys = chart.columns();
    // etar leaves the offset in; comp takes it off once more
    let offset = td.offset as f64;
    let seconds_at = |row: i32| td.time_at_row(row.max(0)) as f64 - offset;
    let mut objects: Vec<(usize, i64, i64)> = Vec::new();
    for n in chart.notes() {
        let (start, end) = match n.kind {
            NoteKind::Tap | NoteKind::Lift => ((seconds_at(n.row) * 1000.0).round() as i64, -1),
            NoteKind::Hold { end_row, .. } => {
                let s = (seconds_at(n.row) * 1000.0).round() as i64;
                (s, if end_row > n.row { (seconds_at(end_row) * 1000.0).round() as i64 } else { -1 })
            }
            _ => continue,
        };
        objects.push((n.col as usize, start, end));
    }
    objects.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    let shift = objects.first().filter(|o| o.1 < 0).map(|o| -o.1).unwrap_or(0);
    let bpm = (td.bpm_at_row(0) as f64).max(1.0);
    let mut osu = format!(
        "osu file format v14\n\n[General]\nMode: 3\n\n[Metadata]\nTitle:comp\nArtist:comp\nVersion:{key}\n\n[Difficulty]\nHPDrainRate:8\nCircleSize:{keys}\nOverallDifficulty:{}\nApproachRate:5\nSliderMultiplier:1\nSliderTickRate:1\n\n[TimingPoints]\n0,{},4,1,0,100,1,0\n\n[HitObjects]\n",
        g6(DAN_OD),
        g6(60000.0 / bpm)
    );
    for (col, start, end) in objects {
        let x = ((col as f64 + 0.5) * 512.0 / keys as f64) as i32;
        if end >= 0 {
            osu.push_str(&format!("{x},192,{},128,0,{}:0:0:0:0:\n", start + shift, end + shift));
        } else {
            osu.push_str(&format!("{x},192,{},1,0,0:0:0:0:\n", start + shift));
        }
    }
    osu
}

/// comp_dan_estimate
pub fn estimate(osu: &str, rate: f64) -> DanOut {
    let options = dan_calc::Options { rate, od: Some(dan_calc::PlayedOd::Value(DAN_OD)), ..Default::default() };
    let mut out = DanOut::default();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| dan_calc::estimate(osu, &options))) {
        Ok(Ok(e)) => {
            out.supported = e.supported;
            match &e.primary {
                Some(d) => {
                    out.ok = true;
                    out.ln = d.family == dan_calc::Family::Ln;
                    out.raw_dan = d.raw_dan;
                    out.confidence = d.confidence;
                    out.name = d.display_name.clone();
                    out.tiles = e.tiles.join(",");
                }
                None => out.error = "chart has no dan".into(),
            }
        }
        Ok(Err(err)) => out.error = err.0,
        Err(_) => out.error = PANICKED.into(),
    }
    out
}

/// The charts of a song folder (or file) by chartkey, as .osu text.
pub fn song_as_osu(path: &Path, keys: &[String]) -> Vec<(String, Option<String>)> {
    let Ok(song) = Song::load(path) else { return keys.iter().map(|k| (k.clone(), None)).collect() };
    let have: Vec<String> = song.charts.iter().map(|c| c.chart_key(&song)).collect();
    keys.iter().map(|k| (k.clone(), have.iter().position(|h| h == k).map(|ci| chart_to_osu(&song, ci, k)))).collect()
}

// ---------------------------------------------------------------- live queue

struct LiveJob {
    id: u64,
    key: String,
    dir: PathBuf,
    rate: f64,
    /// asked by gameplay or its results: runs first, and during gameplay
    urgent: bool,
}

/// The newest urgent job, else the newest one unless those are held.
fn next_job(jobs: &mut VecDeque<LiveJob>, hold: bool) -> Option<LiveJob> {
    match jobs.iter().rposition(|j| j.urgent) {
        Some(i) => jobs.remove(i),
        None if hold => None,
        None => jobs.pop_back(),
    }
}

/// Makes a waiting job urgent; false when it is urgent already or not waiting.
fn promote_in(jobs: &mut VecDeque<LiveJob>, id: u64) -> bool {
    match jobs.iter_mut().find(|j| j.id == id && !j.urgent) {
        Some(j) => {
            j.urgent = true;
            true
        }
        None => false,
    }
}

/// Keeps the queue short (old requests are for charts scrolled past),
/// background jobs going first. Returns the ids dropped.
fn trim(jobs: &mut VecDeque<LiveJob>) -> Vec<u64> {
    let mut dropped = Vec::new();
    while jobs.len() > 200 {
        let i = jobs.iter().position(|j| !j.urgent).unwrap_or(0);
        dropped.extend(jobs.remove(i).map(|j| j.id));
    }
    dropped
}

#[derive(Default)]
struct Live {
    jobs: Mutex<VecDeque<LiveJob>>,
    ready: Mutex<Vec<(u64, DanOut)>>,
    signal: Condvar,
    /// recent charts as .osu text: a rate change needs no reload
    texts: Mutex<HashMap<String, Arc<String>>>,
}

fn live() -> &'static Live {
    static LIVE: OnceLock<&'static Live> = OnceLock::new();
    LIVE.get_or_init(|| {
        let q: &'static Live = Box::leak(Box::default());
        // two workers: menus stay smooth, a screen of charts fills in fast
        for _ in 0..2 {
            let _ = std::thread::Builder::new().name("dan-calc".into()).spawn(move || loop {
                let job = {
                    let mut jobs = q.jobs.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        let hold = crate::downloads::IN_GAMEPLAY.load(Ordering::Relaxed);
                        if let Some(job) = next_job(&mut jobs, hold) {
                            break job;
                        }
                        jobs = if jobs.is_empty() {
                            q.signal.wait(jobs).unwrap_or_else(|e| e.into_inner())
                        } else {
                            // held for gameplay, whose end sends no signal: look again shortly
                            q.signal.wait_timeout(jobs, std::time::Duration::from_millis(250)).unwrap_or_else(|e| e.into_inner()).0
                        };
                    }
                };
                let cached = q.texts.lock().unwrap_or_else(|e| e.into_inner()).get(&job.key).cloned();
                let text = cached.or_else(|| {
                    let t = song_as_osu(&job.dir, std::slice::from_ref(&job.key)).pop().and_then(|(_, t)| t).map(Arc::new)?;
                    let mut texts = q.texts.lock().unwrap_or_else(|e| e.into_inner());
                    if texts.len() > 64 {
                        texts.clear();
                    }
                    texts.insert(job.key.clone(), t.clone());
                    Some(t)
                });
                let out = match text {
                    Some(t) => estimate(&t, job.rate),
                    None => DanOut { error: NOT_LOADED.into(), ..Default::default() },
                };
                q.ready.lock().unwrap_or_else(|e| e.into_inner()).push((job.id, out));
            });
        }
        q
    })
}

/// comp_dan_request: the chart `key` of the song at `dir`, at `rate`; the
/// result comes back from `poll` with `id`. `urgent` ones run first and
/// during gameplay. Returns the ids of requests dropped to make room.
pub fn request(id: u64, key: &str, dir: &Path, rate: f64, urgent: bool) -> Vec<u64> {
    let q = live();
    let mut jobs = q.jobs.lock().unwrap_or_else(|e| e.into_inner());
    let dropped = trim(&mut jobs);
    jobs.push_back(LiveJob { id, key: key.to_string(), dir: dir.to_path_buf(), rate, urgent });
    q.signal.notify_one();
    dropped
}

/// Makes the still waiting request `id` urgent.
pub fn promote(id: u64) {
    let q = live();
    if promote_in(&mut q.jobs.lock().unwrap_or_else(|e| e.into_inner()), id) {
        q.signal.notify_one();
    }
}

/// comp_dan_poll: finished estimates.
pub fn poll() -> Vec<(u64, DanOut)> {
    std::mem::take(&mut *live().ready.lock().unwrap_or_else(|e| e.into_inner()))
}

// ---------------------------------------------------------------- index queue

/// One chart of the index: the estimate at each rate asked for, None when
/// the chart wasn't found.
pub type IndexOut = (String, Option<Vec<DanOut>>);

struct IndexJob {
    dir: PathBuf,
    keys: Vec<String>,
    rates: Vec<f64>,
}

struct IndexQueue {
    jobs: Mutex<VecDeque<IndexJob>>,
    ready: Mutex<Vec<IndexOut>>,
    signal: Condvar,
    /// songs queued plus running
    pending: AtomicUsize,
    workers: usize,
    /// set by cancel: running songs stop after their current estimate
    cancel: AtomicBool,
}

fn index_queue() -> &'static IndexQueue {
    static Q: OnceLock<&'static IndexQueue> = OnceLock::new();
    Q.get_or_init(|| {
        // a quarter of the cores: some estimates start two threads of their
        // own, and the game's threads keep theirs
        let workers = std::thread::available_parallelism().map(|n| n.get() / 4).unwrap_or(2).clamp(1, 6);
        let q: &'static IndexQueue = Box::leak(Box::new(IndexQueue {
            jobs: Mutex::new(VecDeque::new()),
            ready: Mutex::new(Vec::new()),
            signal: Condvar::new(),
            pending: AtomicUsize::new(0),
            workers,
            cancel: AtomicBool::new(false),
        }));
        for _ in 0..workers {
            let _ = std::thread::Builder::new().name("dan-index".into()).spawn(move || loop {
                let job = {
                    let mut jobs = q.jobs.lock().unwrap_or_else(|e| e.into_inner());
                    while jobs.is_empty() {
                        jobs = q.signal.wait(jobs).unwrap_or_else(|e| e.into_inner());
                    }
                    // oldest first: the index fills in order
                    jobs.pop_front()
                };
                let Some(job) = job else { continue };
                for (key, text) in song_as_osu(&job.dir, &job.keys) {
                    let out = text.map(|t| {
                        let mut v = Vec::with_capacity(job.rates.len());
                        for &r in &job.rates {
                            // never during gameplay
                            while crate::downloads::IN_GAMEPLAY.load(Ordering::Relaxed) && !q.cancel.load(Ordering::Relaxed) {
                                std::thread::sleep(std::time::Duration::from_millis(250));
                            }
                            if q.cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            v.push(estimate(&t, r));
                        }
                        v
                    });
                    if q.cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    q.ready.lock().unwrap_or_else(|e| e.into_inner()).push((key, out));
                }
                q.pending.fetch_sub(1, Ordering::SeqCst);
            });
        }
        q
    })
}

/// comp_dan_index_request: a song's charts at `rates`.
pub fn index_request(dir: &Path, keys: Vec<String>, rates: &[f64]) {
    let q = index_queue();
    q.cancel.store(false, Ordering::Relaxed);
    q.pending.fetch_add(1, Ordering::SeqCst);
    q.jobs.lock().unwrap_or_else(|e| e.into_inner()).push_back(IndexJob { dir: dir.to_path_buf(), keys, rates: rates.to_vec() });
    q.signal.notify_one();
}

/// comp_dan_index_poll
pub fn index_poll() -> Vec<IndexOut> {
    std::mem::take(&mut *index_queue().ready.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Songs queued or running.
pub fn index_pending() -> usize {
    index_queue().pending.load(Ordering::SeqCst)
}

/// comp_dan_index_workers
pub fn index_workers() -> usize {
    index_queue().workers
}

/// Drops the queued songs and stops the running ones.
pub fn index_cancel() {
    let q = index_queue();
    q.cancel.store(true, Ordering::Relaxed);
    let n = {
        let mut jobs = q.jobs.lock().unwrap_or_else(|e| e.into_inner());
        let n = jobs.len();
        jobs.clear();
        n
    };
    q.pending.fetch_sub(n, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ostream_numbers() {
        assert_eq!(g6(8.0), "8");
        assert_eq!(g6(60000.0 / 180.0), "333.333");
        assert_eq!(g6(60000.0 / 120.0), "500");
        assert_eq!(g6(60000.0 / 7.0), "8571.43");
        assert_eq!(g6(0.5), "0.5");
    }

    fn queue(jobs: &[(u64, bool)]) -> VecDeque<LiveJob> {
        jobs.iter().map(|&(id, urgent)| LiveJob { id, key: String::new(), dir: PathBuf::new(), rate: 1.0, urgent }).collect()
    }

    #[test]
    fn queue_priority() {
        let mut q = queue(&[(1, false), (2, true), (3, false)]);
        // held: only the urgent one runs, past the newer background job
        assert_eq!(next_job(&mut q, true).map(|j| j.id), Some(2));
        assert!(next_job(&mut q, true).is_none());
        assert_eq!(q.len(), 2);
        // released: newest first
        assert_eq!(next_job(&mut q, false).map(|j| j.id), Some(3));
        assert_eq!(next_job(&mut q, false).map(|j| j.id), Some(1));
    }

    #[test]
    fn queue_promotion_and_trim() {
        let mut q = queue(&[(1, false), (2, false)]);
        assert!(promote_in(&mut q, 1));
        assert!(!promote_in(&mut q, 1));
        assert!(!promote_in(&mut q, 9));
        assert_eq!(next_job(&mut q, true).map(|j| j.id), Some(1));
        let mut q = queue(&(0..202u64).map(|i| (i, i == 0)).collect::<Vec<_>>());
        assert_eq!(trim(&mut q), vec![1, 2]);
        assert_eq!(q.front().map(|j| j.id), Some(0));
    }
}
