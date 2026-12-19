//! A small read-only reader for Realm database files (core file format 24),
//! enough to read osu!lazer's `client.realm`: table schemas, objects, and
//! int, bool, string, link and link-list columns. It never writes and works
//! on a copy of the bytes, so a running osu!lazer is not disturbed.

use std::collections::HashMap;

pub struct Realm {
    data: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Node {
    data: usize,
    inner: bool,
    has_refs: bool,
    ctx: bool,
    wtype: u8,
    width: usize,
    size: usize,
}

#[derive(Debug, Clone)]
pub enum Value {
    Int(i64),
    Str(Option<String>),
    List(Vec<i64>),
}

pub struct Table {
    cols: HashMap<String, (usize, i64, i64)>, // name -> (leaf index, type, attributes)
    root: usize,
}

type R<T> = Result<T, String>;

impl Realm {
    pub fn open(path: &std::path::Path) -> R<Realm> {
        let data = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        if data.len() < 24 || &data[16..20] != b"T-DB" {
            return Err("not a Realm file".into());
        }
        Ok(Realm { data })
    }

    fn node(&self, r: usize) -> R<Node> {
        let h = self.data.get(r..r + 8).ok_or("ref out of range")?;
        if &h[..4] != b"AAAA" {
            return Err(format!("bad node at {r}"));
        }
        let f = h[4];
        Ok(Node {
            data: r + 8,
            inner: f & 0x80 != 0,
            has_refs: f & 0x40 != 0,
            ctx: f & 0x20 != 0,
            wtype: (f >> 3) & 3,
            width: (1usize << (f & 7)) >> 1,
            size: ((h[5] as usize) << 16) | ((h[6] as usize) << 8) | h[7] as usize,
        })
    }

    fn get(&self, n: &Node, i: usize, unsigned: bool) -> R<i64> {
        if n.wtype == 3 {
            return Err("compressed arrays are not supported".into());
        }
        let w = n.width;
        if w == 0 {
            return Ok(0);
        }
        if w < 8 {
            let byte = *self.data.get(n.data + (i * w) / 8).ok_or("out of range")?;
            let shift = (i * w) % 8;
            return Ok(((byte >> shift) & ((1u16 << w) - 1) as u8) as i64);
        }
        let b = w / 8;
        let s = self.data.get(n.data + i * b..n.data + (i + 1) * b).ok_or("out of range")?;
        let mut v: u64 = 0;
        for (k, byte) in s.iter().enumerate() {
            v |= (*byte as u64) << (8 * k);
        }
        if !unsigned && b < 8 && (v >> (8 * b - 1)) & 1 == 1 {
            v |= !0u64 << (8 * b); // sign-extend
        }
        Ok(v as i64)
    }

    fn ints(&self, r: usize, unsigned: bool) -> R<Vec<i64>> {
        let n = self.node(r)?;
        (0..n.size).map(|i| self.get(&n, i, unsigned)).collect()
    }

    fn blob(&self, n: &Node) -> R<&[u8]> {
        self.data.get(n.data..n.data + n.size).ok_or_else(|| "blob out of range".into())
    }

    fn strings(&self, r: usize) -> R<Vec<Option<String>>> {
        let n = self.node(r)?;
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        if !n.has_refs {
            if n.wtype == 1 {
                // short strings: fixed-width slots, the last byte says how much is padding
                let w = n.width;
                let mut out = Vec::with_capacity(n.size);
                for i in 0..n.size {
                    if w == 0 {
                        out.push(Some(String::new()));
                        continue;
                    }
                    let e = self.data.get(n.data + i * w..n.data + (i + 1) * w).ok_or("out of range")?;
                    let pad = e[w - 1] as usize;
                    out.push(if pad == w { None } else { Some(text(&e[..w - 1 - pad])) });
                }
                return Ok(out);
            }
            if n.size == 0 {
                return Ok(vec![]);
            }
            return Err(format!("unknown string leaf at {r}"));
        }
        if !n.ctx {
            // medium strings: end offsets + one blob
            let offs = self.ints(self.get(&n, 0, false)? as usize, false)?;
            let blob_node = self.node(self.get(&n, 1, false)? as usize)?;
            let blob = self.blob(&blob_node)?;
            let mut out = Vec::with_capacity(offs.len());
            let mut start = 0usize;
            for end in offs {
                let end = end as usize;
                let s = blob.get(start..end.saturating_sub(1)).unwrap_or(&[]);
                out.push(Some(text(s)));
                start = end;
            }
            return Ok(out);
        }
        // big strings: one blob each, 0 = null
        let mut out = Vec::with_capacity(n.size);
        for i in 0..n.size {
            let r = self.get(&n, i, false)?;
            if r == 0 {
                out.push(None);
            } else {
                let b = self.node(r as usize)?;
                let s = self.blob(&b)?;
                out.push(Some(text(&s[..s.len().saturating_sub(1)])));
            }
        }
        Ok(out)
    }

