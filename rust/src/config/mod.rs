//! Everything read from an existing Etterna/comp install. Read-only: this
//! never writes into the install.

pub mod ini;
pub mod keymaps;
pub mod modifiers;
pub mod prefs;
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
        let keymap = if keymap_path.exists() {
            Keymap::load(&keymap_path, &game)?
        } else {
            Keymap::from_ini(&ini::Ini::default(), &game)
        };
        let profile = Profile::load(&save_dir, &prefs.default_profile_p1, &game);
        let noteskins = list_dirs(&game_dir.join("NoteSkins").join(&game));

        // Etterna applies the profile's modifiers on top of the global default.
        let mut modstr = prefs.default_modifiers.clone();
        if let Some(pm) = &profile.default_modifiers {
            if !modstr.is_empty() {
                modstr.push_str(", ");
            }
            modstr.push_str(pm);
        }
        let modifiers = Modifiers::parse(&modstr, &noteskins);

        Ok(GameConfig {
            game_dir,
            save_dir,
            prefs,
            keymap,
            profile,
            modifiers,
            noteskins,
        })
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
        let base = self.game_dir.join("NoteSkins").join(&self.prefs.current_game);
        let name = self.modifiers.noteskin.clone().unwrap_or_else(|| "default".into());
        let dir = base.join(&name);
        if dir.is_dir() {
            Some(dir)
        } else {
            let d = base.join("default");
            d.is_dir().then_some(d)
        }
    }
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
