//! Plugins: Lua scripts in the install's `plugins` folder that watch the
//! menus, a play and its results, and draw on top of them. They can have a
//! page in the menus, things to place in Customize Playfield, and files of
//! their own. Each one runs in its own sandbox (sandbox.rs) and can read but
//! never change a play; one that fails is switched off and says why in the
//! settings. What a plugin can use is written up in docs/plugins/README.md.
//!
//! A plugin is `plugins/<id>.lua` or `plugins/<id>/main.lua`.

use crate::config::GameConfig;
use crate::discord::ChartFacts;
use crate::media::{self, Framing, Place};
use crate::sandbox;
use crate::ui::{Align, Ui, BAD, BASE, DIM, GOOD, LINE, SURFACE, SURFACE2, TEXT};
use macroquad::prelude::{draw_line, Color};
use mlua::{Function, IntoLua, Lua, Table, Value};
use std::cell::{Cell, RefCell};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// Lua steps for loading a plugin, and for each call into it.
const MAX_STEPS: u32 = 5_000_000;
/// Things one plugin may draw in a frame.
const MAX_DRAWN: usize = 10_000;
/// Bytes one plugin may save.
const MAX_SAVED: usize = 1 << 20;
/// Saving waits this long, so that dragging something writes one file.
const SAVE_AFTER: Duration = Duration::from_millis(500);

/// The functions a plugin may have, called with a table of facts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hook {
    /// every frame of a menu
    Menu,
    /// a play begins
    Start,
    /// every frame of a play
    Play,
    /// a note was judged
    Judge,
    /// a play ended
    Finish,
    /// every frame of the results
    Results,
    /// every frame of a play, under the notes
    Behind,
    /// every frame of the plugin's own page in the menus
    Page,
    /// what Customize Playfield may move
    Elements,
    /// the player changed one of those
    Edit,
    /// the player picked a file
    Picked,
}

const HOOKS: [(Hook, &str); 11] = [
    (Hook::Menu, "menu"),
    (Hook::Start, "start"),
    (Hook::Play, "play"),
    (Hook::Judge, "judge"),
    (Hook::Finish, "finish"),
    (Hook::Results, "results"),
    (Hook::Behind, "behind"),
    (Hook::Page, "page"),
    (Hook::Elements, "elements"),
    (Hook::Edit, "edit"),
    (Hook::Picked, "picked"),
];

/// A value handed to Lua.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Num(f64),
    On(bool),
    Text(String),
    Table(Facts),
}

pub type Facts = Vec<(&'static str, Val)>;

impl Val {
    /// As the settings show and keep it.
    pub fn label(&self) -> String {
        match self {
            Val::Num(n) => n.to_string(),
            Val::On(b) => if *b { "On" } else { "Off" }.into(),
            Val::Text(s) => s.clone(),
            Val::Table(_) => String::new(),
        }
    }

    fn of_lua(v: Value) -> Option<Val> {
        match v {
            Value::Boolean(b) => Some(Val::On(b)),
            Value::Integer(n) => Some(Val::Num(n as f64)),
            Value::Number(n) => Some(Val::Num(n)),
            Value::String(s) => Some(Val::Text(s.to_string_lossy())),
            _ => None,
        }
    }
}

macro_rules! val_from {
    ($($t:ty => |$v:ident| $e:expr),* $(,)?) => { $(impl From<$t> for Val { fn from($v: $t) -> Val { $e } })* };
}
val_from! {
    f32 => |v| Val::Num(v as f64),
    u32 => |v| Val::Num(v as f64),
    bool => |v| Val::On(v),
    &str => |v| Val::Text(v.into()),
    String => |v| Val::Text(v),
    Facts => |v| Val::Table(v),
}

impl IntoLua for &Val {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        match self {
            Val::Num(n) => n.into_lua(lua),
            Val::On(b) => b.into_lua(lua),
            Val::Text(s) => s.as_str().into_lua(lua),
            Val::Table(f) => lua.create_table_from(f.iter().map(|(k, v)| (*k, v)))?.into_lua(lua),
        }
    }
}

/// A colour as a plugin names it: the theme's own are looked up when drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Paint {
    Accent,
    Fixed(Color),
}

fn paint(v: &Value) -> mlua::Result<Paint> {
    let bad = || mlua::Error::runtime("a colour is 0xRRGGBB, \"#RRGGBB\", or a theme colour like \"accent\"");
    Ok(Paint::Fixed(match v {
        Value::Nil => TEXT,
        Value::Integer(n) => crate::ui::hex(*n as u32),
        Value::Number(n) => crate::ui::hex(*n as u32),
        Value::String(s) => match &*s.to_string_lossy() {
            "accent" => return Ok(Paint::Accent),
            "text" => TEXT,
            "dim" => DIM,
            "good" => GOOD,
            "bad" => BAD,
            "base" => BASE,
            "surface" => SURFACE,
            "surface2" => SURFACE2,
            "line" => LINE,
            h => crate::comp_theme::parse_hex(h).ok_or_else(bad)?,
        },
        _ => return Err(bad()),
    }))
}

