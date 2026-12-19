//! comp's playfield presets (Scripts/20 comp_presets.lua): a named snapshot
//! of the HUD layout per keymode, the HUD toggles and the modifier string,
//! stored as `<name>.compreset` JSON with positions as screen fractions.
//!
//! The port keeps its presets in %LOCALAPPDATA%\etterna-rs\presets and also
//! lists comp's own (Save/comp_settings/presets), which it only reads. A
//! comp preset "deleted" here is hidden through `[Comp] DeletedPresets`.
//! Export writes to %LOCALAPPDATA%\etterna-rs\Exports; Import reads that
//! folder and comp's Exports folder.

use super::profile::{ThemePlayerConfig, PLAYER_DEFAULTS, PLAYER_NUMBERS, SIZE_DEFAULTS, XY_DEFAULTS};
use super::GameConfig;
use crate::lua::LuaValue;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const DEFAULT_NAME: &str = "Default";
const FORMAT: &str = "compreset";
const EXT: &str = "compreset";

/// playerConfig keys a preset carries (SETTING_KEYS).
const SETTING_KEYS: &[&str] = &[
    "BPMDisplay", "DisplayPercent", "ErrorBar", "FullProgressBar", "JudgeCounter", "LaneCover", "DisplayMean", "DisplayEWMA",
    "DisplayStdDev", "Leaderboard", "MeasureCounter", "MiniProgressBar", "NPSDisplay", "NPSGraph", "PlayerInfo", "RateDisplay",
    "TargetTracker", "JudgmentText", "JudgmentTweens", "ComboText", "ComboGlow", "ComboLabel", "ComboTweens", "CBHighlight",
    "ScreenFilter", "TargetGoal", "TargetTrackerMode", "ReceptorSize", "ErrorBarCount", "CompChartDan", "CompPlayerStats",
    "CompLiveMSD",
];

/// sizes measured in pixels (the rest of GameplaySizes are zooms)
fn size_axis(k: &str) -> Option<char> {
    match k {
        "ErrorBarWidth" => Some('X'),
        "ErrorBarHeight" | "CoverHeight" => Some('Y'),
        _ => None,
    }
}

fn coord_axis(k: &str) -> Option<char> {
    k.chars().last().filter(|c| *c == 'X' || *c == 'Y')
}

/// COMP.safeName: trimmed, no characters Windows refuses in file names.
pub fn safe_name(name: &str) -> String {
    name.trim().chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect()
}

fn own_dir() -> PathBuf {
    super::overrides::data_dir().join("presets")
}
fn comp_dir(cfg: &GameConfig) -> PathBuf {
    cfg.save_dir.join("comp_settings").join("presets")
}
pub fn export_dir() -> PathBuf {
    super::overrides::data_dir().join("Exports")
}

fn files(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(EXT)))
                .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p)))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|f| f.0.to_lowercase());
    v
}

fn deleted(cfg: &GameConfig) -> Vec<String> {
    cfg.overrides.comp.get("DeletedPresets").map(|s| s.split(';').filter(|x| !x.is_empty()).map(str::to_string).collect()).unwrap_or_default()
}

fn set_deleted(cfg: &mut GameConfig, list: &[String]) {
    if list.is_empty() {
        cfg.overrides.comp.remove("DeletedPresets");
    } else {
        cfg.overrides.comp.insert("DeletedPresets".into(), list.join(";"));
    }
}

/// The preset file for a name: ours first, then comp's (unless hidden).
fn path_of(cfg: &GameConfig, name: &str) -> Option<PathBuf> {
    let file = format!("{}.{EXT}", safe_name(name));
    let own = own_dir().join(&file);
    if own.is_file() {
        return Some(own);
    }
    let comp = comp_dir(cfg).join(&file);
    (comp.is_file() && !deleted(cfg).iter().any(|d| d.eq_ignore_ascii_case(name))).then_some(comp)
}

