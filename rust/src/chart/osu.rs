//! osu!mania songs (NotesLoaderOSU.cpp). Every .osu file in the folder is a
//! chart of one song. Notes are turned into the SM-style note text the .sm
//! loader stores. The C++ quirks are kept on purpose so chartkeys match:
//! timing points are placed in absolute ms while notes are placed relative
//! to the chart's first note, the song offset comes from the last chart
//! loaded, and inherited timing points become BPM changes.

use super::timing::{Segment, TimingData, ROWS_PER_BEAT};
use super::{Chart, Song, DIFFICULTY_ORDER};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// PrefsManager::LiftsOnOsuHolds (default off; the port has no option for it).
const LIFTS_ON_OSU_HOLDS: bool = false;

type Section = BTreeMap<String, String>;
type Parsed = BTreeMap<String, Section>;

/// SeparateTagsAndContents, byte for byte: `//` starts a comment up to the
/// newline (a single '/' is dropped), '\r' is ignored, a `[` at the start of
/// a line opens a new section.
fn separate(bytes: &[u8]) -> (Vec<String>, Vec<Vec<String>>) {
    let mut tags = Vec::new();
    let mut contents: Vec<Vec<String>> = Vec::new();
    let (mut last, mut comment, mut is_tag, mut is_content) = (0u8, false, false, false);
    let mut tag = Vec::new();
    let mut content: Vec<u8> = Vec::new();
    let s = |v: &[u8]| String::from_utf8_lossy(v).into_owned();
    for (i, &b) in bytes.iter().enumerate() {
        if comment || b == b'\r' {
            if b == b'\n' {
                comment = false;
            }
        } else if b == b'/' {
            if last == b'/' {
                comment = true;
            }
        } else if is_tag {
            if b == b']' {
                tags.push(s(&tag));
                is_tag = false;
                content.clear();
                contents.push(Vec::new());
                is_content = true;
            } else {
                tag.push(b);
            }
        } else if is_content {
            if (b == b'[' && last == b'\n') || i == bytes.len() - 1 {
                if !content.is_empty() {
                    contents.last_mut().unwrap().push(s(&content));
                }
                content.clear();
                is_content = false;
                tag.clear();
                is_tag = true;
            } else if b == b'\n' {
                if !content.is_empty() {
                    contents.last_mut().unwrap().push(s(&content));
                }
                content.clear();
            } else {
                content.push(b);
            }
        } else if b == b'[' {
            tag.clear();
            is_tag = true;
        }
        last = b;
    }
    (tags, contents)
}

/// ParseFileString: section -> tag -> value. Lines without ':' (timing
/// points, hit objects) are keyed by the whole line, so duplicates collapse.
/// Empty unless the file has exactly the 7 usual sections (8 with Colours).
fn parse(bytes: &[u8]) -> Parsed {
    let (sections, contents) = separate(bytes);
    let mut out = Parsed::new();
    let colours = sections.len() == 8 && sections.iter().any(|s| s == "Colours");
    if sections.len() == 7 || colours {
        for (name, lines) in sections.iter().zip(&contents) {
            for line in lines {
                let (tag, value) = match line.find(':') {
                    Some(p) => (&line[..p], &line[p + 1..]),
                    None => (line.as_str(), line.as_str()),
                };
                out.entry(name.clone()).or_default().insert(tag.to_string(), value.to_string());
            }
        }
    }
    out
}

/// std::stoi: leading whitespace, sign, digits; None where it would throw.
fn stoi(s: &str) -> Option<i32> {
    let t = s.trim_start();
    let neg = t.starts_with('-');
    let t = t.strip_prefix(['-', '+']).unwrap_or(t);
    let end = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    let n: i64 = t[..end].parse().ok()?;
    i32::try_from(if neg { -n } else { n }).ok()
}

/// std::stod / std::stof: the longest leading number.
fn stod(s: &str) -> Option<f64> {
    let t = s.trim_start();
    let mut end = 0;
    for i in (1..=t.len()).rev() {
        if t.is_char_boundary(i) && t[..i].parse::<f64>().is_ok() {
            end = i;
            break;
        }
    }
    (end > 0).then(|| t[..end].parse().ok()).flatten()
}

