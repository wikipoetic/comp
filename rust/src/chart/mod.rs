//! Songs and charts from .ssc / .sm files, loaded the way NotesLoaderSSC /
//! NotesLoaderSM and NoteDataUtil::LoadFromSMNoteDataString do.

pub mod dwi;
pub mod msd;
pub mod osu;
pub mod timing;

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use timing::{beat_to_row, Segment, TimingData};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    Tap,
    /// Hold or roll head; `end_row` is the tail.
    Hold { end_row: i32, roll: bool },
    Mine,
    Lift,
    Fake,
    AutoKeysound,
}

impl NoteKind {
    /// TapNoteType enum value (NoteTypes.h), used by the chartkey.
    pub fn tap_note_type(self) -> u8 {
        match self {
            NoteKind::Tap => 1,
            NoteKind::Hold { .. } => 2,
            NoteKind::Mine => 4,
            NoteKind::Lift => 5,
            NoteKind::AutoKeysound => 7,
            NoteKind::Fake => 8,
        }
    }
    pub fn is_scored_tap(self) -> bool {
        matches!(self, NoteKind::Tap | NoteKind::Hold { .. } | NoteKind::Lift)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub row: i32,
    pub col: u8,
    pub kind: NoteKind,
}

#[derive(Debug, Clone)]
pub struct Chart {
    pub steps_type: String,
    pub difficulty: String,
    pub meter: i32,
    pub description: String,
    pub credit: String,
    pub timing: Option<TimingData>,
    notes_raw: String,
}

#[derive(Debug, Clone)]
pub struct Song {
    pub dir: PathBuf,
    pub file: PathBuf,
    pub title: String,
    pub subtitle: String,
    pub artist: String,
    pub credit: String,
    pub music: Option<PathBuf>,
    pub background: Option<PathBuf>,
    pub banner: Option<PathBuf>,
    pub sample_start: f32,
    pub sample_length: f32,
    pub timing: TimingData,
    pub charts: Vec<Chart>,
}

pub const DIFFICULTY_ORDER: [&str; 6] = ["Beginner", "Easy", "Medium", "Hard", "Challenge", "Edit"];

/// Difficulty names from old .sm files, as OldStyleStringToDifficulty maps them.
pub fn normalize_difficulty(s: &str) -> String {
    let l = s.trim().to_ascii_lowercase();
    let d = match l.as_str() {
        "beginner" => "Beginner",
        "easy" | "basic" | "light" => "Easy",
        "medium" | "another" | "trick" | "standard" | "difficult" => "Medium",
        "hard" | "ssr" | "maniac" | "heavy" => "Hard",
        "challenge" | "smaniac" | "expert" | "oni" => "Challenge",
        "edit" => "Edit",
        _ => return s.trim().to_string(),
    };
    d.to_string()
}

pub fn columns_for(steps_type: &str) -> Option<usize> {
    Some(match steps_type.trim().to_ascii_lowercase().as_str() {
        "dance-single" => 4,
        "dance-double" => 8,
        "dance-solo" => 6,
        "dance-threepanel" => 3,
        "pump-single" => 5,
        "pump-halfdouble" => 6,
        "pump-double" => 10,
        "kb7-single" => 7,
        "be-mu-single" | "beat-single5" => 6,
        "beat-single7" => 8,
        "popn-nine" => 9,
        _ => return None,
    })
}

impl Chart {
    pub fn columns(&self) -> usize {
        columns_for(&self.steps_type).unwrap_or(4)
    }

    pub fn timing<'a>(&'a self, song: &'a Song) -> &'a TimingData {
        self.timing.as_ref().unwrap_or(&song.timing)
    }

