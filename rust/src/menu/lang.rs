//! The themes' own wording: Languages/<language>.ini of the look's theme,
//! then of the themes it falls back on, then English.

use crate::config::GameConfig;
use crate::look::{Kind, Look};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Default)]
pub struct Lang {
    /// most specific first
    files: Vec<HashMap<String, HashMap<String, String>>>,
    of: Option<(&'static str, String)>,
}

/// "[section]" and "key=value" lines. Our settings reader (config/ini.rs) drops what looks
/// like a comment, but these texts may hold any character.
fn parse(text: &str) -> HashMap<String, HashMap<String, String>> {
    let mut out: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut section = String::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let t = line.trim();
        if let Some(s) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = s.to_string();
        } else if let Some((k, v)) = line.split_once('=').filter(|_| !t.starts_with(['#', ';'])) {
            out.entry(section.clone()).or_default().insert(k.trim().to_string(), v.trim().replace("\\n", "\n").replace("&nbsp;", " "));
        }
    }
    out
}

impl Lang {
    pub fn update(&mut self, cfg: &GameConfig) {
        let look = Look::from_cfg(cfg);
        let language = cfg.prefs.raw.get("Language").map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).unwrap_or_else(|| "en".into());
        if self.of.as_ref().is_some_and(|o| o.0 == look.name && o.1 == language) {
            return;
        }
        let themes: &[&str] = match look.kind {
            Kind::Comp => &["comp", "Rebirth", "_fallback"],
            Kind::Rebirth => &["Rebirth", "_fallback"],
            Kind::TilDeath => &["Til Death", "_fallback"],
        };
        let dir = cfg.game_dir.join("Themes");
        let mut names = vec![language.as_str()];
        if language != "en" {
            names.push("en");
        }
        let paths = names.iter().flat_map(|l| themes.iter().map(move |t| (l, t))).map(|(l, t)| dir.join(t).join("Languages").join(format!("{l}.ini"))).collect::<Vec<PathBuf>>();
        self.files = paths.iter().filter_map(|p| crate::config::read_text(p).ok()).map(|t| parse(&t)).collect();
        self.of = Some((look.name, language));
    }

    pub fn find(&self, section: &str, key: &str) -> Option<&str> {
        self.files.iter().find_map(|f| f.get(section)?.get(key)).map(String::as_str)
    }

    pub fn get<'a>(&'a self, section: &str, key: &str, default: &'a str) -> &'a str {
        self.find(section, key).unwrap_or(default)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_texts_with_any_character() {
        let p = super::parse("\u{feff}[A]\r\nOne=a; b # c=d\\ne\r\n# no=thing\r\n[B]\r\nTwo = x&nbsp;y\r\n");
        assert_eq!(p["A"]["One"], "a; b # c=d\ne");
        assert_eq!((p["A"].len(), p["B"]["Two"].as_str()), (1, "x y"));
    }
}
