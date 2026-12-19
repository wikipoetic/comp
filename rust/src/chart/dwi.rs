//! .dwi songs (NotesLoaderDWI.cpp). The step data is turned into the same
//! SM-style note text the .sm loader stores, so notes, chartkeys and
//! judging work the same for both.

use super::msd::MsdValue;
use super::timing::{beat_to_row, Segment};
use super::{Chart, Song};
use std::collections::BTreeMap;

const BEATS_PER_MEASURE: f64 = 4.0;
const ROWS_PER_MEASURE: i32 = 192;

#[derive(Clone, Copy, PartialEq)]
enum Panel {
    L,
    UL,
    D,
    U,
    UR,
    R,
}
use Panel::*;

/// DWIcharToNote: the (up to) two panels a character stands for.
fn char_panels(c: char) -> (Option<Panel>, Option<Panel>) {
    match c {
        '1' => (Some(D), Some(L)),
        '2' => (Some(D), None),
        '3' => (Some(D), Some(R)),
        '4' => (Some(L), None),
        '6' => (Some(R), None),
        '7' => (Some(U), Some(L)),
        '8' => (Some(U), None),
        '9' => (Some(U), Some(R)),
        'A' => (Some(U), Some(D)),
        'B' => (Some(L), Some(R)),
        'C' => (Some(UL), None),
        'D' => (Some(UR), None),
        'E' => (Some(L), Some(UL)),
        'F' => (Some(UL), Some(D)),
        'G' => (Some(UL), Some(U)),
        'H' => (Some(UL), Some(R)),
        'I' => (Some(L), Some(UR)),
        'J' => (Some(D), Some(UR)),
        'K' => (Some(U), Some(UR)),
        'L' => (Some(UR), Some(R)),
        'M' => (Some(UL), Some(UR)),
        _ => (None, None),
    }
}

/// Column of a panel. Like the C++ std::map lookup, a panel the steps type
/// doesn't have lands in column 0 (of that pad).
fn column(steps_type: &str, pad: usize, p: Panel) -> usize {
    let base = pad * 4;
    match steps_type {
        "dance-solo" => match p {
            L => 0,
            UL => 1,
            D => 2,
            U => 3,
            UR => 4,
            R => 5,
        },
        _ => {
            base + match p {
                L => 0,
                D => 1,
                U => 2,
                R => 3,
                _ => 0,
            }
        }
    }
}

fn steps_type_of(mode: &str) -> Option<&'static str> {
    match mode.to_ascii_uppercase().as_str() {
        "SINGLE" => Some("dance-single"),
        "DOUBLE" => Some("dance-double"),
        "SOLO" => Some("dance-solo"),
        _ => None,
    }
}

/// Is192: does a `<` start a 1/192 run (has a 0 before the next `>`)?
fn is_192(s: &[char], mut pos: usize) -> bool {
    while pos < s.len() {
        match s[pos] {
            '>' => return false,
            '0' => return true,
            _ => pos += 1,
        }
    }
    false
}

#[derive(Clone, Copy, PartialEq)]
enum Tap {
    Tap,
    HoldHead,
}

