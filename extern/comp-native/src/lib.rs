//! comp_native.dll: comp's native helpers behind a C ABI for comp.exe.
//!
//! - dan-calc (mania-tracker): comp turns a chart into minimal .osu text and
//!   asks for its dan at a rate.
//! - the dan index: a library's charts at a few rates, on a queue of its own
//!   so it never holds up the dans on screen.
//! - the map importer (convert.rs): osu!lazer, osu! and Quaver mania maps
//!   into comp's Songs folder, on a background thread.
//!
//! Everything runs locally; nothing here touches the network.

mod chart;
mod convert;
mod picture;
mod realm;

use std::ffi::{c_char, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};

use dan_calc::{estimate, Family, Options, PlayedOd};

pub const COMP_DAN_ABI: i32 = 6;

#[repr(C)]
pub struct CompDanResult {
    /// 1 when the chart has a dan
    pub ok: i32,
    /// 0 for keymodes dan-calc doesn't rate
    pub supported: i32,
    /// 0 rice, 1 LN
    pub family: i32,
    pub raw_dan: f64,
    pub confidence: f64,
    /// e.g. "7th", NUL-terminated
    pub display_name: [u8; 64],
    /// skill tiles, primary first, comma-separated: jack, tech, speed,
    /// stamina (4K rice) or LN tags; a clear counts toward each
    pub tiles: [u8; 64],
    /// why there is no dan, when ok is 0
    pub error: [u8; 160],
}

fn put(dst: &mut [u8], s: &str) {
    let n = s.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&s.as_bytes()[..n]);
    dst[n] = 0;
}

#[no_mangle]
pub extern "C" fn comp_dan_abi() -> i32 {
    COMP_DAN_ABI
}

/// Estimates the dan of a chart given as .osu text at `rate`, judged at
/// `od` (comp passes 8, the spec's OD). Returns `ok`.
///
/// # Safety
/// `osu` must be a NUL-terminated UTF-8 string and `out` a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn comp_dan_estimate(
    osu: *const c_char,
    rate: f64,
    od: f64,
    out: *mut CompDanResult,
) -> i32 {
    if osu.is_null() || out.is_null() {
        return 0;
    }
    let out = &mut *out;
    *out = CompDanResult {
        ok: 0,
        supported: 0,
        family: 0,
        raw_dan: 0.0,
        confidence: 0.0,
        display_name: [0; 64],
        tiles: [0; 64],
        error: [0; 160],
    };
    let text = match CStr::from_ptr(osu).to_str() {
        Ok(t) => t,
        Err(_) => {
            put(&mut out.error, "chart text is not UTF-8");
            return 0;
        }
    };
    let options = Options {
        rate,
        od: Some(PlayedOd::Value(od)),
        ..Default::default()
    };
    let result = catch_unwind(AssertUnwindSafe(|| estimate(text, &options)));
    match result {
        Ok(Ok(e)) => {
            out.supported = e.supported as i32;
            match &e.primary {
                Some(dan) => {
                    out.ok = 1;
                    out.family = if dan.family == Family::Ln { 1 } else { 0 };
                    out.raw_dan = dan.raw_dan;
                    out.confidence = dan.confidence;
                    put(&mut out.display_name, &dan.display_name);
                    put(&mut out.tiles, &e.tiles.join(","));
                }
                None => put(&mut out.error, "chart has no dan"),
            }
        }
        Ok(Err(err)) => put(&mut out.error, &err.0),
        Err(_) => put(&mut out.error, "dan-calc panicked"),
    }
    out.ok
}

// ---------------------------------------------------------------- importer

#[repr(C)]
pub struct CompConvertStatus {
    pub running: i32,
    pub finished: i32,
    pub sets_total: u32,
    pub sets_done: u32,
    pub sets_imported: u32,
    pub sets_skipped: u32,
    pub charts: u32,
    pub errors: u32,
    pub phase: [u8; 96],
    pub last_error: [u8; 256],
    pub found: [u8; 96],
    pub sets_replaced: u32,
    pub rate_copies: u32,
}

/// Starts importing into `songs_dir` (comp's Songs folder) from the sources
/// in `sources` (1 osu!lazer, 2 osu!, 4 Quaver). Returns 0 if an import is
/// already running.
///
/// # Safety
/// `songs_dir` must be a NUL-terminated UTF-8 path.
#[no_mangle]
pub unsafe extern "C" fn comp_convert_start(songs_dir: *const c_char, sources: u32) -> i32 {
    if songs_dir.is_null() {
        return 0;
    }
    let Ok(dir) = CStr::from_ptr(songs_dir).to_str() else { return 0 };
    // a game-style "/C:/..." path: drop the slash before the drive letter
    let dir = match dir.as_bytes() {
        [b'/', _, b':', ..] => &dir[1..],
        _ => dir,
    };
    let dir = std::path::PathBuf::from(dir);
    {
        let mut p = convert::PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
        if p.as_ref().map(|p| p.running).unwrap_or(false) {
            return 0;
        }
        *p = Some(convert::Progress { running: true, phase: "Starting".into(), ..Default::default() });
    }
    std::thread::spawn(move || {
        let result = catch_unwind(AssertUnwindSafe(|| convert::run(dir, sources)));
        if result.is_err() {
            let mut p = convert::PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(p) = p.as_mut() {
                p.running = false;
                p.finished = true;
                p.errors += 1;
                p.last_error = "the importer stopped unexpectedly".into();
            }
        }
    });
    1
}

