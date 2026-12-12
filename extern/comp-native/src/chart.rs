//! Charts for the importer: parse osu!mania (.osu) charts, drop rate copies,
//! and write a set as one StepMania .sm file that Etterna loads natively.
//!
//! Why .sm and not the .osu files themselves: Etterna's .osu loader names
//! difficulties by file order, never shows the osu! difficulty name, and
//! shifts notes without shifting BPM changes. Here every chart keeps its
//! osu! difficulty name (the .sm description, shown as the chart name),
//! difficulties are ordered by MSD, and notes land on the exact time osu!
//! has for them.

use std::collections::BTreeMap;

#[derive(Clone)]
pub struct Note {
    pub time: f64, // ms
    pub col: usize,
    pub end: Option<f64>, // hold end, ms
}

#[derive(Clone)]
pub struct Chart {
    pub osu_text: String,
    pub version: String,
    pub keys: usize,
    pub audio: String,
    pub background: Option<String>,
    pub preview_ms: f64,
    pub title: String,
    pub title_unicode: String,
    pub artist: String,
    pub artist_unicode: String,
    pub creator: String,
    /// uninherited timing points: (time ms, ms per beat)
    pub timing: Vec<(f64, f64)>,
    pub notes: Vec<Note>,
    /// overall MSD at 1.0x (from dan-calc), for ordering difficulties
    pub msd: Option<f64>,
}

fn sections(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current = String::new();
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with("//") {
            continue;
        }
        if l.starts_with('[') && l.ends_with(']') {
            current = l[1..l.len() - 1].to_string();
            out.entry(current.clone()).or_default();
        } else if !current.is_empty() {
            out.entry(current.clone()).or_default().push(l.to_string());
        }
    }
    out
}

fn field(sec: &BTreeMap<String, Vec<String>>, section: &str, key: &str) -> Option<String> {
    sec.get(section)?.iter().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim().eq_ignore_ascii_case(key)).then(|| v.trim().to_string())
    })
}

/// a mania chart, or None for other modes / charts without notes
pub fn parse_osu(text: &str) -> Option<Chart> {
    let sec = sections(text);
    if field(&sec, "General", "Mode").as_deref() != Some("3") {
        return None;
    }
    let keys = field(&sec, "Difficulty", "CircleSize")?.parse::<f64>().ok()?.round() as usize;
    if keys == 0 || keys > 18 {
        return None;
    }
    let mut timing = vec![];
    for l in sec.get("TimingPoints").into_iter().flatten() {
        let p: Vec<&str> = l.split(',').map(|s| s.trim()).collect();
        if p.len() < 2 {
            continue;
        }
        let (Ok(t), Ok(bl)) = (p[0].parse::<f64>(), p[1].parse::<f64>()) else { continue };
        // field 7 "uninherited": 1 = a real timing point, 0 = slider velocity
        let uninherited = p.get(6).map(|v| *v != "0").unwrap_or(bl > 0.0);
        if uninherited && bl > 0.0 && bl.is_finite() {
            timing.push((t, bl));
        }
    }
    timing.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    timing.dedup_by(|b, a| (a.0 - b.0).abs() < 0.5 && { a.1 = b.1; true });

    let mut notes = vec![];
    for l in sec.get("HitObjects").into_iter().flatten() {
        let p: Vec<&str> = l.split(',').collect();
        if p.len() < 4 {
            continue;
        }
        let (Ok(x), Ok(t), Ok(kind)) = (p[0].trim().parse::<f64>(), p[2].trim().parse::<f64>(), p[3].trim().parse::<u32>())
        else {
            continue;
        };
        let col = ((x * keys as f64 / 512.0).floor().max(0.0) as usize).min(keys - 1);
        let end = if kind & 128 != 0 {
            p.get(5).and_then(|e| e.split(':').next()).and_then(|e| e.trim().parse::<f64>().ok()).filter(|e| *e > t)
        } else {
            None
        };
        notes.push(Note { time: t, col, end });
    }
    if notes.is_empty() {
        return None;
    }
    notes.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap().then(a.col.cmp(&b.col)));

    let background = sec.get("Events").into_iter().flatten().find_map(|l| {
        if !(l.starts_with("0,0,") || l.starts_with("Background,")) {
            return None;
        }
        let start = l.find('"')?;
        let end = l[start + 1..].find('"')?;
        Some(l[start + 1..start + 1 + end].to_string())
    });
    let get = |s: &str, k: &str| field(&sec, s, k).unwrap_or_default();
    Some(Chart {
        osu_text: text.to_string(),
        version: get("Metadata", "Version"),
        keys,
        audio: get("General", "AudioFilename"),
        background,
        preview_ms: field(&sec, "General", "PreviewTime").and_then(|v| v.parse().ok()).unwrap_or(-1.0),
        title: get("Metadata", "Title"),
        title_unicode: get("Metadata", "TitleUnicode"),
        artist: get("Metadata", "Artist"),
        artist_unicode: get("Metadata", "ArtistUnicode"),
        creator: get("Metadata", "Creator"),
        timing,
        notes,
        msd: None,
    })
}

