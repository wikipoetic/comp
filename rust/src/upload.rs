//! Score upload to EtternaOnline, as Etterna does it (StageStats::
//! FinalizeScores → DownloadManager::UploadScoreWithReplayData): every score
//! set while Etterna Online is on and logged in goes up with its replay and
//! input data, unless "Upload Scores Automatically" (Etterna's
//! `automaticScoreSync` preference) is off. Settings > Upload Scores sends
//! the port's personal bests EtternaOnline hasn't had yet.
//!
//! The JSON is DownloadManager's ScoreToJSON; the body is zlib-compressed
//! then base64'd. Uploads run one at a time on a thread. What happened to
//! each score is kept in %LOCALAPPDATA%\etterna-rs\uploaded.tsv so nothing
//! goes up twice.

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::sync::{Condvar, Mutex};

use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::config::GameConfig;
use crate::online::{Client, OnlineConfig, UploadOutcome};
use crate::play::{InputEvent, ReplayHold, ReplayTap};
use crate::replay::{InputData, Replay};
use crate::scores::{Score, ScoreDb};

/// What a score's upload did.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Queued,
    Sending,
    Done(UploadOutcome),
    Failed(String),
}

impl Status {
    /// One line for the results screen.
    pub fn text(&self) -> String {
        match self {
            Status::Queued | Status::Sending => "Uploading to EtternaOnline…".into(),
            Status::Done(UploadOutcome::Uploaded { ratings }) => format!("Uploaded · online rating {:.2}", ratings[0]),
            Status::Done(UploadOutcome::Unranked) => "Not uploaded: the chart isn't ranked on EtternaOnline".into(),
            Status::Done(UploadOutcome::Rejected(r)) => format!("EtternaOnline rejected it: {r}"),
            Status::Failed(e) => format!("Upload failed: {e}"),
        }
    }

    pub fn bad(&self) -> bool {
        matches!(self, Status::Failed(_) | Status::Done(UploadOutcome::Rejected(_)))
    }
}

/// Everything ScoreToJSON reads.
pub struct Job {
    pub score: Score,
    pub replay: Replay,
    /// GetTimeFromRow / rate for each replay tap's row
    pub timestamps: Vec<f32>,
    pub input: Option<InputData>,
    /// the chart's note count (RadarCategory_Notes)
    pub notes: usize,
    /// 1 or 2: the chart's best or second best per-rate PB by overall SSR
    pub top_score: i32,
}

struct Queue {
    jobs: VecDeque<(OnlineConfig, Job)>,
    status: HashMap<String, Status>,
    /// score keys done before (from uploaded.tsv), loaded once
    done: Option<HashMap<String, String>>,
    running: bool,
}

static QUEUE: std::sync::LazyLock<Mutex<Queue>> = std::sync::LazyLock::new(|| Mutex::new(Queue { jobs: VecDeque::new(), status: HashMap::new(), done: None, running: false }));
static WAKE: Condvar = Condvar::new();

fn record_path() -> std::path::PathBuf {
    crate::config::overrides::data_dir().join("uploaded.tsv")
}

fn done_map(q: &mut Queue) -> &mut HashMap<String, String> {
    q.done.get_or_insert_with(|| {
        std::fs::read_to_string(record_path())
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    })
}

fn record(key: &str, what: &str) {
    let path = record_path();
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{key}\t{what}");
    }
}

/// automaticScoreSync (on unless 0), CompOnlineEnabled and a saved login:
/// DownloadManager::ShouldUploadScores.
pub fn should_upload(cfg: &GameConfig) -> bool {
    let auto = cfg.prefs.raw.get("automaticScoreSync").map(|v| v.trim() != "0").unwrap_or(true);
    let oc = OnlineConfig::from_cfg(cfg);
    auto && oc.enabled && oc.token.is_some()
}

/// The upload status of a score, if it was sent this session or before.
pub fn status(key: &str) -> Option<Status> {
    let mut q = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = q.status.get(key) {
        return Some(s.clone());
    }
    done_map(&mut q).get(key).map(|w| match w.as_str() {
        "unranked" => Status::Done(UploadOutcome::Unranked),
        "rejected" => Status::Done(UploadOutcome::Rejected("earlier".into())),
        _ => Status::Done(UploadOutcome::Uploaded { ratings: [0.0; 8] }),
    })
}

