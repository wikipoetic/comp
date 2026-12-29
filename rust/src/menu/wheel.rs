//! The music wheel: which songs it lists and in what order, its input, the
//! song under the cursor with its preview, starting a play, and drawing it.
//! Every screen that shows the wheel beside something else uses the same
//! `wheel_frame`, so packs and songs can be picked on all of them.

use super::select::Radar;
use super::*;

/// A folder of the wheel: a pack, or a group of the chosen sort.
#[derive(Default)]
pub(super) struct Section {
    pub name: String,
    pub songs: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Sort {
    Group,
    Title,
    Artist,
    Bpm,
    Length,
    Grade,
    /// MSD of skillset (0: overall)
    Skill(usize),
    Favorites,
    Author,
}

/// The sort menu, in order.
pub(super) const SORTS: [(&str, Sort); 16] = [
    ("Group", Sort::Group),
    ("Title", Sort::Title),
    ("Artist", Sort::Artist),
    ("Author", Sort::Author),
    ("BPM", Sort::Bpm),
    ("Length", Sort::Length),
    ("Grade", Sort::Grade),
    ("Favorites", Sort::Favorites),
    ("Overall", Sort::Skill(0)),
    ("Stream", Sort::Skill(1)),
    ("Jumpstream", Sort::Skill(2)),
    ("Handstream", Sort::Skill(3)),
    ("Stamina", Sort::Skill(4)),
    ("JackSpeed", Sort::Skill(5)),
    ("Chordjack", Sort::Skill(6)),
    ("Technical", Sort::Skill(7)),
];

/// What a frame of the wheel led to.
pub(super) enum Wheel {
    Stay,
    /// a song was played (or a replay watched): the frame is over
    Played,
    /// Back with nothing left to close
    Leave,
}

/// Where the wheel is and how its rows lie.
#[derive(Clone, Copy)]
pub struct WheelBox {
    pub x: f32,
    pub w: f32,
    pub top: f32,
    pub bottom: f32,
    /// a row's height, and the middle of the current one
    pub row: f32,
    pub cy: f32,
    /// the list starts over at its end
    pub wraps: bool,
}

/// The group a sorted song goes under.
fn initial(s: &str) -> String {
    match s.trim().chars().next() {
        Some(c) if c.is_alphabetic() => c.to_uppercase().collect(),
        Some(c) if c.is_numeric() => "0-9".into(),
        _ => "Other".into(),
    }
}

impl App {
    pub(super) fn wheel_box(&self) -> WheelBox {
        let w = self.ui.w();
        match self.ui.look.kind {
            Kind::Comp => WheelBox { x: PAD, w: 0.43 * w, top: TOP, bottom: 1080.0, row: ITEM_H, cy: TOP + (1080.0 - TOP) / 2.0 - ITEM_H, wraps: false },
            // a plugin's page draws on the right
            Kind::TilDeath => WheelBox { x: if self.screen == Screen::Plugin { 0.0 } else { w - 777.0 }, w: 777.0, top: 78.0, bottom: 960.0, row: 85.5, cy: 535.0, wraps: true },
            Kind::Rebirth => WheelBox { x: 0.0, w: 883.0 * w / 1920.0, top: 220.0, bottom: 1080.0, row: 86.4, cy: 609.0, wraps: true },
        }
    }

    // ------------------------------------------------------------ rows

