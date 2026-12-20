//! Settings changed in this port. They live in our own file
//! (%LOCALAPPDATA%\etterna-rs\settings.ini) and sit on top of what comp's
//! Save holds, so the install itself is never rewritten.
//!
//! [Preferences]  Preferences.ini [Options] keys
//! [PlayerConfig] comp_settings/playerConfig.lua top-level keys
//! [Modifiers]    per game (`dance=C750, Overhead, Froglett-yay`)
//! [Comp]         compConfig.lua keys (AccentColor, ...)
//! [Theme]        comp_settings/themeConfig.lua keys (MeasureLines, ...)
//! [Keymaps]      Keymaps.ini values as `game.1_Left=Key_z::Key_x`

use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Default)]
pub struct Overrides {
    pub prefs: BTreeMap<String, String>,
    pub player: BTreeMap<String, String>,
    pub mods: BTreeMap<String, String>,
    pub comp: BTreeMap<String, String>,
    pub theme: BTreeMap<String, String>,
    pub keymaps: BTreeMap<String, String>,
    path: Option<PathBuf>,
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    base.join("etterna-rs")
}

impl Overrides {
    pub fn load() -> Self {
        let path = data_dir().join("settings.ini");
        let mut o = Overrides { path: Some(path.clone()), ..Default::default() };
        if let Ok(ini) = super::ini::Ini::load(&path) {
            for (name, map) in [("Preferences", &mut o.prefs), ("PlayerConfig", &mut o.player), ("Modifiers", &mut o.mods), ("Comp", &mut o.comp), ("Theme", &mut o.theme), ("Keymaps", &mut o.keymaps)] {
                if let Some(sec) = ini.section(name) {
                    for (k, v) in sec {
                        map.insert(k.to_string(), v.to_string());
                    }
                }
            }
        }
        o
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let mut out = String::from("; etterna-rs settings, layered over the comp install's Save\n");
        for (name, map) in [("Preferences", &self.prefs), ("PlayerConfig", &self.player), ("Modifiers", &self.mods), ("Comp", &self.comp), ("Theme", &self.theme), ("Keymaps", &self.keymaps)] {
            if map.is_empty() {
                continue;
            }
            out.push_str(&format!("\n[{name}]\n"));
            for (k, v) in map {
                out.push_str(&format!("{k}={v}\n"));
            }
        }
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension("ini.tmp");
        std::fs::write(&tmp, out)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}