/// Something to draw, in 1080p units. Plugins only list these; the drawing
/// happens after the call.
#[derive(Clone, Debug, PartialEq)]
enum Drawn {
    Rect { x: f32, y: f32, w: f32, h: f32, paint: Paint, alpha: f32 },
    Line { x: f32, y: f32, x2: f32, y2: f32, thick: f32, paint: Paint, alpha: f32 },
    Text { text: String, x: f32, y: f32, size: f32, paint: Paint, alpha: f32, right: f32, max: Option<f32>, bold: bool },
    Image { file: PathBuf, at: Place, still: bool, radius: f32, border: f32, edge: Paint, alpha: f32 },
}

impl Drawn {
    /// `o` is the alpha, or a table: alpha, fit, still, radius, border,
    /// border_color.
    fn image(file: PathBuf, (x, y, w, h): (f32, f32, f32, f32), o: &Value) -> mlua::Result<Drawn> {
        let mut at = Place { x, y, w, h, fit: false };
        let (mut still, mut radius, mut border, mut edge, mut alpha) = (false, 0.0, 0.0, Paint::Fixed(TEXT), 1.0);
        match o {
            Value::Nil => {}
            Value::Integer(a) => alpha = *a as f32,
            Value::Number(a) => alpha = *a as f32,
            Value::Table(o) => {
                alpha = o.get::<Option<f32>>("alpha")?.unwrap_or(1.0);
                at.fit = o.get::<Option<bool>>("fit")?.unwrap_or(false);
                still = o.get::<Option<bool>>("still")?.unwrap_or(false);
                radius = o.get::<Option<f32>>("radius")?.unwrap_or(0.0);
                border = o.get::<Option<f32>>("border")?.unwrap_or(0.0);
                edge = paint(&o.get("border_color")?)?;
            }
            _ => return Err(mlua::Error::runtime("draw.image ends with an alpha or a table")),
        }
        Ok(Drawn::Image { file, at, still, radius, border, edge, alpha })
    }
}

/// A setting of something in Customize Playfield.
#[derive(Clone, Debug, PartialEq)]
pub enum PropKind {
    Num { value: f32, min: f32, max: f32, step: f32 },
    On(bool),
    /// "#RRGGBB"
    Color(String),
    Button,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    pub key: String,
    pub title: String,
    pub kind: PropKind,
}

/// Something a plugin lets the player place: its box in 1080p units.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub id: String,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// resizing keeps its shape
    pub keep: bool,
    pub props: Vec<Prop>,
}

impl Prop {
    fn read(t: &Table) -> mlua::Result<Prop> {
        let key: String = t.get("key")?;
        let kind = match t.get::<Value>("value")? {
            Value::Nil => PropKind::Button,
            Value::Boolean(b) => PropKind::On(b),
            Value::String(s) => {
                let s = s.to_string_lossy();
                crate::comp_theme::parse_hex(&s).ok_or_else(|| mlua::Error::runtime(format!("{key}: a text value is a colour, \"#RRGGBB\"")))?;
                PropKind::Color(s.to_uppercase())
            }
            v => {
                let value = Val::of_lua(v).and_then(|v| if let Val::Num(n) = v { Some(n as f32) } else { None });
                let min = t.get::<Option<f32>>("min")?.unwrap_or(0.0);
                PropKind::Num {
                    value: value.ok_or_else(|| mlua::Error::runtime(format!("{key}: a value is a number, a colour or true/false")))?,
                    min,
                    max: t.get::<Option<f32>>("max")?.unwrap_or(100.0).max(min),
                    step: t.get::<Option<f32>>("step")?.filter(|s| *s > 0.0).unwrap_or(1.0),
                }
            }
        };
        Ok(Prop { title: t.get::<Option<String>>("title")?.unwrap_or_else(|| key.clone()), key, kind })
    }
}

impl Element {
    fn read(t: &Table) -> mlua::Result<Element> {
        let id: String = t.get("id")?;
        let props = match t.get::<Option<Table>>("props")? {
            Some(p) => p.sequence_values::<Table>().map(|p| Prop::read(&p?)).collect::<mlua::Result<_>>()?,
            None => Vec::new(),
        };
        Ok(Element {
            name: t.get::<Option<String>>("name")?.unwrap_or_else(|| id.clone()),
            id,
            x: t.get("x")?,
            y: t.get("y")?,
            w: t.get("w")?,
            h: t.get("h")?,
            keep: t.get::<Option<bool>>("keep")?.unwrap_or(false),
            props,
        })
    }
}

fn to_json(v: Value, depth: u32) -> mlua::Result<serde_json::Value> {
    use serde_json::Value as Json;
    if depth > 20 {
        return Err(mlua::Error::runtime("tables too deep to save"));
    }
    Ok(match v {
        Value::Nil => Json::Null,
        Value::Boolean(b) => b.into(),
        Value::Integer(n) => (n as i64).into(),
        Value::Number(n) => n.into(),
        Value::String(s) => s.to_string_lossy().into(),
        Value::Table(t) if t.raw_len() > 0 => Json::Array(t.sequence_values::<Value>().map(|v| to_json(v?, depth + 1)).collect::<mlua::Result<_>>()?),
        Value::Table(t) => Json::Object(t.pairs::<String, Value>().map(|p| p.and_then(|(k, v)| Ok((k, to_json(v, depth + 1)?)))).collect::<mlua::Result<_>>()?),
        v => return Err(mlua::Error::runtime(format!("a {} can't be saved", v.type_name()))),
    })
}

