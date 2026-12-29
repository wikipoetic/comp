//! comp skins (comp 0.4-0.6, Themes/comp/Scripts/44 comp_osk.lua): skins in
//! osu!mania's format that the skin editor can change.
//!
//! A comp skin lives in `%LOCALAPPDATA%\etterna-rs\skins\<name>\`:
//! `comp-skin.json` (what the editor changes) and `raw\` (the pictures and
//! skin.ini it was made from). comp's own skin ("comp") is built from the
//! pictures in Themes/comp/Skins/Default, which are compiled in. An installed
//! noteskin becomes a comp skin when the editor saves a copy of it: each part
//! of each column is cut from the noteskin's sheets (frame 0, turned like the
//! noteskin turns it; one picture per snap when it colours notes by snap).
//!
//! comp bakes the note colours into strip pictures on disk; here they are
//! painted in memory when a skin is loaded (`build`), the same way: every
//! pixel becomes the colour times its brightest channel, alpha kept.

use crate::noteskin::{ColumnSkin, Flash, NoteSkinSpec, Part, SpriteSpec};
use macroquad::prelude::{Color, Image};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// One column in noteskin units.
pub const UNIT: f32 = 64.0;
pub const KEYMODES: [usize; 3] = [4, 6, 7];
pub const BUILTIN: &str = "comp";
/// comp-skin.json version (comp's O.DATA_VERSION).
pub const DATA_VERSION: u32 = 7;
const BACKUPS: usize = 10;

/// Note colour copies in NoteType order; 64th and finer share the last.
pub const SNAPS: [&str; 8] = ["4th", "8th", "12th", "16th", "24th", "32nd", "48th", "64th+"];
pub const SNAP_COLORS: [&str; 8] = ["#FF4A4A", "#4A7DFF", "#B45CFF", "#FFE04A", "#FF6FD8", "#FF9F40", "#4AE3FF", "#6BFF7A"];

const DEFAULT_FILES: &[(&str, &[u8])] = &[
    ("skin.ini", include_bytes!("../../Themes/comp/Skins/Default/skin.ini")),
    ("lightingl.png", include_bytes!("../../Themes/comp/Skins/Default/lightingL.png")),
    ("lightingn.png", include_bytes!("../../Themes/comp/Skins/Default/lightingN.png")),
    ("mania-key1.png", include_bytes!("../../Themes/comp/Skins/Default/mania-key1.png")),
    ("mania-key1d.png", include_bytes!("../../Themes/comp/Skins/Default/mania-key1D.png")),
    ("mania-key2.png", include_bytes!("../../Themes/comp/Skins/Default/mania-key2.png")),
    ("mania-key2d.png", include_bytes!("../../Themes/comp/Skins/Default/mania-key2D.png")),
    ("mania-keys.png", include_bytes!("../../Themes/comp/Skins/Default/mania-keyS.png")),
    ("mania-keysd.png", include_bytes!("../../Themes/comp/Skins/Default/mania-keySD.png")),
    ("mania-note1.png", include_bytes!("../../Themes/comp/Skins/Default/mania-note1.png")),
    ("mania-note1l.png", include_bytes!("../../Themes/comp/Skins/Default/mania-note1L.png")),
    ("mania-note2.png", include_bytes!("../../Themes/comp/Skins/Default/mania-note2.png")),
    ("mania-note2l.png", include_bytes!("../../Themes/comp/Skins/Default/mania-note2L.png")),
    ("mania-notes.png", include_bytes!("../../Themes/comp/Skins/Default/mania-noteS.png")),
    ("mania-notesl.png", include_bytes!("../../Themes/comp/Skins/Default/mania-noteSL.png")),
];

// ------------------------------------------------------------------ data

/// A picture in the skin's raw folder.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Pic {
    pub src: String,
    pub w: u32,
    pub h: u32,
    #[serde(default)]
    pub x2: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub note: Option<Pic>,
    pub head: Option<Pic>,
    pub body: Option<Pic>,
    pub tail: Option<Pic>,
    pub key: Option<Pic>,
    pub key_down: Option<Pic>,
    pub hint: Option<Pic>,
    /// lane colour ("#RRGGBB"); none: the skin's own
    pub color: Option<String>,
    /// a noteskin's own picture per snap (raw names)
    pub note_snaps: Option<Vec<String>>,
    pub head_snaps: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Keymode {
    pub hit_position: f32,
    pub column_width: Vec<f32>,
    pub columns: Vec<Column>,
    pub light_n: Option<Pic>,
    pub light_l: Option<Pic>,
}

/// What the editor tunes for a whole skin (comp's O.PARAMS).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Params {
    pub note_scale: f32,
    pub key_scale: f32,
    pub key_offset: f32,
    pub show_keys: bool,
    pub receptor_feedback: bool,
    pub body_scale: f32,
    /// "lane" or "snap"
    pub color_mode: String,
    /// "osu": notes land with their edge on the line; "center"
    pub anchor: String,
    pub explosions: bool,
    pub explosion_scale: f32,
    pub lane_alpha: f32,
    pub lane_color: String,
    /// long note end past the body (noteskins' bottom caps), not centred on its end
    pub tail_attached: bool,
    /// None: the defaults; "" in a slot: the skin's own
    pub snap_colors: Option<Vec<String>>,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            note_scale: 1.0,
            key_scale: 1.0,
            key_offset: 0.0,
            show_keys: true,
            receptor_feedback: true,
            body_scale: 1.0,
            color_mode: "lane".into(),
            anchor: "osu".into(),
            explosions: true,
            explosion_scale: 1.0,
            lane_alpha: 0.0,
            lane_color: "#000000".into(),
            tail_attached: false,
            snap_colors: None,
        }
    }
}

