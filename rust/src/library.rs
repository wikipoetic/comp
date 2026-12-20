//! The song library for song select. Folders are listed at once; titles,
//! artists and charts load on a background thread and are cached in
//! %LOCALAPPDATA%\etterna-rs\songs.tsv (never inside the game install),
//! keyed by chart file and its modified time.

use crate::chart::{self, Song};
use crate::config::{self, GameConfig};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone)]
pub struct ChartMeta {
    pub steps_type: String,
    pub difficulty: String,
    pub meter: i32,
    pub key: String,
    /// MSD at 0.7x..2.0x, 8 skillsets each (empty when unknown)
    pub msd: Vec<[f32; 8]>,
    /// seconds at 1.0x, first to last note
    pub length: f32,
}

impl ChartMeta {
    /// Steps::GetMSD: skillset `ss` (0 = overall) at `rate`, lerped between
    /// the cached tenths.
    pub fn msd_at(&self, rate: f32, ss: usize) -> f32 {
        msd_at(&self.msd, rate, ss)
    }
}

pub fn msd_at(table: &[[f32; 8]], rate: f32, ss: usize) -> f32 {
    if table.len() < 14 {
        return 0.0;
    }
    let rate = rate.clamp(0.7, 2.0);
    let idx = ((rate * 10.0) as i32 - 7).clamp(0, 13) as usize;
    let prop = (rate * 10.0).rem_euclid(1.0);
    if prop < 1e-4 || idx == 13 {
        return table[idx][ss];
    }
    table[idx][ss] + (table[idx + 1][ss] - table[idx][ss]) * prop
}

/// MSD tables from the game's Cache/cache.db by chartkey (read-only),
/// read once: the table has no index on CHARTKEY.
pub struct MsdSource {
    cached: HashMap<String, Vec<[f32; 8]>>,
    calc: crate::minacalc::Calc,
}

impl MsdSource {
    pub fn new(cfg: &GameConfig) -> Self {
        let mut cached = HashMap::new();
        let db_path = cfg.game_dir.join("Cache").join("cache.db");
        let uri = format!("file:{}?mode=ro&immutable=1", db_path.display().to_string().replace('\\', "/"));
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        if let Some(db) = db_path.exists().then(|| rusqlite::Connection::open_with_flags(&uri, flags).ok()).flatten() {
            if let Ok(mut st) = db.prepare("SELECT CHARTKEY, MSD FROM steps WHERE MSD IS NOT NULL AND CHARTKEY IS NOT NULL") {
                if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                    for (key, msd) in rows.flatten() {
                        let v: Vec<f32> = msd.split(':').flat_map(|r| r.split(',')).filter_map(|v| v.trim().parse().ok()).collect();
                        if v.len() == 14 * 8 {
                            cached.insert(key, v.chunks_exact(8).map(|c| c.try_into().unwrap()).collect());
                        }
                    }
                }
            }
        }
        MsdSource { cached, calc: crate::minacalc::Calc::new() }
    }

    fn cached(&self, key: &str) -> Option<Vec<[f32; 8]>> {
        self.cached.get(key).cloned()
    }

    /// The chart's MSD table: the game's cache, else computed.
    pub fn table(&mut self, song: &Song, chart: &chart::Chart, key: &str) -> Vec<[f32; 8]> {
        if let Some(t) = self.cached(key) {
            return t;
        }
        let Some(kc) = chart::columns_for(&chart.steps_type) else { return Vec::new() };
        let rows = crate::minacalc::note_rows(chart, song);
        // a fresh calc per chart: pattern state must not carry over
        self.calc = crate::minacalc::Calc::new();
        self.calc.msd_all_rates(&rows, kc as u32).into_iter().map(|a| a[..8].try_into().unwrap()).collect()
    }

    pub fn meta(&mut self, song: &Song) -> SongMeta {
        let mut m = meta_of(song);
        for (c, cm) in song.charts.iter().zip(m.charts.iter_mut()) {
            cm.msd = self.table(song, c, &cm.key);
        }
        m
    }
}

#[derive(Debug, Clone)]
pub struct SongMeta {
    pub title: String,
    pub artist: String,
    pub charts: Vec<ChartMeta>,
    pub banner: Option<PathBuf>,
    pub subtitle: String,
    pub credit: String,
    /// slowest and fastest BPM
    pub bpm: (f32, f32),
}

impl SongMeta {
    /// The title on its own, for looks that show the subtitle under it.
    pub fn main_title(&self) -> &str {
        let t = self.title.strip_suffix(self.subtitle.as_str()).unwrap_or(&self.title).trim_end();
        if t.is_empty() { &self.title } else { t }
    }

