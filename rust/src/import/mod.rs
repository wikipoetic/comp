//! comp's map importer (extern/comp-native convert.rs): mania maps from
//! other games into the port's own Songs folder, one pack per game:
//! `osu!lazer`, `osu!` (stable) and `Quaver`.
//!
//! - osu!lazer: beatmap sets are read from `client.realm` (see realm.rs);
//!   their files live in lazer's hashed `files/` store.
//! - osu! stable: the `Songs` folder (or the one set in osu!.<user>.cfg).
//! - Quaver: every Steam library's `Quaver/Songs`; .qua charts are turned
//!   into .osu text first.
//!
//! Only mania charts (osu! Mode 3; all Quaver charts) are imported, with the
//! audio and background they use. Each imported set gets a `.comp-import`
//! file naming its source, so running the import again only adds new sets;
//! sets comp already imported into its own Songs are skipped too. The
//! source games' folders are only read.

mod osu;
mod realm;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use osu::Chart;
use realm::Realm;

pub const SOURCE_LAZER: u32 = 1;
pub const SOURCE_STABLE: u32 = 2;
pub const SOURCE_QUAVER: u32 = 4;

/// (pack name, source bit)
pub const GAMES: [(&str, u32); 3] = [("osu!lazer", SOURCE_LAZER), ("osu!", SOURCE_STABLE), ("Quaver", SOURCE_QUAVER)];

const MARKER: &str = ".comp-import";

#[derive(Default, Clone)]
pub struct Progress {
    pub running: bool,
    pub finished: bool,
    pub sets_total: u32,
    pub sets_done: u32,
    pub sets_imported: u32,
    pub sets_skipped: u32,
    pub charts: u32,
    pub errors: u32,
    pub sets_replaced: u32,
    pub rate_copies: u32,
    pub phase: String,
    pub last_error: String,
}

impl Progress {
    /// The status lines comp's import screen shows.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![];
        if self.running {
            out.push(format!("{}: {} of {} sets", self.phase, self.sets_done, self.sets_total));
        } else {
            out.push("Done.".into());
        }
        out.push(format!("{} new sets ({} charts), {} already imported", self.sets_imported - self.sets_replaced, self.charts, self.sets_skipped));
        if self.rate_copies > 0 {
            out.push(format!("{} rate copies (1.1x, 1.2x...) left out: pick the rate in game instead", self.rate_copies));
        }
        if self.sets_replaced > 0 {
            out.push(format!("{} sets from the earlier import were redone with proper names and timing", self.sets_replaced));
        }
        if self.errors > 0 {
            out.push(format!("{} problems; last: {}", self.errors, self.last_error));
        }
        out
    }
}

static PROGRESS: Mutex<Option<Progress>> = Mutex::new(None);
/// a finished import the menu hasn't picked up yet
static PENDING: Mutex<bool> = Mutex::new(false);

fn update(f: impl FnOnce(&mut Progress)) {
    let mut p = PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
    f(p.get_or_insert_with(Progress::default));
}

fn error(msg: String) {
    update(|p| {
        p.errors += 1;
        p.last_error = msg;
    });
}

/// The port's own Songs folder for imports (never the game install's).
pub fn songs_dir() -> PathBuf {
    crate::config::overrides::data_dir().join("Songs")
}

/// The last import's progress, None if none ran.
pub fn status() -> Option<Progress> {
    PROGRESS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Once per import: its progress when it has finished (CompImportStatus
/// polled by comp's ScreenSystemLayer).
pub fn take_finished() -> Option<Progress> {
    let p = status()?;
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if p.finished && *pending {
        *pending = false;
        return Some(p);
    }
    None
}

/// Starts importing from `sources` (SOURCE_* bits) into `out_root` on a
/// thread. Sets already imported into any of `known_roots` are skipped.
/// False if an import is already running.
pub fn start(out_root: PathBuf, known_roots: Vec<PathBuf>, sources: u32) -> bool {
    {
        let mut p = PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
        if p.as_ref().map(|p| p.running).unwrap_or(false) {
            return false;
        }
        *p = Some(Progress { running: true, phase: "Starting".into(), ..Default::default() });
    }
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = true;
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(out_root, &known_roots, sources)));
        if result.is_err() {
            update(|p| {
                p.running = false;
                p.finished = true;
                p.errors += 1;
                p.last_error = "the importer stopped unexpectedly".into();
            });
        }
    });
    true
}