/// Every preset name, sorted.
pub fn list(cfg: &GameConfig) -> Vec<String> {
    let hidden = deleted(cfg);
    let mut names: Vec<String> = files(&own_dir()).into_iter().map(|f| f.0).collect();
    for (n, _) in files(&comp_dir(cfg)) {
        if !names.iter().any(|x| x.eq_ignore_ascii_case(&n)) && !hidden.iter().any(|d| d.eq_ignore_ascii_case(&n)) {
            names.push(n);
        }
    }
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// The profile's active preset ("" when the playfield isn't a saved one).
pub fn active(cfg: &GameConfig) -> String {
    cfg.overrides.comp.get("ActivePreset").cloned().unwrap_or_else(|| cfg.profile.active_preset.clone())
}

/// PRESETS.decode: JSON with format "compreset" and a usable name.
pub fn decode(text: &str) -> Result<Value, String> {
    let mut v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("not JSON ({e})"))?;
    let o = v.as_object_mut().ok_or("not a preset")?;
    if o.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("not a .compreset file".into());
    }
    if o.get("name").and_then(Value::as_str).map(safe_name).unwrap_or_default().is_empty() {
        return Err("preset has no name".into());
    }
    for k in ["layouts", "settings"] {
        if !o.get(k).is_some_and(Value::is_object) {
            o.insert(k.into(), json!({}));
        }
    }
    if !o.get("mods").is_some_and(Value::is_string) {
        o.insert("mods".into(), json!(""));
    }
    Ok(v)
}

pub fn load(cfg: &GameConfig, name: &str) -> Result<Value, String> {
    let p = path_of(cfg, name).ok_or("preset not found")?;
    decode(&super::read_text(&p).map_err(|e| e.to_string())?)
}

/// Write into the port's own preset folder.
fn store(cfg: &mut GameConfig, preset: &mut Value) -> Result<String, String> {
    let name = safe_name(preset["name"].as_str().unwrap_or_default());
    if name.is_empty() {
        return Err("Type a name.".into());
    }
    preset["name"] = json!(name);
    let dir = own_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(preset).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{name}.{EXT}")), text).map_err(|e| e.to_string())?;
    let mut hidden = deleted(cfg);
    hidden.retain(|d| !d.eq_ignore_ascii_case(&name));
    set_deleted(cfg, &hidden);
    Ok(name)
}

/// Keymodes with a layout: the profile's, the port's per-keymode values and 4K.
fn keymodes(cfg: &GameConfig) -> Vec<String> {
    let mut v = vec!["4K".to_string()];
    for t in ["GameplayXYCoordinates", "GameplaySizes"] {
        if let Some(LuaValue::Table(m)) = cfg.profile.player_root.get(t) {
            v.extend(m.keys().cloned());
        }
    }
    for k in cfg.overrides.player.keys() {
        if let Some((km, _)) = k.strip_prefix("GameplayXYCoordinates.").or_else(|| k.strip_prefix("GameplaySizes.")).and_then(|r| r.split_once('.')) {
            v.push(km.to_string());
        }
    }
    v.sort();
    v.dedup();
    v
}

fn to_fractions(map: &std::collections::BTreeMap<String, f32>, w: f32, h: f32, axis: fn(&str) -> Option<char>) -> Map<String, Value> {
    map.iter()
        .map(|(k, v)| {
            let f = match axis(k) {
                Some('X') => *v / w,
                Some('Y') => *v / h,
                _ => *v,
            };
            (k.clone(), json!((f as f64 * 1e6).round() / 1e6))
        })
        .collect()
}

