//! Save/Preferences.ini, read with the same keys and defaults as Etterna's
//! PrefsManager. Unknown keys are kept in `raw` so nothing is lost.

use super::ini::Ini;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Preferences {
    pub raw: BTreeMap<String, String>,

    pub additional_song_folders: Vec<PathBuf>,
    pub additional_folders: Vec<PathBuf>,
    pub current_game: String,
    pub default_profile_p1: String,
    pub default_modifiers: String,
    pub theme: String,

    pub global_offset_seconds: f32,
    pub visual_delay_seconds: f32,

    pub timing_window_scale: f32,
    pub tw_w1: f32,
    pub tw_w2: f32,
    pub tw_w3: f32,
    pub tw_w4: f32,
    pub tw_w5: f32,
    pub tw_mine: f32,
    pub tw_hold: f32,
    pub tw_roll: f32,

    pub sound_volume_master: f32,
    pub sound_volume_bgm: f32,
    pub enable_pitch_rates: bool,

    pub display_width: u32,
    pub display_height: u32,
    pub windowed: bool,
    pub vsync: bool,
    pub frame_limit: u32,
    pub frame_limit_gameplay: u32,

    pub show_backgrounds: bool,
    pub bg_brightness: f32,
    pub center_1player: bool,
    pub full_tap_explosions: bool,
    pub min_tns_to_hide_notes: String,
    pub use_mid_grades: bool,
    pub disable_chord_cohesion: bool,
    pub life_difficulty_scale: f32,
}

fn parse_bool(v: Option<&String>, d: bool) -> bool {
    match v.map(|s| s.trim()) {
        Some("1") | Some("true") | Some("True") => true,
        Some("0") | Some("false") | Some("False") => false,
        _ => d,
    }
}
fn parse_f32(v: Option<&String>, d: f32) -> f32 {
    v.and_then(|s| s.trim().parse().ok()).unwrap_or(d)
}
fn parse_u32(v: Option<&String>, d: u32) -> u32 {
    v.and_then(|s| s.trim().parse().ok()).unwrap_or(d)
}
fn parse_str(v: Option<&String>, d: &str) -> String {
    v.cloned().unwrap_or_else(|| d.to_string())
}
fn parse_folders(v: Option<&String>) -> Vec<PathBuf> {
    v.map(|s| {
        s.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect()
    })
    .unwrap_or_default()
}

impl Default for Preferences {
    fn default() -> Self {
        Self::from_map(BTreeMap::new())
    }
}

impl Preferences {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let ini = Ini::load(path)?;
        let mut map = BTreeMap::new();
        if let Some(sec) = ini.section("Options") {
            for (k, v) in sec {
                map.insert(k.to_string(), v.to_string());
            }
        }
        let mut p = Self::from_map(map);
        // Per-game modifiers (`[Game-dance] DefaultModifiers=`) win when set.
        if let Some(m) = ini.get(&format!("Game-{}", p.current_game), "DefaultModifiers") {
            if !m.trim().is_empty() {
                p.default_modifiers = m.to_string();
            }
        }
        Ok(p)
    }

    fn from_map(raw: BTreeMap<String, String>) -> Self {
        let g = |k: &str| raw.get(k);
        Preferences {
            additional_song_folders: parse_folders(g("AdditionalSongFolders")),
            additional_folders: parse_folders(g("AdditionalFolders")),
            current_game: parse_str(g("CurrentGame"), "dance"),
            default_profile_p1: parse_str(g("DefaultLocalProfileIDP1"), "00000000"),
            default_modifiers: parse_str(g("DefaultModifiers"), ""),
            theme: parse_str(g("Theme"), "comp"),
            global_offset_seconds: parse_f32(g("GlobalOffsetSeconds"), 0.0),
            visual_delay_seconds: parse_f32(g("VisualDelaySeconds"), 0.0),
            timing_window_scale: parse_f32(g("TimingWindowScale"), 1.0),
            tw_w1: parse_f32(g("TimingWindowSecondsW1"), 0.0225),
            tw_w2: parse_f32(g("TimingWindowSecondsW2"), 0.045),
            tw_w3: parse_f32(g("TimingWindowSecondsW3"), 0.090),
            tw_w4: parse_f32(g("TimingWindowSecondsW4"), 0.135),
            tw_w5: parse_f32(g("TimingWindowSecondsW5"), 0.180),
            tw_mine: parse_f32(g("TimingWindowSecondsMine"), 0.075),
            tw_hold: parse_f32(g("TimingWindowSecondsHold"), 0.250),
            tw_roll: parse_f32(g("TimingWindowSecondsRoll"), 0.500),
            sound_volume_master: parse_f32(g("SoundVolumeMaster"), 1.0),
            sound_volume_bgm: parse_f32(g("SoundVolumeBGM"), 0.4),
            enable_pitch_rates: parse_bool(g("EnablePitchRates"), true),
            display_width: parse_u32(g("DisplayWidth"), 1280),
            display_height: parse_u32(g("DisplayHeight"), 720),
            windowed: parse_bool(g("Windowed"), true),
            vsync: parse_bool(g("Vsync"), false),
            frame_limit: parse_u32(g("FrameLimit"), 0),
            frame_limit_gameplay: parse_u32(g("FrameLimitGameplay"), 0),
            show_backgrounds: parse_bool(g("ShowBackgrounds"), true),
            bg_brightness: parse_f32(g("BGBrightness"), 0.2),
            center_1player: parse_bool(g("Center1Player"), true),
            full_tap_explosions: parse_bool(g("FullTapExplosions"), true),
            min_tns_to_hide_notes: parse_str(g("MinTNSToHideNotes"), "W3"),
            use_mid_grades: parse_bool(g("UseMidGrades"), false),
            disable_chord_cohesion: parse_bool(g("DisableChordCohesion"), true),
            life_difficulty_scale: parse_f32(g("LifeDifficultyScale"), 1.0),
            raw,
        }
    }

    /// These preferences with some keys replaced.
    pub fn with_overrides(&self, over: &BTreeMap<String, String>) -> Self {
        if over.is_empty() {
            return self.clone();
        }
        let mut raw = self.raw.clone();
        for (k, v) in over {
            raw.insert(k.clone(), v.clone());
        }
        let mut p = Self::from_map(raw);
        if !over.contains_key("DefaultModifiers") {
            p.default_modifiers = self.default_modifiers.clone();
        }
        p
    }

    /// Etterna clamps the judge scale to (0.001, 1].
    pub fn judge_scale(&self) -> f32 {
        self.timing_window_scale.clamp(0.001, 1.0)
    }

    /// Gameplay music volume. Etterna applies SoundVolumeBGM only to sounds
    /// flagged as BGM (menu/sample music), so gameplay is master only.
    pub fn gameplay_music_volume(&self) -> f32 {
        self.sound_volume_master.clamp(0.0, 1.0)
    }

    /// Menu / preview music volume (master * BGM).
    pub fn menu_music_volume(&self) -> f32 {
        (self.sound_volume_master * self.sound_volume_bgm).clamp(0.0, 1.0)
    }
}
