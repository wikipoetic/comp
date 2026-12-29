//! Loads Etterna/StepMania noteskins from disk.
//!
//! The skin's NoteSkin.lua says what each element draws (noteskin_lua.rs).
//! Elements it can't answer for are worked out from the files alone, where
//! resolution follows NoteSkinManager: `<Button> <Element>` is looked up in
//! the skin, then its fallback (`common`), then `dance/default`; `.redir`
//! files point at another element; `.lua` actors are scanned for the textures
//! they load (`NOTESKIN:GetPath("_down", "tap note")`, `Texture = "_arrow"`).
//! Rotation and button redirects come from NoteSkin.lua's `Rotate`,
//! `PartsToRotate`, `ButtonRedir`/`RedirTable` tables.

use crate::lua::{self, LuaValue};
use crate::note_model::Model;
use macroquad::texture::Image;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use crate::noteskin_lua::Picture;
use std::rc::Rc;

#[derive(Debug, Clone, Default)]
pub struct SpriteSpec {
    pub path: PathBuf,
    /// Frame grid from the file name ("1x8" = 1 column, 8 rows).
    pub cols: u32,
    pub rows: u32,
    /// Texture-coordinate offset per note colour (metrics
    /// `TapNoteNoteColorTextureCoordSpacingY`); 0 means no quant colours.
    pub color_spacing_y: f32,
    /// Size of a frame in noteskin units (a column is 64), from the name's
    /// "(res WxH)" / "(doubleres)" or the picture; None: one column wide.
    pub units: Option<(f32, f32)>,
    /// Beats the frames take to go round; None: 1, Some(0): they stay still.
    pub length: Option<f32>,
    /// The frames shown and for how long each; empty: all, evenly.
    pub states: Vec<(u32, f32)>,
    /// A 3D note: `path` only names it, the sheet is painted from this.
    pub model: Option<Rc<Model>>,
}

impl SpriteSpec {
    /// The whole sheet.
    pub fn image(&self) -> Option<Image> {
        match &self.model {
            Some(m) => Some(m.paint()),
            None => crate::osk::load_image(&self.path),
        }
    }

    /// The frame shown at `beat`.
    pub fn frame(&self, beat: f32) -> u32 {
        // a model's rows are its colours, its columns the movement; a
        // coloured sheet's frames are colours only
        let n = match &self.model {
            Some(_) => self.cols,
            None if self.color_spacing_y > 0.0 => return 0,
            None => self.cols * self.rows,
        }
        .max(1);
        let length = self.length.unwrap_or(1.0);
        let into = if length > 0.0 { (beat / length).rem_euclid(1.0) } else { 0.0 };
        let total: f32 = self.states.iter().map(|s| s.1).sum();
        if total <= 0.0 {
            return self.states.first().map(|s| s.0).unwrap_or((into * n as f32) as u32) % n;
        }
        let mut left = into * total;
        for (f, d) in &self.states {
            if left < *d {
                return f % n;
            }
            left -= d;
        }
        self.states[self.states.len() - 1].0 % n
    }
}

