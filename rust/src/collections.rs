//! What a player collects in song select: favourites, permamirrored charts,
//! playlists, goals and tags. Etterna keeps these in the profile's
//! Etterna.xml and Save/tags.lua; the port keeps its own file in its data
//! folder and never writes comp's Save. Tags made in comp are taken over the
//! first time.

use crate::config::{overrides, read_text, GameConfig};
use crate::lua::{self, LuaValue};
use crate::scores::{same_rate, ScoreDb};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// A chart at a rate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListEntry {
    pub key: String,
    pub rate: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub name: String,
    pub charts: Vec<ListEntry>,
}

/// ScoreGoal (Profile.h).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub key: String,
    pub rate: f32,
    /// wife percent, 0..100
    pub percent: f32,
    pub priority: u8,
    /// "YYYY-MM-DD"
    pub assigned: String,
    #[serde(default)]
    pub achieved: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    favorites: BTreeSet<String>,
    mirrored: BTreeSet<String>,
    playlists: Vec<Playlist>,
    goals: Vec<Goal>,
    tags: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Debug, Default)]
pub struct Collections {
    data: Data,
    /// None: nothing is written (tests)
    path: Option<PathBuf>,
}

fn toggle(set: &mut BTreeSet<String>, key: &str) -> bool {
    if set.remove(key) {
        return false;
    }
    set.insert(key.to_string())
}