    /// The charts of a song the wheel may show.
    fn shown_charts<'a>(m: &'a crate::library::SongMeta, shown: &[&str]) -> Vec<&'a crate::library::ChartMeta> {
        m.charts.iter().filter(|c| is_shown(shown, &c.steps_type)).collect()
    }

    /// The song passes the search, the filters and the tags.
    fn listed(&self, si: usize, shown: &[&str]) -> bool {
        if !self.lib.visible(si, shown) {
            return false;
        }
        let e = &self.lib.songs[si];
        if !self.search.matches(e) {
            return false;
        }
        if !self.filters.active() && self.tag_need.is_empty() && self.tag_hide.is_empty() && self.only_charts.is_none() {
            return true;
        }
        let Some(Ok(m)) = &e.meta else { return false };
        let charts = Self::shown_charts(m, shown);
        let any = |f: &dyn Fn(&str) -> bool| charts.iter().any(|c| f(&c.key));
        self.only_charts.as_ref().is_none_or(|(_, keys)| any(&|k| keys.contains(k)))
            && self.tag_need.iter().all(|t| any(&|k| self.col.has_tag(t, k)))
            && !self.tag_hide.iter().any(|t| any(&|k| self.col.has_tag(t, k)))
            && self.filters.song(&charts, |key, rate| self.best_percent(key, rate))
    }

    fn best_percent(&self, key: &str, rate: f32) -> f32 {
        self.scores.pb_at(key, rate).map_or(0.0, |s| s.wife_j4 * 100.0)
    }

    /// The song's charts the filters let through; None: they don't choose
    /// (off, none does, or the player picked a difficulty of it).
    fn filtered<'a>(&self, e: &'a crate::library::SongEntry) -> Option<Vec<&'a str>> {
        let shown = self.listed_types();
        let all = !self.filters.active() && shown.len() == self.cfg.shown_steps_types().len();
        if all || self.picked_for.as_ref() == Some(&e.dir) {
            return None;
        }
        let Some(Ok(m)) = &e.meta else { return None };
        let charts = Self::shown_charts(m, &shown);
        let keys: Vec<&str> = charts.iter().filter(|c| self.filters.matches(c, &charts, |k, r| self.best_percent(k, r))).map(|c| c.key.as_str()).collect();
        (!keys.is_empty()).then_some(keys)
    }

    /// Songs into the sort's groups, groups and songs in order.
    fn sorted(&self, songs: Vec<usize>, shown: &[&str]) -> Vec<Section> {
        // (group order, group name, song order, song name)
        type Key = (i64, String, i64, String);
        let key = |si: usize| -> Option<Key> {
            let e = &self.lib.songs[si];
            let meta = e.meta.as_ref().and_then(|m| m.as_ref().ok());
            let name = e.title().to_lowercase();
            let by_text = |t: &str| {
                let g = initial(t);
                // letters, then digits, then the rest
                let rank = if g == "0-9" { 1 } else if g == "Other" { 2 } else { 0 };
                (rank, g, 0, format!("{}\u{0}{name}", t.to_lowercase()))
            };
            let by_step = |v: f32, step: f32, label: &dyn Fn(i64) -> String| {
                let g = (v / step).floor() as i64;
                (g, label(g), (v * 1000.0) as i64, name.clone())
            };
            let charts = meta.map(|m| Self::shown_charts(m, shown)).unwrap_or_default();
            Some(match self.sort {
                Sort::Group => return None,
                Sort::Title => by_text(e.title()),
                Sort::Artist => by_text(e.artist()),
                Sort::Author => by_text(meta.map_or("", |m| &m.credit)),
                Sort::Bpm => by_step(meta.map_or(0.0, |m| m.bpm.1), 20.0, &|g| format!("{}-{}", g * 20, g * 20 + 19)),
                Sort::Length => by_step(charts.iter().map(|c| c.length).fold(0.0, f32::max), 60.0, &|g| format!("{g}:00-{g}:59")),
                Sort::Skill(ss) => by_step(charts.iter().map(|c| c.msd_at(1.0, ss)).fold(0.0, f32::max), 1.0, &|g| format!("{g}")),
                Sort::Grade => {
                    let best = charts.iter().filter_map(|c| self.scores.best(&c.key)).map(|s| s.wife_j4).fold(None, |a: Option<f32>, w| Some(a.map_or(w, |a| a.max(w))));
                    match best {
                        Some(b) => {
                            let g = crate::judge::grade(b, false).1;
                            let at = ["AAAAA", "AAAA", "AAA", "AA", "A", "B", "C", "D"].iter().position(|x| *x == g).unwrap_or(8) as i64;
                            (at, g.to_string(), (-b * 1e6) as i64, name)
                        }
                        None => (9, "No Play".into(), 0, name),
                    }
                }
                Sort::Favorites => charts.iter().any(|c| self.col.is_favorite(&c.key)).then(|| (0, "Favorites".into(), 0, name))?,
            })
        };
        let mut keyed: Vec<(Key, usize)> = songs.into_iter().filter_map(|si| Some((key(si)?, si))).collect();
        keyed.sort();
        let mut out: Vec<Section> = Vec::new();
        for ((_, group, _, _), si) in keyed {
            match out.last_mut().filter(|s| s.name == group) {
                Some(s) => s.songs.push(si),
                None => out.push(Section { name: group, songs: vec![si] }),
            }
        }
        out
    }

    pub(super) fn build_rows(&mut self) {
        let shown = self.listed_types();
        // rows are found again by song or folder name: indices move when
        // songs come in
        enum Keep {
            Song(usize),
            Folder(String),
        }
        let keep = self.rows.get(self.cursor).map(|r| match r {
            Row::Song(si) => Keep::Song(*si),
            Row::Pack(pi) => Keep::Folder(self.sections[*pi].name.clone()),
        });
        self.sections = if self.sort == Sort::Group {
            let packs = self.lib.packs.iter().zip(&self.lib.by_pack);
            packs.map(|(name, songs)| Section { name: name.clone(), songs: songs.iter().copied().filter(|&si| self.listed(si, &shown)).collect() }).filter(|s| !s.songs.is_empty()).collect()
        } else {
            self.sorted((0..self.lib.songs.len()).filter(|&si| self.listed(si, &shown)).collect(), &shown)
        };
        let mut rows = Vec::new();
        for (i, s) in self.sections.iter().enumerate() {
            // a text search lists its songs straight away
            let searching = !self.search.is_empty();
            if !searching {
                rows.push(Row::Pack(i));
            }
            if searching || self.open_pack.as_deref() == Some(&s.name) {
                rows.extend(s.songs.iter().copied().map(Row::Song));
            }
        }
        self.rows = rows;
        let before = self.cursor;
        let found = keep.and_then(|k| {
            self.rows.iter().position(|r| match (&k, r) {
                (Keep::Song(a), Row::Song(b)) => a == b,
                (Keep::Folder(n), Row::Pack(p)) => self.sections[*p].name == *n,
                _ => false,
            })
        });
        self.cursor = found.unwrap_or(self.cursor.min(self.rows.len().saturating_sub(1)));
        if self.cursor != before {
            self.wheel_pos = self.cursor as f32;
        }
        self.rows_built_at = get_time();
    }

    /// The search, the filters or the sort changed: list from the top.
    pub(super) fn relist(&mut self) {
        self.picked_for = None;
        self.build_rows();
        self.moved_at = get_time();
    }

    pub(super) fn set_sort(&mut self, s: Sort) {
        let song = self.current_song_index();
        self.sort = s;
        self.open_pack = None;
        self.build_rows();
        if let Some(si) = song {
            self.show_song(si);
        }
        self.moved_at = get_time();
    }

    pub(super) fn current_song_index(&self) -> Option<usize> {
        match self.rows.get(self.cursor) {
            Some(Row::Song(si)) => Some(*si),
            _ => None,
        }
    }

    /// The folder the cursor is on or in.
    pub(super) fn current_section(&self) -> Option<&Section> {
        match self.rows.get(self.cursor)? {
            Row::Pack(i) => self.sections.get(*i),
            Row::Song(si) => self.sections.iter().find(|s| s.songs.contains(si)),
        }
    }

    /// Put the cursor on a song, opening its folder.
    pub(super) fn show_song(&mut self, si: usize) -> bool {
        let Some(s) = self.sections.iter().find(|s| s.songs.contains(&si)) else { return false };
        self.open_pack = Some(s.name.clone());
        self.build_rows();
        let Some(i) = self.rows.iter().position(|r| *r == Row::Song(si)) else { return false };
        self.cursor = i;
        self.wheel_pos = i as f32;
        self.moved_at = get_time();
        true
    }

    /// Rebirth's shuffle button and 'Til Death's title: any listed song.
    pub(super) fn random_song(&mut self) {
        let all: Vec<usize> = self.sections.iter().flat_map(|s| s.songs.iter().copied()).collect();
        if !all.is_empty() {
            self.show_song(all[macroquad::rand::gen_range(0, all.len())]);
        }
    }

    /// The song and chart a key belongs to.
    pub(super) fn find_chart(&self, key: &str) -> Option<(usize, &crate::library::ChartMeta)> {
        self.lib.songs.iter().enumerate().find_map(|(i, e)| match &e.meta {
            Some(Ok(m)) => m.charts.iter().find(|c| c.key == key).map(|c| (i, c)),
            _ => None,
        })
    }

    /// Song select on a chart, from a list that only has its key.
    pub(super) fn go_to_chart(&mut self, key: &str, rate: f32) {
        let found = self.find_chart(key).map(|(i, c)| (i, c.difficulty.clone()));
        match found {
            Some((si, diff)) => self.jump_to(si, &diff, Some(rate)),
            None => self.toast("That chart isn't installed", true),
        }
    }

    // ------------------------------------------------------------ the song under the cursor

    /// Parse the song under the cursor once the wheel has settled.
    fn load_current(&mut self) {
        let shown = self.cfg.shown_steps_types();
        let Some(si) = self.current_song_index() else {
            self.current = None;
            return;
        };
        let dir = self.lib.songs[si].dir.clone();
        if self.current.as_ref().map(|c| c.dir == dir).unwrap_or(false) || self.load_failed.as_ref().map(|f| f.0 == dir).unwrap_or(false) {
            return;
        }
        if get_time() - self.moved_at < 0.12 {
            return;
        }
        match Song::load(&dir) {
            Ok(song) => {
                let known: Vec<(String, Vec<[f32; 8]>)> = match &self.lib.songs[si].meta {
                    Some(Ok(m)) => m.charts.iter().filter(|c| !c.msd.is_empty()).map(|c| (c.key.clone(), c.msd.clone())).collect(),
                    _ => Vec::new(),
                };
                let mut charts: Vec<ChartInfo> = Vec::new();
                for i in (0..song.charts.len()).filter(|&i| is_shown(&shown, &song.charts[i].steps_type)) {
                    let c = &song.charts[i];
                    let notes = c.notes();
                    let td = c.timing(&song);
                    let times: Vec<f32> = notes.iter().filter(|n| n.kind.is_scored_tap()).map(|n| td.time_at_row(n.row)).collect();
                    let first = times.first().copied().unwrap_or(0.0);
                    let last = times.last().copied().unwrap_or(0.0);
                    let density = crate::nps::NoteRows::new(&notes, td);
                    let key = c.chart_key(&song);
                    let msd = match known.iter().find(|k| k.0 == key) {
                        Some(k) => k.1.clone(),
                        None => self.msd_src.table(&song, c, &key),
                    };
                    charts.push(ChartInfo { index: i, key, length: last - first, notes: times.len(), density, msd, radar: Radar::of(&notes) });
                }
                charts.sort_by_key(|c| (shown.iter().position(|st| song.charts[c.index].steps_type.eq_ignore_ascii_case(st)).unwrap_or(9), DIFFICULTY_ORDER.iter().position(|d| *d == song.charts[c.index].difficulty).unwrap_or(9), song.charts[c.index].meter));
                self.current = Some(Current { cdtitle: cdtitle(&song), dir, song, charts });
                self.load_failed = None;
            }
            Err(e) => {
                self.current = None;
                self.load_failed = Some((dir, format!("{e:#}")));
            }
        }
    }

    /// Index into `current.charts` matching the preferred difficulty.
    pub(super) fn chart_slot(&self) -> Option<usize> {
        let c = self.current.as_ref()?;
        if c.charts.is_empty() {
            return None;
        }
        let want = self.diff_pref.as_deref().map(crate::chart::normalize_difficulty);
        let rank = |d: &str| DIFFICULTY_ORDER.iter().position(|x| *x == d).unwrap_or(9) as i32;
        // only charts the filters list, as the wheel's row shows
        let entry = self.current_song_index().map(|i| &self.lib.songs[i]).filter(|e| e.dir == c.dir);
        let fits = entry.and_then(|e| self.filtered(e));
        let slots: Vec<usize> = (0..c.charts.len()).filter(|&i| fits.as_ref().is_none_or(|k| k.contains(&c.charts[i].key.as_str()))).collect();
        let slots = if slots.is_empty() { (0..c.charts.len()).collect() } else { slots };
        Some(match want {
            Some(w) => slots.iter().copied().min_by_key(|&i| (rank(&c.song.charts[c.charts[i].index].difficulty) - rank(&w)).abs()).unwrap_or(c.charts.len() - 1),
            None => slots[slots.len() - 1],
        })
    }

    /// The selected chart.
    pub(super) fn chart(&self) -> Option<(&Current, &ChartInfo)> {
        let c = self.current.as_ref()?;
        Some((c, &c.charts[self.chart_slot()?]))
    }

    pub(super) fn chart_key(&self) -> Option<String> {
        self.chart().map(|c| c.1.key.clone())
    }

    pub(super) fn stop_preview(&mut self) {
        if let Some(a) = self.audio.as_mut() {
            a.stop();
        }
        self.preview_for = None;
    }

    fn update_preview(&mut self) {
        let Some(c) = &self.current else {
            if self.preview_for.is_some() {
                self.stop_preview();
            }
            return;
        };
        let now = get_time();
        let same = self.preview_for.as_ref() == Some(&c.dir);
        if same && now < self.preview_until {
            return;
        }
        if !same && now - self.moved_at < 0.35 {
            return;
        }
        let Some(music) = c.song.music.clone() else { return };
        let len = if c.song.sample_length > 0.5 { c.song.sample_length } else { 12.0 };
        let start = c.song.sample_start.max(0.0);
        let vol = self.cfg.prefs.menu_music_volume();
        let rate = self.rate;
        let dir = c.dir.clone();
        if let Some(a) = self.audio.as_mut() {
            match a.play(&music, rate, 0.0, start, vol) {
                Ok(_) => {
                    self.preview_for = Some(dir);
                    self.preview_until = now + (len / rate) as f64;
                }
                Err(e) => {
                    self.preview_for = Some(dir);
                    self.preview_until = f64::MAX;
                    eprintln!("preview: {e:#}");
                }
            }
        }
    }

    pub(super) fn set_rate(&mut self, r: f32) {
        let r = (r * 100.0).round() / 100.0;
        if (0.3..=3.0).contains(&r) && (r - self.rate).abs() > 1e-4 {
            self.rate = r;
            self.preview_until = 0.0;
        }
    }

    // ------------------------------------------------------------ input

    /// One frame of the wheel. The mouse always works on it; `keys` says the
    /// keyboard is the wheel's too (off while a panel beside it has the keys).
    pub(super) async fn wheel_frame(&mut self, keys: bool) -> Wheel {
        let b = self.wheel_box();
        let n = self.rows.len().max(1);
        let mut ok = false;
        let before = self.cursor;

        // mouse: wheel turns it, a click picks a row, one on the current row
        // opens or plays it
        if self.ui.hover(b.x, b.top, b.w, b.bottom - b.top) && self.popup.is_none() {
            let turn = mouse_wheel().1;
            if turn > 0.0 {
                self.cursor = (self.cursor + n - 1) % n;
            } else if turn < 0.0 {
                self.cursor = (self.cursor + 1) % n;
            }
            if is_mouse_button_pressed(MouseButton::Left) && !self.rows.is_empty() {
                let d = ((mouse_position().1 / self.ui.s - b.cy) / b.row).round() as i64;
                let idx = self.cursor as i64 + d;
                if d == 0 {
                    ok = true;
                } else if b.wraps {
                    self.cursor = idx.rem_euclid(n as i64) as usize;
                } else if idx >= 0 && (idx as usize) < self.rows.len() {
                    self.cursor = idx as usize;
                }
            }
            // right click: pause or resume the music
            if is_mouse_button_pressed(MouseButton::Right) {
                let here = self.current.as_ref().map(|c| c.dir.clone());
                if self.preview_until.is_infinite() && self.preview_for == here {
                    self.preview_until = 0.0; // resume (from the sample start)
                } else if let Some(a) = self.audio.as_mut() {
                    a.stop();
                    self.preview_for = here;
                    self.preview_until = f64::INFINITY;
                }
            }
        }
        if self.cursor != before {
            self.moved_at = get_time();
        }
        if keys {
            match self.wheel_keys() {
                Some(k) => ok |= k,
                None => return Wheel::Leave,
            }
        }

        // the wheel glides to the cursor; long jumps snap
        let target = self.cursor as f32;
        if (target - self.wheel_pos).abs() > 8.0 {
            self.wheel_pos = target;
        }
        self.wheel_pos += (target - self.wheel_pos) * (1.0 - (-get_frame_time() * 18.0).exp());

        // clicks the panels took last frame
        if let (Some(k), Some(c)) = (self.chip_req.take(), self.current.as_ref()) {
            if let Some(ch) = c.charts.get(k) {
                self.diff_pref = Some(c.song.charts[ch.index].difficulty.clone());
                self.picked_for = Some(c.dir.clone());
            }
        }
        if let Some(r) = self.rate_req.take() {
            self.set_rate(r);
        }

        self.load_current();
        self.update_preview();
        if let (Some(c), Some(slot)) = (&self.current, self.chart_slot()) {
            if get_time() - self.moved_at > 0.3 {
                self.online.request_board(&c.charts[slot].key);
            }
        }
        if let Some(key) = self.watch_req.take() {
            if self.watch(&key).await {
                return Wheel::Played;
            }
        }
        if ok && self.activate().await {
            return Wheel::Played;
        }
        Wheel::Stay
    }

    /// The wheel's keys (comp's): Left/Right songs, Up Up / Down Down
    /// difficulty, the rate keys, Enter, Back. Game buttons work as menu
    /// buttons (dance: Left Down Up Right). Some(true): open or play the
    /// current row; None: leave the screen.
    fn wheel_keys(&mut self) -> Option<bool> {
        let km = self.cfg.keymap.clone();
        let ctrl = ctrl();
        let n = self.rows.len().max(1);
        let before = self.cursor;
        let lane = |i: usize| km.lanes.get(i).cloned().unwrap_or_default();
        // while typing a search only the arrow keys move
        let typing = self.search_typing;
        let pair = |i: usize, menu: &[KeyCode], arrow: KeyCode| if typing { vec![arrow] } else { [lane(i), menu.to_vec(), vec![arrow]].concat() };
        let (left, down, up, right) = (pair(0, &km.menu_left, KeyCode::Left), pair(1, &km.menu_down, KeyCode::Down), pair(2, &km.menu_up, KeyCode::Up), pair(3, &km.menu_right, KeyCode::Right));
        if repeat(&left) && !ctrl {
            self.cursor = (self.cursor + n - 1) % n;
        }
        if repeat(&right) && !ctrl {
            self.cursor = (self.cursor + 1) % n;
        }
        if repeat(&[KeyCode::PageUp]) {
            self.cursor = self.cursor.saturating_sub(12);
        }
        if repeat(&[KeyCode::PageDown]) {
            self.cursor = (self.cursor + 12).min(n - 1);
        }
        if is_key_pressed(KeyCode::Home) {
            self.cursor = 0;
        }
        if is_key_pressed(KeyCode::End) {
            self.cursor = n - 1;
        }

        // difficulty: Up Up / Down Down within 0.4 s
        let dir = if ctrl { 0 } else { pressed(&down) as i32 - pressed(&up) as i32 };
        if dir != 0 {
            let now = get_time();
            match self.diff_tap.take() {
                Some((d, t)) if d == dir && now - t < 0.4 => self.step_chart(dir),
                _ => self.diff_tap = Some((dir, now)),
            }
        }
        // rate: EffectUp/Down 0.05, Ctrl+[ / Ctrl+] 0.01
        if ctrl && is_key_pressed(KeyCode::RightBracket) {
            self.set_rate(self.rate + 0.01);
        }
        if ctrl && is_key_pressed(KeyCode::LeftBracket) {
            self.set_rate(self.rate - 0.01);
        }
        if pressed(&km.effect_up) || ctrl && is_key_pressed(KeyCode::Up) {
            self.set_rate(self.rate + 0.05);
        }
        if pressed(&km.effect_down) || ctrl && is_key_pressed(KeyCode::Down) {
            self.set_rate(self.rate - 0.05);
        }
        if is_key_pressed(KeyCode::F8) {
            self.autoplay = !self.autoplay;
            self.toast(if self.autoplay { "Autoplay on" } else { "Autoplay off" }, false);
        }
        if is_key_pressed(KeyCode::F7) {
            self.practice = !self.practice;
            self.toast(if self.practice { "Practice mode on" } else { "Practice mode off" }, false);
        }
        if self.back_pressed() {
            if !self.search.is_empty() {
                let song = self.current_song_index();
                self.search.clear();
                self.search_typing = false;
                self.build_rows();
                if let Some(si) = song {
                    self.show_song(si);
                }
            } else if let Some(name) = self.open_pack.take() {
                self.build_rows();
                self.cursor = self.rows.iter().position(|r| matches!(r, Row::Pack(p) if self.sections[*p].name == name)).unwrap_or(0);
                self.wheel_pos = self.cursor as f32;
            } else {
                return None;
            }
            self.moved_at = get_time();
        }
        if self.cursor != before {
            self.moved_at = get_time();
        }
        // Enter keeps what was typed
        if typing && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)) {
            self.search_typing = false;
            return Some(false);
        }
        Some(self.ok_pressed())
    }

    /// The next easier (-1) or harder (1) chart.
    pub(super) fn step_chart(&mut self, dir: i32) {
        if let (Some(slot), Some(c)) = (self.chart_slot(), self.current.as_ref()) {
            let s = (slot as i32 + dir).clamp(0, c.charts.len() as i32 - 1) as usize;
            self.diff_pref = Some(c.song.charts[c.charts[s].index].difficulty.clone());
            self.picked_for = Some(c.dir.clone());
        }
    }

    // ------------------------------------------------------------ playing

    /// Open the folder or play the song under the cursor. True: it was played.
    async fn activate(&mut self) -> bool {
        match self.rows.get(self.cursor).copied() {
            Some(Row::Pack(pi)) => {
                let name = self.sections[pi].name.clone();
                self.open_pack = if self.open_pack.as_ref() == Some(&name) { None } else { Some(name) };
                self.build_rows();
                self.wheel_pos = self.cursor as f32;
                self.moved_at = get_time();
                false
            }
            Some(Row::Song(_)) => {
                let (Some(slot), Some(c)) = (self.chart_slot(), self.current.as_ref()) else { return false };
                let ci = c.charts[slot].index;
                let mut rate = self.rate;
                // a permamirrored chart plays the other way round
                let mirrored = self.col.is_mirrored(&c.charts[slot].key).then(|| {
                    let mut cfg = self.cfg.clone();
                    cfg.modifiers.mirror = !cfg.modifiers.mirror;
                    cfg
                });
                self.stop_preview();
                self.plugins.set_chart(self.selected_facts());
                crate::discord::set_chart(self.selected_facts());
                let c = self.current.as_ref().unwrap();
                let r = game::gameplay(mirrored.as_ref().unwrap_or(&self.cfg), &c.song, ci, &mut rate, self.autoplay, 0.0, &mut self.ui, &mut self.scores, &mut self.plugins, None, self.practice, None).await;
                self.rate = rate;
                self.back_from_play(r.map(|_| ()).map_err(|e| format!("gameplay: {e:#}")));
                true
            }
            None => false,
        }
    }

    /// Watch a score's replay on the selected chart.
    async fn watch(&mut self, key: &str) -> bool {
        let (Some(slot), Some(sc)) = (self.chart_slot(), self.scores.by_key(key).cloned()) else { return false };
        let Some(w) = game::Watch::load(&self.cfg, &sc) else {
            self.toast("No replay saved for this score", true);
            return false;
        };
        self.stop_preview();
        self.plugins.set_chart(self.selected_facts());
        crate::discord::set_chart(self.selected_facts());
        let c = self.current.as_ref().unwrap();
        let mut rate = sc.rate;
        let r = game::gameplay(&self.cfg, &c.song, c.charts[slot].index, &mut rate, false, 0.0, &mut self.ui, &mut self.scores, &mut self.plugins, Some(w), false, None).await;
        self.back_from_play(r.map(|_| ()).map_err(|e| format!("replay: {e:#}")));
        true
    }

    fn back_from_play(&mut self, r: Result<(), String>) {
        // keys pressed in gameplay must not type into the search
        clear_input_queue();
        if let Err(e) = r {
            self.toast(e, true);
        }
        match self.col.check_goals(&self.scores) {
            0 => {}
            1 => self.toast("Goal achieved!", false),
            n => self.toast(format!("{n} goals achieved!"), false),
        }
        self.moved_at = get_time();
        self.preview_until = 0.0;
    }

    // ------------------------------------------------------------ drawing

    /// The song's background, the wheel over it, and the dan badges the song
    /// panel needs too.
    pub(super) fn draw_wheel_side(&mut self) -> Badges {
        let bg = self.current.as_ref().and_then(|c| c.song.background.clone()).filter(|_| self.cfg.prefs.show_backgrounds).and_then(|p| self.ui.images.get(&p));
        let banners = self.wheel_banners();
        let badges = self.dan_badges();
        let (w, dim) = (self.ui.w(), alpha(WHITE, self.ui.look.background));
        match (&bg, self.ui.look.kind) {
            (Some(t), _) => self.ui.image_cover(t, 0.0, 0.0, w, 1080.0, dim),
            (None, Kind::Rebirth) => self.ui.rect(0.0, 0.0, w, 1080.0, BLACK),
            _ => {}
        }
        self.draw_wheel(&banners, &badges);
        badges
    }

    /// Banner textures for the wheel rows around the cursor.
    fn wheel_banners(&mut self) -> Banners {
        let n = self.rows.len();
        let mut banners = Banners::default();
        for d in -8i64..=8 {
            let idx = self.cursor as i64 + d;
            let Some(row) = (n > 0).then(|| self.rows[idx.rem_euclid(n as i64) as usize]) else { break };
            match row {
                Row::Song(si) => {
                    if let Some(t) = self.song_banner(si) {
                        banners.songs.insert(si, t);
                    }
                }
                Row::Pack(pi) => {
                    if let Some(t) = self.section_banner(pi) {
                        banners.packs.insert(pi, t);
                    }
                }
            }
        }
        banners
    }

    pub(super) fn song_banner(&mut self, si: usize) -> Option<Texture2D> {
        match &self.lib.songs[si].meta {
            Some(Ok(m)) => self.ui.images.get(m.banner.as_ref()?),
            _ => None,
        }
    }

    /// A pack's banner: a picture right in its folder.
    pub(super) fn section_banner(&mut self, pi: usize) -> Option<Texture2D> {
        if self.ui.look.kind != Kind::Rebirth || self.sort != Sort::Group {
            return None;
        }
        let s = self.sections.get(pi)?;
        if !self.pack_pics.contains_key(&s.name) {
            let dir = self.lib.songs[*s.songs.first()?].dir.parent()?.to_path_buf();
            let mut pics: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| ["png", "jpg", "jpeg", "bmp"].iter().any(|k| x.eq_ignore_ascii_case(k)))).collect();
            // one named banner, else the first
            pics.sort_by_key(|p| (!p.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase().contains("bn") || s.to_string_lossy().to_lowercase().contains("banner")), p.clone()));
            self.pack_pics.insert(s.name.clone(), pics.into_iter().next());
        }
        let p = self.pack_pics.get(&self.sections[pi].name)?.clone()?;
        self.ui.images.get(&p)
    }

    /// The chart a song's row stands for: the difficulty nearest the
    /// player's, among those the filters list.
    pub(super) fn pref_chart<'a>(&self, e: &'a crate::library::SongEntry) -> Option<&'a crate::library::ChartMeta> {
        let Some(Ok(m)) = &e.meta else { return None };
        let fits = self.filtered(e);
        let shown = self.cfg.shown_steps_types();
        let rank = |d: &str| DIFFICULTY_ORDER.iter().position(|x| *x == d).unwrap_or(9) as i32;
        let want = self.diff_pref.as_deref().map(|d| rank(&crate::chart::normalize_difficulty(d))).unwrap_or(9);
        m.charts.iter().filter(|c| is_shown(&shown, &c.steps_type) && fits.as_ref().is_none_or(|k| k.contains(&c.key.as_str()))).min_by_key(|c| (rank(&c.difficulty) - want).abs())
    }

    /// The best grade on any of the song's shown charts (Song::GetHighestGrade).
    fn song_grade(&self, m: &crate::library::SongMeta) -> Option<&'static str> {
        let shown = self.cfg.shown_steps_types();
        let best = m.charts.iter().filter(|c| is_shown(&shown, &c.steps_type)).filter_map(|c| self.scores.best(&c.key)).map(|b| b.wife_j4).fold(None, |a: Option<f32>, w| Some(a.map_or(w, |a| a.max(w))))?;
        Some(crate::judge::grade(best, self.cfg.prefs.use_mid_grades).1)
    }

    /// Dan badge textures the frame needs: the wheel's charts and the panel's.
    fn dan_badges(&mut self) -> Badges {
        let mut want: Vec<PathBuf> = Vec::new();
        // only comp's look has them
        if self.ui.look.kind == Kind::Comp {
            let base = self.wheel_pos.round() as i64;
            for d in -8i64..=8 {
                let idx = base + d;
                if let Some(Row::Song(si)) = (idx >= 0).then(|| self.rows.get(idx as usize)).flatten() {
                    let e = &self.lib.songs[*si];
                    if e.meta.is_some() {
                        // D.chartDan: worked out in the background when missing
                        if let Some(cd) = self.pref_chart(e).and_then(|c| self.dans.want(&c.key, self.rate, &e.dir)) {
                            want.push(self.dans.badge(&cd));
                        }
                    }
                }
            }
        }
        if let (Some(c), Some(slot)) = (&self.current, self.chart_slot()) {
            for (k, ch) in c.charts.iter().enumerate() {
                let cd = self.dans.want(&ch.key, self.rate, &c.dir);
                if let Some(cd) = cd.filter(|_| k == slot) {
                    want.push(self.dans.badge(&cd));
                }
            }
        }
        want.into_iter().filter_map(|p| self.ui.images.get(&p).map(|t| (p, t))).collect()
    }

    /// WHEELDATA:GetFolderAverageDifficulty: the songs' hardest MSD, averaged.
    pub(super) fn section_average(&self, s: &Section, shown: &[&str]) -> Option<f32> {
        let mut sum = (0.0f32, 0u32);
        for &si in &s.songs {
            if let Some(Ok(m)) = &self.lib.songs[si].meta {
                let top = m.charts.iter().filter(|c| is_shown(shown, &c.steps_type)).map(|c| c.msd_at(1.0, 0)).fold(0.0f32, f32::max);
                if top > 0.0 {
                    sum = (sum.0 + top, sum.1 + 1);
                }
            }
        }
        (sum.1 > 0).then(|| sum.0 / sum.1 as f32)
    }

    /// How much of the folder has been played, 0..1.
    fn section_progress(&self, s: &Section) -> f32 {
        let played = s.songs.iter().filter(|&&si| matches!(&self.lib.songs[si].meta, Some(Ok(m)) if m.charts.iter().any(|c| !self.scores.for_chart(&c.key).is_empty()))).count();
        played as f32 / s.songs.len().max(1) as f32
    }

    /// A wheel row for the looks that draw their own.
    fn row_item<'a>(&'a self, row: Row, current: bool, banners: &'a Banners, shown: &[&str]) -> looks::Item<'a> {
        let mut it = looks::Item { current, ..Default::default() };
        match row {
            Row::Pack(pi) => {
                let s = &self.sections[pi];
                it.title = &s.name;
                it.count = s.songs.len();
                it.msd = self.section_average(s, shown);
                it.progress = self.section_progress(s);
                it.banner = banners.packs.get(&pi);
                it.pack = true;
            }
            Row::Song(si) => {
                let e = &self.lib.songs[si];
                it.title = e.title();
                it.artist = e.artist();
                it.banner = banners.songs.get(&si);
                if let Some(Ok(m)) = &e.meta {
                    it.title = m.main_title();
                    it.subtitle = &m.subtitle;
                    it.grade = self.song_grade(m);
                    it.favorite = m.charts.iter().any(|c| self.col.is_favorite(&c.key));
                    it.mirrored = m.charts.iter().any(|c| self.col.is_mirrored(&c.key));
                    it.goal = m.charts.iter().any(|c| self.col.goals().iter().any(|g| g.key == c.key && g.achieved.is_none()));
                }
            }
        }
        it
    }

    fn draw_wheel(&self, banners: &Banners, badges: &Badges) {
        let shown = self.cfg.shown_steps_types();
        let ui = &self.ui;
        let b = self.wheel_box();
        let own_rows = ui.look.kind != Kind::Comp;
        if own_rows {
            looks::wheel_back(ui, &b);
        }
        let n = self.rows.len();
        let base = self.wheel_pos.round() as i64;
        for d in -8i64..=8 {
            let at = base + d;
            let idx = if b.wraps && n > 0 { at.rem_euclid(n as i64) } else { at };
            if idx < 0 || idx as usize >= n {
                continue;
            }
            let off = at as f32 - self.wheel_pos;
            let y = b.cy + off * b.row;
            if y < b.top - b.row || y > b.bottom + b.row {
                continue;
            }
            let row = self.rows[idx as usize];
            let current = idx as usize == self.cursor && d.abs() < 2;
            if own_rows {
                looks::row(ui, &self.row_item(row, current, banners, &shown), looks::RowBox { x: b.x, w: b.w, y, h: b.row });
                continue;
            }
            let a = (1.0 - (off.abs() - 4.0).max(0.0) * 0.35).max(0.0);
            if a > 0.0 {
                self.comp_row(row, current, (b.x, b.w, y, a), banners, badges, &shown);
            }
        }
        if self.rows.is_empty() {
            ui.text_ex(if self.lib.loading() { "loading songs…" } else { "no songs match" }, b.x + 24.0, b.cy, 19.0, DIM, Align::Left, None, false);
        }
        if own_rows {
            looks::wheel_front(ui, &b, self.wheel_pos / (n.max(2) - 1) as f32);
        }
    }

    /// A row of comp's own wheel.
    fn comp_row(&self, row: Row, current: bool, (left, wheel_w, y, a): (f32, f32, f32, f32), banners: &Banners, badges: &Badges, shown: &[&str]) {
        let ui = &self.ui;
        let cx = left + wheel_w / 2.0;
        match row {
            Row::Pack(pi) => {
                let s = &self.sections[pi];
                let open = self.open_pack.as_deref() == Some(&s.name);
                ui.rect(left, y - 39.0, wheel_w, 78.0, if current { alpha(ui.accent, 0.16 * a) } else { alpha(SURFACE2, 0.95 * a) });
                ui.rect(left, y - 39.0, 4.0, 78.0, alpha(if current { ui.accent } else { FAINT }, a));
                ui.text_ex(&s.name, cx - 384.8 * wheel_w / 825.6, y - 12.0, 21.0, alpha(TEXT, a), Align::Left, Some(wheel_w * 0.7), false);
                ui.text_ex(&format!("{} songs", s.songs.len()), cx - 384.8 * wheel_w / 825.6, y + 18.0, 15.0, alpha(DIM, a), Align::Left, None, false);
                if let Some(avg) = self.section_average(s, shown).filter(|_| !open) {
                    ui.text_ex(&format!("{avg:.1} avg"), left + wheel_w - 18.0, y, 18.0, alpha(ui.accent, a), Align::Right, None, false);
                }
                if open {
                    ui.text_ex("open", left + wheel_w - 18.0, y, 18.0, alpha(ui.accent, a), Align::Right, None, false);
                }
            }
            Row::Song(si) => {
                let e = &self.lib.songs[si];
                let meta = match &e.meta {
                    Some(Ok(m)) => Some(m),
                    _ => None,
                };
                let chart = self.pref_chart(e);
                ui.rect(left, y - 39.0, wheel_w, 78.0, if current { alpha(ui.accent, 0.14 * a) } else { alpha(SURFACE, 0.92 * a) });
                let stripe = if current { ui.accent } else { chart.map(|c| diff_color(&c.difficulty)).unwrap_or(FAINT) };
                ui.rect(left, y - 39.0, 4.0, 78.0, alpha(stripe, a));
                let bx = left + 14.0;
                match banners.songs.get(&si) {
                    Some(t) => ui.image_cover(t, bx, y - 22.0, 140.0, 44.0, alpha(WHITE, a)),
                    None => ui.rect(bx, y - 22.0, 140.0, 44.0, alpha(SURFACE2, a)),
                }
                let tx = left + 170.0;
                let right_col = left + wheel_w - 110.0;
                let tmax = (wheel_w * 0.5).min(left + wheel_w - 186.0 - tx);
                ui.text_ex(e.title(), tx, y - 13.0, 19.0, alpha(TEXT, a), Align::Left, Some(tmax), false);
                ui.text_ex(e.artist(), tx, y + 15.0, 14.0, alpha(DIM, a), Align::Left, Some(tmax), false);
                if let (Some(c), Some(m)) = (chart, meta) {
                    // dan badge and name, MSD under it, grade on the right
                    let dan = self.dans.chart(&c.key, self.rate);
                    if let Some(t) = dan.as_ref().and_then(|cd| badges.get(&self.dans.badge(cd))) {
                        let bh = ITEM_H * 0.5;
                        let bw = bh * t.width() / t.height().max(1.0);
                        ui.image(t, left + wheel_w - 150.0 - bw / 2.0, y - bh / 2.0, bw, bh, alpha(WHITE, a));
                    }
                    let dan_name = match &dan {
                        Some(cd) => crate::dans::name(cd),
                        None => diff_short(&c.difficulty).to_string(),
                    };
                    ui.text_ex(&dan_name, right_col, y - 12.0, 17.0, alpha(if dan.is_some() { TEXT } else { diff_color(&c.difficulty) }, a), Align::Left, None, false);
                    let msd = if c.msd.is_empty() { "…".to_string() } else { format!("{:.2}", c.msd_at(self.rate, 0)) };
                    ui.text_ex(&msd, right_col, y + 14.0, 15.0, alpha(DIM, a), Align::Left, None, false);
                    if let Some(g) = self.song_grade(m) {
                        ui.text_ex(g, left + wheel_w - 18.0, y, 17.0, alpha(TEXT, a), Align::Right, None, false);
                    }
                }
            }
        }
    }
}

/// The song's CDTITLE picture: the tag's, read from the chart file.
fn cdtitle(song: &Song) -> Option<PathBuf> {
    let text = crate::config::read_text(&song.file).ok()?;
    let at = text.to_ascii_uppercase().find("#CDTITLE:")? + "#CDTITLE:".len();
    let name = text.get(at..)?.split(';').next()?.trim();
    let p = song.dir.join(name);
    (!name.is_empty() && p.is_file()).then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorted_songs_go_under_their_first_letter() {
        assert_eq!([" abc", "Äb", "9x", "~", ""].map(initial), ["A", "Ä", "0-9", "Other", "Other"]);
    }
}
