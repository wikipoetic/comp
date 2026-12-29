//! Local scores. Etterna keeps them in the profile's Etterna.xml under
//! <PlayerScores> (Chart Key → ScoresAt Rate → Score). We read that file
//! from the profile (and from the Etterna install comp sits next to), and
//! keep the port's own scores in %LOCALAPPDATA%\etterna-rs\scores.xml, in
//! the same format, so the install is never written to.

use crate::config::GameConfig;
use crate::play::Stats;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// From an Etterna.xml (read only)
    Profile,
    /// Played in this port, kept in our scores.xml
    Local,
}

#[derive(Debug, Clone)]
pub struct Score {
    pub key: String,
    pub chartkey: String,
    pub rate: f32,
    /// Wife3 at the judge it was played on
    pub wife: f32,
    /// rejudged to J4 (SSRNormPercent)
    pub wife_j4: f32,
    pub judge_scale: f32,
    pub grade: String,
    /// W1..W5, Miss, HitMine
    pub tns: [u32; 7],
    pub held: u32,
    pub let_go: u32,
    pub missed_hold: u32,
    pub max_combo: u32,
    pub modifiers: String,
    pub datetime: String,
    pub overall: Option<f32>,
    /// SkillsetSSRs (Overall first) and the calc version that made them
    pub ssrs: Option<[f32; 8]>,
    pub ssr_calc: i32,
    pub played_seconds: f32,
    /// EtternaValid: false for plays with score-breaking mods
    pub valid: bool,
    pub source: Source,
    // where it came from, for writing it back out
    pub pack: String,
    pub song: String,
    pub steps: String,
}

#[derive(Debug, Default)]
pub struct ScoreDb {
    /// chartkey → scores, best J4 percent first
    by_chart: HashMap<String, Vec<Score>>,
    path: Option<PathBuf>,
}

/// What a save did, for the results screen.
#[derive(Debug, Clone)]
pub struct Saved {
    pub key: String,
    /// best on this chart at any rate before this play
    pub previous_best: Option<(f32, f32)>,
    pub new_pb: bool,
    pub error: Option<String>,
}

impl ScoreDb {
    /// Profile scores plus our own. Every file is optional.
    pub fn load(cfg: &GameConfig) -> Self {
        let own = crate::config::overrides::data_dir().join("scores.xml");
        let files = install_files(cfg);
        let mut db = ScoreDb { path: Some(own.clone()), ..Default::default() };
        let mut seen = HashSet::new();
        for (f, src) in files.iter().map(|f| (f, Source::Profile)).chain([(&own, Source::Local)]) {
            if let Ok(xml) = crate::config::read_text(f) {
                for s in parse(&xml, src) {
                    if seen.insert(s.key.clone()) {
                        db.by_chart.entry(s.chartkey.clone()).or_default().push(s);
                    }
                }
            }
        }
        for v in db.by_chart.values_mut() {
            sort(v);
        }
        db
    }

    /// An empty db that saves to `path`.
    #[cfg(test)]
    pub fn at(path: PathBuf) -> Self {
        ScoreDb { path: Some(path), ..Default::default() }
    }

    pub fn count(&self) -> usize {
        self.by_chart.values().map(Vec::len).sum()
    }

    pub fn charts(&self) -> usize {
        self.by_chart.len()
    }