// ---------------------------------------------------------------- rate copies

/// the rate a difficulty name claims ("1.1x", "x1.2", "(1.05x)"), as
/// mania-tracker's parseNamedRate reads it, for 0.5x to 2.5x
pub fn named_rate(version: &str) -> Option<f64> {
    let v = version.to_lowercase();
    let b = v.as_bytes();
    let is_num = |c: u8| c.is_ascii_digit() || c == b'.' || c == b',';
    let number_at = |i: usize| -> Option<(f64, usize)> {
        // d or d.ddd / d,ddd
        if i >= b.len() || !b[i].is_ascii_digit() {
            return None;
        }
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'.' || b[j] == b',') {
            let mut k = j + 1;
            while k < b.len() && b[k].is_ascii_digit() && k - j <= 3 {
                k += 1;
            }
            if k > j + 1 {
                j = k;
            }
        }
        v[i..j].replace(',', ".").parse::<f64>().ok().map(|n| (n, j))
    };
    for i in 0..b.len() {
        // "1.1x": a number not glued to other digits, then x not followed by a letter
        if (i == 0 || !is_num(b[i - 1])) && b[i].is_ascii_digit() {
            if let Some((n, mut j)) = number_at(i) {
                if j < b.len() && is_num(b[j]) {
                    continue;
                }
                while j < b.len() && b[j] == b' ' {
                    j += 1;
                }
                if j < b.len() && b[j] == b'x' && (j + 1 >= b.len() || !b[j + 1].is_ascii_alphanumeric()) && (0.5..=2.5).contains(&n) {
                    return Some(n);
                }
            }
        }
        // "x1.2"
        if b[i] == b'x' && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) {
            let mut j = i + 1;
            while j < b.len() && b[j] == b' ' {
                j += 1;
            }
            if let Some((n, k)) = number_at(j) {
                if (k >= b.len() || !is_num(b[k])) && (0.5..=2.5).contains(&n) {
                    return Some(n);
                }
            }
        }
    }
    None
}

/// the difficulty name without its rate tag: "Insane 1.0x" -> "Insane"
pub fn strip_rate(version: &str) -> String {
    let Some(rate) = named_rate(version) else { return version.to_string() };
    let mut out = version.to_string();
    for pat in [format!("{rate}x"), format!("{rate:.1}x"), format!("{rate:.2}x"), format!("x{rate}"), format!("x{rate:.1}"), format!("x{rate:.2}")] {
        if let Some(pos) = out.to_lowercase().find(&pat) {
            out.replace_range(pos..pos + pat.len(), "");
            break;
        }
    }
    let cleaned = out.replace("()", "").replace("[]", "");
    let cleaned = cleaned.trim_matches(|c: char| c.is_whitespace() || "-_|:".contains(c)).to_string();
    if cleaned.is_empty() { version.to_string() } else { cleaned }
}

/// note pattern, independent of timing: rate copies share it exactly
fn pattern(c: &Chart) -> Vec<(usize, bool)> {
    c.notes.iter().map(|n| (n.col, n.end.is_some())).collect()
}

/// Drops charts that are rate-changed copies of another chart in the set
/// (same keymode and exactly the same notes, only faster or slower). The
/// kept one is the 1.0x chart (no rate in its name or "1.0x"), else the one
/// closest to 1.0x. Returns how many were dropped.
pub fn drop_rate_copies(charts: &mut Vec<Chart>) -> usize {
    let mut groups: BTreeMap<(usize, Vec<(usize, bool)>), Vec<usize>> = BTreeMap::new();
    for (i, c) in charts.iter().enumerate() {
        groups.entry((c.keys, pattern(c))).or_default().push(i);
    }
    let mut drop = vec![false; charts.len()];
    for (_, idx) in groups {
        if idx.len() < 2 {
            continue;
        }
        let distance = |i: usize| (named_rate(&charts[i].version).unwrap_or(1.0) - 1.0).abs();
        let keep = *idx
            .iter()
            .min_by(|a, b| distance(**a).partial_cmp(&distance(**b)).unwrap().then(a.cmp(b)))
            .unwrap();
        for i in idx {
            if i != keep {
                drop[i] = true;
            }
        }
    }
    // a chart named as another rate ("x1.2") goes too when the set has
    // normal charts: rates are picked in game, not stored as difficulties
    let is_rate = |c: &Chart| named_rate(&c.version).map(|r| (r - 1.0).abs() > 0.001).unwrap_or(false);
    let has_normal = charts.iter().enumerate().any(|(i, c)| !drop[i] && !is_rate(c));
    if has_normal {
        for (i, c) in charts.iter().enumerate() {
            if is_rate(c) {
                drop[i] = true;
            }
        }
    }
    let before = charts.len();
    let mut i = 0;
    charts.retain(|_| {
        let keep = !drop[i];
        i += 1;
        keep
    });
    before - charts.len()
}

