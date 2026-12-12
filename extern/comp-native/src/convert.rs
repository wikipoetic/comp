//! Imports mania maps from other games into comp's Songs folder, one pack
//! per game: `osu!lazer`, `osu!` (stable) and `Quaver`.
//!
//! - osu!lazer: beatmap sets are read from `client.realm` (see realm.rs);
//!   their files live in lazer's hashed `files/` store.
//! - osu! stable: the `Songs` folder (or the one set in osu!.<user>.cfg).
//! - Quaver: every Steam library's `Quaver/Songs`; .qua charts are turned
//!   into .osu text, which Etterna loads natively.
//!
//! Only mania charts (osu! Mode 3; all Quaver charts) are imported, with the
//! audio and background they use. Each imported set gets a `.comp-import`
//! file naming its source, so running the import again only adds new sets.
//! The source games' folders are only read.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::realm::Realm;

pub const SOURCE_LAZER: u32 = 1;
pub const SOURCE_STABLE: u32 = 2;
pub const SOURCE_QUAVER: u32 = 4;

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
    pub phase: String,
    pub last_error: String,
    pub found: String,
}

pub static PROGRESS: Mutex<Option<Progress>> = Mutex::new(None);

fn update(f: impl FnOnce(&mut Progress)) {
    if let Ok(mut p) = PROGRESS.lock() {
        f(p.get_or_insert_with(Progress::default));
    }
}

fn error(msg: String) {
    update(|p| {
        p.errors += 1;
        p.last_error = msg;
    });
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

// ---------------------------------------------------------------- .osu helpers

/// key: value pairs of an .osu section, plus the raw [Events] lines
fn osu_field<'a>(text: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut in_section = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_section = l.eq_ignore_ascii_case(&format!("[{section}]"));
            continue;
        }
        if in_section {
            if let Some((k, v)) = l.split_once(':') {
                if k.trim().eq_ignore_ascii_case(key) {
                    return Some(v.trim());
                }
            }
        }
    }
    None
}

fn osu_is_mania(text: &str) -> bool {
    osu_field(text, "General", "Mode").map(|m| m == "3").unwrap_or(false)
}

fn osu_background(text: &str) -> Option<String> {
    let mut in_events = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_events = l.eq_ignore_ascii_case("[Events]");
            continue;
        }
        if in_events && (l.starts_with("0,0,") || l.starts_with("Background,")) {
            if let Some(start) = l.find('"') {
                if let Some(end) = l[start + 1..].find('"') {
                    return Some(l[start + 1..start + 1 + end].to_string());
                }
            }
        }
    }
    None
}

fn read_text(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    Some(String::from_utf8_lossy(bytes).into_owned())
}

// ---------------------------------------------------------------- Quaver

/// Converts a .qua chart to .osu text (OD 8, HP 8), or None if it has no notes.
pub fn qua_to_osu(qua: &str) -> Option<String> {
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
    // Etterna's loader wants all seven sections, [Editor] included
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
    let mut out: String = s
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    while out.ends_with('.') || out.ends_with(' ') {
        out.pop();
    }
    let out = out.trim().to_string();
    let out: String = out.chars().take(90).collect();
    if out.is_empty() { "Untitled".into() } else { out }
}