    /// Scores on a chart, best (J4) first.
    pub fn for_chart(&self, chartkey: &str) -> &[Score] {
        self.by_chart.get(chartkey).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Best score at this rate (Etterna's PB for the rate). Like
    /// ScoresAtRate::AddScore, scores with invalid mods never become the PB,
    /// unless there is nothing else at the rate.
    pub fn pb_at(&self, chartkey: &str, rate: f32) -> Option<&Score> {
        let at = || self.for_chart(chartkey).iter().filter(|s| same_rate(s.rate, rate));
        at().find(|s| s.valid).or_else(|| at().next())
    }

    pub fn by_key(&self, key: &str) -> Option<&Score> {
        self.all().find(|s| s.key == key)
    }

    pub fn all(&self) -> impl Iterator<Item = &Score> {
        self.by_chart.values().flatten()
    }

    /// Best valid score at any rate (any score when none is valid).
    pub fn best(&self, chartkey: &str) -> Option<&Score> {
        let v = self.for_chart(chartkey);
        v.iter().find(|s| s.valid).or_else(|| v.first())
    }

    /// Add a finished play and write our scores file.
    pub fn add(&mut self, s: Score) -> Saved {
        let previous = self.pb_at(&s.chartkey, s.rate).filter(|p| p.valid).map(|p| (p.wife_j4, p.rate));
        let new_pb = s.valid && previous.map(|(w, _)| s.wife_j4 > w).unwrap_or(true);
        let key = s.key.clone();
        let v = self.by_chart.entry(s.chartkey.clone()).or_default();
        v.push(s);
        sort(v);
        let error = self.write().err().map(|e| format!("{e:#}"));
        Saved { key, previous_best: previous, new_pb, error }
    }

    fn write(&self) -> anyhow::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let mut charts: Vec<(&String, Vec<&Score>)> = self
            .by_chart
            .iter()
            .map(|(k, v)| (k, v.iter().filter(|s| s.source == Source::Local).collect::<Vec<_>>()))
            .filter(|(_, v)| !v.is_empty())
            .collect();
        charts.sort_by(|a, b| a.0.cmp(b.0));
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Stats>\n<PlayerScores>\n");
        for (ck, scores) in charts {
            let f = scores[0];
            out += &format!("<Chart Key='{}' Pack='{}' Song='{}' Steps='{}'>\n", esc(ck), esc(&f.pack), esc(&f.song), esc(&f.steps));
            let mut rates: Vec<String> = scores.iter().map(|s| format!("{:.3}", s.rate)).collect();
            rates.sort();
            rates.dedup();
            for r in rates {
                let at: Vec<&&Score> = scores.iter().filter(|s| format!("{:.3}", s.rate) == r).collect();
                let pb = at.iter().find(|s| s.valid).copied().unwrap_or(at[0]);
                out += &format!("<ScoresAt BestGrade='{}' PBKey='{}' Rate='{r}'>\n", pb.grade, pb.key);
                for s in at {
                    out += &score_xml(s);
                }
                out += "</ScoresAt>\n";
            }
            out += "</Chart>\n";
        }
        out += "</PlayerScores>\n</Stats>\n";
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("xml.tmp");
        std::fs::write(&tmp, out)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}

fn sort(v: &mut [Score]) {
    v.sort_by(|a, b| b.wife_j4.total_cmp(&a.wife_j4).then(b.datetime.cmp(&a.datetime)));
}

pub fn same_rate(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.0005
}

/// A finished play as Etterna would store it.
#[allow(clippy::too_many_arguments)]
pub fn from_play(stats: &Stats, chartkey: &str, rate: f32, judge_scale: f32, mid_grades: bool, modifiers: String, pack: &str, song: &str, steps: &str, played_seconds: f32) -> Score {
    let datetime = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let wife = stats.wife_percent();
    let wife_j4 = stats.wife_at(1.0);
    let (grade, _) = crate::judge::grade(wife, mid_grades);
    let mut h = sha1_smol::Sha1::new();
    h.update(format!("{chartkey}{datetime}{rate}{wife}{}", std::process::id()).as_bytes());
    Score {
        key: format!("S{}", h.digest()),
        chartkey: chartkey.to_string(),
        rate,
        wife,
        wife_j4,
        judge_scale,
        grade: grade.to_string(),
        tns: stats.tns,
        held: stats.held,
        let_go: stats.let_go,
        missed_hold: stats.missed_hold,
        max_combo: stats.max_combo,
        modifiers,
        datetime,
        overall: None,
        ssrs: None,
        ssr_calc: 0,
        played_seconds,
        valid: true,
        source: Source::Local,
        pack: pack.to_string(),
        song: song.to_string(),
        steps: steps.to_string(),
    }
}

/// SSRs for a finished play (StageStats::FinalizeScores → CalcSSR): the
/// calc run at the play's rate with its J4 percent as the goal. Invalid
/// plays and charts the calc can't read get none (Etterna zeroes them).
pub fn set_ssrs(s: &mut Score, chart: &crate::chart::Chart, song: &crate::chart::Song) {
    s.ssr_calc = crate::minacalc::CALC_VERSION;
    let Some(keys) = crate::chart::columns_for(&chart.steps_type) else { return };
    if !s.valid || s.wife_j4 <= 0.0 || !(0.7..=3.0).contains(&s.rate) {
        s.ssrs = Some([0.0; 8]);
        s.overall = Some(0.0);
        return;
    }
    let rows = crate::minacalc::note_rows(chart, song);
    let (rate, goal) = (s.rate, s.wife_j4);
    let v = std::panic::catch_unwind(move || crate::minacalc::Calc::new().ssr(&rows, rate, goal, keys as u32)).ok();
    if let Some(v) = v {
        let v8: [f32; 8] = v[..8].try_into().unwrap();
        s.overall = Some(v8[0]);
        s.ssrs = Some(v8);
    }
}

fn score_xml(s: &Score) -> String {
    let t = &s.tns;
    let tns = format!(
        "<HitMine>{}</HitMine>\n<AvoidMine>0</AvoidMine>\n<Miss>{}</Miss>\n<W5>{}</W5>\n<W4>{}</W4>\n<W3>{}</W3>\n<W2>{}</W2>\n<W1>{}</W1>\n",
        t[6], t[5], t[4], t[3], t[2], t[1], t[0]
    );
    let total = 2.0 * (t[..6].iter().sum::<u32>()) as f32;
    let ssrs = s
        .ssrs
        .map(|v| {
            let body: String = crate::minacalc::SKILLSET_NAMES.iter().zip(v).map(|(n, x)| format!("<{n}>{x:.6}</{n}>\n")).collect();
            format!("<SkillsetSSRs>\n{body}</SkillsetSSRs>\n")
        })
        .unwrap_or_default();
    format!(
        "<Score Key='{key}'>\n<SSRCalcVersion>{calc}</SSRCalcVersion>\n<Grade>{grade}</Grade>\n<WifeScore>{wife:.6}</WifeScore>\n\
         <WifePoints>{pts:.6}</WifePoints>\n<SSRNormPercent>{j4:.6}</SSRNormPercent>\n<JudgeScale>{js:.6}</JudgeScale>\n\
         <NoChordCohesion>1</NoChordCohesion>\n<EtternaValid>{valid}</EtternaValid>\n<PlayedSeconds>{ps:.6}</PlayedSeconds>\n\
         <MaxCombo>{mc}</MaxCombo>\n<Modifiers>{mods}</Modifiers>\n<DateTime>{dt}</DateTime>\n<TopScore>0</TopScore>\n\
         <TapNoteScores>\n{tns}</TapNoteScores>\n<HoldNoteScores>\n<LetGo>{lg}</LetGo>\n<Held>{held}</Held>\n<MissedHold>{mh}</MissedHold>\n</HoldNoteScores>\n{ssrs}<wv>3</wv>\n</Score>\n",
        key = s.key,
        calc = s.ssr_calc,
        ssrs = ssrs,
        grade = s.grade,
        wife = s.wife,
        pts = s.wife * total,
        j4 = s.wife_j4,
        js = s.judge_scale,
        ps = s.played_seconds,
        valid = s.valid as i32,
        mc = s.max_combo,
        mods = esc(&s.modifiers),
        dt = s.datetime,
        lg = s.let_go,
        held = s.held,
        mh = s.missed_hold,
    )
}

/// Every <Score> in an Etterna.xml-shaped file.
pub fn parse(xml: &str, source: Source) -> Vec<Score> {
    let mut out = Vec::new();
    let Some(start) = xml.find("<PlayerScores>") else { return out };
    let end = xml[start..].find("</PlayerScores>").map(|e| start + e).unwrap_or(xml.len());
    let body = &xml[start..end];
    for chart in blocks(body, "<Chart ", "</Chart>") {
        let open = &chart[..chart.find('>').unwrap_or(0)];
        let Some(ck) = attr(open, "Key") else { continue };
        let (pack, song, steps) = (attr(open, "Pack").unwrap_or_default(), attr(open, "Song").unwrap_or_default(), attr(open, "Steps").unwrap_or_default());
        for at in blocks(chart, "<ScoresAt ", "</ScoresAt>") {
            let at_open = &at[..at.find('>').unwrap_or(0)];
            let rate: f32 = attr(at_open, "Rate").and_then(|r| r.parse().ok()).unwrap_or(1.0);
            for sc in blocks(at, "<Score ", "</Score>") {
                let sc_open = &sc[..sc.find('>').unwrap_or(0)];
                let Some(key) = attr(sc_open, "Key") else { continue };
                let txt = |t: &str| tag(sc, t).map(unescape).unwrap_or_default();
                let num = |t: &str| tag(sc, t).and_then(|v| v.trim().parse::<f32>().ok());
                let cnt = |block: Option<&str>, t: &str| block.and_then(|b| tag(b, t)).and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0);
                let tnsb = tag(sc, "TapNoteScores");
                let hnsb = tag(sc, "HoldNoteScores");
                let wife = num("WifeScore").unwrap_or(0.0);
                out.push(Score {
                    key,
                    chartkey: ck.clone(),
                    rate,
                    wife,
                    wife_j4: num("SSRNormPercent").filter(|v| *v > 0.0).unwrap_or(wife),
                    judge_scale: num("JudgeScale").unwrap_or(1.0),
                    grade: txt("Grade"),
                    tns: ["W1", "W2", "W3", "W4", "W5", "Miss", "HitMine"].map(|t| cnt(tnsb, t)),
                    held: cnt(hnsb, "Held"),
                    let_go: cnt(hnsb, "LetGo"),
                    missed_hold: cnt(hnsb, "MissedHold"),
                    max_combo: num("MaxCombo").unwrap_or(0.0) as u32,
                    modifiers: txt("Modifiers"),
                    datetime: txt("DateTime"),
                    overall: tag(sc, "SkillsetSSRs").and_then(|b| tag(b, "Overall")).and_then(|v| v.trim().parse().ok()),
                    ssrs: tag(sc, "SkillsetSSRs").and_then(|b| {
                        let mut v = [0f32; 8];
                        for (k, n) in crate::minacalc::SKILLSET_NAMES.iter().enumerate() {
                            v[k] = tag(b, n)?.trim().parse().ok()?;
                        }
                        Some(v)
                    }),
                    ssr_calc: num("SSRCalcVersion").unwrap_or(0.0) as i32,
                    played_seconds: num("PlayedSeconds").unwrap_or(0.0),
                    valid: tag(sc, "EtternaValid").map(|v| v.trim() != "0").unwrap_or(true),
                    source: source.clone(),
                    pack: pack.clone(),
                    song: song.clone(),
                    steps: steps.clone(),
                });
            }
        }
    }
    out
}

/// Non-overlapping `open`…`close` spans (open tag included).
fn blocks<'a>(s: &'a str, open: &str, close: &str) -> Vec<&'a str> {
    let mut v = Vec::new();
    let mut i = 0;
    while let Some(a) = s[i..].find(open) {
        let a = i + a;
        let Some(b) = s[a..].find(close) else { break };
        let b = a + b;
        v.push(&s[a..b]);
        i = b + close.len();
    }
    v
}

