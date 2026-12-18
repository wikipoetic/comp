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
}

/// The parts of comp's playerConfig.lua gameplay reads.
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
}

impl Default for ThemePlayerConfig {
    fn default() -> Self {
        ThemePlayerConfig {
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
        }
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
        if let Ok(xml) = std::fs::read_to_string(dir.join("Etterna.xml")) {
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
            if p.display_name.is_empty() {
                if let Some(n) = between(head, "<DisplayName>", "</DisplayName>") {
                    p.display_name = xml_unescape(n);
                }
            }
        }
        let cfg = dir.join("comp_settings").join("playerConfig.lua");
        if let Ok(text) = std::fs::read_to_string(&cfg) {
            p.theme = ThemePlayerConfig::from_lua(&text, "4K");
        }
        p
    }
}

impl ThemePlayerConfig {
    pub fn from_lua(text: &str, keymode: &str) -> Self {
        let mut c = ThemePlayerConfig::default();
        let Some(LuaValue::Table(root)) = lua::parse_return(text) else {
            return c;
        };
        let num = |t: &BTreeMap<String, LuaValue>, k: &str, d: f32| match t.get(k) {
            Some(LuaValue::Num(v)) => *v as f32,
            _ => d,
        };
        let flag = |t: &BTreeMap<String, LuaValue>, k: &str, d: bool| match t.get(k) {
            Some(LuaValue::Bool(v)) => *v,
            Some(LuaValue::Num(v)) => *v != 0.0,
            _ => d,
        };
        c.receptor_size = num(&root, "ReceptorSize", c.receptor_size);
        c.screen_filter = num(&root, "ScreenFilter", c.screen_filter);
        c.lane_cover = num(&root, "LaneCover", c.lane_cover);
        c.error_bar = num(&root, "ErrorBar", c.error_bar);
        c.judgment_text = flag(&root, "JudgmentText", c.judgment_text);
        c.combo_text = flag(&root, "ComboText", c.combo_text);
        c.display_percent = flag(&root, "DisplayPercent", c.display_percent);
        c.judge_counter = flag(&root, "JudgeCounter", c.judge_counter);
        c.theme_width = num(&root, "CurrentWidth", c.theme_width);
        c.theme_height = num(&root, "CurrentHeight", c.theme_height);
        if let Some(LuaValue::Table(xy)) = root.get("GameplayXYCoordinates") {
            if let Some(LuaValue::Table(k)) = xy.get(keymode) {
                c.notefield_x = num(k, "NoteFieldX", 0.0);
                c.notefield_y = num(k, "NoteFieldY", 0.0);
                c.judgment_x = num(k, "JudgmentX", 0.0);
                c.judgment_y = num(k, "JudgmentY", 0.0);
                c.combo_x = num(k, "ComboX", 0.0);
                c.combo_y = num(k, "ComboY", 0.0);
            }
        }
        c
    }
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