    /// Parse the note block (LoadFromSMNoteDataStringWithPlayer). Holds with
    /// no tail are dropped, as Etterna does on load.
    pub fn notes(&self) -> Vec<Note> {
        let tracks = self.columns();
        let mut notes: Vec<Note> = Vec::new();
        // open hold index per column
        let mut open: Vec<Option<usize>> = vec![None; tracks];
        // Etterna loads only the first player's data ('&' splits routine charts).
        let data = self.notes_raw.split('&').next().unwrap_or("");
        let mut m = 0u32;
        for measure in data.split(',') {
            // `split(..., ignore_empty=true)` skips empty measures entirely.
            if measure.is_empty() {
                continue;
            }
            let lines: Vec<&str> = measure
                .split('\n')
                .map(|l| l.trim_matches(|c| c == '\r' || c == '\n' || c == '\t' || c == ' '))
                .filter(|l| !l.is_empty())
                .collect();
            let count = lines.len();
            for (l, line) in lines.iter().enumerate() {
                let pct = l as f32 / count as f32;
                let beat = (m as f32 + pct) * 4.0;
                let row = beat_to_row(beat);
                let mut chars = line.chars().peekable();
                let mut track = 0;
                while track < tracks {
                    let Some(ch) = chars.next() else { break };
                    let kind = match ch {
                        '1' => Some(NoteKind::Tap),
                        '2' => Some(NoteKind::Hold { end_row: i32::MAX, roll: false }),
                        '4' => Some(NoteKind::Hold { end_row: i32::MAX, roll: true }),
                        '3' => {
                            if let Some(idx) = open[track].take() {
                                if let NoteKind::Hold { roll, .. } = notes[idx].kind {
                                    notes[idx].kind = NoteKind::Hold { end_row: row, roll };
                                }
                            }
                            None
                        }
                        'M' => Some(NoteKind::Mine),
                        'K' => Some(NoteKind::AutoKeysound),
                        'L' => Some(NoteKind::Lift),
                        'F' => Some(NoteKind::Fake),
                        _ => None,
                    };
                    if chars.peek() == Some(&'[') {
                        for c in chars.by_ref() {
                            if c == ']' {
                                break;
                            }
                        }
                    }
                    if let Some(kind) = kind {
                        notes.push(Note { row, col: track as u8, kind });
                        if matches!(kind, NoteKind::Hold { .. }) {
                            open[track] = Some(notes.len() - 1);
                        }
                    }
                    track += 1;
                }
            }
            m += 1;
        }
        // Holds whose tail never came are removed.
        notes.retain(|n| !matches!(n.kind, NoteKind::Hold { end_row: i32::MAX, .. }));
        // SetTapNote replaces whatever was at (row, col): keep the last one.
        notes.reverse();
        notes.sort_by_key(|n| (n.row, n.col));
        notes.dedup_by_key(|n| (n.row, n.col));
        notes
    }

    /// Etterna's chartkey (Steps::GenerateChartKey).
    pub fn chart_key(&self, song: &Song) -> String {
        let td = self.timing(song);
        let notes = self.notes();
        let tracks = self.columns();
        let mut k = String::new();
        let mut i = 0;
        while i < notes.len() {
            let row = notes[i].row;
            let mut types = vec![0u8; tracks];
            while i < notes.len() && notes[i].row == row {
                types[notes[i].col as usize] = notes[i].kind.tap_note_type();
                i += 1;
            }
            if !td.is_judgable_at_row(row) {
                continue;
            }
            for t in types {
                k.push_str(&t.to_string());
            }
            let bpm = td.bpm_at_row(row);
            k.push_str(&((bpm + 0.374643_f32) as i32).to_string());
        }
        let mut h = sha1_smol::Sha1::new();
        h.update(k.as_bytes());
        format!("X{}", h.digest())
    }
}

fn parse_segments(s: &str, value_is_beats: bool) -> Vec<Segment> {
    let _ = value_is_beats;
    s.split(',')
        .filter_map(|pair| {
            let (b, v) = pair.split_once('=')?;
            let beat: f32 = b.trim().parse().ok()?;
            let value: f32 = v.trim().parse().ok()?;
            Some(Segment { row: beat_to_row(beat), value })
        })
        .collect()
}

fn apply_timing_tag(td: &mut TimingData, tag: &str, val: &str) -> bool {
    match tag {
        "OFFSET" => td.offset = val.trim().parse().unwrap_or(0.0),
        "BPMS" => td.bpms = parse_segments(val, false),
        "STOPS" | "FREEZES" => td.stops = parse_segments(val, false),
        "DELAYS" => td.delays = parse_segments(val, false),
        "WARPS" => td.warps = parse_segments(val, true),
        "FAKES" => td.fakes = parse_segments(val, true),
        "TIMESIGNATURES" => {
            // SMLoader::ProcessTimeSignatures: beat=num=den, both >= 1.
            td.time_sigs = val
                .split(',')
                .filter_map(|p| {
                    let v: Vec<&str> = p.split('=').map(str::trim).collect();
                    if v.len() < 3 {
                        return None;
                    }
                    let beat: f32 = v[0].parse().ok()?;
                    let (num, den): (i32, i32) = (v[1].parse().ok()?, v[2].parse().ok()?);
                    (beat >= 0.0 && num >= 1 && den >= 1).then(|| (beat_to_row(beat), num, den))
                })
                .collect()
        }
        "LABELS" => {
            td.labels = val
                .split(',')
                .filter_map(|p| {
                    let (b, l) = p.split_once('=')?;
                    Some((beat_to_row(b.trim().parse().ok()?), l.trim().to_string()))
                })
                .collect()
        }
        _ => return false,
    }
    true
}

fn fix_negative_bpms(td: &mut TimingData) {
    // Negative BPMs and stops are old-style warps; Etterna converts them.
    // Drop them here so timing stays monotonic.
    td.bpms.retain(|s| s.value > 0.0);
    td.stops.retain(|s| s.value > 0.0);
}

const AUDIO_EXT: [&str; 5] = ["ogg", "mp3", "wav", "flac", "oga"];
const IMAGE_EXT: [&str; 4] = ["png", "jpg", "jpeg", "bmp"];

fn resolve(dir: &Path, name: &str) -> Option<PathBuf> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let p = dir.join(name);
    if p.is_file() {
        return Some(p);
    }
    // Case-insensitive match, as Windows-made packs often get the case wrong.
    let lower = name.to_lowercase().replace('\\', "/");
    std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok()).find_map(|e| {
        (e.file_name().to_string_lossy().to_lowercase() == lower).then(|| e.path())
    })
}

