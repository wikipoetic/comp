//! Everything read from an existing Etterna/comp install. Read-only: this
//! never writes into the install. Settings changed in the port go to our
//! own file (overrides.rs) and are layered on top.

pub mod ini;
pub mod keymaps;
pub mod modifiers;
pub mod overrides;
pub mod prefs;
pub mod presets;
pub mod profile;

use anyhow::{bail, Result};
use std::path::{Path, PathBuf};

pub use keymaps::Keymap;
pub use modifiers::{Modifiers, ScrollSpeed};
pub use prefs::Preferences;
pub use profile::Profile;

#[derive(Debug, Clone)]
pub struct GameConfig {
    pub game_dir: PathBuf,
    pub save_dir: PathBuf,
    pub prefs: Preferences,
    pub keymap: Keymap,
    pub profile: Profile,
    pub modifiers: Modifiers,
    pub noteskins: Vec<String>,
    pub overrides: overrides::Overrides,
    /// comp_settings/themeConfig.lua (global, not per profile)
    pub theme_root: std::collections::BTreeMap<String, crate::lua::LuaValue>,
    /// comp_settings/compConfig.lua (global comp settings: Skin, Font, ...)
    pub comp_root: std::collections::BTreeMap<String, crate::lua::LuaValue>,
    /// What the install itself says, before overrides.
    base_prefs: Preferences,
    base_keymap: ini::Ini,
    base_profile_name: String,
}

/// Rebirth's theme_config defaults (themeConfig.lua `global`).
pub const THEME_DEFAULTS: &[(&str, f64)] = &[
    ("TipType", 1.0), ("ShowVisualizer", 1.0), ("FallbackToAverageColorBG", 1.0), ("StaticBackgrounds", 0.0),
    ("ShowBanners", 1.0), ("VideoBanners", 1.0), ("WheelPosition", 1.0), ("WheelBanners", 1.0), ("WheelSpeed", 15.0),
    ("MeasureLines", 0.0), ("PlayTitleMusic", 1.0), ("PlaySongSelectBGM", 1.0),
];

fn read_lua_table(path: PathBuf) -> std::collections::BTreeMap<String, crate::lua::LuaValue> {
    read_text(path)
        .ok()
        .and_then(|t| match crate::lua::parse_return(&t) {
            Some(crate::lua::LuaValue::Table(m)) => Some(m),
            _ => None,
        })
        .unwrap_or_default()
}

fn lua_num(v: Option<&crate::lua::LuaValue>) -> Option<f64> {
    match v? {
        crate::lua::LuaValue::Bool(b) => Some(*b as i32 as f64),
        crate::lua::LuaValue::Num(n) => Some(*n),
        _ => None,
    }
}

fn str_num(v: &str) -> Option<f64> {
    match v.trim() {
        "true" => Some(1.0),
        "false" => Some(0.0),
        x => x.parse().ok(),
    }
}

impl GameConfig {
    pub fn load(game_dir: Option<&Path>) -> Result<Self> {
        let game_dir = match game_dir {
            Some(d) => d.to_path_buf(),
            None => find_game_dir()?,
        };
        let save_dir = find_save_dir(&game_dir);
        let prefs_path = save_dir.join("Preferences.ini");
        let prefs = if prefs_path.exists() {
            Preferences::load(&prefs_path)?
        } else {
            eprintln!("warning: {} not found, using Etterna defaults", prefs_path.display());
            Preferences::default()
        };
        let game = prefs.current_game.clone();
        let keymap_path = save_dir.join("Keymaps.ini");
        let base_keymap = if keymap_path.exists() { ini::Ini::load(&keymap_path)? } else { ini::Ini::default() };
        let keymap = Keymap::from_ini(&base_keymap, &game);
        let profile = Profile::load(&save_dir, &prefs.default_profile_p1, &game);
        crate::osk::import_installed(&game_dir, &save_dir);
        crate::osk::ensure_builtin();
        let noteskins = noteskins_for(&game_dir, &game);
        let theme_root = read_lua_table(save_dir.join("comp_settings").join("themeConfig.lua"));
        let comp_root = read_lua_table(save_dir.join("comp_settings").join("compConfig.lua"));
        let base_profile_name = profile.display_name.clone();
        let mut cfg = GameConfig {
            game_dir,
            save_dir,
            base_prefs: prefs.clone(),
            base_keymap,
            prefs,
            keymap,
            profile,
            modifiers: Modifiers::default(),
            noteskins,
            overrides: overrides::Overrides::load(),
            theme_root,
            comp_root,
            base_profile_name,
        };
        cfg.rebuild();
        // the port may have picked another profile or game than comp's Save
        if cfg.prefs.default_profile_p1 != cfg.base_prefs.default_profile_p1 || cfg.prefs.current_game != game {
            cfg.reload();
        }
        Ok(cfg)
    }