/// ParseNoteData, then written out as SM measures.
fn parse_note_data(steps_type: &str, pads: [&str; 2]) -> String {
    let tracks = super::columns_for(steps_type).unwrap_or(4);
    let mut grid: Vec<BTreeMap<i32, Tap>> = vec![BTreeMap::new(); tracks];
    for (pad, data) in pads.iter().enumerate() {
        if pad == 1 && data.is_empty() {
            continue;
        }
        let s: Vec<char> = data.chars().filter(|c| !matches!(c, '\n' | '\r' | '\t' | ' ')).collect();
        let mut beat = 0.0f64;
        let mut inc = 1.0 / 8.0 * BEATS_PER_MEASURE;
        let mut i = 0;
        let mut set = |col: usize, row: i32, t: Tap| {
            if col < tracks {
                grid[col].insert(row, t);
            }
        };
        while i < s.len() {
            let c = s[i];
            i += 1;
            match c {
                '(' => inc = 1.0 / 16.0 * BEATS_PER_MEASURE,
                '[' => inc = 1.0 / 24.0 * BEATS_PER_MEASURE,
                '{' => inc = 1.0 / 64.0 * BEATS_PER_MEASURE,
                '`' => inc = 1.0 / 192.0 * BEATS_PER_MEASURE,
                ')' | ']' | '}' | '\'' | '>' => inc = 1.0 / 8.0 * BEATS_PER_MEASURE,
                '!' => {}
                _ => {
                    let mut jump = false;
                    if c == '<' {
                        if is_192(&s, i) {
                            inc = 1.0 / 192.0 * BEATS_PER_MEASURE;
                            continue;
                        }
                        jump = true;
                        i += 1;
                    }
                    let row = beat_to_row(beat as f32);
                    i -= 1;
                    loop {
                        let Some(&c) = s.get(i) else { break };
                        i += 1;
                        if jump && c == '>' {
                            break;
                        }
                        let (a, b) = char_panels(c);
                        for p in [a, b].into_iter().flatten() {
                            set(column(steps_type, pad, p), row, Tap::Tap);
                        }
                        if i >= s.len() {
                            break;
                        }
                        if s[i] == '!' {
                            i += 1;
                            let hc = s.get(i).copied().unwrap_or('0');
                            i += 1;
                            let (a, b) = char_panels(hc);
                            for p in [a, b].into_iter().flatten() {
                                set(column(steps_type, pad, p), row, Tap::HoldHead);
                            }
                        }
                        if !jump {
                            break;
                        }
                    }
                    beat += inc;
                }
            }
        }
    }

    // holds end at the next note in their column, which is removed;
    // a hold that never ends is dropped
    let mut out: Vec<BTreeMap<i32, char>> = vec![BTreeMap::new(); tracks];
    for (t, col) in grid.iter().enumerate() {
        let rows: Vec<(i32, Tap)> = col.iter().map(|(r, k)| (*r, *k)).collect();
        let mut skip = std::collections::HashSet::new();
        for (k, &(row, kind)) in rows.iter().enumerate() {
            if skip.contains(&row) {
                continue;
            }
            match kind {
                Tap::Tap => {
                    out[t].insert(row, '1');
                }
                Tap::HoldHead => {
                    if let Some(&(tail, _)) = rows.get(k + 1) {
                        out[t].insert(row, '2');
                        out[t].insert(tail, '3');
                        skip.insert(tail);
                    }
                }
            }
        }
    }

    let last = out.iter().filter_map(|c| c.keys().next_back().copied()).max().unwrap_or(0);
    let measures = last / ROWS_PER_MEASURE + 1;
    let mut text = String::new();
    for m in 0..measures {
        if m > 0 {
            text.push_str(",\n");
        }
        for r in 0..ROWS_PER_MEASURE {
            let row = m * ROWS_PER_MEASURE + r;
            for col in &out {
                text.push(*col.get(&row).unwrap_or(&'0'));
            }
            text.push('\n');
        }
    }
    text
}

/// HHMMSSToSeconds
fn hhmmss(s: &str) -> f32 {
    let parts: Vec<f32> = s.split(':').map(|p| p.trim().parse().unwrap_or(0.0)).collect();
    parts.iter().rev().enumerate().map(|(i, v)| v * 60f32.powi(i as i32)).sum()
}

/// ParseBrokenDWITimestamp
fn broken_timestamp(a: &str, b: &str, c: &str) -> f32 {
    if a.is_empty() {
        return 0.0;
    }
    if b.is_empty() {
        let v: f32 = a.trim().parse().unwrap_or(0.0);
        return if a.contains('.') { v } else { v / 1000.0 };
    }
    if c.is_empty() {
        return hhmmss(&format!("{a}:{b}"));
    }
    hhmmss(&format!("{a}:{b}:{c}"))
}

/// GetMainAndSubTitlesFromFullTitle
fn split_title(full: &str) -> (String, String) {
    for sep in ["\t", " -", " ~", " (", " ["] {
        if let Some(i) = full.find(sep) {
            return (full[..i].to_string(), full[i + 1..].to_string());
        }
    }
    (full.to_string(), String::new())
}