/// One set to import: where it comes from and how to get each file.
struct SetJob {
    pack: &'static str,
    source_id: String,
    files: SetFiles,
}

enum SetFiles {
    /// a plain folder (osu! stable, Quaver)
    Folder(PathBuf),
    /// lazer: file name -> path in the hashed store
    Store(Vec<(String, PathBuf)>),
}

// ---------------------------------------------------------------- finding

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from)
}

fn lazer_root() -> Option<PathBuf> {
    let default = env_path("APPDATA")?.join("osu");
    // a moved lazer data folder is named in storage.ini (FullPath = ...)
    if let Ok(ini) = fs::read_to_string(default.join("storage.ini")) {
        for line in ini.lines() {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim().eq_ignore_ascii_case("FullPath") {
                    let p = PathBuf::from(v.trim());
                    if p.join("client.realm").exists() {
                        return Some(p);
                    }
                }
            }
        }
    }
    default.join("client.realm").exists().then_some(default)
}

fn stable_songs() -> Option<PathBuf> {
    let root = env_path("LOCALAPPDATA")?.join("osu!");
    let mut songs = root.join("Songs");
    if let Ok(entries) = fs::read_dir(&root) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with("osu!.") && name.ends_with(".cfg") {
                if let Ok(cfg) = fs::read_to_string(e.path()) {
                    for line in cfg.lines() {
                        if let Some((k, v)) = line.split_once('=') {
                            if k.trim() == "BeatmapDirectory" {
                                let p = PathBuf::from(v.trim());
                                songs = if p.is_absolute() { p } else { root.join(p) };
                            }
                        }
                    }
                }
            }
        }
    }
    songs.is_dir().then_some(songs)
}

fn quaver_songs() -> Vec<PathBuf> {
    let mut libraries = vec![];
    for base in [env_path("ProgramFiles(x86)"), env_path("ProgramFiles")].into_iter().flatten() {
        let steam = base.join("Steam");
        if let Ok(vdf) = fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf")) {
            for line in vdf.lines() {
                let parts: Vec<&str> = line.split('"').collect();
                if parts.len() >= 4 && parts[1] == "path" {
                    libraries.push(PathBuf::from(parts[3].replace("\\\\", "\\")));
                }
            }
        }
        libraries.push(steam);
    }
    let mut out: Vec<PathBuf> = vec![];
    for lib in libraries {
        let songs = lib.join("steamapps").join("common").join("Quaver").join("Songs");
        if songs.is_dir() && !out.contains(&songs) {
            out.push(songs);
        }
    }
    out
}

/// Which sources exist on this PC, as SOURCE_* bits.
pub fn detect() -> u32 {
    let mut found = 0;
    if lazer_root().is_some() {
        found |= SOURCE_LAZER;
    }
    if stable_songs().is_some() {
        found |= SOURCE_STABLE;
    }
    if !quaver_songs().is_empty() {
        found |= SOURCE_QUAVER;
    }
    found
}

/// "osu!lazer, osu!, Quaver" for a set of SOURCE_* bits.
pub fn names(sources: u32) -> String {
    GAMES.iter().filter(|g| sources & g.1 != 0).map(|g| g.0).collect::<Vec<_>>().join(", ")
}

// ---------------------------------------------------------------- .osu helpers

fn read_text(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    Some(String::from_utf8_lossy(bytes).into_owned())
}

// ---------------------------------------------------------------- Quaver