/// Drawn sizes a copy of a noteskin keeps (1 = one column).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Sizes {
    pub note: Option<f32>,
    pub key: Option<f32>,
    pub body: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkinData {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    /// comp's own skin: the port version it was made by
    #[serde(default)]
    pub builtin: Option<String>,
    /// the noteskin a copy was made from
    #[serde(default)]
    pub base: Option<String>,
    #[serde(default)]
    pub sizes: Option<Sizes>,
    pub keys: BTreeMap<String, Keymode>,
    #[serde(default)]
    pub params: Params,
}

impl SkinData {
    pub fn keymode(&self, keys: usize) -> Option<&Keymode> {
        self.keys.get(&keys.to_string()).or_else(|| self.keys.get("4"))
    }
    pub fn keymode_mut(&mut self, keys: usize) -> Option<&mut Keymode> {
        let k = if self.keys.contains_key(&keys.to_string()) { keys.to_string() } else { "4".into() };
        self.keys.get_mut(&k)
    }
    pub fn keymodes(&self) -> Vec<usize> {
        let v: Vec<usize> = KEYMODES.iter().copied().filter(|k| self.keys.contains_key(&k.to_string())).collect();
        if v.is_empty() { vec![4] } else { v }
    }
    pub fn snap_mode(&self) -> bool {
        self.params.color_mode == "snap"
    }
    /// The colour of snap i; None: the skin's own.
    pub fn snap_color(&self, i: usize) -> Option<String> {
        match self.params.snap_colors.as_ref().and_then(|l| l.get(i)) {
            None => Some(SNAP_COLORS[i].to_string()),
            Some(s) if s.is_empty() => None,
            Some(s) => Some(s.clone()),
        }
    }
    pub fn set_snap_color(&mut self, i: usize, hex: Option<String>) {
        let mut list = self.params.snap_colors.clone().unwrap_or_else(|| SNAP_COLORS.iter().map(|s| s.to_string()).collect());
        list.resize(8, String::new());
        list[i] = hex.unwrap_or_default();
        self.params.snap_colors = Some(list);
    }
    pub fn reset_colors(&mut self) {
        self.params.snap_colors = None;
        for km in self.keys.values_mut() {
            for c in &mut km.columns {
                c.color = None;
            }
        }
    }
}

// ------------------------------------------------------------------ files

pub fn root() -> PathBuf {
    crate::config::overrides::data_dir().join("skins")
}

fn dir_of(name: &str) -> PathBuf {
    root().join(name)
}

fn raw_dir(name: &str) -> PathBuf {
    dir_of(name).join("raw")
}

/// A folder name Windows accepts.
pub fn safe_name(s: &str) -> String {
    let mut out: String = s.chars().map(|c| if "\\/:*?\"<>|".contains(c) || (c as u32) < 32 { '_' } else { c }).collect();
    while out.ends_with(' ') || out.ends_with('.') {
        out.pop();
    }
    out.trim_start().to_string()
}

pub fn load(name: &str) -> Option<SkinData> {
    let text = std::fs::read_to_string(dir_of(name).join("comp-skin.json")).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save(data: &SkinData) -> std::io::Result<()> {
    let dir = dir_of(&data.name);
    std::fs::create_dir_all(&dir)?;
    let text = serde_json::to_string_pretty(data).map_err(std::io::Error::other)?;
    std::fs::write(dir.join("comp-skin.json"), text)
}

/// Every comp skin, comp's own first.
pub fn installed() -> Vec<String> {
    let mut out: Vec<String> = crate::config::list_dirs(&root()).into_iter().filter(|n| dir_of(n).join("comp-skin.json").is_file()).collect();
    out.sort_by_key(|n| (!n.eq_ignore_ascii_case(BUILTIN), n.to_lowercase()));
    out
}

pub fn is_comp_skin(name: &str) -> bool {
    !name.is_empty() && dir_of(name).join("comp-skin.json").is_file()
}

/// The comp skin called `name`, matched without case.
pub fn find(name: &str) -> Option<String> {
    installed().into_iter().find(|n| n.eq_ignore_ascii_case(name))
}

/// `name`, or "name (2)", ... so no skin or noteskin is overwritten.
pub fn free_name(name: &str, noteskins: &[String]) -> String {
    let taken = |n: &str| dir_of(n).exists() || noteskins.iter().any(|x| x.eq_ignore_ascii_case(n));
    if !taken(name) {
        return name.to_string();
    }
    (2..1000).map(|i| format!("{name} ({i})")).find(|n| !taken(n)).unwrap_or_else(|| name.to_string())
}

/// Copies the skin's comp-skin.json to `backups\<time>.json` (the last 10
/// are kept) before the editor first changes it.
pub fn backup(name: &str) -> bool {
    let dir = dir_of(name);
    let bdir = dir.join("backups");
    if std::fs::create_dir_all(&bdir).is_err() {
        return false;
    }
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S").to_string();
    if std::fs::copy(dir.join("comp-skin.json"), bdir.join(format!("{stamp}.json"))).is_err() {
        return false;
    }
    let mut all: Vec<PathBuf> = std::fs::read_dir(&bdir).map(|r| r.filter_map(|e| e.ok()).map(|e| e.path()).collect()).unwrap_or_default();
    all.sort();
    for p in all.iter().take(all.len().saturating_sub(BACKUPS)) {
        let _ = std::fs::remove_file(p);
    }
    true
}

pub fn delete(name: &str) -> Result<(), String> {
    if name.eq_ignore_ascii_case(BUILTIN) {
        return Err("comp's own skin can't be deleted".into());
    }
    if !is_comp_skin(name) {
        return Err("no such skin".into());
    }
    std::fs::remove_dir_all(dir_of(name)).map_err(|e| e.to_string())
}

/// Saves skin `name` with its edits as a new skin `new_name`.
pub fn save_as(name: &str, new_name: &str, noteskins: &[String]) -> Result<String, String> {
    let mut data = load(name).ok_or("no such skin")?;
    let new_name = safe_name(new_name);
    if new_name.is_empty() {
        return Err("the name is empty".into());
    }
    if free_name(&new_name, noteskins) != new_name {
        return Err(format!("a skin called {new_name} already exists"));
    }
    copy_dir(&raw_dir(name), &raw_dir(&new_name)).map_err(|e| format!("could not copy the pictures: {e}"))?;
    data.name = new_name.clone();
    data.title = new_name.clone();
    data.builtin = None;
    save(&data).map_err(|e| e.to_string())?;
    Ok(new_name)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()))?;
        } else {
            std::fs::copy(&p, to.join(e.file_name()))?;
        }
    }
    Ok(())
}

