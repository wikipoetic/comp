//! Save/LocalProfiles/<id>/: Etterna.xml (modifiers, last difficulty),
//! Editable.ini (name) and the comp theme's comp_settings/playerConfig.lua.

use super::ini::Ini;
use crate::lua::{self, LuaValue};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct Profile {
    pub dir: PathBuf,
    pub id: String,
    pub display_name: String,
    /// `<DefaultModifiers><dance>…</dance>` for the current game.
    pub default_modifiers: Option<String>,
    pub last_difficulty: Option<String>,
    pub player_rating: Option<f32>,
    pub theme: ThemePlayerConfig,
    /// EtternaOnline login comp's theme saved (UserName, PasswordToken).
    pub online_user: Option<String>,
    pub online_token: Option<crate::online::Secret>,
    pub guid: String,
    pub plays: u64,
    pub taps: u64,
    pub gameplay_seconds: u64,
    /// The avatar comp shows (Save/comp_settings/assetsConfig.lua, by GUID).
    pub avatar: Option<PathBuf>,
    /// playerConfig.lua without the login fields, kept to re-apply settings.
    pub player_root: BTreeMap<String, LuaValue>,
    /// comp_settings/compProfile.lua ActivePreset (comp's playfield preset).
    pub active_preset: String,
}

/// comp's playerConfig.lua (Rebirth's player_config): the gameplay element
/// toggles, their 4K positions (GameplayXYCoordinates) and sizes
/// (GameplaySizes). Overrides from the port's own settings sit on top.
#[derive(Debug, Clone)]
pub struct ThemePlayerConfig {
    pub receptor_size: f32,
    pub notefield_x: f32,
    pub notefield_y: f32,
    pub judgment_x: f32,
    pub judgment_y: f32,
    pub combo_x: f32,
    pub combo_y: f32,
    pub screen_filter: f32,
    pub lane_cover: f32,
    pub judgment_text: bool,
    pub combo_text: bool,
    pub display_percent: bool,
    pub judge_counter: bool,
    pub error_bar: f32,
    /// Theme's coordinate space for the XY values.
    pub theme_width: f32,
    pub theme_height: f32,
    /// Top-level scalars (no login fields), as numbers/bools/strings.
    pub root: BTreeMap<String, LuaValue>,
    pub xy: BTreeMap<String, f32>,
    pub sizes: BTreeMap<String, f32>,
}

/// Rebirth's playerConfig defaults for the toggles the port knows.
pub const PLAYER_DEFAULTS: &[(&str, f64)] = &[
    ("BPMDisplay", 1.0), ("DisplayPercent", 1.0), ("ErrorBar", 0.0), ("ErrorBarCount", 30.0), ("FullProgressBar", 1.0),
    ("JudgeCounter", 1.0), ("LaneCover", 0.0), ("DisplayMean", 1.0), ("DisplayEWMA", 0.0), ("DisplayStdDev", 0.0),
    ("Leaderboard", 0.0), ("MeasureCounter", 0.0), ("MiniProgressBar", 1.0), ("NPSDisplay", 1.0), ("NPSGraph", 1.0),
    ("PlayerInfo", 1.0), ("RateDisplay", 1.0), ("TargetTracker", 1.0), ("TargetGoal", 93.0), ("TargetTrackerMode", 0.0),
    ("JudgmentText", 1.0), ("JudgmentTweens", 0.0), ("ComboText", 1.0), ("ComboGlow", 1.0), ("ComboLabel", 1.0),
    ("ComboTweens", 0.0), ("CBHighlight", 0.0), ("ScreenFilter", 1.0), ("ReceptorSize", 100.0),
    ("CompChartDan", 1.0), ("CompPlayerStats", 1.0), ("CompLiveMSD", 1.0),
];

/// playerConfig keys stored as numbers (the other PLAYER_DEFAULTS are bools).
pub const PLAYER_NUMBERS: &[&str] = &["ErrorBar", "ErrorBarCount", "LaneCover", "Leaderboard", "ScreenFilter", "TargetGoal", "TargetTrackerMode", "ReceptorSize"];