    fn top(&self) -> R<Node> {
        let sel = (self.data[23] & 1) as usize;
        let mut b = [0u8; 8];
        b.copy_from_slice(&self.data[sel * 8..sel * 8 + 8]);
        self.node(u64::from_le_bytes(b) as usize)
    }

    pub fn table(&self, name: &str) -> R<Table> {
        let g = self.top()?;
        let names = self.strings(self.get(&g, 0, false)? as usize)?;
        let idx = names
            .iter()
            .position(|n| n.as_deref() == Some(name))
            .ok_or_else(|| format!("no table {name}"))?;
        let tables = self.node(self.get(&g, 1, false)? as usize)?;
        let t = self.node(self.get(&tables, idx, false)? as usize)?;
        let spec = self.node(self.get(&t, 0, false)? as usize)?;
        let types = self.ints(self.get(&spec, 0, false)? as usize, false)?;
        let col_names = self.strings(self.get(&spec, 1, false)? as usize)?;
        let attrs = self.ints(self.get(&spec, 2, false)? as usize, false)?;
        let keys = self.ints(self.get(&spec, 5, false)? as usize, false)?;
        let mut cols = HashMap::new();
        for (i, name) in col_names.iter().enumerate() {
            if let Some(name) = name {
                cols.insert(name.clone(), ((keys[i] & 0xFFFF) as usize, types[i], attrs[i]));
            }
        }
        Ok(Table { cols, root: self.get(&t, 2, false)? as usize })
    }

    fn leaves(&self, r: usize, offset: i64, out: &mut Vec<(Node, Vec<i64>)>, depth: u32) -> R<()> {
        if depth > 32 {
            return Err("cluster tree too deep".into());
        }
        let n = self.node(r)?;
        let kr = self.get(&n, 0, false)?;
        if n.inner {
            let children: Vec<i64> = (3..n.size).map(|i| self.get(&n, i, false)).collect::<R<_>>()?;
            let offs: Vec<i64> = if kr & 1 == 1 {
                (0..children.len() as i64).map(|i| i * (kr >> 1)).collect()
            } else {
                self.ints(kr as usize, true)?
            };
            for (o, c) in offs.iter().zip(children) {
                self.leaves(c as usize, offset + o, out, depth + 1)?;
            }
        } else {
            let keys = if kr & 1 == 1 {
                (0..(kr >> 1)).map(|i| offset + i).collect()
            } else {
                self.ints(kr as usize, true)?.into_iter().map(|k| offset + k).collect()
            };
            out.push((n, keys));
        }
        Ok(())
    }

    fn bptree_ints(&self, r: usize, out: &mut Vec<i64>, depth: u32) -> R<()> {
        if depth > 32 {
            return Err("list tree too deep".into());
        }
        let n = self.node(r)?;
        if !n.inner {
            for i in 0..n.size {
                out.push(self.get(&n, i, false)?);
            }
            return Ok(());
        }
        for i in 1..n.size.saturating_sub(1) {
            self.bptree_ints(self.get(&n, i, false)? as usize, out, depth + 1)?;
        }
        Ok(())
    }

    /// Every object of a table: (object key, column name -> value).
    /// Links come back as the target's key + 1 (0 = none), lists as keys.
    pub fn rows(&self, t: &Table, wanted: &[&str]) -> R<Vec<(i64, HashMap<String, Value>)>> {
        let mut leaves = Vec::new();
        self.leaves(t.root, 0, &mut leaves, 0)?;
        let mut out = Vec::new();
        for (leaf, keys) in leaves {
            let mut columns: Vec<(String, Vec<Value>)> = Vec::new();
            for &c in wanted {
                let &(idx, typ, attr) = t.cols.get(c).ok_or_else(|| format!("no column {c}"))?;
                let r = self.get(&leaf, idx + 1, false)? as usize;
                let vals: Vec<Value> = if attr & 32 != 0 {
                    let list = self.node(r)?;
                    let mut v = Vec::with_capacity(list.size);
                    for i in 0..list.size {
                        let lr = self.get(&list, i, false)?;
                        let mut items = Vec::new();
                        if lr != 0 {
                            self.bptree_ints(lr as usize, &mut items, 0)?;
                        }
                        v.push(Value::List(items));
                    }
                    v
                } else if typ == 2 {
                    self.strings(r)?.into_iter().map(Value::Str).collect()
                } else {
                    self.ints(r, false)?.into_iter().map(Value::Int).collect()
                };
                columns.push((c.to_string(), vals));
            }
            for (i, k) in keys.iter().enumerate() {
                let mut row = HashMap::new();
                for (name, vals) in &columns {
                    if let Some(v) = vals.get(i) {
                        row.insert(name.clone(), v.clone());
                    }
                }
                out.push((*k, row));
            }
        }
        Ok(out)
    }
}

impl Value {
    pub fn int(&self) -> i64 {
        match self {
            Value::Int(i) => *i,
            _ => 0,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Value::Str(Some(s)) => Some(s),
            _ => None,
        }
    }
    pub fn list(&self) -> &[i64] {
        match self {
            Value::List(l) => l,
            _ => &[],
        }
    }
}