/// Converts a .qua chart to .osu text (OD 8, HP 8), or None if it has no notes.
fn qua_to_osu(qua: &str) -> Option<String> {
    let mut top: HashMap<String, String> = HashMap::new();
    let mut timing: Vec<(f64, f64, u32)> = vec![]; // time, bpm, signature
    let mut notes: Vec<(f64, u32, f64)> = vec![]; // time, lane, end
    let mut section = String::new();
    let mut item: HashMap<String, String> = HashMap::new();

    let unquote = |v: &str| -> String {
        let v = v.trim();
        if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
            v[1..v.len() - 1].replace("''", "'")
        } else if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
            v[1..v.len() - 1].to_string()
        } else {
            v.to_string()
        }
    };
    let mut flush = |section: &str, item: &mut HashMap<String, String>| {
        if item.is_empty() {
            return;
        }
        let num = |k: &str| item.get(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        match section {
            "TimingPoints" => {
                let sig = match item.get("Signature").map(|s| s.as_str()) {
                    Some("Triple") => 3,
                    _ => 4,
                };
                timing.push((num("StartTime"), num("Bpm"), sig));
            }
            "HitObjects" => {
                let lane = num("Lane") as u32;
                if lane >= 1 {
                    notes.push((num("StartTime"), lane, num("EndTime")));
                }
            }
            _ => {}
        }
        item.clear();
    };

    for raw in qua.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        let indented = raw.starts_with(' ') || raw.starts_with('-');
        if !indented {
            flush(&section, &mut item);
            if let Some((k, v)) = raw.split_once(':') {
                section = k.trim().to_string();
                let v = v.trim();
                if !v.is_empty() && v != "[]" {
                    top.insert(section.clone(), unquote(v));
                }
            }
            continue;
        }
        let line = raw.trim_start();
        let line = if let Some(rest) = line.strip_prefix("- ") {
            flush(&section, &mut item);
            rest
        } else {
            line
        };
        if let Some((k, v)) = line.split_once(':') {
            item.insert(k.trim().to_string(), unquote(v));
        }
    }
    flush(&section, &mut item);

    let mut keys: u32 = match top.get("Mode").map(|s| s.as_str()) {
        Some("Keys7") => 7,
        _ => 4,
    };
    if top.get("HasScratchKey").map(|v| v == "true").unwrap_or(false) {
        keys += 1;
    }
    if notes.is_empty() {
        return None;
    }
    notes.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
    let get = |k: &str| top.get(k).cloned().unwrap_or_default();
    let clean = |s: String| s.replace(['\r', '\n'], " ");

    let mut out = String::new();
    out.push_str("osu file format v14\n\n[General]\n");
    out.push_str(&format!("AudioFilename: {}\nAudioLeadIn: 0\n", get("AudioFile")));
    out.push_str(&format!("PreviewTime: {}\n", top.get("SongPreviewTime").cloned().unwrap_or_else(|| "-1".into())));
    out.push_str("Countdown: 0\nSampleSet: Soft\nStackLeniency: 0.7\nMode: 3\nLetterboxInBreaks: 0\nSpecialStyle: 0\nWidescreenStoryboard: 0\n\n");
    out.push_str("[Editor]\nDistanceSpacing: 1\nBeatDivisor: 4\nGridSize: 4\nTimelineZoom: 1\n\n");
    out.push_str("[Metadata]\n");
    out.push_str(&format!("Title:{}\nTitleUnicode:{}\n", clean(get("Title")), clean(get("Title"))));
    out.push_str(&format!("Artist:{}\nArtistUnicode:{}\n", clean(get("Artist")), clean(get("Artist"))));
    out.push_str(&format!("Creator:{}\nVersion:{}\n", clean(get("Creator")), clean(get("DifficultyName"))));
    out.push_str(&format!("Source:{}\nTags:{} quaver\n", clean(get("Source")), clean(get("Tags"))));
    out.push_str(&format!("BeatmapID:0\nBeatmapSetID:-1\n\n[Difficulty]\nHPDrainRate:8\nCircleSize:{keys}\nOverallDifficulty:8\nApproachRate:5\nSliderMultiplier:1.4\nSliderTickRate:1\n\n"));
    out.push_str("[Events]\n//Background and Video events\n");
    if let Some(bg) = top.get("BackgroundFile").filter(|b| !b.is_empty()) {
        out.push_str(&format!("0,0,\"{bg}\",0,0\n"));
    }
    out.push_str("\n[TimingPoints]\n");
    if timing.is_empty() {
        timing.push((0.0, 120.0, 4));
    }
    for (t, bpm, sig) in &timing {
        let bpm = if *bpm > 0.0 { *bpm } else { 120.0 };
        out.push_str(&format!("{},{},{},2,0,100,1,0\n", t.round() as i64, 60000.0 / bpm, sig));
    }
    out.push_str("\n\n[HitObjects]\n");
    for (t, lane, end) in &notes {
        let col = (*lane - 1).min(keys - 1);
        let x = ((col as f64 + 0.5) * 512.0 / keys as f64).floor() as i64;
        let t = t.round() as i64;
        let e = end.round() as i64;
        if e > t {
            out.push_str(&format!("{x},192,{t},128,0,{e}:0:0:0:0:\n"));
        } else {
            out.push_str(&format!("{x},192,{t},1,0,0:0:0:0:\n"));
        }
    }
    Some(out)
}

