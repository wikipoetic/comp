//! Just enough Lua to read the data tables Etterna themes and noteskins
//! write: `return { ... }` files and `X.Name = { ... }` table literals.

use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub enum LuaValue {
    Num(f64),
    Str(String),
    Bool(bool),
    Nil,
    Table(BTreeMap<String, LuaValue>),
}

impl LuaValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            LuaValue::Num(v) => Some(*v),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            LuaValue::Bool(v) => Some(*v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            LuaValue::Str(v) => Some(v),
            _ => None,
        }
    }
}

/// Parse the table literal assigned to `name` (as in `ret.Rotate = {`).
pub fn parse_assigned_table(src: &str, name: &str) -> Option<BTreeMap<String, LuaValue>> {
    let mut from = 0;
    while let Some(pos) = src[from..].find(name) {
        let at = from + pos + name.len();
        let rest = src[at..].trim_start();
        if let Some(r) = rest.strip_prefix('=') {
            let r = r.trim_start();
            if r.starts_with('{') {
                let start = src.len() - r.len();
                let mut p = Parser { s: src.as_bytes(), i: start };
                if let Some(LuaValue::Table(t)) = p.value() {
                    return Some(t);
                }
            }
        }
        from = at;
    }
    None
}

/// `name = { Key = "Value", Other = expr and "A" or "B" }` read loosely,
/// line by line, when the table holds code `parse_assigned_table` can't
/// read: each key takes the last string on its line (the `or` branch).
pub fn scan_string_table(src: &str, name: &str) -> Option<BTreeMap<String, LuaValue>> {
    let at = src.find(name)? + name.len();
    let rest = src[at..].trim_start().strip_prefix('=')?.trim_start().strip_prefix('{')?;
    let body = &rest[..rest.find('}')?];
    let mut out = BTreeMap::new();
    for line in body.lines() {
        let line = line.split("--").next().unwrap_or("");
        let Some((k, v)) = line.split_once('=') else { continue };
        let k = k.trim().trim_matches(|c| c == '[' || c == ']' || c == '"');
        let quoted = v.split('"').skip(1).step_by(2);
        if let (false, Some(last)) = (k.is_empty(), quoted.last()) {
            out.insert(k.to_string(), LuaValue::Str(last.to_string()));
        }
    }
    (!out.is_empty()).then_some(out)
}

pub fn parse_return(src: &str) -> Option<LuaValue> {
    let start = src.find("return")? + "return".len();
    let mut p = Parser { s: src.as_bytes(), i: start };
    p.value()
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        loop {
            while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            if self.s[self.i..].starts_with(b"--") {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
            } else {
                break;
            }
        }
    }
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn value(&mut self) -> Option<LuaValue> {
        self.ws();
        match self.peek()? {
            b'{' => self.table(),
            b'"' | b'\'' => self.string().map(LuaValue::Str),
            b't' if self.s[self.i..].starts_with(b"true") => {
                self.i += 4;
                Some(LuaValue::Bool(true))
            }
            b'f' if self.s[self.i..].starts_with(b"false") => {
                self.i += 5;
                Some(LuaValue::Bool(false))
            }
            b'n' if self.s[self.i..].starts_with(b"nil") => {
                self.i += 3;
                Some(LuaValue::Nil)
            }
            _ => self.number().map(LuaValue::Num),
        }
    }
    fn string(&mut self) -> Option<String> {
        let q = self.peek()?;
        self.i += 1;
        let mut out = Vec::new();
        while let Some(c) = self.peek() {
            self.i += 1;
            if c == q {
                return Some(String::from_utf8_lossy(&out).into_owned());
            }
            if c == b'\\' {
                if let Some(n) = self.peek() {
                    self.i += 1;
                    out.push(match n {
                        b'n' => b'\n',
                        b't' => b'\t',
                        o => o,
                    });
                }
            } else {
                out.push(c);
            }
        }
        None
    }
    fn number(&mut self) -> Option<f64> {
        let st = self.i;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E') {
                self.i += 1;
            } else {
                break;
            }
        }
        std::str::from_utf8(&self.s[st..self.i]).ok()?.parse().ok()
    }
    fn ident(&mut self) -> Option<String> {
        let st = self.i;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == b'_' {
                self.i += 1;
            } else {
                break;
            }
        }
        (self.i > st).then(|| String::from_utf8_lossy(&self.s[st..self.i]).into_owned())
    }
    fn table(&mut self) -> Option<LuaValue> {
        self.i += 1; // {
        let mut t = BTreeMap::new();
        let mut auto = 1;
        loop {
            self.ws();
            match self.peek()? {
                b'}' => {
                    self.i += 1;
                    return Some(LuaValue::Table(t));
                }
                b',' | b';' => {
                    self.i += 1;
                    continue;
                }
                b'[' => {
                    self.i += 1;
                    self.ws();
                    let key = match self.value()? {
                        LuaValue::Str(s) => s,
                        LuaValue::Num(n) => format!("{n}"),
                        _ => return None,
                    };
                    self.ws();
                    if self.peek()? != b']' {
                        return None;
                    }
                    self.i += 1;
                    self.ws();
                    if self.peek()? != b'=' {
                        return None;
                    }
                    self.i += 1;
                    let v = self.value()?;
                    t.insert(key, v);
                }
                c if c.is_ascii_alphabetic() || c == b'_' => {
                    let save = self.i;
                    let name = self.ident()?;
                    self.ws();
                    if self.peek() == Some(b'=') {
                        self.i += 1;
                        let v = self.value()?;
                        t.insert(name, v);
                    } else {
                        self.i = save;
                        let v = self.value()?;
                        t.insert(auto.to_string(), v);
                        auto += 1;
                    }
                }
                _ => {
                    let v = self.value()?;
                    t.insert(auto.to_string(), v);
                    auto += 1;
                }
            }
        }
    }
}
