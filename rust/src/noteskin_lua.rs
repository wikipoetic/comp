//! Runs a noteskin's NoteSkin.lua the way NoteSkinManager does, to learn
//! which pictures each button's element draws. Skins choose them in Lua
//! (`M.Load`, per-column files, other heads in Reverse, blank parts), which
//! file names alone can't tell. The Lua side is noteskin_prelude.lua.

use mlua::{Function, Lua, Table};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Lua steps a skin may take in all; one stuck in a loop fails instead of
/// hanging the game.
const MAX_STEPS: u32 = 40_000_000;

/// What an element draws: its pictures, bottom first (none: blank).
pub struct Drawn {
    pub pictures: Vec<Picture>,
    pub rotation: f32,
}

pub struct Picture {
    /// The picture, or a model's meshes.
    pub path: PathBuf,
    /// A model's materials.
    pub materials: Option<PathBuf>,
    /// The frames it names and how long each stays (none: all, evenly).
    pub states: Vec<(u32, f32)>,
    /// Pressing the key hides it.
    pub press_hides: bool,
}

/// File lookups the Lua needs, over the skin's folders (skin first).
pub trait Files {
    /// NOTESKIN:GetPath(button, element)
    fn path(&self, button: &str, element: &str) -> Option<PathBuf>;
    /// A file named in a script that sits in `dir`.
    fn near(&self, dir: &str, name: &str) -> Option<PathBuf>;
    fn metric(&self, group: &str, name: &str) -> String;
}

pub struct SkinLua {
    part: Function,
    _lua: Lua,
}

impl SkinLua {
    /// `scripts`: the NoteSkin.lua files, base fallback first.
    pub fn new(files: impl Files + 'static, scripts: &[PathBuf]) -> mlua::Result<Self> {
        let (lua, _) = crate::sandbox::new(MAX_STEPS)?;
        let g = lua.globals();
        let files = Rc::new(files);
        let text = |p: Option<PathBuf>| p.map(|p| p.to_string_lossy().into_owned());
        let f = files.clone();
        g.set("__find", lua.create_function(move |_, (b, e): (String, String)| Ok(text(f.path(&b, &e))))?)?;
        let f = files.clone();
        g.set("__near", lua.create_function(move |_, (d, n): (String, String)| Ok(text(f.near(&d, &n))))?)?;
        g.set("__metric", lua.create_function(move |_, (a, b): (String, String)| Ok(files.metric(&a, &b)))?)?;
        g.set("__kind", lua.create_function(|_, p: String| Ok(kind(Path::new(&p))))?)?;
        g.set(
            "__source",
            lua.create_function(|_, p: String| {
                let t = crate::config::read_text(&p).map_err(mlua::Error::external)?;
                Ok(strip_cmd(t.trim_start_matches('\u{feff}')))
            })?,
        )?;
        lua.load(include_str!("noteskin_prelude.lua")).set_name("noteskin prelude").exec()?;
        let list: Vec<String> = scripts.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        if !g.get::<Function>("__setup")?.call::<bool>(list)? {
            return Err(mlua::Error::runtime("no NoteSkin.lua"));
        }
        Ok(SkinLua { part: g.get("__part")?, _lua: lua })
    }

    pub fn part(&self, button: &str, element: &str, reverse: bool) -> mlua::Result<Drawn> {
        let (list, rotation): (Vec<Table>, f32) = self.part.call((button, element, reverse))?;
        let mut pictures = Vec::new();
        for t in list {
            let (frames, delays): (Vec<u32>, Vec<f32>) = (t.get("frames")?, t.get("delays")?);
            pictures.push(Picture {
                path: PathBuf::from(t.get::<String>("path")?),
                materials: t.get::<Option<String>>("materials")?.map(PathBuf::from),
                states: frames.into_iter().zip(delays).collect(),
                press_hides: t.get("press_hides")?,
            });
        }
        Ok(Drawn { pictures, rotation })
    }
}

fn kind(p: &Path) -> &'static str {
    match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("lua") => "lua",
        Some("png" | "jpg" | "jpeg" | "bmp" | "gif") => "image",
        _ => "other",
    }
}

/// `cmd(zoom,1;sleep,2)` is Etterna's own syntax, not Lua. Commands don't
/// matter here, so it becomes an empty function.
fn strip_cmd(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(p) = rest.find("cmd(") {
        let in_word = rest[..p].chars().next_back().is_some_and(|c| c.is_alphanumeric() || "_.:".contains(c));
        let mut depth = 0;
        let end = rest[p + 3..].char_indices().find_map(|(i, c)| {
            depth += (c == '(') as i32 - (c == ')') as i32;
            (depth == 0).then_some(p + 3 + i + 1)
        });
        match end {
            Some(end) if !in_word => {
                out.push_str(&rest[..p]);
                out.push_str("function() end");
                rest = &rest[end..];
            }
            _ => {
                out.push_str(&rest[..p + 4]);
                rest = &rest[p + 4..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmd_syntax_is_dropped() {
        assert_eq!(strip_cmd("{ A=cmd(zoom,(1);x,2), B=1 }"), "{ A=function() end, B=1 }");
        assert_eq!(strip_cmd("mycmd(1)"), "mycmd(1)");
    }
}