/// Fills `out` with the importer's progress. Returns 1 if an import ran.
///
/// # Safety
/// `out` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn comp_convert_status(out: *mut CompConvertStatus) -> i32 {
    if out.is_null() {
        return 0;
    }
    let out = &mut *out;
    let p = convert::PROGRESS.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    out.running = p.running as i32;
    out.finished = p.finished as i32;
    out.sets_total = p.sets_total;
    out.sets_done = p.sets_done;
    out.sets_imported = p.sets_imported;
    out.sets_skipped = p.sets_skipped;
    out.charts = p.charts;
    out.errors = p.errors;
    put(&mut out.phase, &p.phase);
    put(&mut out.last_error, &p.last_error);
    put(&mut out.found, &p.found);
    out.sets_replaced = p.sets_replaced;
    out.rate_copies = p.rate_copies;
    (p.running || p.finished) as i32
}

/// Writes the games found on this PC ("osu!lazer, osu!, Quaver") to `buf`.
///
/// # Safety
/// `buf` must point to `len` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn comp_convert_detect(buf: *mut u8, len: usize) -> i32 {
    if buf.is_null() || len == 0 {
        return 0;
    }
    let s = convert::detect();
    let dst = std::slice::from_raw_parts_mut(buf, len);
    put(dst, &s);
    1
}

/// Overall MSD of .osu text at 1.0x with MinaCalc 0.75.0 (as the importer
/// uses it), or -1. For checking imports.
///
/// # Safety
/// `osu` must be a NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn comp_osu_msd(osu: *const c_char) -> f64 {
    if osu.is_null() {
        return -1.0;
    }
    let Ok(text) = CStr::from_ptr(osu).to_str() else { return -1.0 };
    convert::overall_msd(text).unwrap_or(-1.0)
}

// ---------------------------------------------------------------- async dans

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CompDanAsyncResult {
    pub id: u64,
    pub result: CompDanResult,
}

impl Clone for CompDanResult {
    fn clone(&self) -> Self {
        CompDanResult {
            ok: self.ok,
            supported: self.supported,
            family: self.family,
            raw_dan: self.raw_dan,
            confidence: self.confidence,
            display_name: self.display_name,
            tiles: self.tiles,
            error: self.error,
        }
    }
}
impl Copy for CompDanResult {}

struct DanQueue {
    jobs: std::sync::Mutex<std::collections::VecDeque<(u64, String, f64, f64)>>,
    ready: std::sync::Mutex<Vec<CompDanAsyncResult>>,
    signal: std::sync::Condvar,
}

static DAN_QUEUE: std::sync::OnceLock<&'static DanQueue> = std::sync::OnceLock::new();

fn dan_queue() -> &'static DanQueue {
    DAN_QUEUE.get_or_init(|| {
        let q: &'static DanQueue = Box::leak(Box::new(DanQueue {
            jobs: std::sync::Mutex::new(std::collections::VecDeque::new()),
            ready: std::sync::Mutex::new(Vec::new()),
            signal: std::sync::Condvar::new(),
        }));
        // two workers: menus stay smooth, a screen of charts fills in fast
        for _ in 0..2 {
            std::thread::spawn(move || loop {
                let job = {
                    let mut jobs = q.jobs.lock().unwrap_or_else(|e| e.into_inner());
                    while jobs.is_empty() {
                        jobs = q.signal.wait(jobs).unwrap_or_else(|e| e.into_inner());
                    }
                    // newest first: what is on screen right now
                    jobs.pop_back()
                };
                let Some((id, text, rate, od)) = job else { continue };
                let mut r: CompDanResult = unsafe { std::mem::zeroed() };
                if let Ok(c) = std::ffi::CString::new(text) {
                    unsafe { comp_dan_estimate(c.as_ptr(), rate, od, &mut r) };
                }
                q.ready.lock().unwrap_or_else(|e| e.into_inner()).push(CompDanAsyncResult { id, result: r });
            });
        }
        q
    })
}

/// Queues a dan estimate; the result comes back from comp_dan_poll with `id`.
///
/// # Safety
/// `osu` must be a NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn comp_dan_request(id: u64, osu: *const c_char, rate: f64, od: f64) -> i32 {
    if osu.is_null() {
        return 0;
    }
    let Ok(text) = CStr::from_ptr(osu).to_str() else { return 0 };
    let q = dan_queue();
    let mut jobs = q.jobs.lock().unwrap_or_else(|e| e.into_inner());
    // keep the queue short: old requests are for charts scrolled past
    while jobs.len() > 200 {
        jobs.pop_front();
    }
    jobs.push_back((id, text.to_string(), rate, od));
    q.signal.notify_one();
    1
}

