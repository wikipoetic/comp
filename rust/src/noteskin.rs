//! Loads Etterna/StepMania noteskins from disk without running their Lua.
//!
//! Resolution follows NoteSkinManager: `<Button> <Element>` is looked up in
//! the skin, then its fallback (`common`), then `dance/default`; `.redir`
//! files point at another element; `.lua` actors are scanned for the textures
//! they load (`NOTESKIN:GetPath("_down", "tap note")`, `Texture = "_arrow"`).
//! Rotation and button redirects come from NoteSkin.lua's `Rotate`,
//! `PartsToRotate`, `ButtonRedir`/`RedirTable` tables.

use crate::lua::{self, LuaValue};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SpriteSpec {
    pub path: PathBuf,
    /// Frame grid from the file name ("1x8" = 1 column, 8 rows).
    pub cols: u32,
    pub rows: u32,
    /// Texture-coordinate offset per note colour (metrics
    /// `TapNoteNoteColorTextureCoordSpacingY`); 0 means no quant colours.
    pub color_spacing_y: f32,
    pub doubleres: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Part {
    pub sprite: Option<SpriteSpec>,
    /// Second sprite (receptor press overlay).
    pub overlay: Option<SpriteSpec>,
    pub rotation: f32,
}

#[derive(Debug, Clone, Default)]
pub struct ColumnSkin {
    pub tap: Part,
    pub receptor: Part,
    pub hold_head: Part,
    pub hold_body: Part,
    pub hold_cap: Part,
    pub roll_head: Part,
    pub roll_body: Part,
    pub roll_cap: Part,
    pub mine: Part,
    pub lift: Part,
    /// "Tap Explosion Dim": the flash on a hit.
    pub tap_explosion: Part,
    /// "Hold Explosion": shown while a hold is held.
    pub hold_explosion: Part,
}

/// One ghost-arrow command (`W1Command=diffuse,...;zoom,1;linear,0.06;zoom,1.1;linear,0.06;diffusealpha,0`):
/// colour, the zoom it grows to and how long each half lasts.
#[derive(Debug, Clone, Copy)]
pub struct Flash {
    pub color: [f32; 4],
    pub zoom_from: f32,
    pub zoom_to: f32,
    pub grow: f32,
    pub fade: f32,
}

impl Default for Flash {
    fn default() -> Self {
        Flash { color: [1.0; 4], zoom_from: 1.0, zoom_to: 1.1, grow: 0.06, fade: 0.06 }
    }
}

impl Flash {
    fn parse(cmd: &str) -> Option<Flash> {
        let mut f = Flash { grow: 0.0, fade: 0.0, zoom_to: 1.0, ..Default::default() };
        let mut any = false;
        let mut linears = 0;
        for part in cmd.split(';') {
            let mut it = part.split(',').map(str::trim);
            let name = it.next().unwrap_or("").to_lowercase();
            let nums: Vec<f32> = it.filter_map(|v| v.parse().ok()).collect();
            match (name.as_str(), nums.len()) {
                ("diffuse", n) if n >= 3 => {
                    f.color = [nums[0], nums[1], nums[2], nums.get(3).copied().unwrap_or(1.0)];
                    any = true;
                }
                ("zoom", n) if n >= 1 => {
                    if linears == 0 {
                        f.zoom_from = nums[0];
                        f.zoom_to = nums[0];
                    } else {
                        f.zoom_to = nums[0];
                    }
                }
                ("linear" | "accelerate" | "decelerate" | "sleep", n) if n >= 1 => {
                    if linears == 0 {
                        f.grow = nums[0];
                    } else {
                        f.fade += nums[0];
                    }
                    linears += 1;
                }
                _ => {}
            }
        }
        if linears == 1 {
            // a single tween both grows and fades
            f.fade = f.grow;
            f.grow = 0.0;
        }
        (any && f.grow + f.fade > 0.0).then_some(f)
    }
}

#[derive(Debug, Clone, Default)]
pub struct NoteSkinSpec {
    pub name: String,
    pub columns: Vec<ColumnSkin>,
    /// [GhostArrowDim] W1..W5 then Held (index 5).
    pub flashes: [Option<Flash>; 6],
    /// NoteDisplay StopDrawingHoldBodyOffsetFromTail (px at 64 size).
    pub hold_body_tail_offset: f32,
    /// NoteDisplay HoldLetGoGrayPercent.
    pub let_go_gray: f32,
}

struct SkinDir {
    dir: PathBuf,
    files: Vec<PathBuf>,
    /// "Fallback" for the common skin's file prefix.
    fallback_prefix: bool,
}

impl SkinDir {
    fn new(dir: PathBuf, fallback_prefix: bool) -> Option<Self> {
        let files = std::fs::read_dir(&dir)
            .ok()?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        Some(SkinDir { dir, files, fallback_prefix })
    }
}

/// "_Down Tap Note 1x8 (doubleres).png" → ("_down tap note", 1, 8, true).
fn split_name(file: &Path) -> (String, u32, u32, bool) {
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut s = stem.to_lowercase();
    let doubleres = s.contains("(doubleres)");
    // drop parenthesised hints: (doubleres), (res 64x64), (mipmaps), ...
    while let (Some(a), Some(b)) = (s.find('('), s.find(')')) {
        if b > a {
            s.replace_range(a..=b, "");
        } else {
            break;
        }
    }
    let mut cols = 1;
    let mut rows = 1;
    let mut words: Vec<&str> = s.split_whitespace().collect();
    if let Some(last) = words.last() {
        if let Some((c, r)) = last.split_once('x') {
            if let (Ok(c), Ok(r)) = (c.parse::<u32>(), r.parse::<u32>()) {
                cols = c.max(1);
                rows = r.max(1);
                words.pop();
            }
        }
    }
    (words.join(" "), cols, rows, doubleres)
}

const IMG_EXT: [&str; 4] = ["png", "jpg", "jpeg", "bmp"];

struct Resolver {
    dirs: Vec<SkinDir>,
    color_spacing_y: BTreeMap<String, f32>,
}

impl Resolver {
    /// Find a texture for `name` ("down tap note", "_arrow"), following
    /// redirs and Lua references. Returns up to two sprites.
    fn find(&self, name: &str, depth: u32, skin_only: bool) -> Vec<(PathBuf, u32, u32, bool)> {
        if depth > 6 {
            return vec![];
        }
        let want = name.trim().to_lowercase();
        let dirs = if skin_only { &self.dirs[..1.min(self.dirs.len())] } else { &self.dirs[..] };
        for d in dirs {
            let candidates: Vec<String> = if d.fallback_prefix && !want.starts_with("fallback ") {
                // common/common files are "Fallback <Element>"
                let el = want.split_once(' ').map(|(_, e)| e.to_string()).unwrap_or(want.clone());
                vec![format!("fallback {el}"), want.clone()]
            } else {
                vec![want.clone()]
            };
            for cand in &candidates {
                // images
                for f in &d.files {
                    let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    if !IMG_EXT.contains(&ext.as_str()) {
                        continue;
                    }
                    let (base, c, r, dbl) = split_name(f);
                    if &base == cand {
                        return vec![(f.clone(), c, r, dbl)];
                    }
                }
                // .redir
                for f in &d.files {
                    let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    if ext == "redir" && split_name(f).0 == *cand {
                        if let Ok(t) = crate::config::read_text(f) {
                            let target = t.lines().next().unwrap_or("").trim().to_string();
                            if !target.is_empty() {
                                let r = self.find(&target, depth + 1, false);
                                if !r.is_empty() {
                                    return r;
                                }
                            }
                        }
                    }
                }
                // .lua actor
                for f in &d.files {
                    let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    if ext == "lua" && split_name(f).0 == *cand {
                        if let Ok(t) = crate::config::read_text(f) {
                            let mut out = Vec::new();
                            for refname in lua_texture_refs(&t) {
                                out.extend(self.find(&refname, depth + 1, false).into_iter().take(1));
                                if out.len() >= 2 {
                                    break;
                                }
                            }
                            if !out.is_empty() {
                                return out;
                            }
                        }
                    }
                }
            }
        }
        vec![]
    }

    fn spec(&self, found: (PathBuf, u32, u32, bool), element: &str) -> SpriteSpec {
        let (path, cols, rows, doubleres) = found;
        let key = element.replace(' ', "").to_lowercase();
        let spacing = self.color_spacing_y.get(&key).copied().unwrap_or(0.0);
        SpriteSpec { path, cols, rows, color_spacing_y: spacing, doubleres }
    }
}

/// Texture names a noteskin Lua actor loads, in order.
fn lua_texture_refs(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lower = src.to_string();
    let mut i = 0;
    while i < lower.len() {
        let rest = &lower[i..];
        if let Some(p) = rest.find("GetPath(") {
            let args = &rest[p + 8..];
            let end = args.find(')').unwrap_or(args.len());
            let strs: Vec<String> = quoted(&args[..end]);
            if strs.len() >= 2 {
                out.push(format!("{} {}", strs[0], strs[1]));
            }
            i += p + 8;
            continue;
        }
        break;
    }
    // Texture = "_arrow" / LoadActor("_arrow")
    for key in ["Texture", "LoadActor("] {
        let mut from = 0;
        while let Some(p) = src[from..].find(key) {
            let after = &src[from + p + key.len()..];
            let after = after.trim_start().trim_start_matches('=').trim_start();
            if after.starts_with('"') || after.starts_with('\'') {
                if let Some(s) = quoted(after).into_iter().next() {
                    out.push(s);
                }
            }
            from += p + key.len();
        }
    }
    out
}

fn quoted(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '"' || c == '\'' {
            let mut v = String::new();
            for d in chars.by_ref() {
                if d == c {
                    break;
                }
                v.push(d);
            }
            out.push(v);
        }
    }
    out
}