    /// Read the profile and noteskins of the chosen profile and game again.
    fn reload(&mut self) {
        let game = self.prefs.current_game.clone();
        self.profile = Profile::load(&self.save_dir, &self.prefs.default_profile_p1, &game);
        self.base_profile_name = self.profile.display_name.clone();
        self.noteskins = noteskins_for(&self.game_dir, &game);
        self.rebuild();
    }

    /// Play as another of comp's profiles.
    pub fn set_profile(&mut self, id: &str) {
        self.set_pref("DefaultLocalProfileIDP1", id);
        self.reload();
    }

    pub fn set_game(&mut self, game: &str) {
        self.set_pref("CurrentGame", game);
        self.reload();
    }

    /// The profile's "avatar", "judgment" or "toasty" as a path under the
    /// install: the port's pick, else assetsConfig.lua's.
    pub fn asset(&self, kind: &str) -> Option<PathBuf> {
        if let Some(rel) = self.overrides.comp.get(&self.asset_key(kind)) {
            let p = self.game_dir.join(rel);
            if p.exists() {
                return Some(p);
            }
        }
        profile::configured_asset(&self.save_dir, &self.profile.guid, kind)
    }

    pub fn set_asset(&mut self, kind: &str, path: &Path) {
        let rel = path.strip_prefix(&self.game_dir).unwrap_or(path).to_string_lossy().into_owned();
        let key = self.asset_key(kind);
        self.set_comp(&key, rel);
    }

    fn asset_key(&self, kind: &str) -> String {
        format!("Asset.{kind}.{}", self.profile.id)
    }

    /// Re-apply the port's settings over what the install holds.
    fn rebuild(&mut self) {
        self.prefs = self.base_prefs.with_overrides(&self.overrides.prefs);
        self.profile.theme = profile::ThemePlayerConfig::from_root(&self.profile.player_root, "4K", &self.overrides.player);
        // Etterna applies the profile's modifiers on top of the global default.
        let mut modstr = self.prefs.default_modifiers.clone();
        let pm = self.overrides.mods.get(&self.prefs.current_game).cloned().or_else(|| self.profile.default_modifiers.clone());
        if let Some(pm) = pm {
            if !modstr.is_empty() {
                modstr.push_str(", ");
            }
            modstr.push_str(&pm);
        }
        self.modifiers = Modifiers::parse(&modstr, &self.noteskins);
        self.profile.display_name = self.overrides.comp.get(&format!("ProfileName.{}", self.profile.id)).cloned().unwrap_or_else(|| self.base_profile_name.clone());
        self.keymap = Keymap::from_ini(&self.keymap_ini(), &self.prefs.current_game);
        self.profile.avatar = self.asset("avatar");
    }

    /// Keymaps.ini with the port's key changes on top.
    pub fn keymap_ini(&self) -> ini::Ini {
        let mut ini = self.base_keymap.clone();
        for (k, v) in &self.overrides.keymaps {
            if let Some((game, key)) = k.split_once('.') {
                ini.set(game, key, v);
            }
        }
        ini
    }

    /// Bind a game button (`1_Left`, `1_Back`, ...) of `game` to the
    /// Keymaps.ini value `value` (`Key_z::Key_x`), in the port's settings.
    pub fn set_keymap(&mut self, game: &str, key: &str, value: &str) {
        let base = self.base_keymap.get(game, key).unwrap_or("");
        let k = format!("{game}.{key}");
        if value == base {
            self.overrides.keymaps.remove(&k);
        } else {
            self.overrides.keymaps.insert(k, value.to_string());
        }
        self.commit();
    }

    /// Drop the port's key changes.
    pub fn reset_keymaps(&mut self) {
        self.overrides.keymaps.clear();
        self.commit();
    }

    fn commit(&mut self) {
        self.rebuild();
        if let Err(e) = self.overrides.save() {
            eprintln!("settings: could not save: {e:#}");
        }
    }

    /// Save `overrides` after changing it directly.
    pub fn save_changes(&mut self) {
        self.commit();
    }

    /// Change a Preferences.ini [Options] value (kept in the port's settings).
    pub fn set_pref(&mut self, key: &str, value: impl Into<String>) {
        self.overrides.prefs.insert(key.to_string(), value.into());
        self.commit();
    }