fn of_json(lua: &Lua, v: &serde_json::Value) -> mlua::Result<Value> {
    use serde_json::Value as Json;
    match v {
        Json::Null => Ok(Value::Nil),
        Json::Bool(b) => b.into_lua(lua),
        Json::Number(n) => n.as_f64().into_lua(lua),
        Json::String(s) => s.as_str().into_lua(lua),
        Json::Array(a) => lua.create_sequence_from(a.iter().map(|v| of_json(lua, v)).collect::<mlua::Result<Vec<_>>>()?)?.into_lua(lua),
        Json::Object(o) => {
            let t = lua.create_table()?;
            for (k, v) in o {
                t.set(k.as_str(), of_json(lua, v)?)?;
            }
            t.into_lua(lua)
        }
    }
}

/// What a plugin keeps in its folder: its saved table and files the player
/// added.
struct Files {
    /// None for a plugin that is a single file
    home: Option<PathBuf>,
    /// the dialog is open, or what was picked is being copied
    picking: RefCell<Option<Receiver<Result<Vec<String>, String>>>>,
    /// only a page may open the dialog
    on_page: Cell<bool>,
    /// not written yet, since
    unsaved: RefCell<Option<(String, Instant)>>,
    /// to delete, since
    gone: RefCell<Vec<(PathBuf, Instant)>>,
}

impl Files {
    fn new(home: Option<PathBuf>) -> Files {
        Files { home, picking: RefCell::default(), on_page: Cell::new(false), unsaved: RefCell::default(), gone: RefCell::default() }
    }

    fn home(&self) -> mlua::Result<&Path> {
        self.home.as_deref().ok_or_else(|| mlua::Error::runtime("only a plugin with its own folder (a main.lua) can keep files"))
    }

    fn save_path(&self) -> mlua::Result<PathBuf> {
        Ok(self.home()?.join("data.json"))
    }