/// Rebirth's 4K defaults at 1280x720 (playerConfig defaultGameplayCoordinates).
pub const XY_DEFAULTS: &[(&str, f32)] = &[
    ("NoteFieldX", 0.0), ("NoteFieldY", 0.0), ("JudgmentX", 0.0), ("JudgmentY", 0.0), ("ComboX", 44.96), ("ComboY", -30.0),
    ("ErrorBarX", 640.0), ("ErrorBarY", 439.5), ("TargetTrackerX", 58.0), ("TargetTrackerY", 109.0),
    ("MiniProgressBarX", 725.9), ("MiniProgressBarY", 411.0), ("FullProgressBarX", 640.0), ("FullProgressBarY", 30.0),
    ("JudgeCounterX", 160.0), ("JudgeCounterY", 360.0), ("DisplayPercentX", 190.0), ("DisplayPercentY", 278.25),
    ("DisplayMeanX", 190.0), ("DisplayMeanY", 429.75), ("NPSDisplayX", 5.0), ("NPSDisplayY", 457.5),
    ("NPSGraphX", 0.0), ("NPSGraphY", 480.0), ("PlayerInfoX", 0.0), ("PlayerInfoY", 645.0),
    ("LifeP1X", 266.8), ("LifeP1Y", 15.0), ("LifeP1Rotation", 0.0), ("BPMTextX", 640.0), ("BPMTextY", 690.0),
    ("MusicRateX", 640.0), ("MusicRateY", 705.0),
    ("DisplayEWMAX", 190.0), ("DisplayEWMAY", 444.75), ("DisplayStdDevX", 190.0), ("DisplayStdDevY", 459.75),
    ("LeaderboardX", 793.6), ("LeaderboardY", 72.0), ("MeasureCounterX", 640.0), ("MeasureCounterY", 288.0),
    ("CompChartDanX", 1100.8), ("CompChartDanY", 115.2), ("CompPlayerStatsX", 1100.8), ("CompPlayerStatsY", 194.4),
    ("CompLiveMSDX", 1100.8), ("CompLiveMSDY", 266.4), ("PracticeCDGraphX", 14.99), ("PracticeCDGraphY", 127.5),
];

pub const SIZE_DEFAULTS: &[(&str, f32)] = &[
    ("NoteFieldWidth", 1.0), ("NoteFieldHeight", 1.0), ("CoverHeight", 75.0), ("NoteFieldSpacing", 0.0), ("JudgmentZoom", 1.0), ("ComboZoom", 0.6),
    ("DisplayPercentZoom", 1.0), ("DisplayMeanZoom", 1.0), ("NPSDisplayZoom", 0.5), ("PlayerInfoZoom", 1.0),
    ("JudgeCounterWidth", 1.0), ("JudgeCounterHeight", 1.0), ("JudgeCounterSpacing", 1.0), ("LifeP1Width", 1.0), ("LifeP1Height", 1.0),
    ("ErrorBarWidth", 359.72), ("ErrorBarHeight", 15.0), ("TargetTrackerZoom", 0.6), ("FullProgressBarWidth", 1.0),
    ("FullProgressBarHeight", 1.0), ("MiniProgressBarWidth", 1.0), ("MiniProgressBarHeight", 1.0), ("NPSGraphWidth", 1.0),
    ("NPSGraphHeight", 1.0), ("BPMTextZoom", 1.0), ("MusicRateZoom", 1.0),
    ("DisplayEWMAZoom", 1.0), ("DisplayStdDevZoom", 1.0), ("LeaderboardWidth", 1.0), ("LeaderboardHeight", 1.0),
    ("LeaderboardSpacing", 0.0), ("MeasureCounterZoom", 1.0),
    ("CompChartDanZoom", 1.0), ("CompPlayerStatsZoom", 1.0), ("CompLiveMSDZoom", 1.0),
    ("PracticeCDGraphWidth", 0.8), ("PracticeCDGraphHeight", 1.0),
];

impl Default for ThemePlayerConfig {
    fn default() -> Self {
        ThemePlayerConfig::from_root(&BTreeMap::new(), "4K", &BTreeMap::new())
    }
}

impl ThemePlayerConfig {
    /// A number or bool from the top level (bools as 0/1), else Rebirth's default.
    pub fn num(&self, k: &str) -> f64 {
        match self.root.get(k) {
            Some(LuaValue::Num(v)) => *v,
            Some(LuaValue::Bool(b)) => *b as i32 as f64,
            _ => PLAYER_DEFAULTS.iter().find(|d| d.0 == k).map(|d| d.1).unwrap_or(0.0),
        }
    }
    pub fn on(&self, k: &str) -> bool {
        self.num(k) != 0.0
    }
    pub fn xy(&self, k: &str) -> f32 {
        self.xy.get(k).copied().or_else(|| XY_DEFAULTS.iter().find(|d| d.0 == k).map(|d| d.1)).unwrap_or(0.0)
    }
    pub fn size(&self, k: &str) -> f32 {
        self.sizes.get(k).copied().or_else(|| SIZE_DEFAULTS.iter().find(|d| d.0 == k).map(|d| d.1)).unwrap_or(1.0)
    }
}