impl Collections {
    pub fn load(cfg: &GameConfig) -> Collections {
        let path = overrides::data_dir().join("collections").join(format!("{}.json", cfg.profile.id));
        let data = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(d) => d,
                Err(e) => {
                    // keep what can't be read rather than write over it
                    eprintln!("{}: {e}", path.display());
                    let _ = std::fs::rename(&path, path.with_extension("broken.json"));
                    Data::default()
                }
            },
            Err(_) => Data { tags: comp_tags(cfg), ..Default::default() },
        };
        Collections { data, path: Some(path) }
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        let write = || -> anyhow::Result<()> {
            if let Some(d) = path.parent() {
                std::fs::create_dir_all(d)?;
            }
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, serde_json::to_vec_pretty(&self.data)?)?;
            std::fs::rename(&tmp, path)?;
            Ok(())
        };
        if let Err(e) = write() {
            eprintln!("{}: {e:#}", path.display());
        }
    }

    pub fn is_favorite(&self, key: &str) -> bool {
        self.data.favorites.contains(key)
    }
    pub fn toggle_favorite(&mut self, key: &str) -> bool {
        let on = toggle(&mut self.data.favorites, key);
        self.save();
        on
    }

    pub fn is_mirrored(&self, key: &str) -> bool {
        self.data.mirrored.contains(key)
    }
    pub fn toggle_mirrored(&mut self, key: &str) -> bool {
        let on = toggle(&mut self.data.mirrored, key);
        self.save();
        on
    }

    pub fn playlists(&self) -> &[Playlist] {
        &self.data.playlists
    }
    pub fn add_playlist(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("A playlist needs a name.".into());
        }
        if self.data.playlists.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
            return Err(format!("There is already a playlist called {name}."));
        }
        self.data.playlists.push(Playlist { name: name.into(), charts: Vec::new() });
        self.save();
        Ok(())
    }
    pub fn remove_playlist(&mut self, i: usize) {
        if i < self.data.playlists.len() {
            self.data.playlists.remove(i);
            self.save();
        }
    }
    pub fn add_to_playlist(&mut self, i: usize, key: &str, rate: f32) {
        if let Some(p) = self.data.playlists.get_mut(i) {
            p.charts.push(ListEntry { key: key.into(), rate });
            self.save();
        }
    }
    pub fn remove_from_playlist(&mut self, i: usize, at: usize) {
        if let Some(p) = self.data.playlists.get_mut(i).filter(|p| at < p.charts.len()) {
            p.charts.remove(at);
            self.save();
        }
    }
    /// Change an entry's rate by `by`.
    pub fn playlist_rate(&mut self, i: usize, at: usize, by: f32) {
        if let Some(e) = self.data.playlists.get_mut(i).and_then(|p| p.charts.get_mut(at)) {
            e.rate = (((e.rate + by) * 100.0).round() / 100.0).clamp(0.7, 3.0);
            self.save();
        }
    }

    pub fn goals(&self) -> &[Goal] {
        &self.data.goals
    }
    /// A new goal on a chart: 93% (an AA) and first priority, like Etterna's.
    pub fn add_goal(&mut self, key: &str, rate: f32) -> Result<(), String> {
        if self.data.goals.iter().any(|g| g.key == key && same_rate(g.rate, rate) && g.achieved.is_none()) {
            return Err("This chart already has a goal at this rate.".into());
        }
        self.data.goals.push(Goal { key: key.into(), rate, percent: 93.0, priority: 1, assigned: today(), achieved: None });
        self.save();
        Ok(())
    }
    pub fn edit_goal(&mut self, i: usize, f: impl FnOnce(&mut Goal)) {
        if let Some(g) = self.data.goals.get_mut(i) {
            f(g);
            g.percent = g.percent.clamp(50.0, 100.0);
            g.priority = g.priority.clamp(1, 9);
            g.rate = ((g.rate * 100.0).round() / 100.0).clamp(0.7, 3.0);
            self.save();
        }
    }
    pub fn remove_goal(&mut self, i: usize) {
        if i < self.data.goals.len() {
            self.data.goals.remove(i);
            self.save();
        }
    }
    /// Mark the goals the scores meet. Returns how many are new.
    pub fn check_goals(&mut self, scores: &ScoreDb) -> usize {
        let mut met = 0;
        for g in self.data.goals.iter_mut().filter(|g| g.achieved.is_none()) {
            let best = scores.for_chart(&g.key).iter().filter(|s| s.valid && s.rate >= g.rate - 0.001 && s.wife_j4 * 100.0 >= g.percent).map(|s| s.datetime.get(..10).unwrap_or_default().to_string()).min();
            if best.is_some() {
                g.achieved = best;
                met += 1;
            }
        }
        if met > 0 {
            self.save();
        }
        met
    }

    pub fn tags(&self) -> &BTreeMap<String, BTreeSet<String>> {
        &self.data.tags
    }
    pub fn add_tag(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("A tag needs a name.".into());
        }
        if self.data.tags.contains_key(name) {
            return Err(format!("There is already a tag called {name}."));
        }
        self.data.tags.insert(name.into(), BTreeSet::new());
        self.save();
        Ok(())
    }
    pub fn remove_tag(&mut self, name: &str) {
        if self.data.tags.remove(name).is_some() {
            self.save();
        }
    }
    pub fn toggle_tag(&mut self, name: &str, key: &str) {
        if let Some(t) = self.data.tags.get_mut(name) {
            toggle(t, key);
            self.save();
        }
    }
    pub fn has_tag(&self, name: &str, key: &str) -> bool {
        self.data.tags.get(name).is_some_and(|t| t.contains(key))
    }
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// Save/tags.lua: playerTags[name][chartkey].
fn comp_tags(cfg: &GameConfig) -> BTreeMap<String, BTreeSet<String>> {
    let mut out = BTreeMap::new();
    let files = [cfg.save_dir.join("tags.lua"), cfg.save_dir.join("comp_settings").join("tags.lua")];
    let Some(LuaValue::Table(root)) = files.iter().find_map(|f| read_text(f).ok()).and_then(|t| lua::parse_return(&t)) else { return out };
    if let Some(LuaValue::Table(tags)) = root.get("playerTags") {
        for (name, charts) in tags {
            if let LuaValue::Table(c) = charts {
                out.insert(name.clone(), c.keys().cloned().collect());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collections_toggle_and_survive_a_file() {
        let mut c = Collections::default();
        assert!(c.toggle_favorite("X1") && c.is_favorite("X1"));
        assert!(!c.toggle_favorite("X1") && !c.is_favorite("X1"));
        c.add_playlist(" mine ").unwrap();
        assert!(c.add_playlist("MINE").is_err() && c.add_playlist(" ").is_err());
        c.add_to_playlist(0, "X2", 1.1);
        c.playlist_rate(0, 0, 0.05);
        c.add_goal("X2", 1.0).unwrap();
        assert!(c.add_goal("X2", 1.0).is_err());
        c.edit_goal(0, |g| g.percent = 200.0);
        c.add_tag("jacks").unwrap();
        c.toggle_tag("jacks", "X2");
        assert!(c.has_tag("jacks", "X2"));
        let back: Data = serde_json::from_str(&serde_json::to_string(&c.data).unwrap()).unwrap();
        assert_eq!(back.playlists, vec![Playlist { name: "mine".into(), charts: vec![ListEntry { key: "X2".into(), rate: 1.15 }] }]);
        assert_eq!((back.goals[0].percent, back.tags["jacks"].len()), (100.0, 1));
        // files from later versions may have more, older ones less
        assert!(serde_json::from_str::<Data>("{}").is_ok());
    }
}