    pub fn playable(&self, steps_types: &[&str]) -> bool {
        self.charts.iter().any(|c| steps_types.iter().any(|st| c.steps_type.eq_ignore_ascii_case(st)))
    }
}

#[derive(Debug, Clone)]
pub struct SongEntry {
    pub pack: String,
    pub folder: String,
    pub dir: PathBuf,
    /// None until loaded; Some(Err) when the folder has no loadable chart.
    pub meta: Option<Result<SongMeta, String>>,
    /// lowercase "pack/folder title artist" for search
    pub hay: String,
}

impl SongEntry {
    pub fn title(&self) -> &str {
        match &self.meta {
            Some(Ok(m)) if !m.title.is_empty() => &m.title,
            _ => &self.folder,
        }
    }
    pub fn artist(&self) -> &str {
        match &self.meta {
            Some(Ok(m)) => &m.artist,
            _ => "",
        }
    }
}

pub struct Library {
    pub packs: Vec<String>,
    pub songs: Vec<SongEntry>,
    /// pack index -> song indices
    pub by_pack: Vec<Vec<usize>>,
    rx: Receiver<(usize, Result<SongMeta, String>)>,
    tx: Sender<(usize, Result<SongMeta, String>)>,
    pub loaded: usize,
}

static SONGS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("etterna-rs").join("songs3.tsv"))
}

fn mtime(p: &Path) -> u64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r', '|', ';'], " ")
}

fn encode(file: &Path, mt: u64, m: &SongMeta) -> String {
    let charts: Vec<String> = m
        .charts
        .iter()
        .map(|c| {
            let msd: Vec<String> = c.msd.iter().flatten().map(|v| format!("{v:.3}")).collect();
            format!("{}|{}|{}|{}|{}", clean(&c.steps_type), clean(&c.difficulty), c.meter, c.key, msd.join(","))
        })
        .collect();
    let banner = m.banner.as_ref().map(|b| b.display().to_string()).unwrap_or_default();
    let lengths: Vec<String> = m.charts.iter().map(|c| format!("{:.2}", c.length)).collect();
    let more = format!("{}|{}|{:.3}|{:.3}|{}", clean(&m.subtitle), clean(&m.credit), m.bpm.0, m.bpm.1, lengths.join(","));
    format!("{}\t{mt}\t{}\t{}\t{}\t{}\t{more}", file.display(), clean(&m.title), clean(&m.artist), charts.join(";"), banner.replace('\t', " "))
}