/// Uploads still waiting or on their way.
pub fn pending() -> usize {
    let q = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    q.jobs.len() + q.status.values().filter(|s| matches!(s, Status::Sending)).count()
}

/// Queues a score. False if it went up before or is already queued.
pub fn submit(cfg: &GameConfig, job: Job) -> bool {
    let oc = OnlineConfig::from_cfg(cfg);
    machine_guid(cfg);
    let mut q = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let key = job.score.key.clone();
    if q.status.contains_key(&key) || done_map(&mut q).contains_key(&key) {
        return false;
    }
    q.status.insert(key, Status::Queued);
    q.jobs.push_back((oc, job));
    if !q.running {
        q.running = true;
        std::thread::Builder::new().name("score-upload".into()).spawn(worker).ok();
    }
    WAKE.notify_all();
    true
}

fn worker() {
    loop {
        let (oc, job) = {
            let mut q = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(j) = q.jobs.pop_front() {
                    q.status.insert(j.1.score.key.clone(), Status::Sending);
                    break j;
                }
                q = WAKE.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        let key = job.score.key.clone();
        let client = Client::new(oc);
        let body = body(&score_json(&job));
        // a 429 waits and tries again, like Handle401And429Response
        let mut result = client.post_score(&body);
        for wait in [10, 30, 60] {
            match &result {
                Err(e) if format!("{e}").contains("429") => {
                    std::thread::sleep(std::time::Duration::from_secs(wait));
                    result = client.post_score(&body);
                }
                _ => break,
            }
        }
        let status = match result {
            Ok(o) => {
                // a rejected score counts as tried (Etterna marks it uploaded),
                // an unranked chart doesn't
                match &o {
                    UploadOutcome::Uploaded { .. } => record(&key, "uploaded"),
                    UploadOutcome::Rejected(_) => record(&key, "rejected"),
                    UploadOutcome::Unranked => record(&key, "unranked"),
                }
                Status::Done(o)
            }
            Err(e) => Status::Failed(format!("{e:#}")),
        };
        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).status.insert(key, status);
    }
}

// ---------------------------------------------------------------- JSON

/// compress_string (zlib, level 9) then base64.
fn body(v: &Value) -> String {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    let _ = z.write_all(v.to_string().as_bytes());
    let bytes = z.finish().unwrap_or_default();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// GAMESTATE->ProgramHash: SHA-256 of the running program.
fn exe_hash() -> String {
    static HASH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HASH.get_or_init(|| std::env::current_exe().ok().and_then(|p| std::fs::read(p).ok()).map(|b| sha256_hex(&b)).unwrap_or_default()).clone()
}

/// getSystemUniqueId: "<computer>.<cpu>.<mac>.<mac>". Etterna's own value for
/// this PC is taken from a score it saved (comp's or Etterna's Etterna.xml);
/// without one, the computer name alone.
static MACHINE_GUID: Mutex<Option<String>> = Mutex::new(None);

pub fn machine_guid(cfg: &GameConfig) -> String {
    let mut g = MACHINE_GUID.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = g.as_ref() {
        return s.clone();
    }
    let from_xml = |p: std::path::PathBuf| -> Option<String> {
        let text = crate::config::read_text(p).ok()?;
        let i = text.rfind("<MachineGuid>")? + "<MachineGuid>".len();
        let j = text[i..].find('<')? + i;
        Some(text[i..j].trim().to_string()).filter(|s| !s.is_empty())
    };
    let mut paths = vec![cfg.profile.dir.join("Etterna.xml")];
    if let Some(parent) = cfg.game_dir.parent() {
        let id = cfg.profile.dir.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        paths.push(parent.join("Etterna").join("Save").join("LocalProfiles").join(id).join("Etterna.xml"));
    }
    let name = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "unknown".into());
    let guid = paths.into_iter().find_map(from_xml).filter(|s| s.starts_with(&name)).unwrap_or(name);
    *g = Some(guid.clone());
    guid
}

/// GradeToOldString of GetGradeFromPercent(SSRNorm) (mid grades as Etterna's pref has them).
fn old_grade(pc: f32, mid: bool) -> &'static str {
    match crate::judge::grade(pc, mid).0 {
        "Tier01" | "Tier02" | "Tier03" | "Tier04" => "AAAA",
        "Tier05" | "Tier06" | "Tier07" => "AAA",
        "Tier08" | "Tier09" | "Tier10" => "AA",
        "Tier11" | "Tier12" | "Tier13" => "A",
        "Tier14" => "B",
        "Tier15" => "C",
        _ => "D",
    }
}