// ---------------------------------------------------------------- .sm writing

/// keymodes Etterna can play
pub fn playable(keys: usize) -> bool {
    steps_type(keys).is_some()
}

fn steps_type(keys: usize) -> Option<&'static str> {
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

const ROWS_PER_BEAT: i64 = 48;

/// Etterna's grid for a chart: BPM changes on rows, an offset, and where
/// each note row falls. Notes are placed on the row nearest their osu! time
/// under the timing Etterna will actually use.
struct Grid {
    offset_ms: f64,
    segments: Vec<(i64, f64)>, // (row, ms per beat)
}

impl Grid {
    /// `subdivide`: grid rows per real beat are 48 x this, for charts whose
    /// notes aren't snapped to 1/48 of a beat
    fn new(timing: &[(f64, f64)], first_note: f64, subdivide: f64) -> Grid {
        let mut timing: Vec<(f64, f64)> = timing.to_vec();
        if timing.is_empty() {
            timing.push((0.0, 500.0));
        }
        // BPM gimmicks (stops faked with extreme BPMs) can't be put on a
        // grid: use the BPM that lasts longest for the whole chart
        if timing.iter().any(|t| t.1 < 50.0 || t.1 > 3000.0) {
            let mut longest = (0.0f64, timing[0].1);
            for w in timing.windows(2) {
                let d = w[1].0 - w[0].0;
                if d > longest.0 && (50.0..=3000.0).contains(&w[0].1) {
                    longest = (d, w[0].1);
                }
            }
            let bl = if (50.0..=3000.0).contains(&longest.1) { longest.1 } else { 500.0 };
            timing = vec![(timing[0].0, bl)];
        }
        for t in timing.iter_mut() {
            t.1 /= subdivide;
        }
        // beat 0 must come before the first note
        let (mut t0, bl0) = timing[0];
        if first_note < t0 {
            let n = ((t0 - first_note) / bl0).ceil() + 1.0;
            t0 -= n * bl0;
        }
        let mut segments = vec![(0i64, bl0)];
        let mut beat_ms = t0; // Etterna's time at the current segment start
        let mut row = 0i64;
        let mut bl = bl0;
        for &(t, next_bl) in timing.iter().skip(1) {
            let r = row + (((t - beat_ms) / bl) * ROWS_PER_BEAT as f64).round() as i64;
            if r <= row {
                segments.last_mut().unwrap().1 = next_bl;
                bl = next_bl;
                continue;
            }
            beat_ms += (r - row) as f64 / ROWS_PER_BEAT as f64 * bl;
            row = r;
            bl = next_bl;
            segments.push((row, bl));
        }
        Grid { offset_ms: t0, segments }
    }

    /// the row Etterna will play closest to `ms`
    fn row_at(&self, ms: f64) -> i64 {
        let mut seg_ms = self.offset_ms;
        for i in 0..self.segments.len() {
            let (row, bl) = self.segments[i];
            let next = self.segments.get(i + 1);
            let end_ms = next.map(|(r, _)| seg_ms + (r - row) as f64 / ROWS_PER_BEAT as f64 * bl);
            if end_ms.map(|e| ms < e).unwrap_or(true) {
                return row + (((ms - seg_ms) / bl) * ROWS_PER_BEAT as f64).round() as i64;
            }
            seg_ms = end_ms.unwrap();
        }
        0
    }

    /// Etterna's time (ms) of a row
    fn time_at(&self, row: i64) -> f64 {
        let mut seg_ms = self.offset_ms;
        for i in 0..self.segments.len() {
            let (start, bl) = self.segments[i];
            match self.segments.get(i + 1) {
                Some((next, _)) if row >= *next => {
                    seg_ms += (next - start) as f64 / ROWS_PER_BEAT as f64 * bl;
                }
                _ => return seg_ms + (row - start) as f64 / ROWS_PER_BEAT as f64 * bl,
            }
        }
        seg_ms
    }

