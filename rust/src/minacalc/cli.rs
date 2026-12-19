//! `etterna-rs msd`: a chart's MSD at every cached rate, and `msd check`,
//! which compares the port with what the game saved (cache.db MSD and the
//! SSRs of scores rated by this calc version).

use super::{Calc, NoteRow, CALC_VERSION, NUM_SKILLSETS, SKILLSET_NAMES};
use crate::config::GameConfig;
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::Path;

pub fn print_chart(cfg: &GameConfig, path: &Path) -> Result<()> {
    let song = crate::chart::Song::load(path)?;
    println!("{} - {}", song.artist, song.display_title());
    let cache = open_cache(cfg).ok();
    for c in &song.charts {
        if c.steps_type != "dance-single" {
            continue;
        }
        let rows = super::note_rows(c, &song);
        let key = c.chart_key(&song);
        // the game's own calc input for this chart, if cached
        let cached: Option<Vec<u8>> = cache.as_ref().and_then(|db| {
            db.query_row("SELECT SERIALIZEDNOTEDATA FROM steps WHERE CHARTKEY = ?1", [&key], |r| r.get(0)).ok()
        });
        let same = match cached.map(|b| decode_rows(&b)) {
            Some(c) if c == rows => "same as the cache",
            Some(c) => {
                if std::env::var_os("MSD_DEBUG").is_some() {
                    let i = c.iter().zip(&rows).position(|(a, b)| a != b).unwrap_or(c.len().min(rows.len()));
                    println!("  first difference at row {i} of {}: cache {:?}, ours {:?}", c.len(), c.get(i), rows.get(i));
                }
                "differs from the cache"
            }
            None => "not cached",
        };
        println!("  {} {}  {key}  {} rows, {same}", c.difficulty, c.meter, rows.len());
        println!("    rate  {}", SKILLSET_NAMES.map(|s| format!("{:>8}", &s[..s.len().min(7)])).join(""));
        for (i, v) in Calc::new().msd_all_rates(&rows, 4).iter().enumerate() {
            println!("    {:.1}x  {}", (i + 7) as f32 / 10.0, v.map(|x| format!("{x:>8.2}")).join(""));
        }
    }
    Ok(())
}

/// comp's song cache, read only
fn open_cache(cfg: &GameConfig) -> Result<rusqlite::Connection> {
    let db_path = cfg.game_dir.join("Cache").join("cache.db");
    let uri = format!("file:{}?mode=ro&immutable=1", db_path.display().to_string().replace('\\', "/"));
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    rusqlite::Connection::open_with_flags(&uri, flags).with_context(|| format!("opening {}", db_path.display()))
}

/// SERIALIZEDNOTEDATA: (u32 notes, f32 seconds) pairs, little endian
fn decode_rows(blob: &[u8]) -> Vec<NoteRow> {
    blob.chunks_exact(8)
        .map(|b| NoteRow { notes: u32::from_le_bytes([b[0], b[1], b[2], b[3]]), time: f32::from_le_bytes([b[4], b[5], b[6], b[7]]) })
        .collect()
}

fn keycount(steps_type: &str) -> Option<u32> {
    crate::chart::columns_for(steps_type).map(|c| c as u32)
}

/// The game saves MSD and SSRs as std::to_string(x).substr(0, 5)
fn cut4(x: f32) -> f32 {
    let s = format!("{:.6}", x as f64);
    s[..s.len().min(5)].parse().unwrap_or(x)
}

struct Tally {
    charts: usize,
    /// charts with every value the same as saved
    exact: usize,
    /// charts with every value within 0.01
    near: usize,
    values: usize,
    same: usize,
    close: usize,
    worst: (f32, String),
}