fn tag<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let a = s.find(&open)? + open.len();
    let b = s[a..].find(&format!("</{name}>"))?;
    Some(&s[a..a + b])
}

fn attr(open: &str, name: &str) -> Option<String> {
    for q in ['\'', '"'] {
        let pat = format!(" {name}={q}");
        if let Some(a) = open.find(&pat) {
            let a = a + pat.len();
            let b = open[a..].find(q)?;
            return Some(unescape(&open[a..a + b]));
        }
    }
    None
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\'', "&apos;").replace('"', "&quot;")
}

/// The installs' Etterna.xml files that hold this player's scores: the
/// profile's own, and the one with the same id in the Etterna install next
/// to comp. Ids are just numbers (00000000), so Etterna's counts only when
/// it is the same player by name or EtternaOnline login, or comp's profile
/// has no scores yet.
fn install_files(cfg: &GameConfig) -> Vec<PathBuf> {
    let own = cfg.profile.dir.join("Etterna.xml");
    let mut v = vec![own.clone()];
    let Some(parent) = cfg.game_dir.parent() else { return v };
    let save = parent.join("Etterna").join("Save");
    let other = save.join("LocalProfiles").join(&cfg.profile.id);
    let file = other.join("Etterna.xml");
    if file != own && file.is_file() {
        let name = |dir: &Path| crate::config::ini::Ini::load(&dir.join("Editable.ini")).ok().and_then(|i| i.get("Editable", "DisplayName").map(|n| n.trim().to_lowercase())).filter(|n| !n.is_empty());
        let empty = !crate::config::read_text(&own).is_ok_and(|x| x.contains("<Score Key="));
        let login = cfg.profile.online_user.as_ref().map(|u| u.trim().to_lowercase()).filter(|u| !u.is_empty());
        let same_login = login.is_some_and(|u| logins(&other).contains(&u));
        if same_login || shares_scores(empty, name(&cfg.profile.dir).as_deref(), name(&other).as_deref()) {
            v.push(file);
        }
    }
    v
}