// ---------------------------------------------------------------- writing

fn safe_name(s: &str) -> String {
    let mut out: String = s.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    while out.ends_with('.') || out.ends_with(' ') {
        out.pop();
    }
    let out = out.trim().to_string();
    // short enough that Songs/<pack>/<song>/<file> stays under Windows' path limit
    let out: String = out.chars().take(60).collect();
    let out = out.trim_end_matches(['.', ' ']).to_string();
    if out.is_empty() {
        "Untitled".into()
    } else {
        out
    }
}

// marker format: "v2" then the source id. Sets without "v2" came from
// comp's first importer (raw .osu files) and are imported again.
const MARKER_VERSION: &str = "v2";

/// source ids already imported into a pack (current format), and the
/// folders of old-format imports to replace
fn imported(pack_dir: &Path) -> (HashSet<String>, Vec<(String, PathBuf)>) {
    let mut ids = HashSet::new();
    let mut old = vec![];
    if let Ok(entries) = fs::read_dir(pack_dir) {
        for e in entries.flatten() {
            if let Ok(text) = fs::read_to_string(e.path().join(MARKER)) {
                let mut lines = text.lines();
                match (lines.next(), lines.next()) {
                    (Some(v), Some(id)) if v.trim() == MARKER_VERSION => {
                        ids.insert(id.trim().to_string());
                    }
                    (Some(id), None) => old.push((id.trim().to_string(), e.path())),
                    _ => {}
                }
            }
        }
    }
    (ids, old)
}

/// files of a set folder with their relative names (two levels deep)
fn list_folder(dir: &Path, prefix: &str, depth: u32, out: &mut Vec<(String, PathBuf)>) -> std::io::Result<()> {
    for e in fs::read_dir(dir)?.flatten() {
        let name = format!("{prefix}{}", e.file_name().to_string_lossy());
        let path = e.path();
        if path.is_dir() {
            if depth < 2 {
                list_folder(&path, &format!("{name}/"), depth + 1, out)?;
            }
        } else {
            out.push((name, path));
        }
    }
    Ok(())
}

/// Overall MSD at 1.0x with the port's MinaCalc (comp used dan-calc's
/// MinaCalc 0.75 on the .osu text). Rows at osu!'s note times.
fn overall_msd(c: &Chart) -> Option<f64> {
    use crate::minacalc::{Calc, NoteRow};
    let t0 = c.notes.first()?.time;
    let mut rows: Vec<NoteRow> = vec![];
    for n in &c.notes {
        let time = ((n.time - t0) / 1000.0) as f32;
        let bit = 1u32 << n.col.min(31);
        match rows.last_mut() {
            Some(r) if r.time == time => r.notes |= bit,
            _ => rows.push(NoteRow { notes: bit, time }),
        }
    }
    let keys = c.keys as u32;
    let msd = std::panic::catch_unwind(move || Calc::new().msd(&rows, 1.0, keys)[0]).ok()?;
    (msd.is_finite() && msd > 0.0).then_some(msd as f64)
}