/// PRESETS.capture: the playfield as it is now.
pub fn capture(cfg: &GameConfig, name: &str) -> Value {
    let th = &cfg.profile.theme;
    let mut settings = Map::new();
    for k in SETTING_KEYS {
        let v = match th.root.get(*k) {
            Some(LuaValue::Bool(b)) => json!(b),
            Some(LuaValue::Num(n)) => json!(n),
            _ if PLAYER_NUMBERS.contains(k) => json!(th.num(k)),
            _ => json!(th.on(k)),
        };
        settings.insert(k.to_string(), v);
    }
    let mut layouts = Map::new();
    for km in keymodes(cfg) {
        let t = ThemePlayerConfig::from_root(&cfg.profile.player_root, &km, &cfg.overrides.player);
        let (mut xy, mut sizes) = (t.xy.clone(), t.sizes.clone());
        if km == "4K" {
            for (k, v) in XY_DEFAULTS {
                xy.entry(k.to_string()).or_insert(*v);
            }
            for (k, v) in SIZE_DEFAULTS {
                sizes.entry(k.to_string()).or_insert(*v);
            }
        }
        let (w, h) = (th.theme_width.max(1.0), th.theme_height.max(1.0));
        layouts.insert(km, json!({ "coords": to_fractions(&xy, w, h, coord_axis), "sizes": to_fractions(&sizes, w, h, size_axis) }));
    }
    json!({
        "format": FORMAT,
        "version": 1,
        "name": safe_name(name),
        "mods": cfg.modifiers.to_mod_string(),
        "settings": settings,
        "layouts": layouts,
    })
}

/// The Default preset: Rebirth's stock layout and toggles, no mods (picking
/// it keeps the noteskin and scroll speed).
fn default_preset() -> Value {
    let mut settings = Map::new();
    for k in SETTING_KEYS {
        let d = PLAYER_DEFAULTS.iter().find(|d| d.0 == *k).map(|d| d.1).unwrap_or(0.0);
        settings.insert(k.to_string(), if PLAYER_NUMBERS.contains(k) { json!(d) } else { json!(d != 0.0) });
    }
    let xy = XY_DEFAULTS.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    let sizes = SIZE_DEFAULTS.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    json!({
        "format": FORMAT, "version": 1, "name": DEFAULT_NAME, "mods": "", "settings": settings,
        "layouts": { "4K": { "coords": to_fractions(&xy, 1280.0, 720.0, coord_axis), "sizes": to_fractions(&sizes, 1280.0, 720.0, size_axis) } },
    })
}

/// A Default preset exists somewhere (comp makes one on profile load).
pub fn ensure_default(cfg: &mut GameConfig) {
    if path_of(cfg, DEFAULT_NAME).is_none() {
        let _ = store(cfg, &mut default_preset());
    }
}

/// PRESETS.apply + setActiveName: put a preset's values into the port's settings.
pub fn apply(cfg: &mut GameConfig, preset: &Value) {
    let (w, h) = (cfg.profile.theme.theme_width, cfg.profile.theme.theme_height);
    let over = &mut cfg.overrides.player;
    if let Some(s) = preset["settings"].as_object() {
        for (k, v) in s {
            let val = match v {
                Value::Bool(b) => b.to_string(),
                Value::Number(n) => n.to_string(),
                _ => continue,
            };
            over.insert(k.clone(), val);
        }
    }
    if let Some(layouts) = preset["layouts"].as_object() {
        over.retain(|k, _| !k.starts_with("GameplayXYCoordinates.") && !k.starts_with("GameplaySizes."));
        for (km, l) in layouts {
            for (table, axis) in [("coords", coord_axis as fn(&str) -> Option<char>), ("sizes", size_axis)] {
                let prefix = if table == "coords" { "GameplayXYCoordinates" } else { "GameplaySizes" };
                for (k, v) in l[table].as_object().into_iter().flatten() {
                    let Some(f) = v.as_f64() else { continue };
                    let px = match axis(k) {
                        Some('X') => f * w as f64,
                        Some('Y') => f * h as f64,
                        _ => f,
                    };
                    over.insert(format!("{prefix}.{km}.{k}"), format!("{}", (px * 1e4).round() / 1e4));
                }
            }
        }
    }
    if let Some(m) = preset["mods"].as_str().filter(|m| !m.trim().is_empty()) {
        cfg.overrides.mods.insert(cfg.prefs.current_game.clone(), m.trim().to_string());
    }
    cfg.overrides.comp.insert("ActivePreset".into(), preset["name"].as_str().unwrap_or_default().to_string());
    cfg.commit();
}