/// Fill `song` from the tags of a .dwi file. Returns the #FILE tag.
pub fn load(song: &mut Song, tags: &[MsdValue]) -> String {
    let mut music = String::new();
    for t in tags {
        if t.params.len() < 2 {
            continue;
        }
        let name = t.name().to_ascii_uppercase();
        let p1 = t.param(1);
        match name.as_str() {
            "FILE" => music = p1.trim().to_string(),
            "TITLE" => {
                let (m, s) = split_title(p1);
                song.title = m.trim().to_string();
                song.subtitle = s.trim().to_string();
            }
            "ARTIST" => song.artist = p1.trim().to_string(),
            "BPM" => {
                let bpm: f32 = p1.trim().parse().unwrap_or(0.0);
                if bpm > 0.0 {
                    song.timing.bpms.retain(|s| s.row != 0);
                    song.timing.bpms.push(Segment { row: 0, value: bpm });
                }
            }
            "GAP" => song.timing.offset = -(p1.trim().parse::<f32>().unwrap_or(0.0) as i32 as f32) / 1000.0,
            "SAMPLESTART" => song.sample_start = broken_timestamp(p1, t.param(2), t.param(3)),
            "SAMPLELENGTH" => {
                let mut l = broken_timestamp(p1, t.param(2), t.param(3));
                if l > 0.0 && l < 1.0 {
                    l *= 1000.0;
                }
                song.sample_length = l;
            }
            "FREEZE" => {
                for e in p1.split(',') {
                    let v: Vec<&str> = e.split('=').collect();
                    if v.len() != 2 {
                        continue;
                    }
                    let row = beat_to_row(v[0].trim().parse::<f32>().unwrap_or(0.0) / 4.0);
                    let secs = v[1].trim().parse::<f32>().unwrap_or(0.0) / 1000.0;
                    song.timing.stops.push(Segment { row, value: secs });
                }
            }
            "CHANGEBPM" | "BPMCHANGE" => {
                for e in p1.split(',') {
                    let v: Vec<&str> = e.split('=').collect();
                    if v.len() != 2 {
                        continue;
                    }
                    let row = beat_to_row(v[0].trim().parse::<f32>().unwrap_or(0.0) / 4.0);
                    let bpm: f32 = v[1].trim().parse().unwrap_or(0.0);
                    if bpm > 0.0 {
                        song.timing.bpms.retain(|s| s.row != row);
                        song.timing.bpms.push(Segment { row, value: bpm });
                    }
                }
            }
            "SINGLE" | "DOUBLE" | "SOLO" => {
                let Some(st) = steps_type_of(&name) else { continue };
                let meter = t.param(2).trim().parse().unwrap_or(1);
                let step2 = if t.params.len() == 5 { t.param(4) } else { "" };
                song.charts.push(Chart {
                    steps_type: st.to_string(),
                    difficulty: super::normalize_difficulty(p1),
                    meter,
                    description: String::new(),
                    credit: String::new(),
                    timing: None,
                    notes_raw: parse_note_data(st, [t.param(3), step2]),
                });
            }
            _ => {}
        }
    }
    song.timing.bpms.sort_by_key(|s| s.row);
    song.timing.stops.sort_by_key(|s| s.row);
    music
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dwi_steps() {
        // 8ths: L, D, jump L+R, then a hold on U released at the next U
        let n = parse_note_data("dance-single", ["4 2 <46> 8!8 0 8", ""]);
        let rows: Vec<&str> = n.lines().filter(|l| !l.starts_with(',')).collect();
        assert_eq!(rows[0], "1000");
        assert_eq!(rows[24], "0100");
        assert_eq!(rows[48], "1001");
        assert_eq!(rows[72], "0020");
        assert_eq!(rows[120], "0030");
    }

    #[test]
    fn title_and_timestamps() {
        assert_eq!(split_title("Song (Remix)"), ("Song".into(), "(Remix)".into()));
        assert_eq!(broken_timestamp("1", "30.5", ""), 90.5);
        assert_eq!(broken_timestamp("1500", "", ""), 1.5);
    }
}