/// Brings over the skins comp's editor made: NoteSkins/dance/<name>/
/// comp-skin.json and its pictures in Save/comp_osk/<raw>. Each name once
/// (imported.txt), so a skin deleted here stays deleted.
pub fn import_installed(game_dir: &Path, save_dir: &Path) -> usize {
    import_into(&root(), game_dir, save_dir)
}

fn import_into(root: &Path, game_dir: &Path, save_dir: &Path) -> usize {
    let dance = game_dir.join("NoteSkins").join("dance");
    let list = root.join("imported.txt");
    let mut done: Vec<String> = std::fs::read_to_string(&list).unwrap_or_default().lines().map(str::to_string).collect();
    let mut made = 0;
    for folder in crate::config::list_dirs(&dance) {
        let Ok(text) = crate::config::read_text(dance.join(&folder).join("comp-skin.json")) else { continue };
        if done.iter().any(|d| d.eq_ignore_ascii_case(&folder)) {
            continue;
        }
        let dir = root.join(&folder);
        if !dir.join("comp-skin.json").is_file() {
            match import_one(&text, &folder, &dir, save_dir) {
                Ok(()) => made += 1,
                Err(e) => {
                    // not listed as done: tried again next start
                    eprintln!("skin {folder}: could not bring it over: {e}");
                    continue;
                }
            }
        }
        done.push(folder);
        let _ = std::fs::create_dir_all(root).and_then(|_| std::fs::write(&list, done.join("\n") + "\n"));
    }
    made
}

fn import_one(text: &str, name: &str, dir: &Path, save_dir: &Path) -> Result<(), String> {
    let mut data: SkinData = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let raw = json["raw"].as_str().unwrap_or(name);
    if raw.is_empty() || raw.contains(['/', '\\', ':']) || raw == ".." {
        return Err(format!("odd picture folder {raw:?}"));
    }
    let from = save_dir.join("comp_osk").join(raw);
    if !from.is_dir() {
        return Err(format!("{} is missing", from.display()));
    }
    copy_dir(&from, &dir.join("raw")).map_err(|e| e.to_string())?;
    data.name = name.to_string();
    // written last: a skin with a comp-skin.json is complete
    let out = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("comp-skin.json"), out).map_err(|e| e.to_string())
}

/// Makes sure comp's own skin is there and made from this build's pictures,
/// keeping the player's edits.
pub fn ensure_builtin() -> Option<String> {
    let ver = env!("CARGO_PKG_VERSION").to_string();
    let old = load(BUILTIN);
    if old.as_ref().and_then(|d| d.builtin.as_ref()) == Some(&ver) {
        return Some(BUILTIN.into());
    }
    let raw = raw_dir(BUILTIN);
    std::fs::create_dir_all(&raw).ok()?;
    for (f, bytes) in DEFAULT_FILES {
        std::fs::write(raw.join(f), bytes).ok()?;
    }
    let mut data = import_raw(BUILTIN, BUILTIN).ok()?;
    if let Some(old) = old {
        data.params = old.params;
        for (k, km) in &old.keys {
            if let Some(nk) = data.keys.get_mut(k) {
                for (c, oc) in km.columns.iter().enumerate() {
                    if let Some(n) = nk.columns.get_mut(c) {
                        n.color = oc.color.clone();
                    }
                }
            }
        }
    }
    data.builtin = Some(ver);
    save(&data).ok()?;
    Some(BUILTIN.into())
}

// ------------------------------------------------------------------ import

struct Section {
    name: String,
    values: HashMap<String, String>,
}

/// skin.ini: sections with lower-case keys ("Key: value", // comments).
fn parse_ini(text: &str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.starts_with("//") || line.is_empty() {
            continue;
        }
        if let Some(sec) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            out.push(Section { name: sec.trim().to_lowercase(), values: HashMap::new() });
        } else if let (Some(cur), Some((k, v))) = (out.last_mut(), line.split_once(':')) {
            let v = v.split(" //").next().unwrap_or("").trim();
            cur.values.insert(k.trim().to_lowercase(), v.to_string());
        }
    }
    out
}

fn numbers(s: Option<&String>) -> Vec<f32> {
    s.map(|s| s.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|n| n.parse().ok()).collect()).unwrap_or_default()
}

/// osu!'s default picture per column: "1"/"2" from the outside in, "S" in
/// the middle of odd key counts (4K: 1 2 2 1, 7K: 1 2 1 S 1 2 1).
fn default_suffix(col: usize, keys: usize) -> &'static str {
    if keys % 2 == 1 && col == keys.div_ceil(2) {
        return "S";
    }
    if col.min(keys + 1 - col) % 2 == 1 { "1" } else { "2" }
}

pub fn pic_size(path: &Path) -> Option<(u32, u32)> {
    let b = std::fs::read(path).ok()?;
    // PNG: width/height in the IHDR
    if b.len() > 24 && &b[1..4] == b"PNG" {
        return Some((u32::from_be_bytes(b[16..20].try_into().ok()?), u32::from_be_bytes(b[20..24].try_into().ok()?)));
    }
    let img = Image::from_file_with_format(&b, None).ok()?;
    Some((img.width as u32, img.height as u32))
}