/// HighScore::GenerateBrittleValidationKey
pub fn validation_key(s: &Score, guid: &str, valid: bool) -> String {
    let mut key = String::new();
    // TapNoteScore order without None/AvoidMine/Checkpoints: HitMine, Miss, W5..W1
    for n in [s.tns[6], s.tns[5], s.tns[4], s.tns[3], s.tns[2], s.tns[1], s.tns[0]] {
        key.push_str(&n.to_string());
    }
    // HoldNoteScore: LetGo, Held, Missed
    for n in [s.let_go, s.held, s.missed_hold] {
        key.push_str(&n.to_string());
    }
    key.push_str(&s.key);
    key.push_str(&s.chartkey);
    key.push_str(&s.modifiers);
    key.push_str(guid);
    key.push_str(&((s.wife_j4 * 1_000_000.0).round() as i64).to_string());
    key.push_str(&((s.rate * 100.0).round() as i64).to_string());
    key.push_str(&((s.judge_scale * 100.0).round() as i64).to_string());
    // !ChordCohesion: the port never plays with CC on
    key.push('1');
    key.push_str(if valid { "1" } else { "0" });
    // GradeToString(GetWifeGrade()): the grade saved with the score
    key.push_str(if s.grade.is_empty() { "Tier16" } else { &s.grade });
    sha256_hex(key.as_bytes())
}

/// DownloadManager's ScoreToJSON with replay data.
pub fn score_json(j: &Job) -> Value {
    let s = &j.score;
    let guid = MACHINE_GUID.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| "MISSING_GUID".into());
    // judgments normalised to J4 (from the replay when played on another judge)
    let tns: [u32; 6] = if (s.judge_scale - 1.0).abs() < 1e-6 || j.replay.taps.is_empty() {
        [s.tns[0], s.tns[1], s.tns[2], s.tns[3], s.tns[4], s.tns[5]]
    } else {
        j.replay.judgments_at(1.0)
    };
    // forced invalidation: no replay, judge 0, or judgment total far from the note count
    let total: u32 = s.tns.iter().sum();
    let mut valid = s.valid && !j.replay.taps.is_empty() && s.judge_scale > 0.0;
    if valid && j.notes > 0 {
        let n = j.notes as f32;
        valid = total as f32 >= n * 0.9 && total as f32 <= n * 1.1;
    }
    let replay: Vec<Value> = j
        .replay
        .taps
        .iter()
        .zip(&j.timestamps)
        .map(|(t, ts): (&ReplayTap, &f32)| json!([ts, 1000.0 * t.offset, t.col as f32, t.tap_type as f32, t.row as f32]))
        .collect();
    let input = match &j.input {
        Some(d) if !d.events.is_empty() => json!({
            "mods": d.mods,
            "chartkey": d.chart_key,
            "scorekey": d.score_key,
            "music_rate": d.rate,
            "song_offset": d.song_offset,
            "global_offset": d.global_offset,
            "rng_seed": d.rng_seed,
            "data": d.events.iter().map(|e: &InputEvent| json!({
                "column": e.col,
                "is_press": e.press,
                "timestamp": e.time,
                "nearest_noterow": e.row,
                "offset_from_nearest_noterow": e.offset,
                "nearest_notetype": e.note_type,
                "nearest_notesubtype": e.note_subtype,
            })).collect::<Vec<_>>(),
            "misses": d.misses.iter().map(|m| json!({"column": m.col, "row": m.row, "notetype": m.note_type, "notesubtype": m.note_subtype})).collect::<Vec<_>>(),
            "mine_hits": d.mines.iter().map(|(row, col)| json!({"column": col, "row": row})).collect::<Vec<_>>(),
            "hold_drops": d.holds.iter().map(|h: &ReplayHold| json!({"column": h.col, "row": h.row, "subtype": if h.roll { 1 } else { 0 }})).collect::<Vec<_>>(),
        }),
        _ => json!({}),
    };
    json!({
        "key": s.key,
        "wife": s.wife_j4,
        "max_combo": s.max_combo,
        "modifiers": s.modifiers,
        "marvelous": tns[0],
        "perfect": tns[1],
        "great": tns[2],
        "good": tns[3],
        "bad": tns[4],
        "miss": tns[5],
        "hit_mine": s.tns[6],
        "held": s.held,
        "let_go": s.let_go,
        "missed_hold": s.missed_hold,
        "rate": format!("{:.3}", (s.rate as f64 * 1000.0).round() / 1000.0),
        "datetime": s.datetime,
        "chord_cohesion": 0,
        "double_setup": 0,
        "calculator_version": s.ssr_calc,
        "top_score": j.top_score,
        "wife_version": 3,
        "validation_key": validation_key(s, &guid, s.valid),
        "machine_guid": guid,
        "chart_key": s.chartkey,
        "grade": if s.grade == "Failed" { "F" } else { old_grade(s.wife_j4, false) },
        "judge": format!("{:.3}", (s.judge_scale as f64 * 1000.0).round() / 1000.0),
        "valid": valid as i32,
        "exe_hash": exe_hash(),
        "os": std::env::consts::OS,
        "replay_data": replay,
        "input_data": input,
    })
}