fn get<'a>(p: &'a Parsed, section: &str, tag: &str) -> &'a str {
    p.get(section).and_then(|s| s.get(tag)).map(String::as_str).unwrap_or("")
}

/// MsToNoteRow: the row at `ms`; `td.offset` must be 0.
fn ms_to_row(td: &TimingData, ms: i32) -> i32 {
    let (beat, _, _) = td.beat_at_time(ms as f32 / 1000.0);
    (beat * ROWS_PER_BEAT as f32).abs().round() as i32
}

/// TimingData::AddSegment for a BPM: same row replaces, same BPM as the one
/// in effect is dropped.
fn add_bpm(td: &mut TimingData, row: i32, bpm: f32) {
    if let Some(i) = td.bpms.iter().position(|s| s.row == row) {
        td.bpms[i].value = bpm;
        return;
    }
    if td.bpms.last().map(|s| s.value) == Some(bpm) {
        return;
    }
    td.bpms.push(Segment { row, value: bpm });
}

/// SetMetadata + SetTimingData. `None` where the C++ would throw.
fn set_song_data(p: &Parsed, song: &mut Song) -> Option<String> {
    song.title = get(p, "Metadata", "Title").to_string();
    song.subtitle = get(p, "Metadata", "Version").to_string();
    song.artist = get(p, "Metadata", "Artist").to_string();

    let mut tp: Vec<(i32, f32)> = Vec::new();
    for line in p.get("TimingPoints").into_iter().flat_map(|s| s.keys()) {
        let v: Vec<&str> = line.split(',').collect();
        tp.push((stoi(v[0])?, stod(v.get(1)?)? as f32));
    }
    tp.sort_by_key(|t| t.0);
    let mut bpms: Vec<(i32, f32)> = Vec::new();
    let (mut last_bpm, mut last_offset) = (0f32, -9999);
    for (ms, len) in tp {
        let offset = ms.max(0);
        let bpm = if len > 0.0 {
            last_bpm = 60000.0 / len;
            last_bpm
        } else {
            last_bpm * (len / 100.0).abs()
        };
        if offset == last_offset {
            *bpms.last_mut().unwrap() = (offset, bpm);
        } else {
            bpms.push((offset, bpm));
        }
        last_offset = offset;
    }
    let td = &mut song.timing;
    td.bpms.clear();
    td.offset = 0.0;
    add_bpm(td, 0, bpms.first().map(|b| b.1).unwrap_or(120.0));
    for &(ms, bpm) in &bpms {
        let row = ms_to_row(td, ms);
        if row != 0 {
            add_bpm(td, row, bpm);
        }
    }
    song.sample_start = stod(get(p, "General", "PreviewTime"))? as f32 / 1000.0;
    Some(get(p, "General", "AudioFilename").to_string())
}