impl Profile {
    pub fn load(save_dir: &Path, id: &str, game: &str) -> Self {
        let dir = save_dir.join("LocalProfiles").join(id);
        let mut p = Profile {
            dir: dir.clone(),
            id: id.to_string(),
            ..Default::default()
        };
        if let Ok(ini) = Ini::load(&dir.join("Editable.ini")) {
            if let Some(n) = ini.get("Editable", "DisplayName") {
                p.display_name = n.to_string();
            }
        }
        if let Ok(xml) = super::read_text(dir.join("Etterna.xml")) {
            // GeneralData sits at the top; don't scan megabytes of scores.
            let head = match xml.find("<PlayerScores>") {
                Some(i) => &xml[..i],
                None => &xml[..],
            };
            if let Some(block) = between(head, "<DefaultModifiers>", "</DefaultModifiers>") {
                p.default_modifiers =
                    between(block, &format!("<{game}>"), &format!("</{game}>")).map(xml_unescape);
            }
            p.last_difficulty = between(head, "<LastDifficulty>", "</LastDifficulty>").map(xml_unescape);
            p.player_rating = between(head, "<PlayerRating>", "</PlayerRating>").and_then(|v| v.trim().parse().ok());
            let num = |tag: &str| between(head, &format!("<{tag}>"), &format!("</{tag}>")).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0) as u64;
            p.guid = between(head, "<Guid>", "</Guid>").map(|g| g.trim().to_string()).unwrap_or_default();
            p.plays = num("NumTotalSongsPlayed");
            p.taps = num("TotalTapsAndHolds");
            p.gameplay_seconds = num("TotalGameplaySeconds");
            if p.display_name.is_empty() {
                if let Some(n) = between(head, "<DisplayName>", "</DisplayName>") {
                    p.display_name = xml_unescape(n);
                }
            }
        }
        p.avatar = avatar_for(save_dir, &p.guid);
        if let Ok(text) = super::read_text(dir.join("comp_settings").join("compProfile.lua")) {
            if let Some(LuaValue::Table(root)) = lua::parse_return(&text) {
                p.active_preset = root.get("ActivePreset").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            }
        }
        let cfg = dir.join("comp_settings").join("playerConfig.lua");
        if let Ok(text) = super::read_text(&cfg) {
            if let Some(LuaValue::Table(mut root)) = lua::parse_return(&text) {
                let s = |k: &str| root.get(k).and_then(|v| v.as_str()).map(str::to_string).filter(|v| !v.is_empty());
                p.online_user = s("UserName");
                p.online_token = s("PasswordToken").map(crate::online::Secret::new);
                root.remove("PasswordToken");
                p.theme = ThemePlayerConfig::from_root(&root, "4K", &BTreeMap::new());
                p.player_root = root;
            }
        }
        p
    }
}

impl ThemePlayerConfig {
    pub fn from_lua(text: &str, keymode: &str) -> Self {
        match lua::parse_return(text) {
            Some(LuaValue::Table(root)) => Self::from_root(&root, keymode, &BTreeMap::new()),
            _ => Self::from_root(&BTreeMap::new(), keymode, &BTreeMap::new()),
        }
    }