/// Moves up to `max` finished estimates into `out`; returns how many.
///
/// # Safety
/// `out` must point to `max` writable results.
#[no_mangle]
pub unsafe extern "C" fn comp_dan_poll(out: *mut CompDanAsyncResult, max: usize) -> usize {
    if out.is_null() || max == 0 {
        return 0;
    }
    let q = dan_queue();
    let mut ready = q.ready.lock().unwrap_or_else(|e| e.into_inner());
    let n = ready.len().min(max);
    for (i, r) in ready.drain(..n).enumerate() {
        *out.add(i) = r;
    }
    n
}

/// Drops queued (not yet started) estimates.
#[no_mangle]
pub extern "C" fn comp_dan_cancel_all() {
    dan_queue().jobs.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

// ---------------------------------------------------------------- dan index

/// One rate of one chart from the index queue.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CompDanIndexResult {
    pub id: u64,
    pub rate_index: u32,
    pub result: CompDanResult,
}

type IndexJob = (u64, u32, std::sync::Arc<std::ffi::CString>, f64, f64);

struct IndexQueue {
    jobs: std::sync::Mutex<std::collections::VecDeque<IndexJob>>,
    ready: std::sync::Mutex<Vec<CompDanIndexResult>>,
    signal: std::sync::Condvar,
    /// queued plus running jobs
    pending: std::sync::atomic::AtomicUsize,
    workers: usize,
}

static INDEX_QUEUE: std::sync::OnceLock<&'static IndexQueue> = std::sync::OnceLock::new();

fn index_queue() -> &'static IndexQueue {
    INDEX_QUEUE.get_or_init(|| {
        // half the cores: the game's own threads keep theirs
        let workers = std::thread::available_parallelism().map(|n| n.get() / 2).unwrap_or(2).clamp(1, 8);
        let q: &'static IndexQueue = Box::leak(Box::new(IndexQueue {
            jobs: std::sync::Mutex::new(std::collections::VecDeque::new()),
            ready: std::sync::Mutex::new(Vec::new()),
            signal: std::sync::Condvar::new(),
            pending: std::sync::atomic::AtomicUsize::new(0),
            workers,
        }));
        for _ in 0..workers {
            std::thread::spawn(move || loop {
                let job = {
                    let mut jobs = q.jobs.lock().unwrap_or_else(|e| e.into_inner());
                    while jobs.is_empty() {
                        jobs = q.signal.wait(jobs).unwrap_or_else(|e| e.into_inner());
                    }
                    // oldest first: the index fills in order
                    jobs.pop_front()
                };
                let Some((id, rate_index, text, rate, od)) = job else { continue };
                let mut r: CompDanResult = unsafe { std::mem::zeroed() };
                unsafe { comp_dan_estimate(text.as_ptr(), rate, od, &mut r) };
                q.ready.lock().unwrap_or_else(|e| e.into_inner()).push(CompDanIndexResult { id, rate_index, result: r });
                q.pending.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            });
        }
        q
    })
}

/// Queues a chart for the index at `n` rates; each comes back from
/// comp_dan_index_poll with `id` and its index into `rates`.
///
/// # Safety
/// `osu` must be a NUL-terminated UTF-8 string and `rates` point to `n` values.
#[no_mangle]
pub unsafe extern "C" fn comp_dan_index_request(id: u64, osu: *const c_char, rates: *const f64, n: usize, od: f64) -> i32 {
    if osu.is_null() || rates.is_null() || n == 0 {
        return 0;
    }
    let text = std::sync::Arc::new(CStr::from_ptr(osu).to_owned());
    let q = index_queue();
    let mut jobs = q.jobs.lock().unwrap_or_else(|e| e.into_inner());
    for i in 0..n {
        jobs.push_back((id, i as u32, text.clone(), *rates.add(i), od));
    }
    q.pending.fetch_add(n, std::sync::atomic::Ordering::SeqCst);
    q.signal.notify_all();
    1
}

/// Moves up to `max` finished index results into `out`; returns how many.
///
/// # Safety
/// `out` must point to `max` writable results.
#[no_mangle]
pub unsafe extern "C" fn comp_dan_index_poll(out: *mut CompDanIndexResult, max: usize) -> usize {
    if out.is_null() || max == 0 {
        return 0;
    }
    let q = index_queue();
    let mut ready = q.ready.lock().unwrap_or_else(|e| e.into_inner());
    let n = ready.len().min(max);
    for (i, r) in ready.drain(..n).enumerate() {
        *out.add(i) = r;
    }
    n
}

/// Index jobs queued or running.
#[no_mangle]
pub extern "C" fn comp_dan_index_pending() -> usize {
    index_queue().pending.load(std::sync::atomic::Ordering::SeqCst)
}

/// How many threads work on the index.
#[no_mangle]
pub extern "C" fn comp_dan_index_workers() -> usize {
    index_queue().workers
}