/// LoadChartData's steps type for a key count.
fn steps_type(keys: i32) -> Option<&'static str> {
    Some(match keys {
        3 => "dance-threepanel",
        4 => "dance-single",
        5 => "pump-single",
        6 => "dance-solo",
        7 => "kb7-single",
        8 => "dance-double",
        9 => "popn-nine",
        10 => "pump-double",
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Cell {
    Tap,
    Hold(i32),
    Lift,
}

/// NoteData::AddHoldNote: merges with overlapping or touching holds and
/// clears everything it covers, plus whatever sits on its end row.
fn add_hold(track: &mut BTreeMap<i32, Cell>, mut start: i32, mut end: i32) {
    let mut range: Vec<i32> = track.range(start..end).map(|(r, _)| *r).collect();
    if let Some((&r, &Cell::Hold(d))) = track.range(..start).next_back() {
        if r + d + 1 > start {
            range.insert(0, r);
        }
    }
    if let Some(Cell::Hold(_)) = track.get(&end) {
        range.push(end);
    }
    for r in &range {
        if let Some(&Cell::Hold(d)) = track.get(r) {
            start = start.min(*r);
            end = end.max(r + d);
        }
    }
    for r in range {
        track.remove(&r);
    }
    track.remove(&end);
    track.insert(start, Cell::Hold(end - start));
}

/// LoadNoteDataFromParsedData. Returns the note text and the first note's ms.
fn note_data(p: &Parsed, keys: i32, td: &TimingData) -> Option<(String, i32)> {
    let lane = |x: i32| x / (512 / keys);
    let mut taps: Vec<(i32, i32)> = Vec::new();
    let mut holds: Vec<(i32, i32, i32)> = Vec::new();
    for line in p.get("HitObjects")?.keys() {
        let v: Vec<&str> = line.split(',').collect();
        let ty = stoi(v.get(3)?)? as u32;
        if ty == 128 {
            holds.push((stoi(v[2])?, stoi(v.get(5)?)?, stoi(v[0])?));
        } else if ty & 1 == 1 {
            taps.push((stoi(v[2])?, stoi(v[0])?));
        }
    }
    taps.sort_by_key(|t| t.0);
    holds.sort_by_key(|h| h.0);
    let first = match (taps.first(), holds.first()) {
        (Some(t), Some(h)) => t.0.min(h.0),
        (Some(t), None) => t.0,
        (None, Some(h)) => h.0,
        (None, None) => return None,
    };
    let tracks = keys as usize;
    let mut cols: Vec<BTreeMap<i32, Cell>> = vec![BTreeMap::new(); tracks];
    let col = |x: i32| usize::try_from(lane(x)).ok().filter(|&c| c < tracks);
    for &(ms, x) in &taps {
        let row = ms_to_row(td, ms - first);
        if let Some(c) = col(x) {
            cols[c].insert(row, Cell::Tap);
        }
    }
    for &(s, e, x) in &holds {
        let Some(c) = col(x) else { continue };
        let start = ms_to_row(td, s - first);
        let mut end = ms_to_row(td, e - first);
        if end - start > 0 && LIFTS_ON_OSU_HOLDS {
            end -= 1;
        }
        if end <= start {
            cols[c].insert(start, Cell::Tap);
            continue;
        }
        add_hold(&mut cols[c], start, end);
        if LIFTS_ON_OSU_HOLDS {
            cols[c].insert(end + 1, Cell::Lift);
        }
    }
    Some((note_text(&cols), first))
}

/// One 192-row measure block per 4 beats, like a .sm #NOTES body.
fn note_text(cols: &[BTreeMap<i32, Cell>]) -> String {
    let mut grid: Vec<BTreeMap<i32, char>> = vec![BTreeMap::new(); cols.len()];
    for (t, col) in cols.iter().enumerate() {
        for (&row, &cell) in col {
            match cell {
                Cell::Tap => {
                    grid[t].insert(row, '1');
                }
                Cell::Lift => {
                    grid[t].insert(row, 'L');
                }
                Cell::Hold(d) => {
                    grid[t].insert(row, '2');
                    grid[t].insert(row + d, '3');
                }
            }
        }
    }
    const PER: i32 = ROWS_PER_BEAT * 4;
    let last = grid.iter().filter_map(|c| c.keys().next_back().copied()).max().unwrap_or(0);
    let mut text = String::new();
    for m in 0..=last / PER {
        if m > 0 {
            text.push_str(",\n");
        }
        for r in 0..PER {
            for col in &grid {
                text.push(*col.get(&(m * PER + r)).unwrap_or(&'0'));
            }
            text.push('\n');
        }
    }
    text
}

/// The .osu files of a folder, in name order.
pub fn files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("osu")))
        .collect();
    v.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    v
}