/// PRESETS.select: load, apply, make active.
pub fn select(cfg: &mut GameConfig, name: &str) -> Result<(), String> {
    let p = load(cfg, name).map_err(|e| format!("Could not load preset {name}: {e}"))?;
    apply(cfg, &p);
    Ok(())
}

/// PRESETS.saveCurrentAs: the playfield into a preset, which becomes active.
pub fn save_current_as(cfg: &mut GameConfig, name: &str) -> Result<String, String> {
    let mut p = capture(cfg, name);
    let name = store(cfg, &mut p)?;
    cfg.overrides.comp.insert("ActivePreset".into(), name.clone());
    cfg.commit();
    Ok(name)
}

/// PRESETS.delete (the Default preset stays).
pub fn delete(cfg: &mut GameConfig, name: &str) -> Result<(), String> {
    if name.eq_ignore_ascii_case(DEFAULT_NAME) {
        return Err("The Default preset can't be deleted.".into());
    }
    let file = format!("{}.{EXT}", safe_name(name));
    let own = own_dir().join(&file);
    if own.is_file() {
        std::fs::remove_file(&own).map_err(|e| e.to_string())?;
    }
    if comp_dir(cfg).join(&file).is_file() {
        let mut hidden = deleted(cfg);
        hidden.push(safe_name(name));
        set_deleted(cfg, &hidden);
    }
    if active(cfg) == name {
        cfg.overrides.comp.insert("ActivePreset".into(), String::new());
    }
    cfg.commit();
    Ok(())
}

/// PRESETS.export: copy the preset file to the Exports folder.
pub fn export(cfg: &GameConfig, name: &str) -> Result<PathBuf, String> {
    let src = path_of(cfg, name).ok_or("preset not found")?;
    let dir = export_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dst = dir.join(format!("{}.{EXT}", safe_name(name)));
    std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
    Ok(dst)
}

/// PRESETS.importAll: every valid .compreset in the Exports folders (ours,
/// then comp's, read only). Returns imported names and (file, reason) skips.
pub fn import_all(cfg: &mut GameConfig) -> (Vec<String>, Vec<(String, String)>) {
    let (mut done, mut skipped) = (Vec::new(), Vec::new());
    for dir in [export_dir(), cfg.game_dir.join("Exports")] {
        for (stem, path) in files(&dir) {
            match super::read_text(&path).map_err(|e| e.to_string()).and_then(|t| decode(&t)) {
                Ok(mut p) => match store(cfg, &mut p) {
                    Ok(n) if !done.contains(&n) => done.push(n),
                    Ok(_) => {}
                    Err(e) => skipped.push((format!("{stem}.{EXT}"), e)),
                },
                Err(e) => skipped.push((format!("{stem}.{EXT}"), e)),
            }
        }
    }
    cfg.commit();
    (done, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_and_names() {
        assert_eq!(safe_name("  a/b:c "), "a_b_c");
        assert!(decode("{\"format\":\"x\",\"name\":\"a\"}").is_err());
        let p = decode("{\"format\":\"compreset\",\"name\":\"a\"}").unwrap();
        assert_eq!(p["mods"], json!(""));
        assert!(p["layouts"].is_object());
        let d = default_preset();
        assert_eq!(d["layouts"]["4K"]["coords"]["ErrorBarX"], json!(0.5));
        assert_eq!(d["settings"]["ReceptorSize"], json!(100.0));
        assert_eq!(d["settings"]["BPMDisplay"], json!(true));
    }
}