#[derive(Debug, Clone, Default)]
pub struct Part {
    pub sprite: Option<SpriteSpec>,
    /// Second sprite (receptor press overlay).
    pub overlay: Option<SpriteSpec>,
    /// The press overlay is shown instead of the first sprite, not over it.
    pub overlay_replaces: bool,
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

/// The "(res WxH)" of a file name: the size the whole sheet stands for.
fn res_hint(file: &Path) -> Option<(f32, f32)> {
    let s = file.file_stem()?.to_string_lossy().to_lowercase();
    let (w, h) = s.split("(res ").nth(1)?.split(')').next()?.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// RageBitmapTexture's source frame size.
fn frame_units(file: &Path, cols: u32, rows: u32, doubleres: bool) -> Option<(f32, f32)> {
    let (w, h) = res_hint(file).or_else(|| {
        let k = if doubleres { 0.5 } else { 1.0 };
        crate::osk::pic_size(file).map(|(w, h)| (w as f32 * k, h as f32 * k))
    })?;
    Some((w / cols as f32, h / rows as f32)).filter(|(w, h)| *w > 0.0 && *h > 0.0)
}

struct Resolver {
    dirs: Vec<SkinDir>,
    /// [NoteDisplay]'s numbers, names in lower case.
    metrics: BTreeMap<String, f32>,
}

/// The skin's folders as its Lua looks files up (GetPathFromDirAndFile).
struct LuaFiles {
    dirs: Vec<(PathBuf, Vec<PathBuf>)>,
    metrics: Vec<crate::config::ini::Ini>,
}

/// The file called `want` ("down tap note"): scripts, pictures, then redirs.
/// Etterna takes any file whose name starts so ("_Down Go Receptor Go 2x1" for
/// "_down go receptor"); one with just that name goes first.
fn pick(files: &[PathBuf], want: &str) -> Option<PathBuf> {
    let rank = |p: &PathBuf| match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("lua") => Some(0),
        Some(e) if IMG_EXT.contains(&e) => Some(1),
        Some("redir") => Some(2),
        Some("ini") | None => None,
        _ => Some(3),
    };
    let named = |f: &PathBuf| {
        let file = f.file_name()?.to_string_lossy().to_lowercase();
        let name = split_name(f).0;
        if name == want || file == want { Some(0) } else { (name.starts_with(want) || file.starts_with(want)).then_some(1) }
    };
    files.iter().filter_map(|f| Some(((named(f)?, rank(f)?), f))).min_by_key(|(r, _)| *r).map(|(_, f)| f.clone())
}

impl LuaFiles {
    fn named(&self, name: &str) -> Option<PathBuf> {
        let want = name.trim().to_lowercase().replace('\\', "/");
        if want.is_empty() {
            return None;
        }
        // "model/note.txt": in a folder of the skin
        if let Some((sub, file)) = want.rsplit_once('/') {
            return self.dirs.iter().find_map(|(d, _)| pick(&SkinDir::new(d.join(sub), false)?.files, file));
        }
        self.dirs.iter().find_map(|(_, files)| pick(files, &want))
    }

    /// Where a .redir leads.
    fn follow(&self, mut p: PathBuf) -> Option<PathBuf> {
        for _ in 0..20 {
            if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("redir")) {
                return Some(p);
            }
            p = self.named(crate::config::read_text(&p).ok()?.lines().next()?)?;
        }
        None
    }
}

impl crate::noteskin_lua::Files for LuaFiles {
    fn path(&self, button: &str, element: &str) -> Option<PathBuf> {
        let p = if button.is_empty() {
            self.named(element)
        } else {
            self.named(&format!("{button} {element}")).or_else(|| self.named(&format!("Fallback {element}")))
        };
        self.follow(p?)
    }

    fn near(&self, dir: &str, name: &str) -> Option<PathBuf> {
        let full = Path::new(name);
        if full.is_absolute() {
            return full.is_file().then(|| full.to_path_buf());
        }
        let want = name.trim().to_lowercase();
        let own = self.dirs.iter().find(|(d, _)| d.to_string_lossy() == dir).and_then(|(_, files)| pick(files, &want));
        self.follow(own.or_else(|| self.named(name))?)
    }

    fn metric(&self, group: &str, name: &str) -> String {
        let get = |g: &str| self.metrics.iter().find_map(|m| m.get(g, name));
        get(group).or_else(|| get("NoteDisplay")).unwrap_or("").to_string()
    }
}

