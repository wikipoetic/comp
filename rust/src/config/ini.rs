//! Minimal reader for StepMania/Etterna style .ini files
//! (`[Section]` headers, `key=value` lines, order preserved).

use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Default, Clone)]
pub struct Ini {
    sections: Vec<(String, Vec<(String, String)>)>,
}

impl Ini {
    pub fn parse(text: &str) -> Self {
        let mut ini = Ini::default();
        let mut current: Option<usize> = None;
        for raw in text.lines() {
            let line = raw.trim_start_matches('\u{feff}').trim_end_matches('\r');
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                let name = trimmed[1..trimmed.len() - 1].to_string();
                ini.sections.push((name, Vec::new()));
                current = Some(ini.sections.len() - 1);
                continue;
            }
            // Etterna writes `key=value` with no spaces; keep the value verbatim
            // (keymap values contain spaces such as `Key_KP 2`).
            if let Some(eq) = line.find('=') {
                let key = line[..eq].trim().to_string();
                let value = line[eq + 1..].to_string();
                let idx = match current {
                    Some(i) => i,
                    None => {
                        ini.sections.push((String::new(), Vec::new()));
                        let i = ini.sections.len() - 1;
                        current = Some(i);
                        i
                    }
                };
                ini.sections[idx].1.push((key, value));
            }
        }
        ini
    }

    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let bytes = std::fs::read(path)?;
        Ok(Self::parse(&String::from_utf8_lossy(&bytes)))
    }

    pub fn section(&self, name: &str) -> Option<HashMap<&str, &str>> {
        self.sections
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, kv)| kv.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect())
    }

    /// Set (or add) `key` in `section`; an empty value removes it.
    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let i = match self.sections.iter().position(|(n, _)| n.eq_ignore_ascii_case(section)) {
            Some(i) => i,
            None => {
                self.sections.push((section.to_string(), Vec::new()));
                self.sections.len() - 1
            }
        };
        let kv = &mut self.sections[i].1;
        match kv.iter().position(|(k, _)| k == key) {
            Some(j) if value.is_empty() => {
                kv.remove(j);
            }
            Some(j) => kv[j].1 = value.to_string(),
            None if value.is_empty() => {}
            None => kv.push((key.to_string(), value.to_string())),
        }
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(section))
            .and_then(|(_, kv)| kv.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_sections() {
        let ini = Ini::parse("[Options]\nA=1\nB=x y\n[dance]\n1_Left=Key_z\n2_Down=::Key_KP 2\n");
        assert_eq!(ini.get("Options", "A"), Some("1"));
        assert_eq!(ini.get("Options", "B"), Some("x y"));
        assert_eq!(ini.get("dance", "2_Down"), Some("::Key_KP 2"));
    }
}