/// claims a new folder (another thread may want the same name)
fn claim_dir(pack: &Path, base: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(pack).map_err(|e| format!("{}: {e}", pack.display()))?;
    for n in 1..1000 {
        let dir = if n == 1 { pack.join(base) } else { pack.join(format!("{base} ({n})")) };
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        }
    }
    Err(format!("no free folder name for {base}"))
}

/// imports one set; returns (charts written, rate copies dropped)
fn import_set(out_root: &Path, job: &SetJob) -> Result<(u32, u32), String> {
    let listing: Vec<(String, PathBuf)> = match &job.files {
        SetFiles::Folder(dir) => {
            let mut out = vec![];
            list_folder(dir, "", 0, &mut out).map_err(|e| format!("{}: {e}", dir.display()))?;
            out
        }
        SetFiles::Store(files) => files.clone(),
    };
    let find = |name: &str| -> Option<&PathBuf> {
        let want = name.replace('\\', "/").to_lowercase();
        listing.iter().find(|(n, _)| n.replace('\\', "/").to_lowercase() == want).map(|(_, p)| p)
    };

    // mania charts only (Quaver charts go through .osu text)
    let mut charts: Vec<Chart> = vec![];
    for (name, path) in &listing {
        if matches!(job.files, SetFiles::Folder(_)) && name.contains('/') {
            continue;
        }
        let lower = name.to_lowercase();
        let text = if lower.ends_with(".osu") {
            read_text(path)
        } else if lower.ends_with(".qua") {
            read_text(path).and_then(|q| qua_to_osu(&q))
        } else {
            None
        };
        if let Some(c) = text.as_deref().and_then(osu::parse_osu) {
            charts.push(c);
        }
    }
    charts.retain(|c| osu::playable(c.keys));
    if charts.is_empty() {
        return Ok((0, 0));
    }
    let dropped = osu::drop_rate_copies(&mut charts) as u32;
    for c in charts.iter_mut() {
        c.msd = overall_msd(c);
    }
    // easiest first, per keymode; notes per second when there's no MSD
    let nps = |c: &Chart| {
        let span = (c.notes.last().unwrap().time - c.notes[0].time).max(1000.0);
        c.notes.len() as f64 * 1000.0 / span
    };
    charts.sort_by(|a, b| a.keys.cmp(&b.keys).then(a.msd.unwrap_or(nps(a)).partial_cmp(&b.msd.unwrap_or(nps(b))).unwrap_or(std::cmp::Ordering::Equal)));

    // one song per audio file (rate copies with their own audio are gone)
    let mut groups: Vec<(String, Vec<Chart>)> = vec![];
    for c in charts {
        let key = osu::group_key(&c);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, g)) => g.push(c),
            None => groups.push((key, vec![c])),
        }
    }
    let pack = out_root.join(job.pack);
    let mut written = 0u32;
    let mut made: Vec<PathBuf> = vec![];
    let result = (|| -> Result<(), String> {
        let is_pack = groups.len() > 1;
        for (_, group) in &groups {
            let first = &group[0];
            let base = if is_pack {
                safe_name(&format!("{} - {}", first.title, osu::strip_rate(&first.version)))
            } else {
                safe_name(&format!("{} - {}", first.artist, first.title))
            };
            let dir = claim_dir(&pack, &base)?;
            made.push(dir.clone());
            // copied under short, safe names: no characters that mean
            // something in .ssc files, and short paths
            let ext = |f: &str| Path::new(f).extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default();
            let mut renamed: Vec<Chart> = group.clone();
            let bg_to = first.background.as_deref().map(|b| format!("bg{}", ext(b))).unwrap_or_default();
            for (from, to) in [(Some(first.audio.clone()), format!("audio{}", ext(&first.audio))), (first.background.clone(), bg_to)] {
                let Some(from) = from.filter(|f| !f.is_empty()) else { continue };
                let Some(src) = find(&from) else { continue };
                fs::copy(src, dir.join(&to)).map_err(|e| format!("{from}: {e}"))?;
                for c in renamed.iter_mut() {
                    if c.audio.eq_ignore_ascii_case(&from) {
                        c.audio = to.clone();
                    }
                    if c.background.as_deref().map(|b| b.eq_ignore_ascii_case(&from)).unwrap_or(false) {
                        c.background = Some(to.clone());
                    }
                }
            }
            let ssc = osu::write_ssc(&renamed, is_pack).ok_or("no chart the game can play")?;
            fs::write(dir.join(format!("{base}.ssc")), ssc).map_err(|e| e.to_string())?;
            fs::write(dir.join(MARKER), format!("{MARKER_VERSION}\n{}\n", job.source_id)).map_err(|e| e.to_string())?;
            written += group.len() as u32;
        }
        Ok(())
    })();
    if let Err(e) = result {
        for d in made {
            let _ = fs::remove_dir_all(d); // no half-written sets
        }
        return Err(e);
    }
    Ok((written, dropped))
}