fn find_by_ext(dir: &Path, exts: &[&str], hint: Option<&str>) -> Option<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .map(|x| exts.contains(&x.to_string_lossy().to_lowercase().as_str()))
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    if let Some(h) = hint {
        if let Some(f) = files.iter().find(|f| f.to_string_lossy().to_lowercase().contains(h)) {
            return Some(f.clone());
        }
    }
    files.into_iter().next()
}

/// The chart file Etterna would load from a song folder: .ssc, then .sm,
/// then .dwi, then the first .osu (an osu! folder loads all its .osu files).
pub fn find_chart_file(dir: &Path) -> Option<PathBuf> {
    let mut ssc = None;
    let mut sm = None;
    let mut dwi = None;
    for e in std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok()) {
        let p = e.path();
        match p.extension().map(|x| x.to_string_lossy().to_lowercase()).as_deref() {
            Some("ssc") if ssc.is_none() => ssc = Some(p),
            Some("sm") if sm.is_none() => sm = Some(p),
            Some("dwi") if dwi.is_none() => dwi = Some(p),
            _ => {}
        }
    }
    ssc.or(sm).or(dwi).or_else(|| osu::files(dir).into_iter().next())
}

impl Song {
    /// Load a song from a folder or a .sm/.ssc file.
    pub fn load(path: &Path) -> Result<Song> {
        let file = if path.is_dir() {
            find_chart_file(path).with_context(|| format!("no .ssc/.sm/.dwi/.osu in {}", path.display()))?
        } else {
            path.to_path_buf()
        };
        let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
        let bytes = std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
        let text = String::from_utf8_lossy(&bytes);
        let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let tags = if ext == "osu" { Vec::new() } else { msd::parse(&text) };
        let mut song = Song {
            dir: dir.clone(),
            file: file.clone(),
            title: String::new(),
            subtitle: String::new(),
            artist: String::new(),
            credit: String::new(),
            music: None,
            background: None,
            banner: None,
            sample_start: 0.0,
            sample_length: 12.0,
            timing: TimingData::default(),
            charts: Vec::new(),
        };
        let mut music_tag = String::new();
        let mut bg_tag = String::new();
        let mut banner_tag = String::new();
        let mut cur: Option<Chart> = None;
        if ext == "dwi" {
            music_tag = dwi::load(&mut song, &tags);
        }
        if ext == "osu" {
            music_tag = osu::load(&mut song, &dir);
        }

        for t in tags.iter().filter(|_| ext != "dwi") {
            let tag = t.name();
            let val = t.params[1..].join(":");
            if ext == "ssc" {
                if tag == "NOTEDATA" {
                    if let Some(c) = cur.take() {
                        song.charts.push(c);
                    }
                    cur = Some(Chart {
                        steps_type: String::new(),
                        difficulty: "Edit".into(),
                        meter: 1,
                        description: String::new(),
                        credit: String::new(),
                        timing: None,
                        notes_raw: String::new(),
                    });
                    continue;
                }
                if let Some(c) = cur.as_mut() {
                    match tag {
                        "STEPSTYPE" => c.steps_type = val.trim().to_string(),
                        "DIFFICULTY" => c.difficulty = normalize_difficulty(&val),
                        "METER" => c.meter = val.trim().parse().unwrap_or(1),
                        "DESCRIPTION" => c.description = val.trim().to_string(),
                        "CREDIT" => c.credit = val.trim().to_string(),
                        "NOTES" | "NOTES2" => {
                            c.notes_raw = t.param(1).to_string();
                            song.charts.push(cur.take().unwrap());
                        }
                        _ => {
                            let mut td = c.timing.clone().unwrap_or_else(|| song.timing.clone());
                            if apply_timing_tag(&mut td, tag, &val) {
                                c.timing = Some(td);
                            }
                        }
                    }
                    continue;
                }
            }
            match tag {
                "TITLE" => song.title = val.trim().to_string(),
                "SUBTITLE" => song.subtitle = val.trim().to_string(),
                "ARTIST" => song.artist = val.trim().to_string(),
                "CREDIT" => song.credit = val.trim().to_string(),
                "MUSIC" => music_tag = val.trim().to_string(),
                "BACKGROUND" => bg_tag = val.trim().to_string(),
                "BANNER" => banner_tag = val.trim().to_string(),
                "SAMPLESTART" => song.sample_start = val.trim().parse().unwrap_or(0.0),
                "SAMPLELENGTH" => song.sample_length = val.trim().parse().unwrap_or(12.0),
                "NOTES" if ext != "ssc" => {
                    // #NOTES:type:description:difficulty:meter:radar:data;
                    if t.params.len() < 7 {
                        continue;
                    }
                    song.charts.push(Chart {
                        steps_type: t.param(1).trim().to_string(),
                        description: t.param(2).trim().to_string(),
                        difficulty: normalize_difficulty(t.param(3)),
                        meter: t.param(4).trim().parse().unwrap_or(1),
                        credit: String::new(),
                        timing: None,
                        notes_raw: t.param(6).to_string(),
                    });
                }
                _ => {
                    apply_timing_tag(&mut song.timing, tag, &val);
                }
            }
        }
        if let Some(c) = cur.take() {
            song.charts.push(c);
        }
        fix_negative_bpms(&mut song.timing);
        song.timing.normalize();
        for c in &mut song.charts {
            if let Some(td) = c.timing.as_mut() {
                fix_negative_bpms(td);
                td.normalize();
            }
        }
        if song.charts.is_empty() {
            bail!("{} has no charts", file.display());
        }
        song.music = resolve(&dir, &music_tag).or_else(|| find_by_ext(&dir, &AUDIO_EXT, None));
        song.background = resolve(&dir, &bg_tag).or_else(|| find_by_ext(&dir, &IMAGE_EXT, Some("bg")));
        song.banner = resolve(&dir, &banner_tag).or_else(|| {
            // no #BANNER: a picture named like a banner ("bn", "banner")
            find_by_ext(&dir, &IMAGE_EXT, Some("bn")).filter(|p| {
                let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                n.contains("bn") || n.contains("banner")
            })
        });
        Ok(song)
    }