/// A cached song. One written before subtitles were kept comes back with
/// modified time 0, so it's read again, but its MSDs needn't be.
fn decode(line: &str) -> Option<(String, u64, SongMeta)> {
    let mut it = line.split('\t');
    let file = it.next()?.to_string();
    let mt = it.next()?.parse().ok()?;
    let title = it.next()?.to_string();
    let artist = it.next()?.to_string();
    let mut charts: Vec<ChartMeta> = it
        .next()
        .unwrap_or("")
        .split(';')
        .filter(|s| !s.is_empty())
        .filter_map(|c| {
            let mut p = c.split('|');
            let (steps_type, difficulty, meter) = (p.next()?.into(), p.next()?.into(), p.next()?.parse().ok()?);
            let key = p.next()?.to_string();
            let v: Vec<f32> = p.next().unwrap_or("").split(',').filter_map(|v| v.parse().ok()).collect();
            let msd = if v.len() == 112 { v.chunks_exact(8).map(|c| c.try_into().unwrap()).collect() } else { Vec::new() };
            Some(ChartMeta { steps_type, difficulty, meter, key, msd, length: 0.0 })
        })
        .collect();
    let banner = it.next().filter(|b| !b.is_empty()).map(PathBuf::from);
    let Some(more) = it.next() else {
        return Some((file, 0, SongMeta { title, artist, charts, banner, subtitle: String::new(), credit: String::new(), bpm: (0.0, 0.0) }));
    };
    let mut p = more.split('|');
    let (subtitle, credit) = (p.next()?.to_string(), p.next()?.to_string());
    let bpm = (p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    for (c, l) in charts.iter_mut().zip(p.next()?.split(',')) {
        c.length = l.parse().unwrap_or(0.0);
    }
    Some((file, mt, SongMeta { title, artist, charts, banner, subtitle, credit, bpm }))
}

pub fn meta_of(song: &Song) -> SongMeta {
    SongMeta {
        title: song.display_title(),
        artist: song.artist.clone(),
        charts: song
            .charts
            .iter()
            .map(|c| {
                let td = c.timing(song);
                let notes = c.notes();
                let mut rows = notes.iter().filter(|n| n.kind.is_scored_tap()).map(|n| n.row);
                let first = rows.next();
                let length = first.map_or(0.0, |f| td.time_at_row(rows.last().unwrap_or(f)) - td.time_at_row(f));
                ChartMeta { steps_type: c.steps_type.clone(), difficulty: c.difficulty.clone(), meter: c.meter, key: c.chart_key(song), msd: Vec::new(), length }
            })
            .collect(),
        banner: song.banner.clone(),
        subtitle: song.subtitle.clone(),
        credit: song.credit.clone(),
        bpm: song.timing.min_max_bpm(),
    }
}

impl Library {
    /// List every song folder now and start loading their metadata.
    /// Songs the last scan found, for screens without the library at hand.
    pub fn song_count() -> usize {
        SONGS.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn scan(cfg: &GameConfig) -> Library {
        let mut packs: Vec<String> = Vec::new();
        let mut by_pack: Vec<Vec<usize>> = Vec::new();
        let mut songs = Vec::new();
        let mut pack_ix: HashMap<String, usize> = HashMap::new();
        for root in cfg.song_dirs() {
            for pack in config::list_dirs(&root) {
                let pi = *pack_ix.entry(pack.to_lowercase()).or_insert_with(|| {
                    packs.push(pack.clone());
                    by_pack.push(Vec::new());
                    packs.len() - 1
                });
                for folder in config::list_dirs(&root.join(&pack)) {
                    let dir = root.join(&pack).join(&folder);
                    by_pack[pi].push(songs.len());
                    songs.push(SongEntry { hay: format!("{pack}/{folder}").to_lowercase(), pack: pack.clone(), folder, dir, meta: None });
                }
            }
        }
        // sort packs by name, keeping indices straight
        let mut order: Vec<usize> = (0..packs.len()).collect();
        order.sort_by_key(|&i| packs[i].to_lowercase());
        let packs2 = order.iter().map(|&i| packs[i].clone()).collect();
        let by_pack2 = order.iter().map(|&i| by_pack[i].clone()).collect();

        let dirs: Vec<PathBuf> = songs.iter().map(|s| s.dir.clone()).collect();
        let (tx, rx) = channel();
        let tx_keep = tx.clone();
        let cfg_t = cfg.clone();
        std::thread::spawn(move || {
            let mut msd = MsdSource::new(&cfg_t);
            let cache_file = cache_path();
            let mut cache: HashMap<String, (u64, SongMeta)> = HashMap::new();
            if let Some(text) = cache_file.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
                for line in text.lines() {
                    if let Some((f, mt, m)) = decode(line) {
                        if mt == 0 {
                            msd.cached.extend(m.charts.iter().filter(|c| !c.msd.is_empty()).map(|c| (c.key.clone(), c.msd.clone())));
                        }
                        cache.insert(f, (mt, m));
                    }
                }
            }
            let mut out_lines = Vec::new();
            let mut dirty = false;
            for (i, dir) in dirs.iter().enumerate() {
                let Some(file) = chart::find_chart_file(dir) else {
                    if tx.send((i, Err("no .sm/.ssc".into()))).is_err() {
                        return;
                    }
                    continue;
                };
                let mt = mtime(&file);
                let key = file.display().to_string();
                let meta = match cache.get(&key) {
                    Some((cm, m)) if *cm == mt => Ok(m.clone()),
                    _ => {
                        dirty = true;
                        Song::load(&file).map(|s| msd.meta(&s)).map_err(|e| format!("{e:#}"))
                    }
                };
                if let Ok(m) = &meta {
                    out_lines.push(encode(&file, mt, m));
                }
                if tx.send((i, meta)).is_err() {
                    return;
                }
            }
            if dirty || out_lines.len() != cache.len() {
                if let Some(p) = cache_file {
                    if let Some(d) = p.parent() {
                        let _ = std::fs::create_dir_all(d);
                    }
                    let _ = std::fs::write(&p, out_lines.join("\n"));
                }
            }
        });
        SONGS.store(songs.len(), std::sync::atomic::Ordering::Relaxed);
        Library { packs: packs2, songs, by_pack: by_pack2, rx, tx: tx_keep, loaded: 0 }
    }

    /// Add a pack folder that was just installed; its songs load in the
    /// background like the rest. Returns the pack index.
    pub fn add_pack(&mut self, cfg: &GameConfig, dir: &Path) -> Option<usize> {
        let pack = dir.file_name()?.to_string_lossy().into_owned();
        if self.packs.iter().any(|p| p.eq_ignore_ascii_case(&pack)) {
            return None;
        }
        let mut new = Vec::new();
        for folder in config::list_dirs(dir) {
            let sdir = dir.join(&folder);
            new.push(self.songs.len());
            self.songs.push(SongEntry { hay: format!("{pack}/{folder}").to_lowercase(), pack: pack.clone(), folder, dir: sdir, meta: None });
        }
        let at = self.packs.iter().position(|p| p.to_lowercase() > pack.to_lowercase()).unwrap_or(self.packs.len());
        self.packs.insert(at, pack);
        self.by_pack.insert(at, new.clone());
        let jobs: Vec<(usize, PathBuf)> = new.iter().map(|&i| (i, self.songs[i].dir.clone())).collect();
        let tx = self.tx.clone();
        let cfg = cfg.clone();
        std::thread::spawn(move || {
            let mut msd = MsdSource::new(&cfg);
            for (i, d) in jobs {
                let meta = Song::load(&d).map(|s| msd.meta(&s)).map_err(|e| format!("{e:#}"));
                if tx.send((i, meta)).is_err() {
                    return;
                }
            }
        });
        Some(at)
    }

    /// Add the song folders of `dir` (a pack folder) not listed yet, to its
    /// pack of the same name if there is one (map imports). Returns how many.
    pub fn add_new_songs(&mut self, cfg: &GameConfig, dir: &Path) -> usize {
        let Some(pack) = dir.file_name().map(|n| n.to_string_lossy().into_owned()) else { return 0 };
        let Some(pi) = self.packs.iter().position(|p| p.eq_ignore_ascii_case(&pack)) else {
            return self.add_pack(cfg, dir).map(|i| self.by_pack[i].len()).unwrap_or(0);
        };
        let mut jobs: Vec<(usize, PathBuf)> = Vec::new();
        for folder in config::list_dirs(dir) {
            let sdir = dir.join(&folder);
            if self.songs.iter().any(|s| s.dir == sdir) {
                continue;
            }
            let i = self.songs.len();
            self.songs.push(SongEntry { hay: format!("{pack}/{folder}").to_lowercase(), pack: self.packs[pi].clone(), folder, dir: sdir.clone(), meta: None });
            self.by_pack[pi].push(i);
            jobs.push((i, sdir));
        }
        let n = jobs.len();
        let tx = self.tx.clone();
        let cfg = cfg.clone();
        std::thread::spawn(move || {
            let mut msd = MsdSource::new(&cfg);
            for (i, d) in jobs {
                let meta = Song::load(&d).map(|s| msd.meta(&s)).map_err(|e| format!("{e:#}"));
                if tx.send((i, meta)).is_err() {
                    return;
                }
            }
        });
        n
    }

    /// Take whatever the loader finished since the last call.
    pub fn poll(&mut self) -> bool {
        let mut any = false;
        loop {
            match self.rx.try_recv() {
                Ok((i, meta)) => {
                    let e = &mut self.songs[i];
                    if let Ok(m) = &meta {
                        e.hay = format!("{}/{} {} {}", e.pack, e.folder, m.title, m.artist).to_lowercase();
                    }
                    e.meta = Some(meta);
                    self.loaded += 1;
                    any = true;
                }
                Err(_) => break,
            }
        }
        any
    }

    pub fn loading(&self) -> bool {
        self.loaded < self.songs.len()
    }

    /// Songs worth showing: loaded with a chart of one of `steps_types`, or not loaded yet.
    pub fn visible(&self, i: usize, steps_types: &[&str]) -> bool {
        match &self.songs[i].meta {
            None => true,
            Some(Ok(m)) => m.playable(steps_types),
            Some(Err(_)) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_line_roundtrip() {
        let m = SongMeta {
            title: "A\tB".into(),
            artist: "C".into(),
            charts: vec![ChartMeta { steps_type: "dance-single".into(), difficulty: "Hard".into(), meter: 12, key: "Xabc".into(), msd: vec![[1.5; 8]; 14], length: 61.5 }],
            banner: Some(PathBuf::from("x/bn.png")),
            subtitle: "B".into(),
            credit: "D".into(),
            bpm: (90.0, 180.5),
        };
        let line = encode(Path::new("x/y.sm"), 5, &m);
        let (f, mt, m2) = decode(&line).unwrap();
        assert_eq!((f.as_str(), mt), ("x/y.sm", 5));
        assert_eq!(m2.title, "A B");
        assert_eq!(m2.charts[0].meter, 12);
        assert_eq!(m2.charts[0].key, "Xabc");
        assert_eq!(m2.charts[0].msd_at(1.05, 0), 1.5);
        assert_eq!(m2.banner, Some(PathBuf::from("x/bn.png")));
        assert_eq!((m2.main_title(), m2.credit.as_str(), m2.bpm, m2.charts[0].length), ("A", "D", (90.0, 180.5), 61.5));
        // a line from before: read again, MSDs kept
        let (_, mt, old) = decode(line.rsplit_once('\t').unwrap().0).unwrap();
        assert_eq!((mt, old.charts[0].msd.len()), (0, 14));
    }
}