impl Tally {
    fn new() -> Self {
        Tally { charts: 0, exact: 0, near: 0, values: 0, same: 0, close: 0, worst: (0.0, String::new()) }
    }
    /// the saved values went through cut4
    fn add(&mut self, key: &str, ours: &[f32], theirs: &[f32]) -> bool {
        self.charts += 1;
        let (mut all_same, mut all_close) = (true, true);
        for (&a, &b) in ours.iter().zip(theirs) {
            let a = cut4(a);
            let d = (a - b).abs();
            self.values += 1;
            if d < 0.0005 {
                self.same += 1;
            } else {
                all_same = false;
            }
            if d <= 0.0101 {
                self.close += 1;
            } else {
                all_close = false;
            }
            if d > self.worst.0 {
                self.worst = (d, key.to_string());
            }
        }
        self.exact += all_same as usize;
        self.near += all_close as usize;
        all_same
    }
    fn report(&self, what: &str) {
        let pct = |a: usize, b: usize| if b == 0 { 0.0 } else { a as f32 * 100.0 / b as f32 };
        println!(
            "{what}: {}/{} identical ({:.1}%), {} within 0.01 ({:.1}%); values identical {:.2}%, within 0.01 {:.2}%; worst off by {:.3} ({})",
            self.exact,
            self.charts,
            pct(self.exact, self.charts),
            self.near,
            pct(self.near, self.charts),
            pct(self.same, self.values),
            pct(self.close, self.values),
            self.worst.0,
            self.worst.1
        );
    }
}

/// Saved MSD in cache.db vs the port, every rate and skillset; then the
/// SSRs of scores rated by this calc version.
pub fn check(cfg: &GameConfig, filter: Option<&str>) -> Result<()> {
    let db = open_cache(cfg)?;
    let mut st = db.prepare("SELECT STEPSTYPE, CHARTKEY, MSD, SERIALIZEDNOTEDATA FROM steps WHERE SERIALIZEDNOTEDATA IS NOT NULL")?;
    let mut rows = st.query([])?;
    let verbose = std::env::var_os("MSD_DEBUG").is_some();
    let mut tallies: Vec<(u32, Tally)> = Vec::new();
    let mut notes_by_key: HashMap<String, (u32, Vec<NoteRow>)> = HashMap::new();
    while let Some(r) = rows.next()? {
        let steps_type: String = r.get(0)?;
        let key: String = r.get(1)?;
        let msd: String = r.get::<_, Option<String>>(2)?.unwrap_or_default();
        let blob: Vec<u8> = r.get(3)?;
        let Some(kc) = keycount(&steps_type) else { continue };
        if filter.is_some_and(|f| f != key && f != steps_type) {
            continue;
        }
        let saved: Vec<f32> = msd.split(':').flat_map(|r| r.split(',')).filter_map(|v| v.parse().ok()).collect();
        let notes = decode_rows(&blob);
        if saved.len() != 14 * NUM_SKILLSETS {
            continue;
        }
        let ours: Vec<f32> = Calc::new().msd_all_rates(&notes, kc).into_iter().flatten().collect();
        let t = match tallies.iter().position(|t| t.0 == kc) {
            Some(i) => &mut tallies[i].1,
            None => {
                tallies.push((kc, Tally::new()));
                &mut tallies.last_mut().unwrap().1
            }
        };
        if !t.add(&key, &ours, &saved) && verbose {
            println!("  {key} {steps_type}");
            for i in 0..14 {
                let s = i * NUM_SKILLSETS..(i + 1) * NUM_SKILLSETS;
                let cut: Vec<f32> = ours[s.clone()].iter().map(|&x| cut4(x)).collect();
                println!("    {:.1}x ours  {cut:?}\n         saved {:?}", (i + 7) as f32 / 10.0, &saved[s]);
            }
        }
        notes_by_key.insert(key, (kc, notes));
    }
    tallies.sort_by_key(|t| t.0);
    for (kc, t) in &tallies {
        t.report(&format!("{kc}K cache MSD"));
    }

    // scores rated by this calc version
    let mut t = Tally::new();
    let mut missing = 0;
    for f in crate::scores::profile_files(cfg) {
        let Ok(text) = crate::config::read_text(&f) else { continue };
        for s in saved_ssrs(&text) {
            let Some((kc, notes)) = notes_by_key.get(&s.chart) else {
                missing += 1;
                continue;
            };
            let ours = Calc::new().ssr(notes, s.rate, s.wife, *kc);
            if verbose {
                println!("  {} {:.2}x {:.4}: ours {ours:?}\n    saved {:?}", s.key, s.rate, s.wife, s.ssrs);
            }
            t.add(&s.key, &ours, &s.ssrs);
        }
    }
    t.report(&format!("score SSRs (calc {CALC_VERSION})"));
    if missing > 0 {
        println!("{missing} scores skipped: chart not in the cache");
    }
    Ok(())
}