/// The skin's Lua, ready to ask; None when it has none or it fails.
fn run_lua(dirs: &[SkinDir]) -> Option<crate::noteskin_lua::SkinLua> {
    let scripts: Vec<PathBuf> = dirs.iter().rev().map(|d| d.dir.join("NoteSkin.lua")).filter(|p| p.is_file()).collect();
    let files = LuaFiles {
        dirs: dirs.iter().map(|d| (d.dir.clone(), d.files.clone())).collect(),
        metrics: dirs.iter().filter_map(|d| crate::config::ini::Ini::load(&d.dir.join("metrics.ini")).ok()).collect(),
    };
    crate::noteskin_lua::SkinLua::new(files, &scripts)
        .map_err(|e| eprintln!("noteskin {}: {e}", dirs.first().map(|d| d.dir.display().to_string()).unwrap_or_default()))
        .ok()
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
        let mut spacing = self.metric(element, "NoteColorTextureCoordSpacingY").unwrap_or(0.0);
        if spacing > 0.0 {
            // the metric counts in Etterna's texture, padded to a power of two
            if let Some((_, h)) = crate::osk::pic_size(&path) {
                spacing *= h.next_power_of_two() as f32 / h.max(1) as f32;
            }
        }
        let units = frame_units(&path, cols, rows, doubleres);
        SpriteSpec { path, cols, rows, color_spacing_y: spacing, units, length: self.metric(element, "AnimationLength"), ..Default::default() }
    }

    /// NoteDisplay's `name` for `element` ("Tap Note").
    fn metric(&self, element: &str, name: &str) -> Option<f32> {
        self.metrics.get(&format!("{}{name}", element.replace(' ', "")).to_lowercase()).copied()
    }

    /// What the Lua says is drawn.
    fn picture(&self, p: Picture, element: &str) -> Option<SpriteSpec> {
        if let Some(materials) = &p.materials {
            let mut m = Model::load(&p.path, materials)?;
            let n = |k: &str| self.metric(element, k).unwrap_or(0.0);
            m.spacing = [n("NoteColorTextureCoordSpacingX"), n("NoteColorTextureCoordSpacingY")];
            if m.spacing != [0.0, 0.0] {
                m.colors = (self.metric(element, "NoteColorCount").unwrap_or(8.0) as u32).clamp(1, 16);
            }
            let mut path = p.path.clone().into_os_string();
            // heads usually are the tap note's model again: one sheet does
            path.push(format!("#{}x{:?}", m.colors, m.spacing));
            return Some(SpriteSpec {
                path: path.into(),
                cols: m.steps(),
                rows: m.colors,
                color_spacing_y: if m.colors > 1 { 1.0 / m.colors as f32 } else { 0.0 },
                units: Some(m.units()),
                length: self.metric(element, "AnimationLength"),
                states: Vec::new(),
                model: Some(Rc::new(m)),
            });
        }
        let (_, c, r, dbl) = split_name(&p.path);
        let mut s = self.spec((p.path, c, r, dbl), element);
        s.states = p.states;
        Some(s)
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
    /// `reverse`: notes fall (some skins draw other heads then).
    pub fn load(skin_dir: &Path, buttons: &[&str], reverse: bool) -> Self {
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
        let mut metrics = BTreeMap::new();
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
                        if let Ok(f) = v.split_whitespace().next().unwrap_or("").parse::<f32>() {
                            metrics.insert(k.to_lowercase(), f);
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

        let script = run_lua(&dirs);
        let resolver = Resolver { dirs, metrics };
        // what the Lua draws for the first of `elements` with a picture; a
        // part without one is blank, None: it couldn't say
        let drawn = |button: &str, elements: &[&str]| -> Option<Part> {
            let script = script.as_ref()?;
            let mut blank = None;
            for el in elements {
                let Ok(d) = script.part(button, el, reverse) else { continue };
                let key = el.replace(" Active", "");
                let overlay_replaces = d.pictures.first().is_some_and(|p| p.press_hides);
                let mut pics = d.pictures.into_iter().filter_map(|p| resolver.picture(p, &key));
                let part = Part { sprite: pics.next(), overlay: pics.next(), overlay_replaces, rotation: d.rotation };
                if part.sprite.is_some() {
                    return Some(part);
                }
                blank = Some(part);
            }
            blank
        };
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
                        return Part { sprite: Some(sprite), overlay, rotation: rot_for(button, rot_part), ..Default::default() };
                    }
                }
                Part { rotation: rot_for(button, rot_part), ..Default::default() }
            };
            let part = |lua: &[&str], elements: &[&str], rot_part: &str| drawn(button, lua).unwrap_or_else(|| get(elements, rot_part));
            columns.push(ColumnSkin {
                tap: part(&["Tap Note"], &["Tap Note"], "Tap Note"),
                receptor: part(&["Receptor"], &["Receptor"], "Receptor"),
                hold_head: part(&["Hold Head Active"], &["Hold Head Active", "Hold Head", "Tap Note"], "Hold Head Active"),
                hold_body: part(&["Hold Body Active"], &["Hold Body Active", "Hold Body"], "Hold Body"),
                hold_cap: part(&["Hold Bottomcap Active"], &["Hold BottomCap Active", "Hold BottomCap"], "Hold BottomCap"),
                roll_head: part(&["Roll Head Active"], &["Roll Head Active", "Hold Head Active", "Tap Note"], "Roll Head Active"),
                roll_body: part(&["Roll Body Active"], &["Roll Body Active", "Hold Body Active"], "Roll Body"),
                roll_cap: part(&["Roll Bottomcap Active"], &["Roll BottomCap Active", "Hold BottomCap Active"], "Roll BottomCap"),
                mine: part(&["Tap Mine"], &["Tap Mine"], "Tap Mine"),
                lift: part(&["Tap Lift"], &["Tap Lift"], "Tap Lift"),
                tap_explosion: part(&["Tap Explosion Dim", "Tap Explosion Bright"], &["Tap Explosion Dim", "Tap Explosion Bright"], "Tap Explosion Dim"),
                hold_explosion: part(&["Hold Explosion"], &["Hold Explosion"], "Hold Explosion"),
            });
        }
        NoteSkinSpec {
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
            let spec = NoteSkinSpec::load(&dir, buttons, false);
            for (b, c) in buttons.iter().zip(&spec.columns) {
                assert!(c.tap.sprite.is_some(), "{game} {b} tap");
            }
        }
        let t = lua::scan_string_table("ret.RedirTable = {\n Key1 = \"Key\",\n Key4 = X(\"P2\") and \"Space\" or \"Key\",\n}", ".RedirTable").unwrap();
        assert_eq!(t.get("Key4").and_then(|v| v.as_str()), Some("Key"));
    }
    #[test]
    fn size_hints() {
        assert_eq!(frame_units(Path::new("_Left note (res 90x90).png"), 1, 1, false), Some((90.0, 90.0)));
        assert_eq!(frame_units(Path::new("a 1x8 (res 64x512).png"), 1, 8, false), Some((64.0, 64.0)));
    }

    /// The skin's Lua picks per-column files, another head in Reverse, and
    /// leaves parts blank.
    #[test]
    fn runs_the_skins_lua() {
        let base = std::env::temp_dir().join(format!("etterna-rs-ns-{}", std::process::id()));
        let dir = base.join("dance").join("mine");
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["_Left note", "_Left head", "_Left receptor", "_Left pressed", "Left Hold Body Active"] {
            std::fs::write(dir.join(format!("{f} (res 90x90).png")), b"x").unwrap();
        }
        std::fs::write(dir.join("metrics.ini"), "[Global]\nFallbackNoteSkin=common\n").unwrap();
        let lua = r#"local M = {}
function M.Load()
  local b, e = Var "Button", Var "Element"
  local rev = GAMESTATE:GetPlayerState():GetCurrentPlayerOptions():UsingReverse()
  if e:find("Explosion") then return Def.Actor {} end
  if e:find("Head") then return Def.Sprite { Texture = NOTESKIN:GetPath("_" .. b, rev and "head" or "note") } end
  if e == "Tap Note" then return Def.Sprite { Texture = NOTESKIN:GetPath("_" .. b, "note"), BaseRotationZ = 90 } end
  if e == "Receptor" then
    return Def.ActorFrame {
      Def.Sprite { Texture = NOTESKIN:GetPath("_" .. b, "receptor") },
      Def.Sprite { Texture = NOTESKIN:GetPath("_" .. b, "pressed"), InitCommand = function(self) self:diffusealpha(0) end },
      Def.Sprite { Texture = NOTESKIN:GetPath("_" .. b, "head"), InitCommand = function(self) self:visible(false) end },
    }
  end
  return LoadActor(NOTESKIN:GetPath(b, e))
end
return M"#;
        std::fs::write(dir.join("NoteSkin.lua"), lua).unwrap();
        let name = |s: &Option<SpriteSpec>| s.as_ref().map(|s| split_name(&s.path).0).unwrap_or_default();
        let s = NoteSkinSpec::load(&dir, &["Left"], true);
        let c = &s.columns[0];
        assert_eq!((name(&c.tap.sprite).as_str(), c.tap.rotation), ("_left note", 90.0));
        assert_eq!(name(&c.hold_head.sprite), "_left head");
        assert_eq!(name(&c.hold_body.sprite), "left hold body active");
        assert_eq!((name(&c.receptor.sprite).as_str(), name(&c.receptor.overlay).as_str()), ("_left receptor", "_left pressed"));
        assert!(c.tap_explosion.sprite.is_none());
        assert_eq!(c.tap.sprite.as_ref().unwrap().units, Some((90.0, 90.0)));
        assert_eq!(name(&NoteSkinSpec::load(&dir, &["Left"], false).columns[0].hold_head.sprite), "_left note");
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn finds_files_by_how_they_start() {
        let files: Vec<PathBuf> = ["a/_Down Go Receptor Go 2x1.png", "a/_down tap note model.txt", "a/_Down Tap Note 1x8.png"].iter().map(PathBuf::from).collect();
        let name = |w: &str| pick(&files, w).map(|p| p.file_name().unwrap().to_string_lossy().into_owned());
        assert_eq!(name("_down go receptor").as_deref(), Some("_Down Go Receptor Go 2x1.png"));
        assert_eq!(name("_down tap note").as_deref(), Some("_Down Tap Note 1x8.png"));
        assert_eq!(name("_down tap note model").as_deref(), Some("_down tap note model.txt"));
        assert_eq!(name("_up tap note"), None);
    }

    #[test]
    fn frames() {
        let s = SpriteSpec { cols: 2, rows: 1, ..Default::default() };
        assert_eq!([s.frame(0.4), s.frame(0.6), s.frame(1.1)], [0, 1, 0]);
        let s = SpriteSpec { states: vec![(0, 0.2), (1, 0.8)], ..s };
        assert_eq!([s.frame(0.1), s.frame(0.3), s.frame(5.9)], [0, 1, 1]);
        let s = SpriteSpec { states: vec![(0, 1.0)], rows: 8, ..s };
        assert_eq!(s.frame(0.9), 0, "one frame named: it stays");
        let s = SpriteSpec { states: vec![], length: Some(0.0), ..s };
        assert_eq!(s.frame(0.9), 0);
    }

    /// Every installed noteskin finds its notes and receptors.
    #[test]
    #[ignore]
    fn installed_skins_are_whole() {
        let root = PathBuf::from(std::env::var("OSK_TEST_GAME_DIR").expect("OSK_TEST_GAME_DIR")).join("NoteSkins");
        let out = std::env::var("SKIN_SHEET_DIR").ok().map(PathBuf::from);
        let mut bad = Vec::new();
        for style in crate::style::STYLES {
            for n in crate::config::list_dirs(&root.join(style.game)) {
                let dir = root.join(style.game).join(&n);
                let spec = NoteSkinSpec::load(&dir, &style.buttons(), false);
                if let Some(s) = spec.columns[0].tap.sprite.as_ref().filter(|s| s.model.is_some()) {
                    let t = std::time::Instant::now();
                    s.image();
                    println!("{n}: painted in {:?}", t.elapsed());
                }
                for (b, c) in style.buttons().iter().zip(&spec.columns) {
                    for (what, p) in [("tap", &c.tap), ("receptor", &c.receptor), ("head", &c.hold_head), ("body", &c.hold_body), ("mine", &c.mine), ("lift", &c.lift), ("roll", &c.roll_head)] {
                        let img = p.sprite.as_ref().and_then(|s| s.image());
                        println!("{}/{n} {b} {what}: {:?}", style.keymode, p.sprite.as_ref().map(|s| (s.path.file_name().unwrap(), s.cols, s.rows, s.color_spacing_y, s.units, s.length, s.states.len(), p.rotation, p.overlay.is_some(), p.overlay_replaces)));
                        match (&img, &out) {
                            // its Lua leaves the space bar's receptor blank
                            (None, _) if (n.as_str(), *b, what) == ("default", "Key4", "receptor") => {}
                            (None, _) => bad.push(format!("{}/{n} {b} {what}", style.keymode)),
                            (Some(i), Some(d)) if p.sprite.as_ref().unwrap().model.is_some() && *b == style.buttons()[0] => crate::osk::save_png(i, &d.join(format!("{}-{n}-{what}.png", style.keymode))).unwrap(),
                            _ => {}
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn lua_refs() {
        let r = lua_texture_refs("Def.Sprite { Texture = NOTESKIN:GetPath(\"_down\", \"tap note\") }");
        assert_eq!(r, vec!["_down tap note".to_string()]);
        let r = lua_texture_refs("Def.Sprite { Texture = \"_arrow\", }");
        assert_eq!(r, vec!["_arrow".to_string()]);
    }
}