    fn write(&self) -> Result<(), String> {
        let Some((text, _)) = self.unsaved.take() else { return Ok(()) };
        let p = self.save_path().map_err(|e| short(&e))?;
        // a crash half way leaves the old one
        let tmp = p.with_extension("tmp");
        std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &p)).map_err(|e| format!("{}: {e}", p.display()))
    }

    fn list(&self, dir: &str) -> mlua::Result<Vec<String>> {
        let at = inside(self.home()?, dir)?;
        let gone = self.gone.borrow();
        let mut v: Vec<String> = std::fs::read_dir(&at)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_file() && !gone.iter().any(|g| g.0 == e.path()))
            .map(|e| format!("{dir}/{}", e.file_name().to_string_lossy()))
            .collect();
        v.sort_by_cached_key(|n| n.to_lowercase());
        Ok(v)
    }

    fn pick(&self, o: &Table) -> mlua::Result<bool> {
        if !self.on_page.get() {
            return Err(mlua::Error::runtime("files.pick only works in the plugin's page"));
        }
        let to: String = o.get::<Option<String>>("to")?.unwrap_or_else(|| "files".into());
        let dir = inside(self.home()?, &to)?;
        if self.picking.borrow().is_some() {
            return Ok(false);
        }
        let types = o.get::<Option<Vec<String>>>("types")?.unwrap_or_default();
        let types: Vec<String> = types.iter().map(|t| t.chars().filter(char::is_ascii_alphanumeric).collect()).collect();
        let ask = crate::files::Ask { title: o.get::<Option<String>>("title")?.unwrap_or_else(|| "Add files".into()), types };
        let owner = crate::files::owner();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let copied = crate::files::ask(owner, &ask).map_err(|e| e.to_string()).and_then(|files| {
                files.iter().map(|f| crate::files::copy_into(f, &dir).map(|n| format!("{to}/{n}")).map_err(|e| format!("{}: {e}", f.display()))).collect()
            });
            let _ = tx.send(copied);
        });
        self.picking.replace(Some(rx));
        Ok(true)
    }

    /// What the dialog brought, once it's closed.
    fn picked(&self) -> Option<Result<Vec<String>, String>> {
        let got = self.picking.borrow().as_ref().map(|rx| rx.try_recv())?;
        let got = match got {
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("the file dialog failed".into()),
            Ok(r) => r,
        };
        self.picking.replace(None);
        Some(got)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        if let Err(e) = self.write() {
            eprintln!("plugin: {e}");
        }
        for (p, _) in self.gone.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// `files` (list, pick, remove, size) and `store` (load, save).
fn file_functions(lua: &Lua, files: &Rc<Files>) -> mlua::Result<()> {
    let t = lua.create_table()?;
    let f = files.clone();
    t.set("list", lua.create_function(move |_, dir: String| f.list(&dir))?)?;
    let f = files.clone();
    t.set("pick", lua.create_function(move |_, o: Table| f.pick(&o))?)?;
    let f = files.clone();
    t.set(
        "remove",
        lua.create_function(move |_, name: String| {
            let p = inside(f.home()?, &name)?;
            // its script and what it saved stay
            if p.parent() == Some(f.home()?) {
                return Err(mlua::Error::runtime("files.remove only deletes files in a folder of the plugin"));
            }
            if p.is_file() {
                f.gone.borrow_mut().push((p, Instant::now()));
            }
            Ok(())
        })?,
    )?;
    let f = files.clone();
    t.set("size", lua.create_function(move |_, name: String| Ok(media::size(&inside(f.home()?, &name)?).ok().unzip()))?)?;
    lua.globals().set("files", t)?;

    let t = lua.create_table()?;
    let f = files.clone();
    t.set(
        "load",
        lua.create_function(move |lua, ()| {
            let text = std::fs::read_to_string(f.save_path()?).ok();
            match text.and_then(|t| serde_json::from_str(&t).ok()) {
                Some(v) => of_json(lua, &v),
                None => Ok(Value::Nil),
            }
        })?,
    )?;
    let f = files.clone();
    t.set(
        "save",
        lua.create_function(move |_, t: Table| {
            f.home()?;
            let text = to_json(Value::Table(t), 0)?.to_string();
            if text.len() > MAX_SAVED {
                return Err(mlua::Error::runtime("too much to save"));
            }
            let since = f.unsaved.borrow().as_ref().map_or_else(Instant::now, |u| u.1);
            f.unsaved.replace(Some((text, since)));
            Ok(())
        })?,
    )?;
    lua.globals().set("store", t)
}

type List = Rc<RefCell<Vec<Drawn>>>;

/// One thing the player can set, from the plugin's `options`.
#[derive(Clone)]
pub struct PlugOption {
    pub key: String,
    pub title: String,
    pub explain: String,
    pub choices: Vec<Val>,
    default: usize,
}

impl PlugOption {
    fn cfg_key(&self, id: &str) -> String {
        format!("Plugin.{id}.{}", self.key)
    }

    pub fn chosen(&self, cfg: &GameConfig, id: &str) -> usize {
        cfg.comp_str(&self.cfg_key(id)).and_then(|v| self.choices.iter().position(|c| c.label() == v)).unwrap_or(self.default)
    }

    pub fn choose(&self, cfg: &mut GameConfig, id: &str, i: usize) {
        cfg.set_comp(&self.cfg_key(id), self.choices[i].label());
    }

    fn read(t: &Table) -> mlua::Result<PlugOption> {
        let key = safe_key(&t.get::<String>("key")?);
        let default = Val::of_lua(t.get("default")?);
        let choices = match t.get::<Option<Table>>("choices")? {
            Some(c) => c.sequence_values::<Value>().filter_map(|v| v.ok().and_then(Val::of_lua)).collect(),
            None => vec![Val::On(true), Val::On(false)],
        };
        if choices.is_empty() {
            return Err(mlua::Error::runtime(format!("option {key} has no choices")));
        }
        let default = default.and_then(|d| choices.iter().position(|c| *c == d)).unwrap_or(0);
        Ok(PlugOption { title: t.get::<Option<String>>("title")?.unwrap_or_else(|| key.clone()), explain: t.get::<Option<String>>("explain")?.unwrap_or_default(), key, choices, default })
    }
}

/// What may stand in a settings.ini key.
fn safe_key(s: &str) -> String {
    s.chars().map(|c| if c.is_alphanumeric() || "-_ ".contains(c) { c } else { '_' }).collect::<String>().trim().to_string()
}

/// `name` inside `dir`, unless it points out of it.
fn inside(dir: &Path, name: &str) -> mlua::Result<PathBuf> {
    let p = Path::new(name);
    if name.is_empty() || !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(mlua::Error::runtime(format!("{name}: only files in the plugin's own folder")));
    }
    Ok(dir.join(p))
}

/// The running part of a plugin.
struct Script {
    lua: Lua,
    steps: sandbox::Steps,
    hooks: [Option<Function>; HOOKS.len()],
    drawn: List,
    files: Rc<Files>,
}

pub struct Plugin {
    pub id: String,
    pub name: String,
    pub explain: String,
    pub options: Vec<PlugOption>,
    /// what its page is called, if it has one
    pub page: Option<String>,
    /// why it doesn't run
    pub error: Option<String>,
    on: bool,
    script: Option<Script>,
}

pub fn on_key(id: &str) -> String {
    format!("Plugin.{id}")
}

pub fn dir(cfg: &GameConfig) -> PathBuf {
    cfg.game_dir.join("plugins")
}

/// The first line of a Lua error, without the stack.
fn short(e: &mlua::Error) -> String {
    e.to_string().lines().next().unwrap_or_default().trim_start_matches("runtime error: ").trim_start_matches("syntax error: ").to_string()
}

impl Plugin {
    fn load(id: String, file: &Path) -> Plugin {
        let mut p = Plugin { name: id.clone(), id, explain: String::new(), options: Vec::new(), page: None, error: None, on: true, script: None };
        match p.start(file) {
            Ok(s) => p.script = Some(s),
            Err(e) => p.error = Some(short(&e)),
        }
        p
    }