struct SavedSsr {
    key: String,
    chart: String,
    rate: f32,
    wife: f32,
    ssrs: [f32; NUM_SKILLSETS],
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let i = tag.find(&format!("{name}='"))? + name.len() + 2;
    Some(&tag[i..i + tag[i..].find('\'')?])
}

fn elem<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let i = body.find(&open)? + open.len();
    Some(&body[i..i + body[i..].find('<')?])
}

/// Scores in an Etterna.xml whose SSRs this calc version made
fn saved_ssrs(xml: &str) -> Vec<SavedSsr> {
    let mut out = Vec::new();
    let (mut chart, mut rate) = (String::new(), 1.0f32);
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        rest = &rest[i..];
        let end = rest.find('>').unwrap_or(rest.len());
        let tag = &rest[..end];
        if tag.starts_with("<Chart ") {
            chart = attr(tag, "Key").unwrap_or_default().to_string();
        } else if tag.starts_with("<ScoresAt ") {
            rate = attr(tag, "Rate").and_then(|r| r.parse().ok()).unwrap_or(1.0);
        } else if tag.starts_with("<Score ") {
            let close = rest.find("</Score>").unwrap_or(rest.len());
            let body = &rest[..close];
            let version: i32 = elem(body, "SSRCalcVersion").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
            let wife: Option<f32> = elem(body, "SSRNormPercent").or_else(|| elem(body, "WifeScore")).and_then(|v| v.trim().parse().ok());
            if let (CALC_VERSION, Some(wife), Some(ss)) = (version, wife, body.find("<SkillsetSSRs>")) {
                let ss = &body[ss..];
                let mut ssrs = [0.0; NUM_SKILLSETS];
                let mut ok = true;
                for (i, n) in SKILLSET_NAMES.iter().enumerate() {
                    match elem(ss, n).and_then(|v| v.trim().parse().ok()) {
                        Some(v) => ssrs[i] = v,
                        None => ok = false,
                    }
                }
                if ok {
                    out.push(SavedSsr { key: attr(tag, "Key").unwrap_or_default().to_string(), chart: chart.clone(), rate, wife, ssrs });
                }
            }
            rest = &rest[close..];
            continue;
        }
        rest = &rest[end.min(rest.len())..];
        if rest.len() <= 1 {
            break;
        }
        rest = &rest[1..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_like_to_string_substr() {
        assert_eq!(cut4(19.219999), 19.21);
        assert_eq!(cut4(19.220001), 19.22);
        assert_eq!(cut4(4.84155), 4.841);
        assert_eq!(cut4(0.18), 0.18);
    }

    #[test]
    fn reads_saved_ssrs() {
        let xml = "<Chart Key='Xab' Pack='p'><ScoresAt Rate='1.100'><Score Key='Sc1'><SSRCalcVersion>527</SSRCalcVersion>\
            <SSRNormPercent>0.95</SSRNormPercent><SkillsetSSRs><Overall>15.47</Overall><Stream>13.81</Stream><Jumpstream>7.94</Jumpstream>\
            <Handstream>7.22</Handstream><Stamina>14.44</Stamina><JackSpeed>8.1</JackSpeed><Chordjack>4.841</Chordjack><Technical>15.47</Technical>\
            </SkillsetSSRs></Score><Score Key='Sc2'><SSRCalcVersion>515</SSRCalcVersion></Score></ScoresAt></Chart>";
        let s = saved_ssrs(xml);
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].key.as_str(), s[0].chart.as_str(), s[0].rate, s[0].wife), ("Sc1", "Xab", 1.1, 0.95));
        assert_eq!(s[0].ssrs[6], 4.841);
    }
}