    /// share of note times (starts and ends) within `ms` of where they play
    fn fit(&self, chart: &Chart, ms: f64) -> f64 {
        let mut total = 0usize;
        let mut good = 0usize;
        for n in &chart.notes {
            for t in std::iter::once(n.time).chain(n.end) {
                total += 1;
                if (self.time_at(self.row_at(t)) - t).abs() <= ms {
                    good += 1;
                }
            }
        }
        if total == 0 { 1.0 } else { good as f64 / total as f64 }
    }

    /// the grid for a chart: the normal one (48 rows a beat) if its notes are
    /// snapped to it, else finer ones until notes land within 1 ms (osu!
    /// stores whole milliseconds, so that's as exact as the source)
    fn for_chart(chart: &Chart) -> Grid {
        let first = chart.notes[0].time;
        let mut last = None;
        for k in [1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0] {
            let g = Grid::new(&chart.timing, first, k);
            if g.fit(chart, 1.0) >= 0.995 {
                return g;
            }
            last = Some(g);
        }
        last.unwrap()
    }

    fn bpms(&self) -> String {
        self.segments
            .iter()
            .map(|(row, bl)| format!("{:.6}={:.6}", *row as f64 / ROWS_PER_BEAT as f64, 60000.0 / bl))
            .collect::<Vec<_>>()
            .join(",\n")
    }
}