    /// Change a playerConfig.lua value (`ReceptorSize`, `GameplaySizes.NoteFieldWidth`, ...).
    /// A layout key without a keymode (`GameplaySizes.NoteFieldWidth`) applies
    /// to every keymode, so it drops the per-keymode values a preset set.
    pub fn set_player(&mut self, key: &str, value: impl Into<String>) {
        for prefix in ["GameplayXYCoordinates.", "GameplaySizes."] {
            if let Some(name) = key.strip_prefix(prefix).filter(|n| !n.contains('.')) {
                self.overrides.player.retain(|k, _| !(k.starts_with(prefix) && k.ends_with(&format!(".{name}")) && k.len() > prefix.len() + name.len() + 1));
            }
        }
        self.overrides.player.insert(key.to_string(), value.into());
        self.commit();
    }

    /// Replace the player's modifiers for the current game.
    pub fn set_modifiers(&mut self, m: &Modifiers) {
        self.overrides.mods.insert(self.prefs.current_game.clone(), m.to_mod_string());
        self.commit();
    }

    /// Change a compConfig.lua value (AccentColor, ...).
    pub fn set_comp(&mut self, key: &str, value: impl Into<String>) {
        self.overrides.comp.insert(key.to_string(), value.into());
        self.commit();
    }

    /// A themeConfig.lua switch (Rebirth's theme_config defaults when unset).
    pub fn theme_on(&self, key: &str) -> bool {
        self.theme_num(key) != 0.0
    }

    /// A themeConfig.lua `global` value (bools as 0/1).
    pub fn theme_num(&self, key: &str) -> f64 {
        if let Some(v) = self.overrides.theme.get(key).and_then(|v| str_num(v)) {
            return v;
        }
        let global = match self.theme_root.get("global") {
            Some(crate::lua::LuaValue::Table(g)) => lua_num(g.get(key)),
            _ => None,
        };
        global
            .or_else(|| lua_num(self.theme_root.get(key)))
            .or_else(|| THEME_DEFAULTS.iter().find(|d| d.0 == key).map(|d| d.1))
            .unwrap_or(0.0)
    }

    /// A compConfig.lua value as text (port setting, else comp's file).
    pub fn comp_str(&self, key: &str) -> Option<String> {
        if let Some(v) = self.overrides.comp.get(key) {
            return Some(v.clone());
        }
        // "Theme.Colors": a key of a nested table
        let mut parts = key.split('.');
        let mut v = self.comp_root.get(parts.next()?)?;
        for p in parts {
            match v {
                crate::lua::LuaValue::Table(t) => v = t.get(p)?,
                _ => return None,
            }
        }
        match v {
            crate::lua::LuaValue::Str(s) => Some(s.clone()),
            crate::lua::LuaValue::Bool(b) => Some(b.to_string()),
            crate::lua::LuaValue::Num(n) => Some(n.to_string()),
            _ => None,
        }
    }

    /// A compConfig.lua switch, `default` when neither the port nor comp set it.
    pub fn comp_on(&self, key: &str, default: bool) -> bool {
        self.comp_str(key).and_then(|v| str_num(&v)).map(|v| v != 0.0).unwrap_or(default)
    }

    pub fn set_theme(&mut self, key: &str, value: impl Into<String>) {
        self.overrides.theme.insert(key.to_string(), value.into());
        self.commit();
    }

    /// Drop every port setting, back to what comp's Save says.
    pub fn reset_overrides(&mut self) {
        self.overrides.prefs.clear();
        self.overrides.player.clear();
        self.overrides.mods.clear();
        self.overrides.comp.clear();
        self.overrides.theme.clear();
        self.overrides.keymaps.clear();
        self.commit();
    }