    fn start(&mut self, file: &Path) -> mlua::Result<Script> {
        let (lua, steps) = sandbox::new(MAX_STEPS)?;
        let drawn = List::default();
        let home = file.parent().unwrap_or(Path::new("")).to_path_buf();
        lua.globals().set("options", lua.create_table()?)?;
        draw_functions(&lua, &drawn, &home)?;
        let own = file.file_name().is_some_and(|n| n.eq_ignore_ascii_case("main.lua"));
        let files = Rc::new(Files::new(own.then(|| home.clone())));
        file_functions(&lua, &files)?;
        // another Lua file of the plugin, run in place
        lua.globals().set(
            "include",
            lua.create_function(move |lua, name: String| run_file(lua, &inside(&home, &name)?))?,
        )?;
        let Value::Table(t) = run_file(&lua, file)? else {
            return Err(mlua::Error::runtime("the script has to end with `return` and the plugin's table"));
        };
        if let Some(n) = t.get::<Option<String>>("name")? {
            self.name = n;
        }
        let about = [("about", ""), ("version", "version "), ("author", "by ")];
        let about: Vec<String> = about.iter().filter_map(|(k, pre)| t.get::<Option<String>>(*k).ok()?.map(|v| format!("{pre}{v}"))).collect();
        self.explain = about.join(" \u{b7} ");
        if let Some(o) = t.get::<Option<Table>>("options")? {
            self.options = o.sequence_values::<Table>().map(|o| PlugOption::read(&o?)).collect::<mlua::Result<_>>()?;
        }
        let mut hooks = [const { None }; HOOKS.len()];
        for (slot, (_, name)) in hooks.iter_mut().zip(HOOKS) {
            *slot = t.get::<Option<Function>>(name)?;
        }
        if hooks[Hook::Page as usize].is_some() {
            self.page = Some(t.get::<Option<String>>("page_title")?.unwrap_or_else(|| self.name.clone()));
        }
        drawn.borrow_mut().clear();
        Ok(Script { lua, steps, hooks, drawn, files })
    }

    pub fn running(&self) -> bool {
        self.on && self.error.is_none()
    }

    fn hook(&self, h: Hook) -> Option<(&Script, &Function)> {
        let s = self.script.as_ref().filter(|_| self.running())?;
        Some((s, s.hooks[h as usize].as_ref()?))
    }

    /// Put what the player chose into the plugin's `options` table.
    fn set_options(&self, cfg: &GameConfig) -> mlua::Result<()> {
        let Some(s) = &self.script else { return Ok(()) };
        let t = s.lua.create_table()?;
        for o in &self.options {
            t.set(o.key.as_str(), &o.choices[o.chosen(cfg, &self.id)])?;
        }
        s.lua.globals().set("options", t)
    }
}

fn run_file(lua: &Lua, file: &Path) -> mlua::Result<Value> {
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let src = crate::config::read_text(file).map_err(|e| mlua::Error::runtime(format!("{name}: {e}")))?;
    lua.load(src.trim_start_matches('\u{feff}')).set_mode(mlua::ChunkMode::Text).set_name(format!("@{name}")).eval()
}

/// `draw.rect`, `draw.line`, `draw.text` and `draw.image`.
fn draw_functions(lua: &Lua, drawn: &List, home: &Path) -> mlua::Result<()> {
    fn add(list: &List, d: Drawn) -> mlua::Result<()> {
        let mut l = list.borrow_mut();
        if l.len() >= MAX_DRAWN {
            return Err(mlua::Error::runtime("too much to draw in one frame"));
        }
        l.push(d);
        Ok(())
    }
    let draw = lua.create_table()?;
    let l = drawn.clone();
    draw.set(
        "rect",
        lua.create_function(move |_, (x, y, w, h, c, a): (f32, f32, f32, f32, Value, Option<f32>)| {
            add(&l, Drawn::Rect { x, y, w, h, paint: paint(&c)?, alpha: a.unwrap_or(1.0) })
        })?,
    )?;
    let l = drawn.clone();
    draw.set(
        "line",
        lua.create_function(move |_, (x, y, x2, y2, t, c, a): (f32, f32, f32, f32, Option<f32>, Value, Option<f32>)| {
            add(&l, Drawn::Line { x, y, x2, y2, thick: t.unwrap_or(2.0), paint: paint(&c)?, alpha: a.unwrap_or(1.0) })
        })?,
    )?;
    let l = drawn.clone();
    draw.set(
        "text",
        // the rest goes in a table: color, alpha, align, max, bold
        lua.create_function(move |_, (text, x, y, size, o): (String, f32, f32, f32, Option<Table>)| {
            let mut d = (Paint::Fixed(TEXT), 1.0, 0.0, None, false);
            if let Some(o) = o {
                let right = match o.get::<Option<String>>("align")?.as_deref() {
                    None | Some("left") => 0.0,
                    Some("center") => 0.5,
                    Some("right") => 1.0,
                    Some(_) => return Err(mlua::Error::runtime("align is \"left\", \"center\" or \"right\"")),
                };
                d = (paint(&o.get("color")?)?, o.get::<Option<f32>>("alpha")?.unwrap_or(1.0), right, o.get("max")?, o.get::<Option<bool>>("bold")?.unwrap_or(false));
            }
            add(&l, Drawn::Text { text, x, y, size: size.clamp(1.0, 400.0), paint: d.0, alpha: d.1, right: d.2, max: d.3, bold: d.4 })
        })?,
    )?;
    let (l, home) = (drawn.clone(), home.to_path_buf());
    draw.set(
        "image",
        lua.create_function(move |_, (file, x, y, w, h, o): (String, f32, f32, f32, f32, Value)| {
            add(&l, Drawn::image(inside(&home, &file)?, (x, y, w, h), &o)?)
        })?,
    )?;
    lua.globals().set("draw", draw)
}

