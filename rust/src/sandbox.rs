//! The Lua that noteskins and plugins run in: tables, strings and maths, no
//! files, no system, no precompiled chunks, and a limit on how long and how
//! big a script may get.

use mlua::{ChunkMode, HookTriggers, Lua, LuaOptions, StdLib, Value, VmState};
use std::cell::Cell;
use std::rc::Rc;

/// Instructions between two looks at the step count.
const STEP: u32 = 10_000;
const MEMORY: usize = 256 * 1024 * 1024;

/// How many Lua steps a script took; `reset` before a call that gets the
/// whole limit to itself.
#[derive(Clone)]
pub struct Steps(Rc<Cell<u32>>);

impl Steps {
    pub fn reset(&self) {
        self.0.set(0);
    }
}

/// A Lua state whose scripts fail after `limit` steps instead of hanging
/// the game.
pub fn new(limit: u32) -> mlua::Result<(Lua, Steps)> {
    let lua = Lua::new_with(StdLib::TABLE | StdLib::STRING | StdLib::MATH, LuaOptions::default())?;
    let steps = Steps(Rc::new(Cell::new(0)));
    let count = steps.clone();
    lua.set_hook(HookTriggers::new().every_nth_instruction(STEP), move |_, _| {
        let n = count.0.get().saturating_add(STEP);
        count.0.set(n);
        if n > limit {
            return Err(mlua::Error::runtime("script runs too long"));
        }
        Ok(VmState::Continue)
    });
    lua.set_memory_limit(MEMORY)?;
    let g = lua.globals();
    for n in ["dofile", "loadfile", "load"] {
        g.set(n, Value::Nil)?;
    }
    // Lua 5.1's own takes bytecode too, which can break out of the sandbox
    g.set(
        "loadstring",
        lua.create_function(|lua, (src, name): (mlua::String, Option<String>)| {
            let chunk = lua.load(src.as_bytes().to_vec()).set_mode(ChunkMode::Text).set_name(name.unwrap_or_else(|| "=string".into()));
            Ok(match chunk.into_function() {
                Ok(f) => (Some(f), None),
                Err(e) => (None, Some(e.to_string())),
            })
        })?,
    )?;
    Ok((lua, steps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_stay_inside() {
        let (lua, steps) = new(1_000_000).unwrap();
        for gone in ["io", "os", "package", "require", "debug", "dofile", "loadfile", "load"] {
            assert!(lua.globals().get::<Value>(gone).unwrap().is_nil(), "{gone} is reachable");
        }
        assert!(lua.load("while true do end").exec().unwrap_err().to_string().contains("too long"));
        steps.reset();
        assert_eq!(lua.load("return loadstring('return 1 + 1')()").eval::<i32>().unwrap(), 2);
        let refused: bool = lua.load("return loadstring(string.dump(function() end)) == nil").eval().unwrap();
        assert!(refused);
    }
}
