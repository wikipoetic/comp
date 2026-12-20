//! Player modifier strings like `C750, Overhead, Froglett-yay`, parsed the way
//! PlayerOptions::FromOneModString reads them.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollSpeed {
    /// Constant: notes move as if the song were this BPM.
    C(f32),
    /// Multiplier of the chart's BPM.
    X(f32),
    /// Max-BPM normalised: X = M / displayed max BPM.
    M(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Modifiers {
    pub speed: ScrollSpeed,
    /// 0 = upscroll ("Overhead"), 1 = downscroll ("Reverse").
    pub reverse: f32,
    /// 0..1, `Mini` shrinks the notefield by half at 100%.
    pub mini: f32,
    pub mirror: bool,
    pub noteskin: Option<String>,
    /// Tokens we read but do not act on yet.
    pub unhandled: Vec<String>,
}

impl Default for Modifiers {
    fn default() -> Self {
        Modifiers {
            speed: ScrollSpeed::X(1.0),
            reverse: 0.0,
            mini: 0.0,
            mirror: false,
            noteskin: None,
            unhandled: Vec::new(),
        }
    }
}

impl Modifiers {
    /// `noteskins` is the list of installed noteskin folder names; a token that
    /// matches one (case-insensitively) selects it, as Etterna does.
    pub fn parse(s: &str, noteskins: &[String]) -> Self {
        let mut m = Modifiers::default();
        for tok in s.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            m.apply(tok, noteskins);
        }
        m
    }

    fn apply(&mut self, tok: &str, noteskins: &[String]) {
        let lower = tok.to_ascii_lowercase();
        // Optional leading "NN% " or "*N " amount, as in "50% Mini".
        let (amount, name) = split_amount(&lower);

        if let Some(v) = speed_token(&name) {
            self.speed = v;
            return;
        }
        match name.as_str() {
            // Perspective mod (flat, no tilt): the only one we draw.
            "overhead" => {}
            "reverse" => self.reverse = amount.unwrap_or(1.0),
            "mini" => self.mini = amount.unwrap_or(1.0),
            "mirror" => self.mirror = true,
            "no mirror" => self.mirror = false,
            _ => {
                // comp skins used to be called "comp <name>" (comp's own skin
                // "comp Default"); a profile saved then still names them so
                let old = tok.get(..5).filter(|p| p.eq_ignore_ascii_case("comp ")).map(|_| if tok.eq_ignore_ascii_case("comp default") { "comp" } else { &tok[5..] });
                let find = |t: &str| noteskins.iter().find(|n| n.eq_ignore_ascii_case(t)).cloned();
                if let Some(ns) = find(tok).or_else(|| old.and_then(find)) {
                    self.noteskin = Some(ns);
                } else {
                    self.unhandled.push(tok.to_string());
                }
            }
        }
    }

    /// A mod the port keeps but doesn't act on (`Hidden`, `50% Sudden`,
    /// `NoMines`, ...): its amount (1.0 when given without one).
    pub fn extra(&self, name: &str) -> Option<f32> {
        let want = name.to_ascii_lowercase();
        self.unhandled.iter().rev().find_map(|t| {
            let (amount, n) = split_amount(&t.to_ascii_lowercase());
            (n == want).then(|| amount.unwrap_or(1.0))
        })
    }

    /// Set (Some, 0 removes) or remove such a mod.
    pub fn set_extra(&mut self, name: &str, amount: Option<f32>) {
        let want = name.to_ascii_lowercase();
        self.unhandled.retain(|t| split_amount(&t.to_ascii_lowercase()).1 != want);
        match amount {
            Some(v) if (v - 1.0).abs() < 1e-6 => self.unhandled.push(name.to_string()),
            Some(v) if v != 0.0 => self.unhandled.push(format!("{}% {name}", trim_num(v * 100.0))),
            _ => {}
        }
    }

    pub fn to_mod_string(&self) -> String {
        let mut parts = vec![match self.speed {
            ScrollSpeed::C(v) => format!("C{}", trim_num(v)),
            ScrollSpeed::X(v) => format!("{}x", trim_num(v)),
            ScrollSpeed::M(v) => format!("M{}", trim_num(v)),
        }];
        if self.reverse >= 1.0 {
            parts.push("Reverse".into());
        } else if self.reverse > 0.0 {
            parts.push(format!("{}% Reverse", trim_num(self.reverse * 100.0)));
        }
        parts.push("Overhead".into());
        if self.mini > 0.0 {
            parts.push(format!("{}% Mini", trim_num(self.mini * 100.0)));
        }
        if self.mirror {
            parts.push("Mirror".into());
        }
        if let Some(ns) = &self.noteskin {
            parts.push(ns.clone());
        }
        parts.extend(self.unhandled.iter().cloned());
        parts.join(", ")
    }
}

fn trim_num(v: f32) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn split_amount(tok: &str) -> (Option<f32>, String) {
    if let Some((first, rest)) = tok.split_once(' ') {
        if let Some(pct) = first.strip_suffix('%') {
            if let Ok(v) = pct.parse::<f32>() {
                return (Some(v / 100.0), rest.trim().to_string());
            }
        }
        if let Some(n) = first.strip_prefix('*') {
            if n.parse::<f32>().is_ok() {
                return (None, rest.trim().to_string());
            }
        }
    }
    (None, tok.to_string())
}

fn speed_token(t: &str) -> Option<ScrollSpeed> {
    let num = |s: &str| s.parse::<f32>().ok().filter(|v| *v > 0.0);
    if let Some(r) = t.strip_prefix('c') {
        return num(r).map(ScrollSpeed::C);
    }
    if let Some(r) = t.strip_prefix('m') {
        return num(r).map(ScrollSpeed::M);
    }
    if let Some(r) = t.strip_suffix('x') {
        return num(r).map(ScrollSpeed::X);
    }
    if let Some(r) = t.strip_prefix('x') {
        return num(r).map(ScrollSpeed::X);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn user_mods() {
        let skins = vec!["FROGLETT-YAY".to_string(), "default".to_string()];
        let m = Modifiers::parse("C750, Overhead, Froglett-yay", &skins);
        assert_eq!(m.speed, ScrollSpeed::C(750.0));
        assert_eq!(m.reverse, 0.0);
        assert_eq!(m.noteskin.as_deref(), Some("FROGLETT-YAY"));
        let m = Modifiers::parse("1.5x, Reverse, 50% Mini, Mirror", &skins);
        assert_eq!(m.speed, ScrollSpeed::X(1.5));
        assert_eq!(m.reverse, 1.0);
        assert!((m.mini - 0.5).abs() < 1e-6);
        assert!(m.mirror);
        assert_eq!(Modifiers::parse("m800", &skins).speed, ScrollSpeed::M(800.0));
    }

    #[test]
    fn extra_mods() {
        let mut m = Modifiers::parse("C750, 50% Hidden, NoMines", &[]);
        assert_eq!(m.extra("hidden"), Some(0.5));
        assert_eq!(m.extra("NoMines"), Some(1.0));
        assert_eq!(m.extra("Sudden"), None);
        m.set_extra("Hidden", None);
        m.set_extra("HiddenOffset", Some(-0.25));
        assert_eq!(m.extra("Hidden"), None);
        let s = m.to_mod_string();
        assert!(s.contains("-25% HiddenOffset"), "{s}");
        assert_eq!(Modifiers::parse(&s, &[]).extra("hiddenoffset"), Some(-0.25));
    }
}