    pub fn display_title(&self) -> String {
        if self.subtitle.is_empty() {
            self.title.clone()
        } else {
            format!("{} {}", self.title, self.subtitle)
        }
    }

    /// Pick a chart: by difficulty name if given, else the profile's last
    /// difficulty, else the hardest dance-single.
    pub fn pick_chart(&self, difficulty: Option<&str>, steps_type: &str) -> Option<usize> {
        let cands: Vec<usize> = (0..self.charts.len())
            .filter(|&i| self.charts[i].steps_type.eq_ignore_ascii_case(steps_type))
            .collect();
        if let Some(d) = difficulty {
            let d = normalize_difficulty(d);
            if let Some(&i) = cands.iter().find(|&&i| self.charts[i].difficulty.eq_ignore_ascii_case(&d)) {
                return Some(i);
            }
        }
        cands.into_iter().max_by_key(|&i| {
            let c = &self.charts[i];
            let rank = DIFFICULTY_ORDER.iter().position(|d| *d == c.difficulty).unwrap_or(0);
            (rank, c.meter)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(text: &str) -> Song {
        let dir = std::env::temp_dir().join(format!("etterna-rs-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let f = dir.join(format!("t{}.sm", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::write(&f, text).unwrap();
        Song::load(&f).unwrap()
    }

    #[test]
    fn time_signatures_space_measures() {
        let s = song("#TITLE:T;#OFFSET:0;#BPMS:0=120;#TIMESIGNATURES:0=4=4,8=3=4,14=7=8,x=1;\n#NOTES:\n dance-single:\n :\n Hard:\n 10:\n 0,0,0,0,0:\n1000\n,\n0001\n;\n");
        assert_eq!(s.timing.time_sigs, vec![(0, 4, 4), (384, 3, 4), (672, 7, 8)]);
        let m = s.timing.measure_beats(40.0);
        assert_eq!(&m[..6], &[0.0, 4.0, 8.0, 11.0, 14.0, 28.0]);
    }

    #[test]
    fn parses_sm_notes() {
        let s = song("#TITLE:T;#OFFSET:0;#BPMS:0=120;\n#NOTES:\n dance-single:\n :\n Hard:\n 10:\n 0,0,0,0,0:\n1000\n0200\n0300\n000M\n,\n0001\n0000\n;\n");
        let c = &s.charts[0];
        let n = c.notes();
        assert_eq!(n.len(), 4);
        assert_eq!(n[0], Note { row: 0, col: 0, kind: NoteKind::Tap });
        assert_eq!(n[1].kind, NoteKind::Hold { end_row: 96, roll: false });
        assert_eq!(n[2].kind, NoteKind::Mine);
        assert_eq!(n[3].row, 192);
        assert!((c.timing(&s).time_at_row(192) - 2.0).abs() < 1e-6);
    }
}