fn show(d: Drawn, ui: &mut Ui) {
    let color = |ui: &Ui, p: Paint, alpha: f32| {
        let c = match p {
            Paint::Accent => ui.accent,
            Paint::Fixed(c) => c,
        };
        Color { a: alpha.clamp(0.0, 1.0), ..c }
    };
    match d {
        Drawn::Rect { x, y, w, h, paint, alpha } => ui.rect(x, y, w, h, color(ui, paint, alpha)),
        Drawn::Line { x, y, x2, y2, thick, paint, alpha } => draw_line(x * ui.s, y * ui.s, x2 * ui.s, y2 * ui.s, thick * ui.s, color(ui, paint, alpha)),
        Drawn::Text { text, x, y, size, paint, alpha, right, max, bold } => {
            let align = if right == 0.0 { Align::Left } else if right == 1.0 { Align::Right } else { Align::Center };
            ui.text_ex(&text, x, y, size, color(ui, paint, alpha), align, max, bold);
        }
        Drawn::Image { file, at, still, radius, border, edge, alpha } => {
            let edge = color(ui, edge, 1.0);
            let f = Framing { radius, border, color: ui.color(edge), alpha: alpha.clamp(0.0, 1.0) };
            media::draw(ui, &file, at, still, &f);
        }
    }
}

/// Every plugin of the install.
#[derive(Default)]
pub struct Plugins {
    pub list: Vec<Plugin>,
    chart: Option<ChartFacts>,
    /// failures the menus haven't shown yet
    news: Vec<String>,
}

impl Plugins {
    pub fn load(cfg: &GameConfig) -> Plugins {
        let mut p = Plugins { list: Self::read_dir(&dir(cfg)), ..Default::default() };
        p.apply(cfg);
        p.news = p.list.iter().filter(|p| p.on).filter_map(|p| Some(format!("{}: {}", p.name, p.error.as_ref()?))).collect();
        p
    }