    /// Songs folders in the order Etterna scans them.
    pub fn song_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = vec![self.game_dir.join("Songs"), self.game_dir.join("AdditionalSongs")];
        for d in &self.prefs.additional_song_folders {
            dirs.push(if d.is_absolute() { d.clone() } else { self.game_dir.join(d) });
        }
        for d in &self.prefs.additional_folders {
            let base = if d.is_absolute() { d.clone() } else { self.game_dir.join(d) };
            dirs.push(base.join("Songs"));
        }
        // the port's own (map imports)
        dirs.push(overrides::data_dir().join("Songs"));
        let mut seen = Vec::new();
        dirs.retain(|d| {
            let key = d.to_string_lossy().to_lowercase();
            let keep = d.is_dir() && !seen.contains(&key);
            seen.push(key);
            keep
        });
        dirs
    }

    pub fn noteskin_dir(&self) -> Option<PathBuf> {
        self.noteskin_dir_for(&self.prefs.current_game)
    }

    /// The chosen noteskin in a game's folder, else that game's default.
    /// Solo has no folder of its own and borrows dance's.
    pub fn noteskin_dir_for(&self, game: &str) -> Option<PathBuf> {
        let mut base = self.game_dir.join("NoteSkins").join(game);
        if !base.is_dir() && game == "solo" {
            base = self.game_dir.join("NoteSkins").join("dance");
        }
        let name = self.modifiers.noteskin.clone().unwrap_or_else(|| "default".into());
        let dir = base.join(&name);
        if dir.is_dir() {
            Some(dir)
        } else {
            let d = base.join("default");
            d.is_dir().then_some(d)
        }
    }

    /// This config with the player's positions and sizes for another
    /// keymode ("6K", "7K", ...), as Rebirth keeps them per keymode.
    pub fn for_keymode(&self, keymode: &str) -> GameConfig {
        let mut c = self.clone();
        c.profile.theme = profile::ThemePlayerConfig::from_root(&c.profile.player_root, keymode, &c.overrides.player);
        c
    }

    /// comp's "4K Only" (Preference Comp4KOnly): hide other keymodes.
    pub fn only_4k(&self) -> bool {
        self.prefs.raw.get("Comp4KOnly").map(|v| v.trim() == "1" || v.trim().eq_ignore_ascii_case("true")).unwrap_or(false)
    }

    /// Steps types the song wheel lists: the current game's styles, or
    /// just 4K with comp's filter on.
    pub fn shown_steps_types(&self) -> Vec<&'static str> {
        let mut v = crate::style::steps_types_for_game(&self.prefs.current_game);
        if v.is_empty() {
            v = crate::style::steps_types_for_game("dance");
        }
        if self.only_4k() {
            v.retain(|st| crate::chart::columns_for(st) == Some(4));
        }
        v
    }
}

/// A text file Etterna wrote. Those aren't always UTF-8 (song names from
/// Latin-1 charts end up raw in Etterna.xml), so bad bytes become U+FFFD
/// instead of failing the whole read.
pub fn read_text(path: impl AsRef<std::path::Path>) -> std::io::Result<String> {
    std::fs::read(path).map(|b| match String::from_utf8(b) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    })
}

/// A game's noteskins, comp skins (the skin editor's) first.
fn noteskins_for(game_dir: &Path, game: &str) -> Vec<String> {
    let mut v = list_dirs(&game_dir.join("NoteSkins").join(game));
    for (i, n) in crate::osk::installed().into_iter().enumerate() {
        if !v.iter().any(|x| x.eq_ignore_ascii_case(&n)) {
            v.insert(i.min(v.len()), n);
        }
    }
    v
}

pub fn list_dirs(path: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(path)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|s| s.to_lowercase());
    out
}

fn looks_like_install(d: &Path) -> bool {
    d.join("Save").is_dir() || d.join("NoteSkins").is_dir() || d.join("Songs").is_dir()
}

fn find_game_dir() -> Result<PathBuf> {
    if let Ok(d) = std::env::var("ETTERNA_DIR") {
        return Ok(PathBuf::from(d));
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        for a in exe.ancestors().skip(1).take(4) {
            candidates.push(a.to_path_buf());
        }
    }
    candidates.push(PathBuf::from(r"C:\Games\comp"));
    candidates.push(PathBuf::from(r"C:\Games\Etterna"));
    // A folder with a real Save/Preferences.ini wins over one that merely
    // has game folders (like the source checkout).
    if let Some(c) = candidates.iter().find(|c| c.join("Save").join("Preferences.ini").is_file()) {
        return Ok(c.clone());
    }
    if let Some(c) = candidates.iter().find(|c| looks_like_install(c)) {
        return Ok(c.clone());
    }
    bail!("could not find an Etterna/comp install; pass --game-dir or set ETTERNA_DIR")
}

/// Portable installs keep Save next to the game; otherwise Etterna uses
/// %APPDATA%/Etterna/Save.
fn find_save_dir(game_dir: &Path) -> PathBuf {
    let local = game_dir.join("Save");
    if local.is_dir() {
        return local;
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let d = PathBuf::from(appdata).join("Etterna").join("Save");
        if d.is_dir() {
            return d;
        }
    }
    local
}