/// source ids already imported into a pack
fn imported(pack_dir: &Path) -> HashSet<String> {
    let mut ids = HashSet::new();
    if let Ok(entries) = fs::read_dir(pack_dir) {
        for e in entries.flatten() {
            if let Ok(id) = fs::read_to_string(e.path().join(MARKER)) {
                ids.insert(id.trim().to_string());
            }
        }
    }
    ids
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

fn import_set(out_root: &Path, job: &SetJob) -> Result<u32, String> {
    // collect the files: name -> path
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

    // the charts to write (file name, .osu text), mania only
    let mut charts: Vec<(String, String)> = vec![];
    for (name, path) in &listing {
        let lower = name.to_lowercase();
        if matches!(job.files, SetFiles::Folder(_)) && name.contains('/') {
            continue;
        }
        if lower.ends_with(".osu") {
            if let Some(text) = read_text(path) {
                if osu_is_mania(&text) {
                    charts.push((name.rsplit(['/', '\\']).next().unwrap_or(name).to_string(), text));
                }
            }
        } else if lower.ends_with(".qua") {
            if let Some(text) = read_text(path).and_then(|q| qua_to_osu(&q)) {
                let stem = name.rsplit(['/', '\\']).next().unwrap_or(name);
                charts.push((format!("{}.osu", &stem[..stem.len() - 4]), text));
            }
        }
    }
    if charts.is_empty() {
        return Ok(0);
    }

    let first = &charts[0].1;
    let artist = osu_field(first, "Metadata", "Artist").unwrap_or("").to_string();
    let title = osu_field(first, "Metadata", "Title").unwrap_or("").to_string();
    let base = safe_name(&format!("{artist} - {title}"));
    let pack = out_root.join(job.pack);
    let mut dir = pack.join(&base);
    let mut n = 2;
    while dir.exists() {
        dir = pack.join(format!("{base} ({n})"));
        n += 1;
    }
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;

    // audio and backgrounds the charts use
    let mut needed: Vec<String> = vec![];
    for (_, text) in &charts {
        for f in [osu_field(text, "General", "AudioFilename").map(|s| s.to_string()), osu_background(text)]
            .into_iter()
            .flatten()
        {
            if !f.is_empty() && !needed.iter().any(|n| n.eq_ignore_ascii_case(&f)) {
                needed.push(f);
            }
        }
    }
    let result = (|| -> Result<u32, String> {
        for f in &needed {
            if let Some(src) = find(f) {
                let rel = f.replace('\\', "/");
                let dst = dir.join(&rel);
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::copy(src, &dst).map_err(|e| format!("{f}: {e}"))?;
            }
        }
        // short, unique names: long "Artist - Title (Mapper) [Diff]" names
        // would collide once shortened
        for (i, (name, text)) in charts.iter().enumerate() {
            let version = osu_field(text, "Metadata", "Version").unwrap_or("").to_string();
            let label: String = safe_name(if version.is_empty() { name } else { &version }).chars().take(48).collect();
            let file = format!("{:02} {}.osu", i + 1, label.trim());
            fs::write(dir.join(&file), text).map_err(|e| format!("{name}: {e}"))?;
        }
        fs::write(dir.join(MARKER), &job.source_id).map_err(|e| e.to_string())?;
        Ok(charts.len() as u32)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&dir); // no half-written sets
    }
    result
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
        let id = row
            .get("Hash")
            .and_then(|v| v.str())
            .filter(|h| !h.is_empty())
            .map(|h| h.to_string())
            .unwrap_or_else(|| key.to_string());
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
            let has = fs::read_dir(&path)
                .map(|it| it.flatten().any(|f| f.file_name().to_string_lossy().to_lowercase().ends_with(ext)))
                .unwrap_or(false);
            if has {
                let id = format!("{prefix}:{}", e.file_name().to_string_lossy());
                jobs.push(SetJob { pack, source_id: id, files: SetFiles::Folder(path) });
            }
        }
    }
    jobs
}

/// Which sources exist on this PC, as "osu!lazer, osu!, Quaver".
pub fn detect() -> String {
    let mut found = vec![];
    if lazer_root().is_some() {
        found.push("osu!lazer");
    }
    if stable_songs().is_some() {
        found.push("osu!");
    }
    if !quaver_songs().is_empty() {
        found.push("Quaver");
    }
    found.join(", ")
}

pub fn run(out_root: PathBuf, sources: u32) {
    update(|p| {
        *p = Progress { running: true, phase: "Looking for maps".into(), found: detect(), ..Default::default() };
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
    for pack in ["osu!lazer", "osu!", "Quaver"] {
        done_ids.insert(pack, imported(&out_root.join(pack)));
    }
    update(|p| {
        p.sets_total = jobs.len() as u32;
        p.phase = "Importing".into();
    });
    for job in &jobs {
        if done_ids.get(job.pack).map(|s| s.contains(&job.source_id)).unwrap_or(false) {
            update(|p| {
                p.sets_skipped += 1;
                p.sets_done += 1;
            });
            continue;
        }
        update(|p| p.phase = format!("Importing from {}", job.pack));
        match import_set(&out_root, job) {
            Ok(0) => update(|p| p.sets_done += 1), // no mania charts
            Ok(n) => update(|p| {
                p.sets_imported += 1;
                p.charts += n;
                p.sets_done += 1;
            }),
            Err(e) => {
                error(format!("{}: {e}", job.pack));
                update(|p| p.sets_done += 1);
            }
        }
    }
    update(|p| {
        p.running = false;
        p.finished = true;
        p.phase = "Done".into();
    });
}