/// The EtternaOnline user names a profile's themes saved (each theme keeps
/// its own <theme>_settings/playerConfig.lua).
fn logins(profile: &Path) -> Vec<String> {
    let Ok(dirs) = std::fs::read_dir(profile) else { return Vec::new() };
    dirs.flatten()
        .filter_map(|d| crate::config::read_text(d.path().join("playerConfig.lua")).ok())
        .filter_map(|t| match crate::lua::parse_return(&t)? {
            crate::lua::LuaValue::Table(root) => root.get("UserName").and_then(|v| v.as_str()).map(|u| u.trim().to_lowercase()),
            _ => None,
        })
        .filter(|u| !u.is_empty())
        .collect()
}

fn shares_scores(own_empty: bool, own_name: Option<&str>, other_name: Option<&str>) -> bool {
    own_empty || (own_name.is_some() && own_name == other_name)
}

/// For the `scores` command.
pub fn profile_files(cfg: &GameConfig) -> Vec<PathBuf> {
    let mut v = install_files(cfg);
    v.push(crate::config::overrides::data_dir().join("scores.xml"));
    v.into_iter().filter(|p: &PathBuf| Path::new(p).exists()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "<Stats><PlayerScores>\n<Chart Key='Xabc' Pack='P &amp; Q' Song='S' Steps='Hard'>\n<ScoresAt BestGrade='Tier16' PBKey='S1' Rate='1.100'>\n<Score Key='S1'>\n<Grade>Tier16</Grade>\n<WifeScore>0.596994</WifeScore>\n<SSRNormPercent>0.61</SSRNormPercent>\n<JudgeScale>1.000000</JudgeScale>\n<MaxCombo>127</MaxCombo>\n<Modifiers>C950, Overhead</Modifiers>\n<DateTime>2026-05-23 20:56:51</DateTime>\n<TapNoteScores>\n<HitMine>1</HitMine>\n<Miss>12</Miss>\n<W5>14</W5>\n<W4>32</W4>\n<W3>123</W3>\n<W2>183</W2>\n<W1>293</W1>\n</TapNoteScores>\n<HoldNoteScores>\n<LetGo>2</LetGo>\n<Held>12</Held>\n<MissedHold>0</MissedHold>\n</HoldNoteScores>\n<SkillsetSSRs>\n<Overall>4.299</Overall>\n</SkillsetSSRs>\n</Score>\n</ScoresAt>\n</Chart>\n</PlayerScores></Stats>";

    #[test]
    fn reads_etterna_scores() {
        let v = parse(SAMPLE, Source::Profile);
        assert_eq!(v.len(), 1);
        let s = &v[0];
        assert_eq!(s.chartkey, "Xabc");
        assert_eq!(s.pack, "P & Q");
        assert!((s.rate - 1.1).abs() < 1e-6);
        assert!((s.wife_j4 - 0.61).abs() < 1e-6);
        assert_eq!(s.tns, [293, 183, 123, 32, 14, 12, 1]);
        assert_eq!((s.held, s.let_go), (12, 2));
        assert_eq!(s.overall, Some(4.299));
    }

    #[test]
    fn other_players_scores_stay_out() {
        assert!(shares_scores(true, Some("a"), Some("b")));
        assert!(shares_scores(false, Some("a"), Some("a")));
        assert!(!shares_scores(false, Some("a"), Some("b")));
        assert!(!shares_scores(false, None, None));
    }

    #[test]
    fn logins_are_read_from_every_theme() {
        let dir = std::env::temp_dir().join(format!("etterna-rs-logins-{}", std::process::id()));
        for (t, u) in [("A_settings", "Someone"), ("B_settings", "")] {
            std::fs::create_dir_all(dir.join(t)).unwrap();
            std::fs::write(dir.join(t).join("playerConfig.lua"), format!("return {{ UserName= \"{u}\", }}")).unwrap();
        }
        assert_eq!(logins(&dir), ["someone"]);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn saves_and_reads_back() {
        let dir = std::env::temp_dir().join(format!("etterna-rs-test-{}", std::process::id()));
        let path = dir.join("scores.xml");
        let mut db = ScoreDb::at(path.clone());
        let mut st = Stats { total_taps: 2, ..Default::default() };
        st.tns[0] = 2;
        st.wife_points = 4.0;
        st.offsets = vec![(0.0, 0.0), (1.0, 0.0)];
        let s = from_play(&st, "Xk", 1.0, 1.0, false, "C900".into(), "Pack", "Song's", "Hard", 10.0);
        let saved = db.add(s);
        assert!(saved.new_pb && saved.error.is_none());
        let back = parse(&std::fs::read_to_string(&path).unwrap(), Source::Local);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].song, "Song's");
        assert!((back[0].wife - 1.0).abs() < 1e-6);
        assert_eq!(back[0].tns[0], 2);
        std::fs::remove_dir_all(dir).ok();
    }
}