// ---------------------------------------------------------------- jobs per game

fn lazer_jobs(root: &Path) -> Result<Vec<SetJob>, String> {
    let realm = Realm::open(&root.join("client.realm"))?;
    let store = root.join("files");
    let hashes: HashMap<i64, String> = realm
        .rows(&realm.table("class_File")?, &["Hash"])?
        .into_iter()
        .filter_map(|(k, r)| r.get("Hash").and_then(|v| v.str()).map(|h| (k, h.to_string())))
        .collect();
    let usages: HashMap<i64, (i64, String)> = realm
        .rows(&realm.table("class_RealmNamedFileUsage")?, &["File", "Filename"])?
        .into_iter()
        .map(|(k, r)| {
            let file = r.get("File").map(|v| v.int()).unwrap_or(0);
            let name = r.get("Filename").and_then(|v| v.str()).unwrap_or("").to_string();
            (k, (file, name))
        })
        .collect();
    let sets = realm.rows(&realm.table("class_BeatmapSet")?, &["Files", "DeletePending", "Hash"])?;
    let mut jobs = vec![];
    for (key, row) in sets {
        if row.get("DeletePending").map(|v| v.int()).unwrap_or(0) != 0 {
            continue;
        }
        let mut files = vec![];
        let mut has_osu = false;
        for u in row.get("Files").map(|v| v.list().to_vec()).unwrap_or_default() {
            let Some((file, name)) = usages.get(&u) else { continue };
            let Some(hash) = hashes.get(&(file - 1)) else { continue };
            if hash.len() < 2 {
                continue;
            }
            has_osu |= name.to_lowercase().ends_with(".osu");
            files.push((name.clone(), store.join(&hash[..1]).join(&hash[..2]).join(hash)));
        }
        if !has_osu {
            continue;
        }
        let id = row.get("Hash").and_then(|v| v.str()).filter(|h| !h.is_empty()).map(|h| h.to_string()).unwrap_or_else(|| key.to_string());
        jobs.push(SetJob { pack: "osu!lazer", source_id: format!("lazer:{id}"), files: SetFiles::Store(files) });
    }
    Ok(jobs)
}

fn folder_jobs(songs: &Path, pack: &'static str, prefix: &str, ext: &str) -> Vec<SetJob> {
    let mut jobs = vec![];
    if let Ok(entries) = fs::read_dir(songs) {
        for e in entries.flatten() {
            let path = e.path();
            if !path.is_dir() {
                continue;
            }
            let has = fs::read_dir(&path).map(|it| it.flatten().any(|f| f.file_name().to_string_lossy().to_lowercase().ends_with(ext))).unwrap_or(false);
            if has {
                let id = format!("{prefix}:{}", e.file_name().to_string_lossy());
                jobs.push(SetJob { pack, source_id: id, files: SetFiles::Folder(path) });
            }
        }
    }
    jobs
}