fn table_f(t: &Option<BTreeMap<String, LuaValue>>, k: &str) -> Option<f32> {
    t.as_ref()?.get(k)?.as_f64().map(|v| v as f32)
}

impl NoteSkinSpec {
    /// `skin_dir` is NoteSkins/<game>/<name>; `buttons` the game buttons
    /// (Left Down Up Right for dance-single).
    pub fn load(skin_dir: &Path, buttons: &[&str]) -> Self {
        let game_dir = skin_dir.parent().map(Path::to_path_buf).unwrap_or_default();
        let root = game_dir.parent().map(Path::to_path_buf).unwrap_or_default();
        // NoteSkinManager's chain: the skin, then each [Global]
        // FallbackNoteSkin in turn ("common" = NoteSkins/common/common).
        let mut dirs = Vec::new();
        let mut next = Some(skin_dir.to_path_buf());
        while let Some(d) = next.take() {
            if dirs.len() > 6 || dirs.iter().any(|x: &SkinDir| x.dir == d) {
                break;
            }
            let fb = crate::config::ini::Ini::load(&d.join("metrics.ini"))
                .ok()
                .and_then(|ini| ini.get("Global", "FallbackNoteSkin").map(|v| v.trim().to_string()));
            dirs.extend(SkinDir::new(d.clone(), false));
            next = match fb.as_deref() {
                Some(f) if f.eq_ignore_ascii_case("common") => None,
                Some("") => None,
                Some(f) => Some(game_dir.join(f)),
                None if d.file_name().map(|n| n != "default").unwrap_or(true) => Some(game_dir.join("default")),
                None => None,
            };
        }
        dirs.extend(SkinDir::new(root.join("common").join("common"), true));

        // metrics.ini: the skin overrides its fallbacks
        let mut color_spacing_y = BTreeMap::new();
        let mut flashes: [Option<Flash>; 6] = [None; 6];
        let mut hold_body_tail_offset = 0.0;
        let mut let_go_gray = 0.25;
        for d in dirs.iter().rev() {
            if let Ok(ini) = crate::config::ini::Ini::load(&d.dir.join("metrics.ini")) {
                if let Some(sec) = ini.section("GhostArrowDim") {
                    for (i, k) in ["W1Command", "W2Command", "W3Command", "W4Command", "W5Command", "HeldCommand"].iter().enumerate() {
                        if let Some(v) = sec.get(*k) {
                            flashes[i] = Flash::parse(v);
                        }
                    }
                }
                if let Some(sec) = ini.section("NoteDisplay") {
                    if let Some(v) = sec.get("StopDrawingHoldBodyOffsetFromTail").and_then(|v| v.trim().parse().ok()) {
                        hold_body_tail_offset = v;
                    }
                    if let Some(v) = sec.get("HoldLetGoGrayPercent").and_then(|v| v.trim().parse().ok()) {
                        let_go_gray = v;
                    }
                }
                if let Some(sec) = ini.section("NoteDisplay") {
                    for (k, v) in sec {
                        if let Some(el) = k.strip_suffix("NoteColorTextureCoordSpacingY") {
                            if let Ok(f) = v.trim().split_whitespace().next().unwrap_or("").parse::<f32>() {
                                color_spacing_y.insert(el.to_lowercase(), f);
                            }
                        }
                    }
                }
            }
        }

        let skin_lua = crate::config::read_text(skin_dir.join("NoteSkin.lua")).unwrap_or_default();
        let rotate = lua::parse_assigned_table(&skin_lua, ".Rotate");
        let parts_to_rotate = lua::parse_assigned_table(&skin_lua, ".PartsToRotate");
        let button_redir = lua::parse_assigned_table(&skin_lua, ".ButtonRedir")
            .or_else(|| lua::parse_assigned_table(&skin_lua, ".RedirTable"))
            .or_else(|| lua::scan_string_table(&skin_lua, ".ButtonRedir"))
            .or_else(|| lua::scan_string_table(&skin_lua, ".RedirTable"));
        let has_rotate_table = rotate.is_some();

        let resolver = Resolver { dirs, color_spacing_y };
        let rot_for = |button: &str, part: &str| -> f32 {
            let rotates = match &parts_to_rotate {
                Some(t) => t.get(part).and_then(|v| v.as_bool()).unwrap_or(false),
                None => true,
            };
            if !rotates {
                return 0.0;
            }
            if has_rotate_table {
                table_f(&rotate, button).unwrap_or(0.0)
            } else {
                match button {
                    "Left" => 90.0,
                    "Up" => 180.0,
                    "Right" => -90.0,
                    _ => 0.0,
                }
            }
        };

        let mut columns = Vec::new();
        for &button in buttons {
            let file_button = button_redir
                .as_ref()
                .and_then(|t| t.get(button))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    // dance skins draw every column from Down's files; other
                    // games (pump, kb7) name files after each button
                    let own = !resolver.find(&format!("{button} Tap Note"), 0, true).is_empty();
                    if button_redir.is_some() || own { button.to_string() } else { "Down".to_string() }
                });
            let get = |elements: &[&str], rot_part: &str| -> Part {
                // The skin's own files first, for every alternative element,
                // before falling back to default/common.
                let tries = elements.iter().map(|e| (e, true)).chain(elements.iter().map(|e| (e, false)));
                for (el, skin_only) in tries {
                    let found = resolver.find(&format!("{file_button} {el}"), 0, skin_only);
                    if let Some(first) = found.first() {
                        let spec_el = el.replace(" Active", "").replace(" Inactive", "");
                        let sprite = resolver.spec(first.clone(), &spec_el);
                        let overlay = found.get(1).map(|f| resolver.spec(f.clone(), &spec_el));
                        return Part { sprite: Some(sprite), overlay, rotation: rot_for(button, rot_part) };
                    }
                }
                Part { sprite: None, overlay: None, rotation: rot_for(button, rot_part) }
            };
            columns.push(ColumnSkin {
                tap: get(&["Tap Note"], "Tap Note"),
                receptor: get(&["Receptor"], "Receptor"),
                hold_head: get(&["Hold Head Active", "Hold Head", "Tap Note"], "Hold Head Active"),
                hold_body: get(&["Hold Body Active", "Hold Body"], "Hold Body"),
                hold_cap: get(&["Hold BottomCap Active", "Hold BottomCap"], "Hold BottomCap"),
                roll_head: get(&["Roll Head Active", "Hold Head Active", "Tap Note"], "Roll Head Active"),
                roll_body: get(&["Roll Body Active", "Hold Body Active"], "Roll Body"),
                roll_cap: get(&["Roll BottomCap Active", "Hold BottomCap Active"], "Roll BottomCap"),
                mine: get(&["Tap Mine"], "Tap Mine"),
                lift: get(&["Tap Lift"], "Tap Lift"),
                tap_explosion: get(&["Tap Explosion Dim", "Tap Explosion Bright"], "Tap Explosion Dim"),
                hold_explosion: get(&["Hold Explosion"], "Hold Explosion"),
            });
        }
        NoteSkinSpec {
            name: skin_dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            columns,
            flashes,
            hold_body_tail_offset,
            let_go_gray,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(
            split_name(Path::new("_Down Tap Note 1x8 (doubleres).png")),
            ("_down tap note".into(), 1, 8, true)
        );
        assert_eq!(
            split_name(Path::new("Down Hold Body Active (res 63x1).png")),
            ("down hold body active".into(), 1, 1, false)
        );
    }
    #[test]
    fn ghost_commands() {
        let f = Flash::parse("diffuse,0.25,1,1,1;zoom,1;linear,0.06;zoom,1.1;linear,0.06;diffusealpha,0").unwrap();
        assert_eq!(f.color, [0.25, 1.0, 1.0, 1.0]);
        assert!((f.zoom_to - 1.1).abs() < 1e-6 && (f.grow - 0.06).abs() < 1e-6 && (f.fade - 0.06).abs() < 1e-6);
        assert!(Flash::parse("").is_none());
    }
    #[test]
    fn other_games_find_their_files() {
        // read-only look at the user's Etterna skins, when present
        let root = Path::new("C:/Games/Etterna/NoteSkins");
        for (game, buttons) in [("kb7", &["Key1", "Key2", "Key3", "Key4", "Key5", "Key6", "Key7"][..]), ("pump", &["DownLeft", "UpLeft", "Center", "UpRight", "DownRight"][..])] {
            let dir = root.join(game).join("default");
            if !dir.is_dir() {
                continue;
            }
            let spec = NoteSkinSpec::load(&dir, buttons);
            for (b, c) in buttons.iter().zip(&spec.columns) {
                assert!(c.tap.sprite.is_some(), "{game} {b} tap");
            }
        }
        let t = lua::scan_string_table("ret.RedirTable = {\n Key1 = \"Key\",\n Key4 = X(\"P2\") and \"Space\" or \"Key\",\n}", ".RedirTable").unwrap();
        assert_eq!(t.get("Key4").and_then(|v| v.as_str()), Some("Key"));
    }
    #[test]
    fn lua_refs() {
        let r = lua_texture_refs("Def.Sprite { Texture = NOTESKIN:GetPath(\"_down\", \"tap note\") }");
        assert_eq!(r, vec!["_down tap note".to_string()]);
        let r = lua_texture_refs("Def.Sprite { Texture = \"_arrow\", }");
        assert_eq!(r, vec!["_arrow".to_string()]);
    }
}