    fn read_dir(dir: &Path) -> Vec<Plugin> {
        let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
        let mut files: Vec<(String, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let main = p.join("main.lua");
                let file = if main.is_file() { main } else { p.clone() };
                let lua = file.is_file() && file.extension().is_some_and(|x| x.eq_ignore_ascii_case("lua"));
                lua.then(|| (safe_key(&p.file_stem().unwrap_or_default().to_string_lossy()), file))
            })
            .collect();
        files.sort();
        files.dedup_by(|a, b| a.0 == b.0);
        files.into_iter().map(|(id, f)| Plugin::load(id, &f)).collect()
    }

    /// Follow the settings: which plugins are on, and their options.
    pub fn apply(&mut self, cfg: &GameConfig) {
        for p in &mut self.list {
            p.on = cfg.comp_on(&on_key(&p.id), true);
            if let Err(e) = p.set_options(cfg) {
                p.error = Some(short(&e));
            }
        }
    }

    /// Once per frame: files the player picked or a plugin deletes, and
    /// what plugins saved.
    pub fn tick(&mut self, ui: &mut Ui) {
        for i in 0..self.list.len() {
            let Some(files) = self.list[i].script.as_ref().map(|s| s.files.clone()) else { continue };
            match files.picked() {
                Some(Ok(names)) => {
                    for n in names {
                        self.run::<()>(i, Hook::Picked, n, None);
                    }
                }
                Some(Err(e)) => self.news.push(format!("{}: {e}", self.list[i].name)),
                None => {}
            }
            // a video's decoder may hold on to its file for a moment
            files.gone.borrow_mut().retain(|(p, since)| {
                ui.media.forget(p);
                std::fs::remove_file(p).is_err() && p.exists() && since.elapsed() < Duration::from_secs(5)
            });
            let due = files.unsaved.borrow().as_ref().is_some_and(|u| u.1.elapsed() > SAVE_AFTER);
            if due {
                if let Err(e) = files.write() {
                    self.news.push(format!("{}: {e}", self.list[i].name));
                }
            }
        }
    }

    /// Draw plugin `i`'s page. It may ask for another screen by name.
    pub fn page(&mut self, i: usize, facts: Facts, ui: &mut Ui) -> Option<String> {
        let files = self.list.get(i)?.script.as_ref()?.files.clone();
        files.on_page.set(true);
        let r = self.run::<Option<String>>(i, Hook::Page, &Val::Table(facts), Some(ui));
        files.on_page.set(false);
        r.flatten()
    }

    /// What every plugin lets the player place, with the plugin's index.
    pub fn elements(&mut self, w: f32) -> Vec<(usize, Element)> {
        let facts = Val::Table(vec![("w", w.into()), ("h", 1080.0f32.into())]);
        let mut all = Vec::new();
        for i in 0..self.list.len() {
            let Some(Some(t)) = self.run::<Option<Table>>(i, Hook::Elements, &facts, None) else { continue };
            let read: mlua::Result<Vec<Element>> = t.sequence_values::<Table>().map(|e| Element::read(&e?)).collect();
            match read {
                Ok(v) => all.extend(v.into_iter().map(|e| (i, e))),
                Err(e) => self.fail(i, &e),
            }
        }
        all
    }

    /// Tell plugin `i` what the player changed on its element `id`.
    pub fn edit(&mut self, i: usize, id: &str, changes: Vec<(String, Val)>, w: f32) {
        let Some(s) = self.list[i].script.as_ref() else { return };
        let Ok(t) = s.lua.create_table() else { return };
        for (k, v) in &changes {
            let _ = t.set(k.as_str(), v);
        }
        let facts = Val::Table(vec![("w", w.into()), ("h", 1080.0f32.into())]);
        self.run::<()>(i, Hook::Edit, (id, t, &facts), None);
    }

    /// Switch plugin `i` off and say why.
    fn fail(&mut self, i: usize, e: &mlua::Error) {
        let p = &mut self.list[i];
        let e = short(e);
        eprintln!("plugin {}: {e}", p.id);
        self.news.push(format!("{} stopped: {e}", p.name));
        p.error = Some(e);
    }

    /// Call plugin `i` and draw what it lists. None when it doesn't listen
    /// or fails.
    fn run<R: mlua::FromLuaMulti>(&mut self, i: usize, h: Hook, args: impl mlua::IntoLuaMulti, ui: Option<&mut Ui>) -> Option<R> {
        let (s, f) = self.list[i].hook(h)?;
        s.steps.reset();
        let r = f.call::<R>(args);
        let mut drawn = s.drawn.take();
        if let Some(ui) = ui {
            drawn.drain(..).for_each(|d| show(d, ui));
        }
        drawn.clear();
        s.drawn.replace(drawn);
        r.map_err(|e| self.fail(i, &e)).ok()
    }

    pub fn take_news(&mut self) -> Vec<String> {
        std::mem::take(&mut self.news)
    }

    /// The chart plugins see as `chart` in what they're told.
    pub fn set_chart(&mut self, c: Option<ChartFacts>) {
        self.chart = c;
    }

    /// Does any plugin listen? Saves gathering facts for nobody.
    pub fn wants(&self, h: Hook) -> bool {
        self.list.iter().any(|p| p.hook(h).is_some())
    }

    /// The chart's overall MSD at `rate`, when known.
    pub fn msd(&self, rate: f32) -> Option<f32> {
        let c = self.chart.as_ref().filter(|c| !c.msd.is_empty())?;
        Some(crate::library::msd_at(&c.msd, rate, 0))
    }

    /// The chart's facts, with its MSD at `rate`.
    pub fn chart(&self, rate: f32) -> Facts {
        const SKILLS: [&str; 8] = ["overall", "stream", "jumpstream", "handstream", "stamina", "jackspeed", "chordjack", "technical"];
        let Some(c) = &self.chart else { return Vec::new() };
        let msd: Facts = SKILLS.iter().enumerate().map(|(i, k)| (*k, crate::library::msd_at(&c.msd, rate, i).into())).collect();
        vec![
            ("title", c.title.clone().into()),
            ("artist", c.artist.clone().into()),
            ("pack", c.pack.clone().into()),
            ("difficulty", c.difficulty.clone().into()),
            ("key", c.chartkey.clone().into()),
            ("columns", c.keys.into()),
            ("msd", msd.into()),
        ]
    }

    /// Tell every listening plugin; with `ui` it may draw.
    pub fn call(&mut self, h: Hook, facts: Facts, mut ui: Option<&mut Ui>) {
        let mut facts = facts;
        if let Some(ui) = &ui {
            facts.push(("w", ui.w().into()));
            facts.push(("h", ui.h().into()));
        }
        let facts = Val::Table(facts);
        for i in 0..self.list.len() {
            self.run::<()>(i, h, &facts, ui.as_deref_mut());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(test: &str, files: &[(&str, &str)]) -> Plugin {
        let d = std::env::temp_dir().join(format!("comp-plugin-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (n, t) in files {
            std::fs::write(d.join(n), t).unwrap();
        }
        let p = Plugin::load(test.into(), &d.join("main.lua"));
        std::fs::remove_dir_all(&d).unwrap();
        p
    }

    fn one(p: Plugin) -> Plugins {
        Plugins { list: vec![p], ..Default::default() }
    }

    #[test]
    fn hooks_get_facts_and_draw() {
        let p = plugin(
            "draws",
            &[
                ("main.lua", "local n = include('n.lua')\nreturn { name = 'Draws', play = function(c) draw.rect(c.combo, n, 3, 4, 'accent', 0.5) draw.text(c.chart.title, 1, 2, 20, { align = 'right' }) end }"),
                ("n.lua", "return 7"),
            ],
        );
        assert_eq!((p.name.as_str(), &p.error), ("Draws", &None));
        let (s, f) = p.hook(Hook::Play).unwrap();
        f.call::<()>(&Val::Table(vec![("combo", 5u32.into()), ("chart", vec![("title", "Song".into())].into())])).unwrap();
        let d = s.drawn.take();
        assert_eq!(d[0], Drawn::Rect { x: 5.0, y: 7.0, w: 3.0, h: 4.0, paint: Paint::Accent, alpha: 0.5 });
        assert!(matches!(&d[1], Drawn::Text { text, right, .. } if text == "Song" && *right == 1.0));
        let all = one(p);
        assert!(all.wants(Hook::Play) && !all.wants(Hook::Menu));
    }

    #[test]
    fn a_failing_plugin_is_switched_off() {
        for (test, src) in [("error", "return { judge = function(e) error('no') end }"), ("loop", "return { judge = function() while true do end end }")] {
            let mut all = one(plugin(test, &[("main.lua", src)]));
            all.call(Hook::Judge, Vec::new(), None);
            assert!(all.list[0].error.is_some() && !all.wants(Hook::Judge), "{test}");
            assert_eq!(all.take_news().len(), 1);
        }
    }

    #[test]
    fn bad_plugins_say_why() {
        assert!(plugin("syntax", &[("main.lua", "return {")]).error.is_some());
        assert!(plugin("nothing", &[("main.lua", "local a = 1")]).error.unwrap().contains("return"));
        assert!(plugin("outside", &[("main.lua", "include('../x.lua')")]).error.unwrap().contains("own folder"));
        assert!(plugin("drive", &[("main.lua", "draw.image('C:/x.png', 0, 0, 1, 1)")]).error.unwrap().contains("own folder"));
    }

    #[test]
    fn the_example_runs() {
        let p = plugin("example", &[("main.lua", include_str!("../../docs/plugins/examples/session.lua"))]);
        assert_eq!(p.error, None);
        let mut all = one(p);
        let counts: Facts = vec![("perfect", 3u32.into()), ("miss", 1u32.into())];
        all.call(Hook::Start, Vec::new(), None);
        all.call(Hook::Judge, vec![("offset", 12.0f32.into())], None);
        all.call(Hook::Finish, vec![("kind", "play".into()), ("gave_up", false.into()), ("wife", 93.5f32.into()), ("judgments", counts.into())], None);
        let (s, f) = all.list[0].hook(Hook::Menu).unwrap();
        f.call::<()>(&Val::Table(vec![("screen", "title".into()), ("w", 1920u32.into()), ("h", 1080u32.into())])).unwrap();
        assert!(matches!(&s.drawn.borrow()[0], Drawn::Text { text, .. } if text == "1 plays, 3 notes, best 93.50%"));
        assert_eq!(all.list[0].error, None);
    }

    #[test]
    fn elements_are_placed_and_kept() {
        let d = std::env::temp_dir().join(format!("comp-plugin-elements-{}", std::process::id()));
        std::fs::create_dir_all(d.join("media")).unwrap();
        std::fs::write(d.join("media/b.gif"), "").unwrap();
        std::fs::write(
            d.join("main.lua"),
            "local s = store.load() or { x = 5, files = files.list('media') }
            return {
                page_title = 'Pictures', page = function(c) files.remove(s.files[1]) return 'customize' end,
                elements = function(c) return { { id = 'a', x = s.x, y = 2, w = 3, h = 4, keep = true, props = {
                    { key = 'on', value = true }, { key = 'color', value = '#ff00aa' }, { key = 'border', title = 'Border', value = 2, max = 9 }, { key = 'go' } } } } end,
                edit = function(id, t) s.x = t.x store.save(s) end,
            }",
        )
        .unwrap();
        let mut all = one(Plugin::load("a".into(), &d.join("main.lua")));
        assert_eq!((&all.list[0].error, all.list[0].page.as_deref()), (&None, Some("Pictures")));
        let e = all.elements(1920.0).remove(0).1;
        assert_eq!((e.name.as_str(), e.x, e.keep), ("a", 5.0, true));
        let kinds: Vec<&PropKind> = e.props.iter().map(|p| &p.kind).collect();
        assert_eq!(kinds, [&PropKind::On(true), &PropKind::Color("#FF00AA".into()), &PropKind::Num { value: 2.0, min: 0.0, max: 9.0, step: 1.0 }, &PropKind::Button]);
        all.edit(0, "a", vec![("x".into(), Val::Num(7.5))], 1920.0);
        assert_eq!(all.list[0].error, None);
        // dropping it writes what it saved
        drop(all);
        let mut all = one(Plugin::load("a".into(), &d.join("main.lua")));
        assert_eq!(all.elements(1920.0)[0].1.x, 7.5);
        // a file it removes leaves the list at once, the folder later
        assert_eq!(all.run::<Option<String>>(0, Hook::Page, (), None).flatten().as_deref(), Some("customize"));
        assert!(all.list[0].script.as_ref().unwrap().files.list("media").unwrap().is_empty());
        drop(all);
        assert!(!d.join("media/b.gif").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn files_stay_in_the_plugins_folder() {
        for (test, src) in [("pick", "files.pick({})"), ("remove", "files.remove('main.lua')"), ("up", "files.list('..')")] {
            assert!(plugin(test, &[("main.lua", &format!("{src} return {{}}"))]).error.is_some(), "{test}");
        }
    }

    #[test]
    fn options_have_defaults() {
        let p = plugin("options", &[("main.lua", "return { options = { { key = 'size', choices = { 10, 20, 30 }, default = 20 }, { key = 'on', default = false } } }")]);
        assert_eq!(p.error, None);
        assert_eq!(p.options[0].choices[p.options[0].default], Val::Num(20.0));
        assert_eq!(p.options[1].choices[p.options[1].default], Val::On(false));
    }
}