fn run(out_root: PathBuf, known_roots: &[PathBuf], sources: u32) {
    // \\?\ paths: no 260-character limit while writing
    let _ = fs::create_dir_all(&out_root);
    let out_root = fs::canonicalize(&out_root).unwrap_or(out_root);
    update(|p| {
        *p = Progress { running: true, phase: "Looking for maps".into(), ..Default::default() };
    });
    let mut jobs: Vec<SetJob> = vec![];
    if sources & SOURCE_LAZER != 0 {
        if let Some(root) = lazer_root() {
            update(|p| p.phase = "Reading osu!lazer's library".into());
            match lazer_jobs(&root) {
                Ok(j) => jobs.extend(j),
                Err(e) => error(format!("osu!lazer: {e}")),
            }
        }
    }
    if sources & SOURCE_STABLE != 0 {
        if let Some(songs) = stable_songs() {
            jobs.extend(folder_jobs(&songs, "osu!", "osu", ".osu"));
        }
    }
    if sources & SOURCE_QUAVER != 0 {
        for songs in quaver_songs() {
            jobs.extend(folder_jobs(&songs, "Quaver", "quaver", ".qua"));
        }
    }

    let mut done_ids: HashMap<&'static str, HashSet<String>> = HashMap::new();
    let mut old_dirs: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for (pack, _) in GAMES {
        let (ids, old) = imported(&out_root.join(pack));
        let set = done_ids.entry(pack).or_default();
        set.extend(ids);
        for (id, dir) in old {
            old_dirs.entry(id).or_default().push(dir);
        }
        // comp's own imports show in the song list already; its folders are
        // never touched, so its old-format sets aren't replaced here
        for root in known_roots {
            set.extend(imported(&root.join(pack)).0);
        }
    }
    update(|p| {
        p.sets_total = jobs.len() as u32;
        p.phase = "Importing".into();
    });

    // a few sets at once: reading charts and rating them is the slow part
    let next = std::sync::atomic::AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map(|n| n.get() / 2).unwrap_or(2).clamp(1, 4);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some(job) = jobs.get(i) else { break };
                if done_ids.get(job.pack).map(|s| s.contains(&job.source_id)).unwrap_or(false) {
                    update(|p| {
                        p.sets_skipped += 1;
                        p.sets_done += 1;
                    });
                    continue;
                }
                // a set from comp's first importer: replace it
                let replacing = old_dirs.get(&job.source_id);
                if let Some(dirs) = replacing {
                    for d in dirs {
                        let _ = fs::remove_dir_all(d);
                    }
                }
                update(|p| p.phase = format!("Importing from {}", job.pack));
                match import_set(&out_root, job) {
                    Ok((0, _)) => update(|p| p.sets_done += 1), // no mania charts
                    Ok((n, dropped)) => update(|p| {
                        p.sets_imported += 1;
                        p.charts += n;
                        p.rate_copies += dropped;
                        if replacing.is_some() {
                            p.sets_replaced += 1;
                        }
                        p.sets_done += 1;
                    }),
                    Err(e) => {
                        error(format!("{}: {e}", job.pack));
                        update(|p| p.sets_done += 1);
                    }
                }
            });
        }
    });
    update(|p| {
        p.running = false;
        p.finished = true;
        p.phase = "Done".into();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qua_converts_to_mania() {
        let qua = "AudioFile: a.mp3\nMode: Keys4\nTitle: T\nArtist: A\nDifficultyName: Hard\nTimingPoints:\n- StartTime: 0\n  Bpm: 120\nHitObjects:\n- StartTime: 500\n  Lane: 1\n- StartTime: 1000\n  Lane: 4\n  EndTime: 1500\n";
        let osu_text = qua_to_osu(qua).unwrap();
        let c = osu::parse_osu(&osu_text).unwrap();
        assert_eq!(c.keys, 4);
        assert_eq!(c.notes.len(), 2);
        assert_eq!(c.notes[1].col, 3);
        assert_eq!(c.notes[1].end, Some(1500.0));
        assert!(osu::write_ssc(&[c], false).unwrap().contains("#STEPSTYPE:dance-single;"));
    }
}
