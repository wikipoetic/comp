//! Plugins: Lua scripts in the install's `plugins` folder that watch the
//! menus, a play and its results, and draw on top of them. Each one runs in
//! its own sandbox (sandbox.rs) and can read but never change a play; one
//! that fails is switched off and says why in the settings. What a plugin
//! can use is written up in docs/plugins/README.md.
//!
//! A plugin is `plugins/<id>.lua` or `plugins/<id>/main.lua`.

use crate::config::GameConfig;
use crate::discord::ChartFacts;
use crate::sandbox;
use crate::ui::{Align, Ui, BAD, DIM, GOOD, TEXT};
use macroquad::prelude::{draw_line, Color, WHITE};
use mlua::{Function, IntoLua, Lua, Table, Value};
use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

/// Lua steps for loading a plugin, and for each call into it.
const MAX_STEPS: u32 = 5_000_000;
/// Things one plugin may draw in a frame.
const MAX_DRAWN: usize = 10_000;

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
}

const HOOKS: [(Hook, &str); 6] =
    [(Hook::Menu, "menu"), (Hook::Start, "start"), (Hook::Play, "play"), (Hook::Judge, "judge"), (Hook::Finish, "finish"), (Hook::Results, "results")];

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
    let bad = || mlua::Error::runtime("a colour is 0xRRGGBB, \"#RRGGBB\", \"accent\", \"text\", \"dim\", \"good\" or \"bad\"");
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
    Image { file: PathBuf, x: f32, y: f32, w: f32, h: f32, alpha: f32 },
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
}

pub struct Plugin {
    pub id: String,
    pub name: String,
    pub explain: String,
    pub options: Vec<PlugOption>,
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
        let mut p = Plugin { name: id.clone(), id, explain: String::new(), options: Vec::new(), error: None, on: true, script: None };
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
        drawn.borrow_mut().clear();
        Ok(Script { lua, steps, hooks, drawn })
    }

    fn hook(&self, h: Hook) -> Option<(&Script, &Function)> {
        let s = self.script.as_ref().filter(|_| self.on && self.error.is_none())?;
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
        lua.create_function(move |_, (file, x, y, w, h, a): (String, f32, f32, f32, f32, Option<f32>)| {
            add(&l, Drawn::Image { file: inside(&home, &file)?, x, y, w, h, alpha: a.unwrap_or(1.0) })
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
        Drawn::Image { file, x, y, w, h, alpha } => {
            if let Some(t) = ui.images.get(&file) {
                ui.image(&t, x, y, w, h, Color { a: alpha.clamp(0.0, 1.0), ..WHITE });
            }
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
        for p in &mut self.list {
            let Some((s, f)) = p.hook(h) else { continue };
            s.steps.reset();
            let r = f.call::<()>(&facts);
            let mut drawn = s.drawn.take();
            if let Some(ui) = &mut ui {
                drawn.drain(..).for_each(|d| show(d, ui));
            }
            drawn.clear();
            s.drawn.replace(drawn);
            if let Err(e) = r {
                let e = short(&e);
                eprintln!("plugin {}: {e}", p.id);
                self.news.push(format!("{} stopped: {e}", p.name));
                p.error = Some(e);
            }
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
    fn options_have_defaults() {
        let p = plugin("options", &[("main.lua", "return { options = { { key = 'size', choices = { 10, 20, 30 }, default = 20 }, { key = 'on', default = false } } }")]);
        assert_eq!(p.error, None);
        assert_eq!(p.options[0].choices[p.options[0].default], Val::Num(20.0));
        assert_eq!(p.options[1].choices[p.options[1].default], Val::On(false));
    }
}