/// Finds a picture the way osu! does: @2x first, then animation frame 0.
struct Finder {
    dir: PathBuf,
    files: HashMap<String, String>,
}

impl Finder {
    fn new(dir: &Path) -> Self {
        let mut files = HashMap::new();
        fn walk(dir: &Path, prefix: &str, out: &mut HashMap<String, String>, depth: u32) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                let rel = format!("{prefix}{n}");
                if e.path().is_dir() {
                    if depth < 4 {
                        walk(&e.path(), &format!("{rel}/"), out, depth + 1);
                    }
                } else {
                    out.insert(rel.to_lowercase(), rel);
                }
            }
        }
        walk(dir, "", &mut files, 0);
        Finder { dir: dir.to_path_buf(), files }
    }

    fn find(&self, name: Option<&str>) -> Option<Pic> {
        let name = name?.trim().replace('\\', "/");
        let mut name = name.trim_start_matches('/').to_lowercase();
        for ext in [".png", ".jpg", ".jpeg"] {
            if let Some(n) = name.strip_suffix(ext) {
                name = n.to_string();
            }
        }
        if name.is_empty() {
            return None;
        }
        for ext in [".png", ".jpg", ".jpeg"] {
            for cand in [format!("{name}@2x{ext}"), format!("{name}{ext}"), format!("{name}-0@2x{ext}"), format!("{name}-0{ext}")] {
                if let Some(rel) = self.files.get(&cand) {
                    let (w, h) = pic_size(&self.dir.join(rel))?;
                    return Some(Pic { src: rel.clone(), w, h, x2: cand.contains("@2x") });
                }
            }
        }
        None
    }

    /// "s<p>-" -> the 8 snap pictures (raw names), if the first is there.
    fn snaps(&self, prefix: Option<&String>) -> Option<Vec<String>> {
        let prefix = prefix?;
        let list: Vec<String> = (1..=8).filter_map(|i| self.find(Some(&format!("{prefix}{i}"))).map(|p| p.src)).collect();
        (list.len() == 8).then_some(list)
    }
}

/// Builds a comp skin called `name` from the pictures and skin.ini in its
/// raw folder (the skin's folder must already hold them).
pub fn import_raw(name: &str, title_fallback: &str) -> Result<SkinData, String> {
    let raw = raw_dir(name);
    let f = Finder::new(&raw);
    let ini = f.files.get("skin.ini").and_then(|r| crate::config::read_text(raw.join(r)).ok()).unwrap_or_default();
    let sections = parse_ini(&ini);
    let general = sections.iter().find(|s| s.name == "general");
    let gv = |k: &str| general.and_then(|g| g.values.get(k)).cloned().unwrap_or_default();
    let title = if gv("name").is_empty() { title_fallback.to_string() } else { gv("name") };
    let mut data = SkinData {
        format: "comp-osk".into(),
        version: DATA_VERSION,
        name: name.to_string(),
        title,
        author: gv("author"),
        ..Default::default()
    };
    for keys in KEYMODES {
        let empty = HashMap::new();
        let m = sections.iter().find(|s| s.name == "mania" && s.values.get("keys").and_then(|k| k.trim().parse::<usize>().ok()) == Some(keys)).map(|s| &s.values).unwrap_or(&empty);
        let g = |k: &str| m.get(k).map(String::as_str);
        let widths = numbers(m.get("columnwidth"));
        let hint = f.find(g("stagehint")).or_else(|| f.find(Some("mania-stage-hint")));
        let mut km = Keymode {
            hit_position: g("hitposition").and_then(|v| v.trim().parse().ok()).unwrap_or(402.0),
            light_n: f.find(g("lightingn")).or_else(|| f.find(Some("lightingN"))),
            light_l: f.find(g("lightingl")).or_else(|| f.find(Some("lightingL"))),
            ..Default::default()
        };
        for c in 1..=keys {
            let i = c - 1;
            let sfx = default_suffix(c, keys);
            km.column_width.push(widths.get(i).or(widths.first()).copied().unwrap_or(30.0));
            let note = f.find(g(&format!("noteimage{i}"))).or_else(|| f.find(Some(&format!("mania-note{sfx}"))));
            km.columns.push(Column {
                head: f.find(g(&format!("noteimage{i}h"))).or_else(|| f.find(Some(&format!("mania-note{sfx}H")))).or_else(|| note.clone()),
                body: f.find(g(&format!("noteimage{i}l"))).or_else(|| f.find(Some(&format!("mania-note{sfx}L")))),
                tail: f.find(g(&format!("noteimage{i}t"))).or_else(|| f.find(Some(&format!("mania-note{sfx}T")))),
                key: f.find(g(&format!("keyimage{i}"))).or_else(|| f.find(Some(&format!("mania-key{sfx}")))),
                key_down: f.find(g(&format!("keyimage{i}d"))).or_else(|| f.find(Some(&format!("mania-key{sfx}D")))),
                hint: hint.clone(),
                note,
                color: None,
                note_snaps: f.snaps(m.get(&format!("compnotesnaps{i}"))),
                head_snaps: f.snaps(m.get(&format!("compheadsnaps{i}"))),
            });
        }
        data.keys.insert(keys.to_string(), km);
    }
    if data.keys.values().all(|k| k.columns.iter().all(|c| c.note.is_none())) {
        return Err("no note pictures found".into());
    }
    // the skin's own settings (skin.ini [comp])
    if let Some(s) = sections.iter().find(|s| s.name == "comp") {
        if let Some(v) = s.values.get("colormode") {
            data.params.color_mode = v.to_lowercase();
        }
        if let Some(v) = s.values.get("anchor") {
            data.params.anchor = v.to_lowercase();
        }
        if s.values.get("tail").map(|v| v.eq_ignore_ascii_case("attached")) == Some(true) {
            data.params.tail_attached = true;
        }
        data.base = s.values.get("base").cloned();
        if let Some(v) = s.values.get("sizes") {
            let mut sz = Sizes::default();
            for part in v.split(',') {
                if let Some((k, n)) = part.split_once('=') {
                    let n: Option<f32> = n.trim().parse().ok().filter(|n: &f32| *n > 0.0);
                    match k.trim() {
                        "note" => sz.note = n,
                        "key" => sz.key = n,
                        "body" => sz.body = n,
                        _ => {}
                    }
                }
            }
            data.sizes = Some(sz);
        }
    }
    Ok(data)
}