/// the chart's real BPM (range), whatever grid it is written on
fn display_bpm(c: &Chart) -> String {
    let bpms: Vec<f64> = c.timing.iter().map(|(_, bl)| 60000.0 / bl).filter(|b| b.is_finite() && *b > 0.0).collect();
    if bpms.is_empty() {
        return "*".into();
    }
    let lo = bpms.iter().cloned().fold(f64::MAX, f64::min);
    let hi = bpms.iter().cloned().fold(f64::MIN, f64::max);
    if (hi - lo).abs() < 0.01 { format!("{lo:.3}") } else { format!("{lo:.3}:{hi:.3}") }
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn note_block(chart: &Chart, grid: &Grid) -> String {
    // row -> one char per column
    let mut rows: BTreeMap<i64, Vec<u8>> = BTreeMap::new();
    let keys = chart.keys;
    let mut busy_until: Vec<i64> = vec![-1; keys]; // a hold occupies its column
    let put = |rows: &mut BTreeMap<i64, Vec<u8>>, row: i64, col: usize, c: u8| -> bool {
        let line = rows.entry(row).or_insert_with(|| vec![b'0'; keys]);
        if line[col] != b'0' {
            return false;
        }
        line[col] = c;
        true
    };
    for n in &chart.notes {
        let row = grid.row_at(n.time).max(0);
        if row <= busy_until[n.col] {
            continue; // inside a hold on this column
        }
        match n.end {
            Some(end) => {
                let end_row = grid.row_at(end).max(row + 1);
                if put(&mut rows, row, n.col, b'2') {
                    put(&mut rows, end_row, n.col, b'3');
                    busy_until[n.col] = end_row;
                }
            }
            None => {
                put(&mut rows, row, n.col, b'1');
            }
        }
    }
    let last = rows.keys().next_back().copied().unwrap_or(0);
    let per_measure = 4 * ROWS_PER_BEAT; // 192
    let measures = last / per_measure + 1;
    let empty = "0".repeat(keys);
    let mut out = String::new();
    for m in 0..measures {
        let start = m * per_measure;
        let in_measure: Vec<(&i64, &Vec<u8>)> = rows.range(start..start + per_measure).collect();
        // fewest lines that still hit every note row
        let mut step = per_measure;
        for (r, _) in &in_measure {
            step = gcd(step, *r - start);
        }
        if step == 0 {
            step = per_measure;
        }
        let lines = per_measure / step;
        for l in 0..lines {
            let r = start + l * step;
            match rows.get(&r) {
                Some(line) => out.push_str(std::str::from_utf8(line).unwrap()),
                None => out.push_str(&empty),
            }
            out.push('\n');
        }
        out.push_str(if m + 1 < measures { ",\n" } else { ";\n" });
    }
    out
}

fn sm_escape(s: &str) -> String {
    // ; : # end or start tags, and // starts a comment in .sm/.ssc files
    let mut out = s.replace([';', ':', '#', '\\'], " ").replace(['\r', '\n'], " ");
    while out.contains("//") {
        out = out.replace("//", "/");
    }
    out.trim().to_string()
}

const DIFFICULTIES: [&str; 5] = ["Beginner", "Easy", "Medium", "Hard", "Challenge"];

/// One .ssc for the charts of a set that share an audio file, easiest
/// first. Each chart keeps its own timing (osu! difficulties of one set can
/// differ slightly), is named after its osu! difficulty, and per keymode the
/// easiest five get Beginner..Challenge and any more are Edits.
pub fn write_ssc(charts: &[Chart], song_from_difficulty: bool) -> Option<String> {
    let first = charts.first()?;
    // a beatmap set that is really a pack (one song per difficulty): the
    // difficulty name is the song, the set title goes in the subtitle
    let diff_title = strip_rate(&first.version);
    let title = if song_from_difficulty {
        &diff_title
    } else if first.title_unicode.is_empty() {
        &first.title
    } else {
        &first.title_unicode
    };
    let artist = if first.artist_unicode.is_empty() { &first.artist } else { &first.artist_unicode };
    let mut creators: Vec<String> = vec![];
    for c in charts {
        if !c.creator.is_empty() && !creators.contains(&c.creator) {
            creators.push(c.creator.clone());
        }
    }
    let song_grid = Grid::for_chart(first);
    let mut out = String::new();
    out.push_str("#VERSION:0.83;\n");
    out.push_str(&format!("#TITLE:{};\n", sm_escape(title)));
    if !song_from_difficulty && first.title != *title {
        out.push_str(&format!("#TITLETRANSLIT:{};\n", sm_escape(&first.title)));
    }
    if song_from_difficulty {
        out.push_str(&format!("#SUBTITLE:{};\n", sm_escape(&first.title)));
    } else {
        out.push_str("#SUBTITLE:;\n");
    }
    out.push_str(&format!("#ARTIST:{};\n", sm_escape(artist)));
    if first.artist != *artist {
        out.push_str(&format!("#ARTISTTRANSLIT:{};\n", sm_escape(&first.artist)));
    }
    out.push_str(&format!("#CREDIT:{};\n", sm_escape(&creators.join(", "))));
    out.push_str(&format!("#MUSIC:{};\n", first.audio));
    if let Some(bg) = &first.background {
        out.push_str(&format!("#BACKGROUND:{};\n", bg));
    }
    let preview = if first.preview_ms >= 0.0 { first.preview_ms / 1000.0 } else { 30.0 };
    out.push_str(&format!("#SAMPLESTART:{preview:.3};\n#SAMPLELENGTH:15.000;\n#SELECTABLE:YES;\n"));
    out.push_str(&format!(
        "#OFFSET:{:.6};\n#BPMS:{};\n#STOPS:;\n#DISPLAYBPM:{};\n\n",
        -song_grid.offset_ms / 1000.0,
        song_grid.bpms(),
        display_bpm(first)
    ));

    let mut per_keymode: BTreeMap<usize, usize> = BTreeMap::new();
    let mut any = false;
    for c in charts {
        let Some(st) = steps_type(c.keys) else { continue };
        let i = per_keymode.entry(c.keys).or_insert(0);
        let diff = DIFFICULTIES.get(*i).copied().unwrap_or("Edit");
        let meter = c.msd.map(|m| m.round().max(1.0) as i64).unwrap_or(*i as i64 + 1);
        *i += 1;
        let name = sm_escape(&strip_rate(&c.version));
        let grid = Grid::for_chart(c);
        out.push_str(&format!(
            "//---------------{st} - {name}----------------\n// comp: MinaCalc 0.75 MSD {}\n#NOTEDATA:;\n#CHARTNAME:{name};\n#STEPSTYPE:{st};\n#DESCRIPTION:{name};\n#CHARTSTYLE:;\n#DIFFICULTY:{diff};\n#METER:{meter};\n#CREDIT:{};\n#OFFSET:{:.6};\n#BPMS:{};\n#STOPS:;\n#DISPLAYBPM:{};\n#NOTES:\n",
            c.msd.map(|m| format!("{m:.4}")).unwrap_or_else(|| "-".into()),
            sm_escape(&c.creator),
            -grid.offset_ms / 1000.0,
            grid.bpms(),
            display_bpm(c)
        ));
        out.push_str(&note_block(c, &grid));
        out.push('\n');
        any = true;
    }
    any.then_some(out)
}

/// charts that can share one file: the same audio
pub fn group_key(c: &Chart) -> String {
    c.audio.to_lowercase()
}