    /// `over` holds the port's own settings: top-level keys, or
    /// `GameplayXYCoordinates.NoteFieldX` / `GameplaySizes.NoteFieldWidth`.
    pub fn from_root(root: &BTreeMap<String, LuaValue>, keymode: &str, over: &BTreeMap<String, String>) -> Self {
        let mut top: BTreeMap<String, LuaValue> = root
            .iter()
            .filter(|(k, v)| !matches!(v, LuaValue::Table(_)) && k.as_str() != "PasswordToken" && k.as_str() != "UserName")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let table = |name: &str| -> BTreeMap<String, f32> {
            match root.get(name) {
                Some(LuaValue::Table(t)) => match t.get(keymode) {
                    Some(LuaValue::Table(k)) => k.iter().filter_map(|(n, v)| v.as_f64().map(|f| (n.clone(), f as f32))).collect(),
                    _ => BTreeMap::new(),
                },
                _ => BTreeMap::new(),
            }
        };
        let mut xy = table("GameplayXYCoordinates");
        let mut sizes = table("GameplaySizes");
        // `GameplayXYCoordinates.NoteFieldX` applies to every keymode,
        // `GameplayXYCoordinates.4K.NoteFieldX` (from a preset) to one and wins
        for per_keymode in [false, true] {
            for (k, v) in over {
                let (map, rest) = if let Some(n) = k.strip_prefix("GameplayXYCoordinates.") {
                    (&mut xy, n)
                } else if let Some(n) = k.strip_prefix("GameplaySizes.") {
                    (&mut sizes, n)
                } else {
                    continue;
                };
                let name = match (rest.split_once('.'), per_keymode) {
                    (Some((km, n)), true) if km == keymode => n,
                    (None, false) => rest,
                    _ => continue,
                };
                if let Ok(f) = v.parse() {
                    map.insert(name.to_string(), f);
                }
            }
        }
        for (k, v) in over {
            if k.starts_with("GameplayXYCoordinates.") || k.starts_with("GameplaySizes.") {
                continue;
            }
            let val = match v.as_str() {
                "true" => LuaValue::Bool(true),
                "false" => LuaValue::Bool(false),
                x => x.parse().map(LuaValue::Num).unwrap_or_else(|_| LuaValue::Str(x.to_string())),
            };
            top.insert(k.clone(), val);
        }
        let mut c = ThemePlayerConfig {
            receptor_size: 100.0,
            notefield_x: 0.0,
            notefield_y: 0.0,
            judgment_x: 0.0,
            judgment_y: 0.0,
            combo_x: 0.0,
            combo_y: 0.0,
            screen_filter: 0.0,
            lane_cover: 0.0,
            judgment_text: true,
            combo_text: true,
            display_percent: true,
            judge_counter: true,
            error_bar: 0.0,
            theme_width: 1280.0,
            theme_height: 720.0,
            root: top,
            xy,
            sizes,
        };
        c.receptor_size = c.num("ReceptorSize") as f32;
        c.screen_filter = c.num("ScreenFilter") as f32;
        c.lane_cover = c.num("LaneCover") as f32;
        c.error_bar = c.num("ErrorBar") as f32;
        c.judgment_text = c.on("JudgmentText");
        c.combo_text = c.on("ComboText");
        c.display_percent = c.on("DisplayPercent");
        c.judge_counter = c.on("JudgeCounter");
        if let Some(v) = c.root.get("CurrentWidth").and_then(|v| v.as_f64()) {
            c.theme_width = v as f32;
        }
        if let Some(v) = c.root.get("CurrentHeight").and_then(|v| v.as_f64()) {
            c.theme_height = v as f32;
        }
        c.notefield_x = c.xy("NoteFieldX");
        c.notefield_y = c.xy("NoteFieldY");
        c.judgment_x = c.xy("JudgmentX");
        c.judgment_y = c.xy("JudgmentY");
        c.combo_x = c.xy("ComboX");
        c.combo_y = c.xy("ComboY");
        c
    }
}

/// assetsConfig.lua: which judgment graphic the profile uses.
pub fn judgment_asset(save_dir: &Path, guid: &str) -> Option<PathBuf> {
    let install = save_dir.parent()?;
    let text = super::read_text(save_dir.join("comp_settings").join("assetsConfig.lua")).ok()?;
    let Some(LuaValue::Table(root)) = lua::parse_return(&text) else { return None };
    let Some(LuaValue::Table(j)) = root.get("judgment") else { return None };
    let rel = j.get(guid).or_else(|| j.get("default")).and_then(|v| v.as_str())?;
    let p = install.join(rel);
    p.is_file().then_some(p)
}

/// getAssetPathFromProfileID("avatar"): assetsConfig.lua maps profile
/// GUIDs to pictures under the install's Assets folder.
fn avatar_for(save_dir: &Path, guid: &str) -> Option<PathBuf> {
    let install = save_dir.parent()?;
    let text = super::read_text(save_dir.join("comp_settings").join("assetsConfig.lua")).ok()?;
    let Some(LuaValue::Table(root)) = lua::parse_return(&text) else { return None };
    let Some(LuaValue::Table(av)) = root.get("avatar") else { return None };
    let rel = av.get(guid).or_else(|| av.get("default")).and_then(|v| v.as_str())?;
    let p = install.join(rel);
    p.is_file().then_some(p)
}

/// Every local profile: (id, display name, rating).
pub fn list_profiles(save_dir: &Path, game: &str) -> Vec<Profile> {
    let mut ids = super::list_dirs(&save_dir.join("LocalProfiles"));
    ids.sort();
    ids.iter().map(|id| Profile::load(save_dir, id, game)).collect()
}

fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let a = s.find(open)? + open.len();
    let b = s[a..].find(close)? + a;
    Some(&s[a..b])
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_theme_config() {
        let src = r#"return {
  ReceptorSize= 90, JudgmentText= true, ScreenFilter= 1, UserName= "x",
  GameplayXYCoordinates= { ["4K"]= {NoteFieldX= -0.5, NoteFieldY= 53.9, JudgmentX= -540.8}, ["5K"]={NoteFieldX=3} },
}"#;
        let c = ThemePlayerConfig::from_lua(src, "4K");
        assert_eq!(c.receptor_size, 90.0);
        assert_eq!(c.screen_filter, 1.0);
        assert!((c.notefield_y - 53.9).abs() < 1e-4);
        assert!((c.judgment_x + 540.8).abs() < 1e-3);
    }
}