// ------------------------------------------------------------------ copies of noteskins

/// The dance buttons of each key count (7K reuses them).
fn ns_buttons(keys: usize) -> &'static [&'static str] {
    match keys {
        6 => &["Left", "UpLeft", "Down", "Up", "UpRight", "Right"],
        7 => &["Left", "Down", "Up", "Down", "Up", "Down", "Right"],
        _ => &["Left", "Down", "Up", "Right"],
    }
}

pub(crate) fn load_image(p: &Path) -> Option<Image> {
    let b = std::fs::read(p).ok()?;
    Image::from_file_with_format(&b, None).ok()
}

/// Saves a picture the way up it is: Image::export_png turns it over, being
/// meant for screenshots.
pub(crate) fn save_png(img: &Image, to: &Path) -> image::ImageResult<()> {
    image::save_buffer(to, &img.bytes, img.width as u32, img.height as u32, image::ColorType::Rgba8)
}

/// A w x h piece of `img` from (x, y), turned clockwise by a multiple of 90.
fn cut(img: &Image, x: u32, y: u32, w: u32, h: u32, degrees: f32) -> Image {
    let turns = (((degrees / 90.0).round() as i32) % 4 + 4) % 4;
    let (ow, oh) = if turns % 2 == 1 { (h, w) } else { (w, h) };
    let mut out = Image::gen_image_color(ow as u16, oh as u16, Color::new(0.0, 0.0, 0.0, 0.0));
    let iw = img.width as u32;
    for oy in 0..oh {
        for ox in 0..ow {
            let (sx, sy) = match turns {
                1 => (oy, h - 1 - ox),
                2 => (w - 1 - ox, h - 1 - oy),
                3 => (w - 1 - oy, ox),
                _ => (ox, oy),
            };
            let (sx, sy) = (x + sx, y + sy);
            if sx >= iw || sy >= img.height as u32 {
                continue;
            }
            let si = ((sy * iw + sx) * 4) as usize;
            let di = ((oy * ow + ox) * 4) as usize;
            out.bytes[di..di + 4].copy_from_slice(&img.bytes[si..si + 4]);
        }
    }
    out
}

/// Makes a comp skin called `new_name` from installed noteskin `dir` (a
/// folder under NoteSkins/dance). The noteskin itself is left as it is.
pub fn from_noteskin(dir: &Path, new_name: &str, noteskins: &[String]) -> Result<String, String> {
    let name = safe_name(new_name);
    if name.is_empty() {
        return Err("the name is empty".into());
    }
    if free_name(&name, noteskins) != name {
        return Err(format!("a skin called {name} already exists"));
    }
    let base = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let raw = raw_dir(&name);
    let _ = std::fs::remove_dir_all(dir_of(&name));
    std::fs::create_dir_all(&raw).map_err(|e| e.to_string())?;

    let mut images: HashMap<PathBuf, Option<Image>> = HashMap::new();
    let mut made: HashMap<String, Option<(String, u32, u32)>> = HashMap::new();
    let mut n = 0;
    // saves one frame (or snap copy) of a sprite, turned; its raw name and size
    let mut save_cut = |sp: &SpriteSpec, copy: usize, deg: f32| -> Option<(String, u32, u32)> {
        let id = format!("{}|{copy}|{deg}", sp.path.display());
        if let Some(m) = made.get(&id) {
            return m.clone();
        }
        let img = images.entry(sp.path.clone()).or_insert_with(|| sp.image()).as_ref()?;
        let (tw, th) = (img.width as u32, img.height as u32);
        let (fw, fh) = (tw / sp.cols.max(1), th / sp.rows.max(1));
        let r = if fw == 0 || fh == 0 {
            None
        } else {
            // a quantised sheet moves down by spacing per snap; otherwise frame 0
            let y = if sp.color_spacing_y > 0.0 { ((copy as f32 * sp.color_spacing_y * th as f32).round() as u32) % th } else { 0 };
            let y = y.min(th - fh);
            let pic = cut(img, 0, y, fw, fh, deg);
            n += 1;
            let rel = if copy == 0 { format!("p{n}.png") } else { format!("p{n}-s{copy}.png") };
            save_png(&pic, &raw.join(&rel)).ok()?;
            Some((rel, pic.width as u32, pic.height as u32))
        };
        made.insert(id, r.clone());
        r
    };

    let mut ini = vec![
        "[General]".to_string(),
        format!("Name: {name}"),
        String::new(),
        "[comp]".into(),
        "Anchor: center".into(),
        "Tail: attached".into(),
        format!("Base: {base}"),
        String::new(),
    ];
    // the copy draws its parts as wide as the noteskin does
    if let Some(c) = NoteSkinSpec::load(dir, ns_buttons(4), false).columns.first() {
        let width = |p: &Part| p.sprite.as_ref().and_then(|s| s.units).map(|(w, _)| w / UNIT);
        let list: Vec<String> = [("note", &c.tap), ("key", &c.receptor), ("body", &c.hold_body)].iter().filter_map(|(k, p)| width(p).map(|w| format!("{k}={w:.4}"))).collect();
        if !list.is_empty() {
            ini.insert(7, format!("Sizes: {}", list.join(",")));
        }
    }
    let mut any = false;
    for keys in KEYMODES {
        let spec = NoteSkinSpec::load(dir, ns_buttons(keys), false);
        let mut sec = Vec::new();
        let mut key_h = None;
        for (i, c) in spec.columns.iter().enumerate() {
            let parts: [(&Part, &str, bool); 5] = [
                (&c.tap, "NoteImage{i}", true),
                (&c.hold_head, "NoteImage{i}H", true),
                (&c.hold_body, "NoteImage{i}L", false),
                (&c.hold_cap, "NoteImage{i}T", false),
                (&c.receptor, "KeyImage{i}", true),
            ];
            for (part, tag, turns) in parts {
                let Some(sp) = &part.sprite else { continue };
                let deg = if turns { part.rotation } else { 0.0 };
                let Some((rel, w, h)) = save_cut(sp, 0, deg) else { continue };
                any = true;
                let tag = tag.replace("{i}", &i.to_string());
                sec.push(format!("{tag}: {}", rel.trim_end_matches(".png")));
                if tag.starts_with("KeyImage") {
                    if key_h.is_none() && w > 0 {
                        key_h = Some(UNIT * h as f32 / w as f32);
                    }
                    if let Some(ov) = &part.overlay {
                        if let Some((d, _, _)) = save_cut(ov, 0, deg) {
                            sec.push(format!("KeyImage{i}D: {}", d.trim_end_matches(".png")));
                        }
                    }
                }
                // a noteskin that colours notes by snap: one picture per snap
                let snaps = sp.color_spacing_y > 0.0 && (tag == format!("NoteImage{i}") || tag == format!("NoteImage{i}H"));
                if snaps {
                    let stem = rel.trim_end_matches(".png").to_string();
                    for k in 1..=8 {
                        let pic = save_cut(sp, k - 1, deg);
                        let target = raw.join(format!("s{stem}-{k}.png"));
                        if let Some((r, _, _)) = pic {
                            let _ = std::fs::copy(raw.join(r), target);
                        }
                    }
                    let what = if tag.ends_with('H') { "Head" } else { "Note" };
                    sec.push(format!("Comp{what}Snaps{i}: s{stem}-"));
                }
            }
        }
        // receptors sit centred on the hit line, as in Etterna
        let hp = (480.0 - key_h.unwrap_or(UNIT) / 2.0).round();
        ini.push("[Mania]".into());
        ini.push(format!("Keys: {keys}"));
        ini.push(format!("ColumnWidth: {}", vec!["64"; keys].join(",")));
        ini.push(format!("HitPosition: {hp}"));
        ini.extend(sec);
        ini.push(String::new());
    }
    if !any {
        let _ = std::fs::remove_dir_all(dir_of(&name));
        return Err(format!("no note pictures found in {base}"));
    }
    std::fs::write(raw.join("skin.ini"), ini.join("\n")).map_err(|e| e.to_string())?;
    let data = import_raw(&name, &name)?;
    save(&data).map_err(|e| e.to_string())?;
    Ok(name)
}

