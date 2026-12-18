//! MsdFile: the `#TAG:param:param;` format .sm and .ssc share.
//! Mirrors MsdFile.cpp: `//` comments are stripped, `\` escapes, and a `#`
//! at the start of a line begins a new tag even if `;` was forgotten.

#[derive(Debug, Clone)]
pub struct MsdValue {
    pub params: Vec<String>,
}

impl MsdValue {
    pub fn name(&self) -> &str {
        &self.params[0]
    }
    pub fn param(&self, i: usize) -> &str {
        self.params.get(i).map(|s| s.as_str()).unwrap_or("")
    }
}

pub fn parse(text: &str) -> Vec<MsdValue> {
    let b: Vec<char> = text.trim_start_matches('\u{feff}').chars().collect();
    let mut out: Vec<MsdValue> = Vec::new();
    let mut in_tag = false;
    let mut cur = String::new();
    let mut params: Vec<String> = Vec::new();
    let mut i = 0;
    let n = b.len();

    let flush = |params: &mut Vec<String>, cur: &mut String, out: &mut Vec<MsdValue>| {
        params.push(std::mem::take(cur));
        out.push(MsdValue { params: std::mem::take(params) });
    };

    while i < n {
        let c = b[i];
        // Comments run to end of line.
        if c == '/' && i + 1 < n && b[i + 1] == '/' {
            while i < n && b[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if in_tag && c == '#' {
            // A '#' at the start of a line begins a new tag.
            let prev = cur.trim_end_matches([' ', '\t', '\r']).chars().last();
            if prev == Some('\n') {
                cur = cur.trim_end().to_string();
                flush(&mut params, &mut cur, &mut out);
                i += 1;
                continue;
            }
        }
        if !in_tag {
            if c == '#' {
                in_tag = true;
                cur.clear();
                params.clear();
            }
            i += 1;
            continue;
        }
        match c {
            ':' => params.push(std::mem::take(&mut cur)),
            ';' => {
                flush(&mut params, &mut cur, &mut out);
                in_tag = false;
            }
            '\\' if i + 1 < n => {
                i += 1;
                cur.push(b[i]);
            }
            _ => cur.push(c),
        }
        i += 1;
    }
    if in_tag {
        flush(&mut params, &mut cur, &mut out);
    }
    for v in &mut out {
        if let Some(first) = v.params.first_mut() {
            *first = first.trim().to_ascii_uppercase();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn tags() {
        let v = super::parse("#TITLE:Foo; // c\n#BPMS:0=120\n,4=240;\n#NOTES:\n dance-single:\n :Hard:10::\n0000\n;");
        assert_eq!(v[0].name(), "TITLE");
        assert_eq!(v[0].param(1), "Foo");
        assert_eq!(v[1].param(1), "0=120\n,4=240");
        assert_eq!(v[2].params.len(), 7);
    }
    #[test]
    fn missing_semicolon() {
        let v = super::parse("#TITLE:Foo\n#ARTIST:Bar;");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].param(1), "Foo");
        assert_eq!(v[1].param(1), "Bar");
    }
}