/// OsuLoader::LoadFromDir. Fills `song` and returns the AudioFilename.
pub fn load(song: &mut Song, dir: &Path) -> String {
    let mut music = String::new();
    let mut have_timing = false;
    for f in files(dir) {
        let Ok(bytes) = std::fs::read(&f) else { continue };
        let p = parse(&bytes);
        if p.is_empty() {
            continue;
        }
        if !have_timing {
            // only the first readable file sets metadata and timing, mania or not
            match set_song_data(&p, song) {
                Some(m) => music = m,
                None => continue,
            }
            have_timing = true;
        }
        if stoi(get(&p, "General", "Mode")) != Some(3) || !p.contains_key("HitObjects") {
            continue;
        }
        let Some(keys) = stoi(get(&p, "Difficulty", "CircleSize")) else { continue };
        let Some(st) = steps_type(keys) else { continue };
        let n = song.charts.len();
        // MsToNoteRow works with the offset set to 0
        let prev = std::mem::replace(&mut song.timing.offset, 0.0);
        let Some((notes_raw, first)) = note_data(&p, keys, &song.timing) else {
            song.timing.offset = prev;
            continue;
        };
        song.timing.offset = -(first as f32) / 1000.0;
        song.charts.push(Chart {
            steps_type: st.to_string(),
            difficulty: DIFFICULTY_ORDER[n.min(5)].to_string(),
            meter: (n as i32).max(1),
            description: String::new(),
            credit: String::new(),
            timing: None,
            notes_raw,
        });
    }
    music
}

#[cfg(test)]
mod tests {
    use super::*;

    const OSU: &str = "osu file format v14\n\n[General]\nAudioFilename: audio.mp3\nPreviewTime: 5000\nMode: 3\n\n[Editor]\nDistanceSpacing: 1\n\n[Metadata]\nTitle:Song\nArtist:Someone\nVersion:Hard\n\n[Difficulty]\nCircleSize:4\n\n[Events]\n//Background\n0,0,\"bg.jpg\",0,0\n\n[TimingPoints]\n1000,500,4,1,0,100,1,0\n\n[HitObjects]\n64,192,1000,1,0,0:0:0:0:\n192,192,1250,1,0,0:0:0:0:\n320,192,1500,128,0,2000:0:0:0:0:\n448,192,1750,1,0,0:0:0:0:\n";

    #[test]
    fn parses_osu_mania() {
        let p = parse(OSU.as_bytes());
        assert_eq!(get(&p, "Metadata", "Title"), "Song");
        assert_eq!(get(&p, "General", "Mode"), " 3");
        assert_eq!(p["HitObjects"].len(), 4);

        let dir = std::env::temp_dir().join(format!("etterna-rs-osu-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.osu"), OSU).unwrap();
        let s = Song::load(&dir).unwrap();
        assert_eq!(s.title, "Song");
        assert_eq!(s.subtitle, "Hard");
        assert_eq!(s.charts.len(), 1);
        let c = &s.charts[0];
        assert_eq!(c.steps_type, "dance-single");
        assert_eq!((c.difficulty.as_str(), c.meter), ("Beginner", 1));
        // 120 BPM from ms 0, first note at 1000 ms -> offset -1
        assert_eq!(s.timing.offset, -1.0);
        let n = c.notes();
        assert_eq!(n.len(), 4);
        assert_eq!((n[0].row, n[0].col), (0, 0));
        assert_eq!((n[1].row, n[1].col), (24, 1));
        assert_eq!(n[2].kind, super::super::NoteKind::Hold { end_row: 96, roll: false });
        assert_eq!((n[3].row, n[3].col), (72, 3));
        assert!((s.timing.time_at_row(0) - 1.0).abs() < 1e-6);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn hold_merges_and_clears() {
        let mut t = BTreeMap::new();
        t.insert(10, Cell::Tap);
        t.insert(20, Cell::Tap);
        t.insert(30, Cell::Hold(10));
        add_hold(&mut t, 5, 30);
        assert_eq!(t.into_iter().collect::<Vec<_>>(), vec![(5, Cell::Hold(35))]);
        assert_eq!(stoi(" 12.5x"), Some(12));
        assert_eq!(stod("-100.25,"), Some(-100.25));
    }
}