/// ScoresForChart::SetTopScores for the score `key`: 1 if its overall SSR
/// is the best among the chart's valid per-rate PBs, 2 if second, else 0.
pub fn top_score(db: &ScoreDb, chartkey: &str, key: &str) -> i32 {
    let mut pbs: Vec<&Score> = vec![];
    for s in db.for_chart(chartkey).iter().filter(|s| s.valid && s.ssr_calc == crate::minacalc::CALC_VERSION && s.grade != "Failed") {
        match pbs.iter_mut().find(|p| (p.rate - s.rate).abs() < 0.001) {
            Some(p) if p.wife_j4 < s.wife_j4 => *p = s,
            Some(_) => {}
            None => pbs.push(s),
        }
    }
    let overall = |s: &Score| s.ssrs.map(|v| v[0]).or(s.overall).unwrap_or(0.0);
    pbs.sort_by(|a, b| overall(b).total_cmp(&overall(a)));
    match pbs.iter().position(|s| s.key == key) {
        Some(0) => 1,
        Some(1) => 2,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_round_trips() {
        let v = json!({"a": 1});
        let b = base64::engine::general_purpose::STANDARD.decode(body(&v)).unwrap();
        let mut out = String::new();
        std::io::Read::read_to_string(&mut flate2::read::ZlibDecoder::new(&b[..]), &mut out).unwrap();
        assert_eq!(out, r#"{"a":1}"#);
    }

    /// Against keys Etterna itself saved: ETTERNA_XML=<path to Etterna.xml>
    /// cargo test validation_key_matches_etterna -- --ignored
    #[test]
    #[ignore]
    fn validation_key_matches_etterna() {
        let path = std::env::var("ETTERNA_XML").expect("ETTERNA_XML");
        let text = std::fs::read_to_string(path).unwrap();
        let scores = crate::scores::parse(&text, crate::scores::Source::Profile);
        let mut checked = 0;
        for block in text.split("<Score Key='").skip(1) {
            let key = &block[..block.find('\'').unwrap()];
            let body = &block[..block.find("</Score>").unwrap()];
            let get = |t: &str| body.find(&format!("<{t}>")).map(|i| { let a = i + t.len() + 2; body[a..a + body[a..].find('<').unwrap()].to_string() });
            let (Some(brittle), Some(guid)) = (get("Brittle"), get("MachineGuid")) else { continue };
            // the XML keeps 6 decimals of the percent the key was made from
            let s = scores.iter().find(|s| s.key == key).unwrap();
            let ok = [0.0, 1e-6, -1e-6].iter().any(|d| {
                let mut t = s.clone();
                t.wife_j4 = (s.wife_j4 as f64 + d) as f32;
                validation_key(&t, &guid, t.valid) == brittle
            });
            assert!(ok, "score {key}");
            checked += 1;
        }
        assert!(checked > 0, "no scores with validation keys");
        eprintln!("{checked} validation keys match");
    }

    #[test]
    fn grades() {
        assert_eq!(old_grade(0.9999, false), "AAAA");
        assert_eq!(old_grade(0.95, false), "AA");
        assert_eq!(old_grade(0.5, false), "D");
    }
}