// ------------------------------------------------------------------ building the look

/// How a comp skin draws beyond its pictures (comp's O.look), in column
/// widths so it scales with the field.
#[derive(Debug, Clone)]
pub struct Look {
    pub note_zoom: f32,
    /// notes land with their edge on the line
    pub osu_anchor: bool,
    pub body_scale: f32,
    pub tail_attached: bool,
    pub show_keys: bool,
    pub key_zoom: f32,
    /// key offset from the hit line, in columns
    pub key_offset: f32,
    /// per column: the point of the key picture on the hit line (0 top .. 1 bottom, notes falling)
    pub key_v: Vec<f32>,
    /// hit lighting width, in columns
    pub light_n: f32,
    pub light_l: f32,
    pub lane: Option<Color>,
    /// per column: the hit line picture's sprite
    pub hint: Vec<Option<SpriteSpec>>,
}

pub struct Built {
    pub spec: NoteSkinSpec,
    /// pictures made in memory, keyed by the paths in `spec`
    pub images: HashMap<PathBuf, Image>,
    pub look: Look,
}

fn hex_rgb(s: &str) -> Option<[u8; 3]> {
    let s = s.strip_prefix('#')?;
    if s.len() < 6 {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(s.get(i..i + 2)?, 16).ok();
    Some([v(0)?, v(2)?, v(4)?])
}

/// One copy per colour stacked top to bottom; a colour repaints the picture
/// keeping its shading (brightness = the brightest channel), "" leaves it.
/// `own`: each copy's own picture, when it has one of the same size.
fn paint(src: &Image, colors: &[String], own: &[Option<Image>]) -> Image {
    let (w, h) = (src.width as usize, src.height as usize);
    let n = colors.len().max(1);
    let mut out = Image::gen_image_color(w as u16, (h * n) as u16, Color::new(0.0, 0.0, 0.0, 0.0));
    for (i, c) in colors.iter().enumerate() {
        let from = own.get(i).and_then(|o| o.as_ref()).filter(|o| o.width == src.width && o.height == src.height).unwrap_or(src);
        let rgb = hex_rgb(c);
        let dst = &mut out.bytes[i * w * h * 4..(i + 1) * w * h * 4];
        match rgb {
            None => dst.copy_from_slice(&from.bytes),
            Some([r, g, b]) => {
                for (d, s) in dst.chunks_exact_mut(4).zip(from.bytes.chunks_exact(4)) {
                    let v = s[0].max(s[1]).max(s[2]) as u32;
                    d[0] = (r as u32 * v / 255) as u8;
                    d[1] = (g as u32 * v / 255) as u8;
                    d[2] = (b as u32 * v / 255) as u8;
                    d[3] = s[3];
                }
            }
        }
    }
    out
}

/// Builds skin `name` for `keys` columns: a noteskin spec whose pictures are
/// in memory, plus how it draws. `fallback`: the noteskin mines and lifts
/// come from (comp skins have none).
pub fn build(name: &str, keys: usize, fallback: Option<&NoteSkinSpec>) -> Option<Built> {
    let data = load(name)?;
    Some(build_data(&data, keys, fallback))
}

pub fn build_data(data: &SkinData, keys: usize, fallback: Option<&NoteSkinSpec>) -> Built {
    let raw = raw_dir(&data.name);
    let km = data.keymode(keys).cloned().unwrap_or_default();
    let p = &data.params;
    let sizes = data.sizes.clone().unwrap_or_default();
    let mut images: HashMap<PathBuf, Image> = HashMap::new();
    let mut loaded: HashMap<String, Option<Image>> = HashMap::new();
    let mut get = |rel: &str| -> Option<Image> { loaded.entry(rel.to_string()).or_insert_with(|| load_image(&raw.join(rel))).clone() };

    // a sprite of pic painted in colors (one copy per snap when they differ)
    let mut sprite = |pic: &Option<Pic>, colors: Vec<String>, snaps: &Option<Vec<String>>, images: &mut HashMap<PathBuf, Image>| -> Option<SpriteSpec> {
        let pic = pic.as_ref()?;
        let img = get(&pic.src)?;
        let distinct = colors.iter().any(|c| *c != colors[0]) || snaps.is_some();
        let colors = if distinct { colors } else { vec![colors[0].clone()] };
        let own: Vec<Option<Image>> = match snaps {
            Some(s) if distinct => s.iter().map(|r| get(r)).collect(),
            _ => Vec::new(),
        };
        let n = colors.len() as u32;
        let key = PathBuf::from(format!("osk:/{}/{}|{}|{}", data.name, pic.src, colors.join(","), snaps.as_ref().map(|s| s.join(",")).unwrap_or_default()));
        if !images.contains_key(&key) {
            images.insert(key.clone(), paint(&img, &colors, &own));
        }
        Some(SpriteSpec { path: key, cols: 1, rows: n, color_spacing_y: if n > 1 { 1.0 / n as f32 } else { 0.0 }, ..Default::default() })
    };

    let mut columns = Vec::new();
    let mut key_v = Vec::new();
    let mut hints = Vec::new();
    for (ci, c) in km.columns.iter().enumerate().take(keys.max(1)) {
        let lane = c.color.clone().unwrap_or_default();
        let note_colors: Vec<String> = (0..8).map(|i| if data.snap_mode() { data.snap_color(i).unwrap_or_default() } else { lane.clone() }).collect();
        let body_colors = vec![if data.snap_mode() { String::new() } else { lane.clone() }];
        let head_pic = c.head.clone().or_else(|| c.note.clone());
        let head_snaps = if c.head.is_some() && c.head_snaps.is_some() { c.head_snaps.clone() } else { c.note_snaps.clone() };
        let tap = sprite(&c.note, note_colors.clone(), &c.note_snaps, &mut images);
        let head = sprite(&head_pic, note_colors, &head_snaps, &mut images);
        let body = sprite(&c.body, body_colors.clone(), &None, &mut images);
        let tail = sprite(&c.tail, body_colors, &None, &mut images);
        let plain = |pic: &Option<Pic>| pic.as_ref().map(|p| SpriteSpec { path: raw.join(&p.src), cols: 1, rows: 1, ..Default::default() });
        let key = plain(&c.key);
        let key_down = if p.receptor_feedback { plain(&c.key_down) } else { None };
        let part = |s: Option<SpriteSpec>| Part { sprite: s, ..Default::default() };
        let fb = fallback.and_then(|f| f.columns.get(ci.min(f.columns.len().saturating_sub(1))));
        let light = |pic: &Option<Pic>| if p.explosions { plain(pic) } else { None };
        columns.push(ColumnSkin {
            tap: part(tap),
            hold_head: part(head.clone()),
            roll_head: part(head),
            hold_body: part(body.clone()),
            roll_body: part(body),
            hold_cap: part(tail.clone()),
            roll_cap: part(tail),
            receptor: Part { sprite: key.clone().or(key_down.clone()), overlay: key_down, ..Default::default() },
            mine: fb.map(|f| f.mine.clone()).unwrap_or_default(),
            lift: fb.map(|f| f.lift.clone()).unwrap_or_default(),
            tap_explosion: part(light(&km.light_n)),
            hold_explosion: part(light(&km.light_l)),
        });
        // the point of the key picture on the hit line
        let scale = UNIT / km.column_width.get(ci).copied().unwrap_or(30.0).max(1.0);
        let bottom = (480.0 - km.hit_position) * scale;
        let kv = c.key.as_ref().or(c.key_down.as_ref()).filter(|k| k.w > 0).map(|k| {
            let kh = UNIT * k.h as f32 / k.w as f32;
            if kh > 0.0 { ((kh - bottom) / kh).clamp(0.0, 1.0) } else { 1.0 }
        });
        key_v.push(kv.unwrap_or(0.5));
        hints.push(plain(&c.hint));
    }
    let scale = UNIT / km.column_width.first().copied().unwrap_or(30.0).max(1.0);
    let light_w = |pic: &Option<Pic>| pic.as_ref().map(|l| l.w as f32 * scale * p.explosion_scale * if l.x2 { 0.5 } else { 1.0 } / UNIT).unwrap_or(1.0);
    let flash = Flash { color: [1.0; 4], zoom_from: 1.05, zoom_to: 1.0, grow: 0.0, fade: 0.22 };
    let spec = NoteSkinSpec {
        columns,
        flashes: [Some(flash), Some(flash), Some(flash), Some(flash), Some(flash), None],
        hold_body_tail_offset: 0.0,
        let_go_gray: 0.25,
    };
    let look = Look {
        note_zoom: p.note_scale * sizes.note.unwrap_or(1.0),
        osu_anchor: p.anchor != "center",
        body_scale: p.body_scale * sizes.body.unwrap_or(1.0),
        tail_attached: p.tail_attached,
        show_keys: p.show_keys,
        key_zoom: p.key_scale * sizes.key.unwrap_or(1.0),
        key_offset: p.key_offset / UNIT,
        key_v,
        light_n: light_w(&km.light_n),
        light_l: light_w(&km.light_l),
        lane: (p.lane_alpha > 0.0).then(|| crate::comp_theme::parse_hex(&p.lane_color).map(|c| Color::new(c.r, c.g, c.b, p.lane_alpha))).flatten(),
        hint: hints,
    };
    Built { spec, images, look }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffixes() {
        let s: Vec<_> = (1..=4).map(|c| default_suffix(c, 4)).collect();
        assert_eq!(s, ["1", "2", "2", "1"]);
        let s: Vec<_> = (1..=7).map(|c| default_suffix(c, 7)).collect();
        assert_eq!(s, ["1", "2", "1", "S", "1", "2", "1"]);
    }

    #[test]
    fn ini_sections() {
        let s = parse_ini("[General]\nName: x // c\n\n[Mania]\nKeys: 4\nColumnWidth: 30,31\n[Mania]\nKeys: 7\n");
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].values["name"], "x");
        assert_eq!(numbers(s[1].values.get("columnwidth")), vec![30.0, 31.0]);
    }

    #[test]
    fn painting_keeps_shading() {
        let mut img = Image::gen_image_color(1, 1, Color::from_rgba(128, 64, 0, 200));
        img.bytes = vec![128, 64, 0, 200];
        let out = paint(&img, &["#FF0000".into(), "".into()], &[]);
        assert_eq!(&out.bytes[0..4], &[128, 0, 0, 200]);
        assert_eq!(&out.bytes[4..8], &[128, 64, 0, 200]);
    }

    #[test]
    fn brings_over_comps_skins_once() {
        let base = std::env::temp_dir().join(format!("etterna-rs-osk-{}", std::process::id()));
        let (game, save, root) = (base.join("g"), base.join("g").join("Save"), base.join("skins"));
        let ns = game.join("NoteSkins").join("dance").join("mine");
        std::fs::create_dir_all(&ns).unwrap();
        std::fs::create_dir_all(save.join("comp_osk").join("pics")).unwrap();
        std::fs::write(save.join("comp_osk").join("pics").join("p1.png"), b"x").unwrap();
        std::fs::write(ns.join("comp-skin.json"), r##"{"format":"comp-osk","version":7,"name":"mine","title":"mine","raw":"pics","strips":{},"params":{"showKeys":false},"keys":{"4":{"hitPosition":448,"columnWidth":[64],"columns":[{"color":"#FF9EF9","note":{"file":"img/p1.png","src":"p1.png","w":2,"h":2,"x2":false},"strips":{}}]}}}"##).unwrap();
        assert_eq!(import_into(&root, &game, &save), 1);
        let d: SkinData = serde_json::from_str(&std::fs::read_to_string(root.join("mine").join("comp-skin.json")).unwrap()).unwrap();
        assert!(!d.params.show_keys);
        assert_eq!(d.keys["4"].columns[0].color.as_deref(), Some("#FF9EF9"));
        assert!(root.join("mine").join("raw").join("p1.png").is_file());
        // deleted here: stays deleted
        std::fs::remove_dir_all(root.join("mine")).unwrap();
        assert_eq!(import_into(&root, &game, &save), 0);
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn saved_pictures_stay_upright() {
        let mut img = Image::gen_image_color(1, 2, Color::new(1.0, 0.0, 0.0, 1.0));
        img.bytes[4..8].copy_from_slice(&[0, 0, 255, 255]);
        let to = std::env::temp_dir().join(format!("etterna-rs-png-{}.png", std::process::id()));
        save_png(&img, &to).unwrap();
        assert_eq!(load_image(&to).unwrap().bytes, img.bytes);
        std::fs::remove_file(to).ok();
    }

    #[test]
    fn turning() {
        let mut img = Image::gen_image_color(2, 1, Color::new(0.0, 0.0, 0.0, 0.0));
        img.bytes = vec![1, 1, 1, 1, 2, 2, 2, 2];
        let t = cut(&img, 0, 0, 2, 1, 90.0);
        assert_eq!((t.width, t.height), (1, 2));
        assert_eq!(t.bytes[0], 1);
        assert_eq!(t.bytes[4], 2);
    }
}

#[cfg(test)]
mod disk_tests {
    /// Copies installed noteskins into comp skins. Needs a game folder:
    /// OSK_TEST_GAME_DIR=C:\Games\comp, and LOCALAPPDATA pointed somewhere
    /// disposable. `cargo test -- --ignored copies_noteskins`
    #[test]
    #[ignore]
    fn copies_noteskins() {
        let game = std::path::PathBuf::from(std::env::var("OSK_TEST_GAME_DIR").expect("OSK_TEST_GAME_DIR"));
        let dance = game.join("NoteSkins").join("dance");
        for n in crate::config::list_dirs(&dance) {
            if n.eq_ignore_ascii_case("common") {
                continue;
            }
            let name = format!("test copy {n}");
            let _ = std::fs::remove_dir_all(super::dir_of(&name));
            match super::from_noteskin(&dance.join(&n), &name, &[]) {
                Ok(made) => {
                    let d = super::load(&made).expect("saved");
                    let km = d.keymode(4).unwrap();
                    let notes = km.columns.iter().filter(|c| c.note.is_some()).count();
                    let snaps = km.columns.iter().filter(|c| c.note_snaps.is_some()).count();
                    let keys = km.columns.iter().filter(|c| c.key.is_some()).count();
                    println!("{n}: notes {notes}/4, snap pictures {snaps}/4, keys {keys}/4, hit {}", km.hit_position);
                    let b = super::build_data(&d, 4, None);
                    assert_eq!(b.spec.columns.len(), 4);
                }
                Err(e) => println!("{n}: {e}"),
            }
        }
    }
}
