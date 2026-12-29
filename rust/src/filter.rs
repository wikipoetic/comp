//! Which songs the wheel lists: the text search with its fields ("artist=",
//! "title=", ... as 'Til Death has them) and FilterManager's ranges
//! (Song::ChartMatchesFilter).

use crate::library::{ChartMeta, SongEntry};

pub const FIELDS: [&str; 6] = ["Any", "Title", "Subtitle", "Artist", "Author", "Group"];

/// What was typed in each field, in FIELDS' order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Search {
    pub fields: [String; 6],
}

impl Search {
    pub fn is_empty(&self) -> bool {
        self.fields.iter().all(|f| f.trim().is_empty())
    }
    pub fn clear(&mut self) {
        *self = Search::default();
    }

    /// As one line.
    pub fn text(&self) -> String {
        let named = |i: usize| (!self.fields[i].is_empty()).then(|| format!("{}={}", FIELDS[i].to_lowercase(), self.fields[i]));
        let any = Some(self.fields[0].clone()).filter(|s| !s.is_empty());
        any.into_iter().chain((1..6).filter_map(named)).collect::<Vec<_>>().join(";")
    }

    pub fn matches(&self, e: &SongEntry) -> bool {
        // "artist=x;title=y" works in the first field too
        let mut want: Vec<(usize, String)> = Vec::new();
        for (i, f) in self.fields.iter().enumerate() {
            if i > 0 {
                want.push((i, f.trim().to_lowercase()));
                continue;
            }
            for part in f.split(';') {
                let named = part.split_once('=').and_then(|(k, v)| Some((FIELDS.iter().skip(1).position(|n| n.eq_ignore_ascii_case(k.trim()))? + 1, v)));
                let (i, v) = named.unwrap_or((0, part));
                want.push((i, v.trim().to_lowercase()));
            }
        }
        let meta = e.meta.as_ref().and_then(|m| m.as_ref().ok());
        want.iter().filter(|w| !w.1.is_empty()).all(|(i, v)| {
            let has = |s: &str| s.to_lowercase().contains(v.as_str());
            match i {
                0 => v.split_whitespace().all(|t| e.hay.contains(t)),
                1 => has(e.title()),
                2 => meta.is_some_and(|m| has(&m.subtitle)),
                3 => has(e.artist()),
                4 => meta.is_some_and(|m| has(&m.credit)),
                _ => has(&e.pack),
            }
        })
    }
}

/// The filter's rows: the eight skillsets, length and best percent.
pub const ROWS: [&str; 10] = ["Overall", "Stream", "Jumpstream", "Handstream", "Stamina", "JackSpeed", "Chordjack", "Technical", "Length", "Best %"];

#[derive(Debug, Clone, PartialEq)]
pub struct Filters {
    /// lower and upper bound per row; 0 is off
    pub range: [[f32; 2]; 10],
    pub min_rate: f32,
    pub max_rate: f32,
    /// every row has to match (AND), not just one (OR)
    pub all: bool,
    pub highest_skill_only: bool,
    pub highest_difficulty_only: bool,
    /// the skillset (1..8) a chart has to be hardest in; 0: any
    pub top_skill: usize,
    /// a search or filter lists only charts with this many keys; 0: any
    pub keys: usize,
    /// `keys` was picked by hand: it counts without a search too
    pub keys_picked: bool,
    /// the rates are the song's rate, until one is picked here
    pub follow_rate: bool,
}

impl Default for Filters {
    fn default() -> Self {
        // Etterna starts with OR; with two ranges set, a chart outside one of
        // them only looks like a mistake
        Filters { range: [[0.0; 2]; 10], min_rate: 1.0, max_rate: 1.0, all: true, highest_skill_only: false, highest_difficulty_only: false, top_skill: 0, keys: 4, keys_picked: false, follow_rate: true }
    }
}

impl Filters {
    pub fn active(&self) -> bool {
        self.top_skill > 0 || self.ranges()
    }

    fn ranges(&self) -> bool {
        self.range.iter().flatten().any(|&v| v > 0.0)
    }

    /// The top skill wanted, by name.
    pub fn top_skill_name(&self) -> &'static str {
        if self.top_skill == 0 { "Any" } else { ROWS[self.top_skill] }
    }

    /// A chart of the song matches at one of the rates. `best`: the best
    /// percent (0..100) on a chart at a rate.
    pub fn song(&self, charts: &[&ChartMeta], best: impl Fn(&str, f32) -> f32) -> bool {
        charts.iter().any(|c| self.matches(c, charts, &best))
    }

    /// This chart of the song `charts` does.
    pub fn matches(&self, c: &ChartMeta, charts: &[&ChartMeta], best: impl Fn(&str, f32) -> f32) -> bool {
        if !self.active() {
            return true;
        }
        let steps = ((self.max_rate - self.min_rate) / 0.1).round().max(0.0) as i32;
        (0..=steps).any(|k| {
            let rate = self.max_rate - 0.1 * k as f32;
            self.chart(c, charts, rate, &best)
        })
    }

    fn chart(&self, c: &ChartMeta, song: &[&ChartMeta], rate: f32, best: &impl Fn(&str, f32) -> f32) -> bool {
        if self.top_skill > 0 {
            let v = c.msd_at(rate, self.top_skill);
            if v <= 0.0 || (1..8).any(|s| c.msd_at(rate, s) > v + 0.001) {
                return false;
            }
            if !self.ranges() {
                return true;
            }
        }
        let skills = self.range[..8].iter().flatten().any(|&v| v > 0.0);
        let mut found = self.all;
        for (i, &[lo, hi]) in self.range.iter().enumerate() {
            if lo <= 0.0 && hi <= 0.0 {
                continue;
            }
            let skill = i < 8;
            if !self.all && skill {
                let v = c.msd_at(rate, i);
                if self.highest_skill_only && i > 0 && (1..8).any(|s| c.msd_at(rate, s) > v + 0.001) {
                    continue;
                }
                if self.highest_difficulty_only && song.iter().any(|o| o.msd_at(rate, i) > v + 0.1) {
                    continue;
                }
            }
            let v = match i {
                0..=7 => c.msd_at(rate, i),
                8 => c.length / rate.max(0.1),
                _ => best(&c.key, rate),
            };
            let inside = (lo <= 0.0 || v >= lo) && (hi <= 0.0 || v <= hi);
            if self.all {
                if !inside {
                    return false;
                }
            } else if inside {
                // length and percent only decide alone; beside a skill
                // they're a condition on top
                found |= skill || !skills;
            } else if !skill {
                return false;
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(key: &str, stream: f32, stamina: f32, length: f32) -> ChartMeta {
        let mut m = [0.0; 8];
        (m[0], m[1], m[4]) = (stream.max(stamina), stream, stamina);
        ChartMeta { steps_type: "dance-single".into(), difficulty: "Hard".into(), meter: 1, key: key.into(), msd: vec![m; 14], length }
    }

    #[test]
    fn filters_match_like_etterna() {
        let (a, b) = (chart("a", 20.0, 10.0, 60.0), chart("b", 12.0, 25.0, 200.0));
        let song = [&a, &b];
        let best = |_: &str, _: f32| 0.0;
        let with = |f: &dyn Fn(&mut Filters)| {
            let mut x = Filters { all: false, ..Default::default() };
            f(&mut x);
            x.song(&song, best)
        };
        assert!(with(&|_| {}));
        assert!(with(&|f| f.range[1] = [18.0, 0.0]));
        assert!(!with(&|f| f.range[1] = [21.0, 0.0]));
        // either row does, unless all must
        assert!(with(&|f| (f.range[1], f.range[4]) = ([18.0, 0.0], [24.0, 0.0])));
        assert!(!with(&|f| (f.range[1], f.range[4], f.all) = ([18.0, 0.0], [24.0, 0.0], true)));
        // length is a condition on top of a skill
        assert!(!with(&|f| (f.range[1], f.range[8]) = ([18.0, 0.0], [100.0, 0.0])));
        assert!(with(&|f| f.range[8] = [100.0, 0.0]));
        // stream isn't the top skill of b
        assert!(with(&|f| f.range[1] = [11.0, 13.0]));
        assert!(!with(&|f| (f.range[1], f.highest_skill_only) = ([11.0, 13.0], true)));
        assert!(!with(&|f| (f.range[1], f.highest_difficulty_only) = ([11.0, 13.0], true)));
        // hardest in a skill, alone and with a range on top
        assert!(with(&|f| f.top_skill = 4) && !with(&|f| f.top_skill = 5));
        assert!(with(&|f| (f.top_skill, f.range[0], f.all) = (4, [24.0, 26.0], true)));
        assert!(!with(&|f| (f.top_skill, f.range[0], f.all) = (4, [19.0, 21.0], true)));
        let f = Filters { top_skill: 4, ..Default::default() };
        assert!(!f.matches(&a, &song, best) && f.matches(&b, &song, best));
        // every range counts unless OR is picked
        let f = Filters { range: { let mut r = [[0.0; 2]; 10]; (r[0], r[1]) = ([13.0, 19.0], [10.0, 19.0]); r }, ..Default::default() };
        assert!(!f.song(&song, best));
    }

    #[test]
    fn search_reads_named_fields() {
        let e = SongEntry { pack: "Pack One".into(), folder: "f".into(), dir: "x".into(), meta: None, hay: "pack one/f".into() };
        let s = |t: &str| Search { fields: [t.into(), "".into(), "".into(), "".into(), "".into(), "".into()] };
        assert!(s("one pack").matches(&e) && s("group=pack one").matches(&e) && s("").matches(&e));
        assert!(!s("group=two").matches(&e) && !s("pack;artist=x").matches(&e));
        let mut two = s("a");
        two.fields[3] = "b".into();
        assert_eq!(two.text(), "a;artist=b");
    }
}
