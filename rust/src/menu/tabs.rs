//! What stands beside the wheel in song select in the 'Til Death and Rebirth
//! looks: 'Til Death's ten tabs and Rebirth's song box over its six. The
//! lists (scores, goals, playlists, tags, top scores) are the same code for
//! both and take their place and sizes from `Pane`.
//!
//! Drawing only reads the app; what a click asks for comes back as an `Act`.

use super::*;
use crate::filter;

const SKILLSETS: [&str; 8] = ["Overall", "Stream", "Jumpstream", "Handstream", "Stamina", "JackSpeed", "Chordjack", "Technical"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tab {
    General,
    Msd,
    Scores,
    Search,
    Profile,
    Filters,
    Goals,
    Playlists,
    Packs,
    Tags,
}

const TIL_DEATH: [(&str, Tab); 10] = [
    ("General", Tab::General),
    ("MSD", Tab::Msd),
    ("Scores", Tab::Scores),
    ("Search", Tab::Search),
    ("Profile", Tab::Profile),
    ("Filters", Tab::Filters),
    ("Goals", Tab::Goals),
    ("Playlists", Tab::Playlists),
    ("Packs", Tab::Packs),
    ("Tags", Tab::Tags),
];
const REBIRTH: [(&str, Tab); 6] = [("General", Tab::General), ("Scores", Tab::Scores), ("Profile", Tab::Profile), ("Goals", Tab::Goals), ("Playlists", Tab::Playlists), ("Tags", Tab::Tags)];

/// What the profile tab lists.
#[derive(Clone, Copy, PartialEq)]
enum ProfileList {
    Ratings,
    /// best plays of a skillset
    Skill(usize),
    Percent,
    Recent,
}

/// What a click on a tag does.
#[derive(Clone, Copy, PartialEq)]
enum TagMode {
    Assign,
    Need,
    Hide,
    Delete,
}

pub(super) struct Tabs {
    tab: Tab,
    page: usize,
    online: bool,
    /// online: only the current rate's
    this_rate: bool,
    /// the score shown in full
    score: usize,
    profile: ProfileList,
    /// 0 all, 1 completed, 2 incomplete
    goals: u8,
    playlist: Option<usize>,
    tags: TagMode,
    /// the filter being typed (row, bound) and its text
    editing: Option<(usize, usize, String)>,
}

impl Tabs {
    pub(super) fn show(&mut self, tab: Tab) {
        (self.tab, self.page) = (tab, 0);
    }
    /// The filter value being typed: its row and bound.
    pub(super) fn editing_at(&self) -> Option<(usize, usize)> {
        self.editing.as_ref().map(|e| (e.0, e.1))
    }
    pub(super) fn is_editing(&self) -> bool {
        self.editing.is_some()
    }
}

impl Default for Tabs {
    fn default() -> Self {
        Tabs { tab: Tab::General, page: 0, online: false, this_rate: true, score: 0, profile: ProfileList::Ratings, goals: 0, playlist: None, tags: TagMode::Assign, editing: None }
    }
}

/// What a click asks for.
enum Act {
    Tab(Tab),
    Page(usize),
    Online(bool),
    ThisRate(bool),
    Score(usize),
    Watch(String),
    Profile(ProfileList),
    GoTo(String, f32),
    GoalFilter,
    NewGoal,
    Goal(usize, GoalEdit),
    OpenList(Option<usize>),
    NewList,
    DeleteList(usize),
    ListEntry(usize, usize, f32),
    DropEntry(usize, usize),
    AddToList(usize),
    OnlyList(usize),
    AllCharts,
    Tags(TagMode),
    Tag(String),
    NewTag,
    ResetTags,
    Filter(FilterAct),
    Sort,
    Upload,
    Go(Screen),
}

#[derive(Clone, Copy)]
enum GoalEdit {
    Percent(f32),
    Rate(f32),
    Priority(i32),
    Delete,
}

#[derive(Clone, Copy)]
pub(super) enum FilterAct {
    Keys(i32),
    Edit(usize, usize),
    MaxRate(f32),
    MinRate(f32),
    Mode,
    HighestSkill,
    HighestDifficulty,
    /// the next (1) or last (-1) top skill
    TopSkill(i32),
    Reset,
}

/// Where a list goes and how it's drawn.
#[derive(Clone, Copy)]
struct Pane {
    x: f32,
    y: f32,
    w: f32,
    bottom: f32,
    size: f32,
    row: f32,
    text: Color,
    accent: Color,
}

impl Pane {
    fn rows(&self) -> usize {
        ((self.bottom - self.y) / self.row).floor().max(1.0) as usize
    }
    /// Middle of row `i`.
    fn at(&self, i: usize) -> f32 {
        self.y + (i as f32 + 0.5) * self.row
    }
    fn right(&self) -> f32 {
        self.x + self.w
    }
}

/// SM pixels of 'Til Death's 480-high screen in units.
const fn sm(v: f32) -> f32 {
    v * 2.25
}

pub(super) fn bpm_color(bpm: f32) -> Color {
    // getBPMColor: green, then yellow to red as it gets faster
    let f = ((bpm - 100.0) / 250.0).clamp(0.0, 1.0);
    macroquad::color::hsl_to_rgb((90.0 - 90.0 * f) / 360.0, 1.0, 0.6)
}

/// getSongLengthColor: longer songs shift from green to red.
fn length_color(secs: f32) -> Color {
    macroquad::color::hsl_to_rgb((90.0 - (secs / 360.0).clamp(0.0, 1.0) * 120.0).max(0.0) / 360.0, 0.85, 0.55)
}

fn size_color(mb: f32) -> Color {
    macroquad::color::hsl_to_rgb((100.0 - (mb / 600.0).clamp(0.0, 1.0) * 100.0) / 360.0, 0.85, 0.55)
}

pub(super) fn pack_size_color(bytes: u64) -> Color {
    size_color(bytes as f32 / 1e6)
}

/// 0 (any) and the key counts of these steps types.
fn key_choices(shown: &[&str]) -> Vec<usize> {
    let mut v: Vec<usize> = std::iter::once(0).chain(shown.iter().filter_map(|st| crate::chart::columns_for(st))).collect();
    v.sort_unstable();
    v.dedup();
    v
}

impl App {
    /// The tab open has a text field of its own.
    pub(super) fn tab_types(&self) -> bool {
        self.ui.look.kind != Kind::Comp && self.tabs.editing.is_some()
    }

    fn tab_list(&self) -> &'static [(&'static str, Tab)] {
        if self.ui.look.kind == Kind::TilDeath {
            &TIL_DEATH
        } else {
            &REBIRTH
        }
    }

    /// The tabs' frame: keys, drawing, and what was clicked.
    pub(super) fn tabs(&mut self, input: bool) -> Next {
        let list = self.tab_list();
        if !list.iter().any(|t| t.1 == self.tabs.tab) {
            self.tabs.tab = Tab::General;
        }
        let mut acts: Vec<Act> = Vec::new();
        if input {
            self.filter_typing();
            if self.tabs.editing.is_none() && !self.search_typing && !ctrl() {
                const DIGITS: [KeyCode; 10] = [KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4, KeyCode::Key5, KeyCode::Key6, KeyCode::Key7, KeyCode::Key8, KeyCode::Key9, KeyCode::Key0];
                if let Some(i) = DIGITS.iter().position(|k| is_key_pressed(*k)).filter(|i| *i < list.len()) {
                    acts.push(Act::Tab(list[i].1));
                }
            }
        }
        let banner = self.current.as_ref().and_then(|c| c.song.banner.clone().or(c.song.background.clone())).and_then(|p| self.ui.images.get(&p));
        let cdtitle = self.current.as_ref().and_then(|c| c.cdtitle.clone()).and_then(|p| self.ui.images.get(&p));
        let avatar = self.cfg.profile.avatar.clone().and_then(|p| self.ui.images.get(&p));
        if self.ui.look.kind == Kind::TilDeath {
            self.til_death(banner.as_ref(), cdtitle.as_ref(), &mut acts);
        } else {
            self.rebirth(banner.as_ref(), cdtitle.as_ref(), avatar.as_ref(), &mut acts);
        }
        // a box over them has the mouse
        if !input {
            return None;
        }
        acts.into_iter().fold(None, |next, a| self.act(a).or(next))
    }

    fn act(&mut self, a: Act) -> Next {
        let t = &mut self.tabs;
        match a {
            Act::Tab(Tab::Packs) => return Some(Some(Screen::Downloads)),
            Act::Tab(n) => {
                t.page = 0;
                t.editing = None;
                t.tab = n;
            }
            Act::Page(p) => t.page = p,
            Act::Online(on) => (t.online, t.page, t.score) = (on, 0, 0),
            Act::ThisRate(on) => (t.this_rate, t.page) = (on, 0),
            Act::Score(i) => t.score = i,
            Act::Watch(k) => self.watch_req.set(Some(k)),
            Act::Profile(p) => (t.profile, t.page) = (p, 0),
            Act::GoTo(k, rate) => self.go_to_chart(&k, rate),
            Act::GoalFilter => (t.goals, t.page) = ((t.goals + 1) % 3, 0),
            Act::NewGoal => match self.chart_key() {
                Some(k) => self.new_goal(&k),
                None => self.toast("Pick a chart first", true),
            },
            Act::Goal(i, e) => match e {
                GoalEdit::Delete => self.col.remove_goal(i),
                GoalEdit::Percent(d) => {
                    // the grades above AA sit close together
                    self.col.edit_goal(i, |g| {
                        const TOP: [f32; 4] = [99.7, 99.955, 99.9935, 100.0];
                        g.percent = if d > 0.0 && g.percent >= 99.0 { TOP.into_iter().find(|t| *t > g.percent + 1e-4).unwrap_or(100.0) } else if d < 0.0 && g.percent > 99.0 { TOP.into_iter().rev().find(|t| *t < g.percent - 1e-4).unwrap_or(99.0) } else { (g.percent + d).round() };
                        g.achieved = None;
                    });
                    self.col.check_goals(&self.scores);
                }
                GoalEdit::Rate(d) => {
                    self.col.edit_goal(i, |g| (g.rate, g.achieved) = (g.rate + d, None));
                    self.col.check_goals(&self.scores);
                }
                GoalEdit::Priority(d) => self.col.edit_goal(i, |g| g.priority = (g.priority as i32 + d).clamp(1, 9) as u8),
            },
            Act::OpenList(l) => (t.playlist, t.page) = (l, 0),
            Act::NewList => self.open_popup(Popup::Text { title: "Name of the new playlist", text: String::new(), ask: Ask::Playlist }),
            Act::DeleteList(i) => {
                t.playlist = None;
                self.col.remove_playlist(i);
            }
            Act::ListEntry(l, i, by) => self.col.playlist_rate(l, i, by),
            Act::DropEntry(l, i) => self.col.remove_from_playlist(l, i),
            Act::AddToList(l) => match self.chart_key() {
                Some(k) => self.col.add_to_playlist(l, &k, self.rate),
                None => self.toast("Pick a chart first", true),
            },
            Act::OnlyList(l) => {
                if let Some(p) = self.col.playlists().get(l) {
                    self.only_charts = Some((p.name.clone(), p.charts.iter().map(|e| e.key.clone()).collect()));
                    self.relist();
                }
            }
            Act::AllCharts => {
                self.only_charts = None;
                self.relist();
            }
            Act::Tags(m) => t.tags = m,
            Act::NewTag => self.open_popup(Popup::Text { title: "Name of the new tag", text: String::new(), ask: Ask::Tag }),
            Act::ResetTags => {
                self.tag_need.clear();
                self.tag_hide.clear();
                self.relist();
            }
            Act::Tag(name) => {
                let flip = |v: &mut Vec<String>| match v.iter().position(|n| *n == name) {
                    Some(i) => drop(v.remove(i)),
                    None => v.push(name.clone()),
                };
                match t.tags {
                    TagMode::Assign => match self.chart_key() {
                        Some(k) => self.col.toggle_tag(&name, &k),
                        None => self.toast("Pick a chart first", true),
                    },
                    TagMode::Need => {
                        flip(&mut self.tag_need);
                        self.relist();
                    }
                    TagMode::Hide => {
                        flip(&mut self.tag_hide);
                        self.relist();
                    }
                    TagMode::Delete => {
                        self.col.remove_tag(&name);
                        self.tag_need.retain(|n| *n != name);
                        self.tag_hide.retain(|n| *n != name);
                        self.relist();
                    }
                }
            }
            Act::Filter(f) => self.filter_act(f),
            Act::Sort => {
                let at = SORTS.iter().position(|s| s.1 == self.sort).unwrap_or(0);
                self.open_popup(Popup::Sort(at));
            }
            Act::Upload => self.upload_all(),
            Act::Go(Screen::Assets) => return self.open_assets(),
            Act::Go(s) => return Some(Some(s)),
        }
        None
    }

    // ------------------------------------------------------------ filters

    pub(super) fn filter_act(&mut self, f: FilterAct) {
        let r = |v: f32| ((v * 10.0).round() / 10.0).clamp(0.7, 3.0);
        self.sync_filter_rate();
        let fl = &mut self.filters;
        match f {
            FilterAct::Edit(i, b) => {
                let v = fl.range[i][b];
                self.tabs.editing = Some((i, b, if v > 0.0 { format!("{v}") } else { String::new() }));
                clear_input_queue();
                return;
            }
            FilterAct::MaxRate(d) => {
                fl.follow_rate = false;
                fl.max_rate = r(fl.max_rate + d);
                fl.min_rate = fl.min_rate.min(fl.max_rate);
            }
            FilterAct::MinRate(d) => {
                fl.follow_rate = false;
                fl.min_rate = r(fl.min_rate + d);
                fl.max_rate = fl.max_rate.max(fl.min_rate);
            }
            FilterAct::Mode => fl.all = !fl.all,
            FilterAct::TopSkill(d) => fl.top_skill = (fl.top_skill as i32 + d).rem_euclid(8) as usize,
            FilterAct::Keys(d) => {
                let all = key_choices(&self.cfg.shown_steps_types());
                let at = all.iter().position(|k| *k == fl.keys).unwrap_or(0) as i32;
                fl.keys = all[(at + d).rem_euclid(all.len() as i32) as usize];
                fl.keys_picked = true;
            }
            FilterAct::HighestSkill if !fl.all => fl.highest_skill_only = !fl.highest_skill_only,
            FilterAct::HighestDifficulty if !fl.all => fl.highest_difficulty_only = !fl.highest_difficulty_only,
            FilterAct::HighestSkill | FilterAct::HighestDifficulty => return,
            FilterAct::Reset => {
                *fl = Default::default();
                self.tabs.editing = None;
                self.sync_filter_rate();
            }
        }
        self.relist();
    }

    /// The filters look at the rate songs are played at, which the wheel
    /// shows, unless their own was picked. True when that changed them.
    pub(super) fn sync_filter_rate(&mut self) -> bool {
        let (f, rate) = (&mut self.filters, self.rate);
        let changed = f.follow_rate && (f.min_rate, f.max_rate) != (rate, rate);
        if changed {
            (f.min_rate, f.max_rate) = (rate, rate);
        }
        changed
    }

    /// Typing into the open filter value. Enter, Esc or a click elsewhere
    /// ends it.
    pub(super) fn filter_typing(&mut self) {
        let Some((i, b, mut text)) = self.tabs.editing.take() else { return };
        let mut changed = false;
        while let Some(c) = self.typed() {
            if (c.is_ascii_digit() || c == '.' && !text.contains('.')) && text.len() < 6 {
                text.push(c);
                changed = true;
            }
        }
        if repeat(&[KeyCode::Backspace]) {
            changed |= text.pop().is_some();
        }
        if is_key_pressed(KeyCode::Delete) {
            text.clear();
            changed = true;
        }
        if changed {
            self.filters.range[i][b] = text.parse().unwrap_or(0.0);
            self.sync_filter_rate();
            self.relist();
        }
        let ends = self.ok_pressed() || self.back_pressed() || is_mouse_button_pressed(MouseButton::Left) || is_mouse_button_pressed(MouseButton::Right);
        if !ends {
            self.tabs.editing = Some((i, b, text));
        }
    }

    pub(super) fn filter_text(&self, i: usize, b: usize) -> String {
        match &self.tabs.editing {
            Some((r, c, t)) if (*r, *c) == (i, b) => format!("{t}_"),
            _ => format!("{}", self.filters.range[i][b]),
        }
    }

    /// The key count a search keeps to; 0: any (or the game has none like it).
    pub(super) fn keys_wanted(&self) -> usize {
        let k = self.filters.keys;
        if key_choices(&self.cfg.shown_steps_types()).contains(&k) { k } else { 0 }
    }

    pub(super) fn keys_name(&self) -> String {
        match self.keys_wanted() {
            0 => "Any".into(),
            k => format!("{k}K"),
        }
    }

    /// The steps types listed: every shown one, or while searching or
    /// filtering the ones with the keys wanted.
    pub(super) fn listed_types(&self) -> Vec<&'static str> {
        let mut v = self.cfg.shown_steps_types();
        let k = self.keys_wanted();
        if k > 0 && (self.filters.keys_picked || self.filters.active() || !self.search.is_empty()) {
            v.retain(|st| crate::chart::columns_for(st) == Some(k));
        }
        v
    }

    /// Songs listed and songs there are.
    pub(super) fn matches(&self) -> (usize, usize) {
        let shown = self.cfg.shown_steps_types();
        (self.sections.iter().map(|s| s.songs.len()).sum(), (0..self.lib.songs.len()).filter(|&i| self.lib.visible(i, &shown)).count())
    }

    /// The choices beside the filter values: text and what a left or right
    /// click does.
    pub(super) fn filter_choices(&self, and: &str, or: &str, skill: &str, diff: &str) -> [(String, FilterAct, FilterAct); 7] {
        let f = &self.filters;
        let on = |b: bool| if b { "On" } else { "Off" };
        [
            (format!("Max Rate:  {}", ui::rate_text(f.max_rate)), FilterAct::MaxRate(0.1), FilterAct::MaxRate(-0.1)),
            (format!("Min Rate:  {}", ui::rate_text(f.min_rate)), FilterAct::MinRate(0.1), FilterAct::MinRate(-0.1)),
            (format!("Mode: {}", if f.all { and } else { or }), FilterAct::Mode, FilterAct::Mode),
            (format!("{skill}: {}", on(f.highest_skill_only)), FilterAct::HighestSkill, FilterAct::HighestSkill),
            (format!("{diff}: {}", on(f.highest_difficulty_only)), FilterAct::HighestDifficulty, FilterAct::HighestDifficulty),
            (format!("Top Skill: {}", f.top_skill_name()), FilterAct::TopSkill(1), FilterAct::TopSkill(-1)),
            (format!("Keys: {}", self.keys_name()), FilterAct::Keys(1), FilterAct::Keys(-1)),
        ]
    }

    // ------------------------------------------------------------ 'Til Death

    fn til_death(&self, banner: Option<&Texture2D>, cdtitle: Option<&Texture2D>, acts: &mut Vec<Act>) {
        let ui = &self.ui;
        let c = ui.accent;
        match self.tabs.tab {
            Tab::General => self.td_general(banner, cdtitle, acts),
            Tab::Msd => self.td_msd(),
            Tab::Search => self.td_search(),
            Tab::Filters => self.td_filters(acts),
            Tab::Packs => {}
            t => {
                let w = if matches!(t, Tab::Goals | Tab::Scores) { 1070.0 } else { 895.0 };
                ui.rect(22.0, 101.0, w, 861.0 - 73.0, alpha(looks::tab_back(), 0.6));
                ui.rect(22.0, 101.0, w, 45.0, alpha(looks::frames(), 0.5));
                let head = self.lang.get(&format!("Tab{t:?}"), "Title", TIL_DEATH.iter().find(|n| n.1 == t).map_or("", |n| n.0));
                if t != Tab::Scores {
                    ui.text_ex(head, 34.0, 123.0, 32.0, TEXT, Align::Left, None, false);
                }
                let p = Pane { x: 40.0, y: 210.0, w: w - 36.0, bottom: 850.0, size: 27.0, row: 49.0, text: TEXT, accent: c };
                match t {
                    Tab::Scores => self.score_tab(p, 123.0, acts),
                    Tab::Profile => self.profile_tab(p, 123.0, None, acts),
                    Tab::Goals => self.goal_tab(p, 123.0, acts),
                    Tab::Playlists => self.playlist_tab(p, 123.0, acts),
                    _ => self.tag_tab(p, 123.0, acts),
                }
            }
        }
        if !matches!(self.tabs.tab, Tab::Filters | Tab::Playlists | Tab::Profile | Tab::Tags) {
            self.td_steps();
        }
        // the row of tabs
        let w = 1125.0 / 10.0;
        for (i, (name, tab)) in TIL_DEATH.iter().enumerate() {
            let x = 4.0 + i as f32 * w;
            let on = *tab == self.tabs.tab;
            ui.rect(x, 910.0, w, 50.0, if on { alpha(ui::hex(0x2d194c), 0.8) } else { alpha(looks::frames(), 0.5) });
            let color = if *tab == Tab::Filters && self.filters.active() { ui::hex(0xcc2929) } else { c };
            ui.text_ex(name, x + w / 2.0, 934.0, 21.8, alpha(color, if on { 1.0 } else { 0.7 }), Align::Center, Some(w - 6.0), false);
            if ui.clicked(x, 910.0, w, 50.0) {
                acts.push(Act::Tab(*tab));
            }
        }
    }

    /// The song's charts, top right: style and difficulty, then the meter.
    fn td_steps(&self) {
        let (ui, Some(c)) = (&self.ui, &self.current) else { return };
        let slot = self.chart_slot();
        for (k, info) in c.charts.iter().enumerate().take(6) {
            let chart = &c.song.charts[info.index];
            let (x, y) = (948.0, 134.0 + k as f32 * 37.5);
            let col = diff_color(&chart.difficulty);
            ui.rect(x, y, 56.0, 36.0, col);
            ui.rect(x + 56.0, y, 76.0, 36.0, alpha(col, 0.35));
            if Some(k) == slot {
                ui.rect(x + 124.0, y, 12.0, 36.0, alpha(WHITE, 0.7));
            }
            let style = crate::style::Style::for_steps_type(&chart.steps_type).filter(|s| s.keymode != "4K").map_or("Single", |s| s.keymode);
            ui.text_ex(style, x + 28.0, y + 10.0, 18.0, TEXT, Align::Center, Some(54.0), false);
            ui.text_ex(diff_short(&chart.difficulty), x + 28.0, y + 27.0, 18.0, TEXT, Align::Center, None, false);
            ui.text_ex(&chart.meter.to_string(), x + 118.0, y + 18.0, 40.0, TEXT, Align::Right, Some(58.0), false);
            if ui.clicked(x, y, 136.0, 36.0) {
                self.chip_req.set(Some(k));
            }
        }
    }

    fn td_general(&self, banner: Option<&Texture2D>, cdtitle: Option<&Texture2D>, acts: &mut Vec<Act>) {
        let ui = &self.ui;
        let c = ui.accent;
        if let Some(t) = banner {
            ui.image_cover(t, 22.0, 138.0, 863.0, 268.0, WHITE);
        }
        ui.rect(22.0, 432.0, 18.0, 476.0, alpha(looks::highlight(), 0.6));
        for (i, (name, act)) in [("Open Sort Menu", Act::Sort), ("Player Options", Act::Go(Screen::Settings)), ("Customize Playfield", Act::Go(Screen::Customize))].into_iter().enumerate() {
            if ui.link(name, 44.0, 450.0 + i as f32 * 37.5, 27.0, c, Align::Left, None, false) {
                acts.push(act);
            }
        }
        self.rate_text(&format!("{}xMusic", trim(self.rate)), 46.0, 570.0, 43.0, Align::Left);
        ui.rect(40.0, 800.0, 1010.0, 106.0, alpha(looks::tab_back(), 0.6));
        let Some((cur, ch)) = self.chart() else { return };
        let msd = |s| crate::library::msd_at(&ch.msd, self.rate, s);
        ui.text_ex(&format!("{:.2}", msd(0)), 152.0, 624.0, 64.0, crate::game::color_by_msd(msd(0)), Align::Center, None, false);
        let r = ch.radar;
        for (i, (name, v)) in [("Notes", r.notes), ("Jumps", r.jumps), ("Hands", r.hands), ("Holds", r.holds), ("Mines", r.mines)].iter().enumerate() {
            let y = 673.0 + i as f32 * 29.0;
            ui.text_ex(&format!("{name}:"), 52.0, y, 26.5, TEXT, Align::Left, None, false);
            ui.text_ex(&v.to_string(), 256.0, y, 26.5, TEXT, Align::Right, None, false);
        }
        for (i, s) in top_skills(&ch.msd, self.rate).into_iter().enumerate() {
            ui.text_ex(SKILLSETS[s], 292.0, 626.0 + i as f32 * 67.0, 32.0, TEXT, Align::Left, None, false);
        }
        if let Some(cd) = self.dans.chart(&ch.key, self.rate) {
            self.chart_dan_block(&cd, (560.0, 644.0, 330.0), 84.0, (32.0, 22.0), c);
        }
        if let Some(t) = cdtitle {
            let k = (170.0 / t.width().max(1.0)).min(120.0 / t.height().max(1.0)).min(2.25);
            let (w, h) = (t.width() * k, t.height() * k);
            ui.image(t, 960.0 - w / 2.0, 515.0 - h / 2.0, w, h, WHITE);
        }
        let (lo, hi) = cur.song.timing.min_max_bpm();
        let len = ch.length / self.rate;
        let bpm = bpm_text(lo * self.rate, hi * self.rate);
        ui.text_ex(&bpm, 1034.0, 823.0, 27.0, bpm_color(hi * self.rate), Align::Right, None, false);
        ui.text_ex("BPM", 1034.0 - ui.measure(&bpm, 27.0, false) - 10.0, 823.0, 27.0, TEXT, Align::Right, None, false);
        ui.text_ex(&length_text(len), 1034.0, 870.0, 63.0, length_color(len), Align::Right, None, false);
        if let Some(s) = self.scores.pb_at(&ch.key, self.rate).or_else(|| self.scores.best(&ch.key)) {
            let (_, g) = crate::judge::grade(s.wife_j4, self.cfg.prefs.use_mid_grades);
            ui.text_ex(g, 60.0, 853.0, 60.0, looks::grade_color(g), Align::Left, Some(170.0), false);
            ui.text_ex(&format!("{} ({})", percent_text(s.wife_j4), ui::rate_text(s.rate)), 250.0, 838.0, 32.0, TEXT, Align::Left, None, false);
            ui.text_ex(s.datetime.get(..10).unwrap_or(""), 250.0, 875.0, 23.0, TEXT, Align::Left, None, false);
        }
    }

    /// The rate, a button: left click up, right click down, wheel both ways.
    fn rate_text(&self, t: &str, x: f32, y: f32, size: f32, align: Align) {
        let ui = &self.ui;
        ui.text_ex(t, x, y, size, TEXT, align, None, false);
        let w = ui.measure(t, size, false);
        let left = if align == Align::Right { x - w } else { x };
        if ui.hover(left - 6.0, y - size / 2.0, w + 12.0, size) {
            let by = if is_mouse_button_pressed(MouseButton::Left) {
                1.0
            } else if is_mouse_button_pressed(MouseButton::Right) {
                -1.0
            } else if mouse_wheel().1 != 0.0 {
                mouse_wheel().1.signum()
            } else {
                return;
            };
            self.rate_req.set(Some(self.rate + 0.05 * by));
        }
    }

    /// The density graph with its average line.
    fn density(&self, ch: &ChartInfo, (x, y, w, h): (f32, f32, f32, f32), bar: Color) {
        let ui = &self.ui;
        let nps = ch.density.nps(self.rate.max(0.05));
        let peak = nps.iter().map(|&v| v as f32).fold(1.0, f32::max);
        let bw = w / nps.len().max(1) as f32;
        for (i, &v) in nps.iter().enumerate() {
            let bh = v as f32 / peak * h;
            ui.rect(x + i as f32 * bw, y + h - bh, bw + 0.3, bh, bar);
        }
        ui.text_ex(&format!("{:.1}nps", peak * 2.0), x + 3.0, y + 10.0, 18.0, ui::hex(0xcc2929), Align::Left, None, false);
        ui.rect(x, y + 20.0, w, 2.0, alpha(ui::hex(0xcc2929), 0.8));
    }

    fn td_msd(&self) {
        let ui = &self.ui;
        ui.rect(22.0, 101.0, 1070.0, 805.0, alpha(looks::tab_back(), 0.6));
        ui.rect(22.0, 101.0, 1070.0, 33.0, alpha(looks::frames(), 0.5));
        ui.text_ex(&format!("MSD Breakdown (Calc v{})", crate::minacalc::CALC_VERSION), 34.0, 111.0, 32.0, TEXT, Align::Left, None, false);
        let Some((cur, ch)) = self.chart() else { return };
        let chart = &cur.song.charts[ch.index];
        ui.text_ex(&cur.song.title, 46.0, 172.0, 60.0, ui.accent, Align::Left, Some(880.0), false);
        let style = chart.steps_type.split('-').map(capital).collect::<Vec<_>>().join(" ");
        ui.text_ex(&format!("{style} {} {}", chart.difficulty, chart.meter), 46.0, 233.0, 27.0, ui.accent, Align::Left, Some(370.0), false);
        let len = (ch.length / self.rate).max(0.1);
        ui.text_ex(&format!("{:.2} Average NPS", ch.notes as f32 / len), 436.0, 233.0, 27.0, TEXT, Align::Left, None, false);
        self.density(ch, (44.0, 267.0, 672.0, 94.0), alpha(WHITE, 0.55));
        self.rate_text(&format!("{}x", trim(self.rate)), 716.0, 379.0, 32.0, Align::Right);
        for (i, name) in SKILLSETS.iter().enumerate() {
            let (y, v) = (407.0 + i as f32 * 64.3, crate::library::msd_at(&ch.msd, self.rate, i));
            let name = if i == 0 { "Overall" } else { name };
            ui.text_ex(&format!("{name}:"), 46.0, y, 58.0, if i == 0 { ui.accent } else { TEXT }, Align::Left, Some(350.0), false);
            ui.text_ex(&format!("{v:.2}"), 558.0, y, 58.0, crate::game::color_by_msd(v), Align::Right, None, false);
        }
    }

    fn td_search(&self) {
        let ui = &self.ui;
        let l = |k, d| self.lang.get("TabSearch", k, d);
        for (i, t) in [l("ExplainStart", "Start to lock search results."), l("ExplainBack", "Escape to cancel search."), l("ExplainDelete", "Delete resets search query.")].iter().enumerate() {
            ui.text_ex(t, 68.0, 226.0 + i as f32 * 56.0, 46.0, TEXT, Align::Left, None, false);
        }
        let (head, color) = if self.search_typing || self.search.is_empty() { (l("Active", "Search Active"), ui::hex(0x66cc66)) } else { (l("Complete", "Search Complete"), ui::hex(0xff9999)) };
        ui.text_ex(&format!("{head}:"), 558.0, 466.0, 72.0, color, Align::Center, None, false);
        ui.rect(30.0, 518.0, 1056.0, 98.0, alpha(WHITE, 0.08));
        ui.text_ex(&self.search.fields[0], 558.0, 567.0, 60.0, TEXT, Align::Center, Some(1030.0), false);
        let mut y = 670.0;
        for t in [l("ExplainSuperSearch", "Type \"artist=\" to search for a specific artist.\nYou may also search by: title=, subtitle=, author=, or group=\nSearch for multiple fields by separating with \";\"")] {
            for line in t.lines() {
                ui.text_ex(line, 68.0, y, 29.0, TEXT, Align::Left, Some(1000.0), false);
                y += 33.0;
            }
        }
        let (n, all) = self.matches();
        ui.text_ex(&format!("{n}/{all}"), 558.0, 640.0, 27.0, TEXT, Align::Center, None, false);
    }

    fn td_filters(&self, acts: &mut Vec<Act>) {
        let ui = &self.ui;
        let l = |k, d| self.lang.get("TabFilter", k, d);
        ui.rect(22.0, 101.0, 900.0, sm(350.0), alpha(looks::tab_back(), 0.6));
        ui.rect(22.0, 101.0, 900.0, 45.0, alpha(looks::frames(), 0.5));
        ui.text_ex(l("Title", "Filters"), 34.0, 126.0, 32.0, TEXT, Align::Left, None, false);
        for (i, t) in [l("ExplainStartInput", "Left click on the filter value to set it."), l("ExplainCancelInput", "Right click/Start/Back to cancel input."), l("ExplainGrey", "Greyed out values are inactive."), l("ExplainBounds", "Using both bounds creates a range.")].iter().enumerate() {
            ui.text_ex(t, 46.0, 165.0 + i as f32 * 45.0, 32.4, TEXT, Align::Left, None, false);
        }
        for (i, name) in filter::ROWS.iter().enumerate() {
            let y = 454.0 + i as f32 * 44.7;
            ui.text_ex(name, 46.0, y, 37.8, TEXT, Align::Left, None, false);
            for b in 0..2 {
                let (w, x) = if i < 8 { (43.0, 320.0 + b as f32 * 55.0) } else { (64.0, 320.0 + b as f32 * 78.0) };
                let editing = matches!(&self.tabs.editing, Some((r, c, _)) if (*r, *c) == (i, b));
                ui.rect(x, y - 20.0, w, 40.0, if editing { ui::hex(0x2d194c) } else { ui::hex(0x000000) });
                let on = self.filters.range[i][b] > 0.0 || editing;
                ui.text_ex(&self.filter_text(i, b), x + w - 5.0, y, 37.8, if on { TEXT } else { ui::hex(0x666666) }, Align::Right, Some(w - 8.0), false);
                if ui.clicked(x, y - 20.0, w, 40.0) {
                    acts.push(Act::Filter(FilterAct::Edit(i, b)));
                }
            }
        }
        let choices = self.filter_choices(l("AND", "ALL"), l("OR", "ANY"), l("HighestOnly", "Highest Skill Only"), l("HighestDifficultyOnly", "Highest Diff Only"));
        for (i, (t, left, right)) in choices.into_iter().enumerate() {
            let y = 494.0 + i as f32 * 44.7;
            let off = (i == 3 || i == 4) && self.filters.all;
            if ui.link(&t, 494.0, y, 37.8, if off { alpha(WHITE, 0.2) } else { ui.accent }, Align::Left, Some(410.0), false) {
                acts.push(Act::Filter(left));
            }
            if is_mouse_button_pressed(MouseButton::Right) && ui.hover(490.0, y - 20.0, 410.0, 40.0) {
                acts.push(Act::Filter(right));
            }
        }
        let (n, all) = self.matches();
        ui.text_ex(&format!("{}: {n}/{all}", l("Matches", "Matches")), 494.0, 806.7, 37.8, TEXT, Align::Left, None, false);
        if ui.link(l("Reset", "Reset"), 556.0, 850.0, 37.8, ui.accent, Align::Left, None, false) {
            acts.push(Act::Filter(FilterAct::Reset));
        }
    }

    // ------------------------------------------------------------ Rebirth

    fn rebirth(&self, banner: Option<&Texture2D>, cdtitle: Option<&Texture2D>, avatar: Option<&Texture2D>, acts: &mut Vec<Act>) {
        let ui = &self.ui;
        let (x, w) = self.side_box();
        ui.rect(x, 109.0, w, 971.0, alpha(ui::hex(0x111111), 0.75));
        match banner {
            Some(t) => ui.image_cover(t, x, 109.0, w, 243.0, WHITE),
            None => ui.rect(x, 109.0, w, 243.0, BLACK),
        }
        ui.rect(x, 352.0, w, 114.0, alpha(ui::hex(0x111111), 0.75));
        ui.rect(x, 464.0, w, 2.0, alpha(ui::hex(0x999999), 0.6));
        let tx = x + 12.0;
        if let Some((c, ch)) = self.chart() {
            let s = &c.song;
            let max = Some(w - 120.0);
            ui.text_ex(&format!("{} - {}", s.title, if s.artist.is_empty() { "Unknown artist" } else { &s.artist }), tx, 369.0, 28.0, TEXT, Align::Left, max, false);
            let sub = if s.subtitle.is_empty() { self.current_song_index().map_or(String::new(), |i| self.lib.songs[i].pack.clone()) } else { s.subtitle.clone() };
            ui.text_ex(&sub, tx, 406.0, 28.0, TEXT, Align::Left, max, false);
            let len = ch.length / self.rate;
            let (lo, hi) = s.timing.min_max_bpm();
            let mut at = tx;
            for (label, value, color) in [("LENGTH", length_text(len), length_color(len)), ("BPM", bpm_text(lo * self.rate, hi * self.rate), bpm_color(hi * self.rate))] {
                ui.text_ex(label, at, 447.0, 26.0, TEXT, Align::Left, None, false);
                at += ui.measure(label, 26.0, false) + 8.0;
                ui.text_ex(&value, at, 447.0, 26.0, color, Align::Left, None, false);
                at += ui.measure(&value, 26.0, false) + 24.0;
            }
            self.rate_text(&format!("{}x", two(self.rate)), at, 447.0, 26.0, Align::Left);
            // the charts' chips, to the left from the right edge
            let n = c.charts.len().min(6);
            for (k, info) in c.charts.iter().enumerate().take(n) {
                let chart = &s.charts[info.index];
                let (cw, cx) = (72.0, x + w - 18.0 - (n - k) as f32 * 78.0);
                let on = Some(k) == self.chart_slot();
                ui.rect(cx - 2.0, 381.0, cw + 4.0, 52.0, if on { WHITE } else { alpha(WHITE, 0.15) });
                ui.rect(cx, 383.0, cw, 48.0, diff_color(&chart.difficulty));
                let keys = crate::style::Style::for_steps_type(&chart.steps_type).map_or("4K", |s| s.keymode);
                ui.text_ex(keys, cx + cw / 2.0, 396.0, 23.0, TEXT, Align::Center, None, false);
                ui.text_ex(&format!("{} {}", diff_short(&chart.difficulty), chart.meter), cx + cw / 2.0, 418.0, 23.0, TEXT, Align::Center, Some(cw - 6.0), false);
                if ui.clicked(cx, 381.0, cw, 52.0) {
                    self.chip_req.set(Some(k));
                }
            }
        }
        let p = Pane { x: x + 14.0, y: 540.0, w: w - 34.0, bottom: 1015.0, size: 24.0, row: 46.0, text: TEXT, accent: WHITE };
        match self.tabs.tab {
            Tab::Scores => self.score_tab(p, 490.0, acts),
            Tab::Profile => self.profile_tab(p, 490.0, Some(avatar), acts),
            Tab::Goals => self.goal_tab(p, 490.0, acts),
            Tab::Playlists => self.playlist_tab(p, 490.0, acts),
            Tab::Tags => self.tag_tab(p, 490.0, acts),
            _ => self.rebirth_general(x, w, cdtitle),
        }
        ui.rect(x, 1024.0, w, 56.0, alpha(ui::hex(0x111111), 0.75));
        let tw = w / REBIRTH.len() as f32;
        for (i, (name, tab)) in REBIRTH.iter().enumerate() {
            let cx = x + (i as f32 + 0.5) * tw;
            if ui.link(name, cx, 1052.0, 28.7, TEXT, Align::Center, Some(tw - 6.0), *tab == self.tabs.tab) {
                acts.push(Act::Tab(*tab));
            }
            if *tab == self.tabs.tab {
                ui.rect(cx - 45.0, 1071.0, 90.0, 2.0, WHITE);
            }
        }
    }

    fn rebirth_general(&self, x: f32, w: f32, cdtitle: Option<&Texture2D>) {
        let ui = &self.ui;
        let Some((_, ch)) = self.chart() else { return };
        let k = w / 780.0;
        let msd = |s| crate::library::msd_at(&ch.msd, self.rate, s);
        ui.text_ex(&format!("{:.2}", msd(0)), x + 116.0 * k, 523.0, 43.0, crate::game::color_by_msd(msd(0)), Align::Center, None, false);
        if let Some(t) = cdtitle {
            let f = (110.0 / t.width().max(1.0)).min(105.0 / t.height().max(1.0)).min(1.5);
            let (cw, chh) = (t.width() * f, t.height() * f);
            ui.image(t, x + 285.0 * k - cw / 2.0, 548.0 - chh / 2.0, cw, chh, WHITE);
        }
        let r = ch.radar;
        for (i, (name, v)) in [("Notes", r.notes), ("Jumps", r.jumps), ("Hands", r.hands), ("Holds", r.holds), ("Rolls", r.rolls), ("Mines", r.mines)].iter().enumerate() {
            let y = 644.0 + i as f32 * 41.6;
            ui.text_ex(&format!("{name}:"), x + 12.0, y, 30.0, TEXT, Align::Left, None, false);
            ui.text_ex(&v.to_string(), x + 170.0 * k, y, 30.0, TEXT, Align::Right, None, false);
        }
        for (i, s) in top_skills(&ch.msd, self.rate).into_iter().enumerate() {
            ui.text_ex(SKILLSETS[s], x + 206.0 * k, 644.0 + i as f32 * 41.6, 30.0, TEXT, Align::Left, None, false);
        }
        if let Some(cd) = self.dans.chart(&ch.key, self.rate) {
            self.chart_dan_block(&cd, (x + 206.0 * k, 822.0, 172.0 * k), 60.0, (26.0, 19.0), TEXT);
        }
        ui.rect(x + 386.0 * k, 506.0, 3.0, 370.0, WHITE);
        let right = x + 712.0 * k;
        let len = (ch.length / self.rate).max(0.1);
        ui.text_ex("Average NPS:", x + 451.0 * k, 560.0, 28.0, TEXT, Align::Left, None, false);
        ui.text_ex(&format!("{:.2}", ch.notes as f32 / len), right, 560.0, 28.0, TEXT, Align::Right, None, false);
        for (i, name) in SKILLSETS.iter().enumerate().skip(1) {
            let y = 560.0 + i as f32 * 41.6;
            ui.text_ex(&format!("{name}:"), x + 451.0 * k, y, 28.0, TEXT, Align::Left, None, false);
            ui.text_ex(&format!("{:.2}", msd(i)), right, y, 28.0, crate::game::color_by_msd(msd(i)), Align::Right, None, false);
        }
        ui.rect(x + 12.0, 891.0, w - 30.0, 3.0, WHITE);
        self.density(ch, (x + 12.0, 902.0, w - 30.0, 110.0), alpha(WHITE, 0.45));
    }

    /// The chart's dan as comp's song panel shows it: the badge, then
    /// "7th+ dan" over "Stream (7.23)". `(x, centre y, width)`.
    fn chart_dan_block(&self, cd: &crate::dans::ChartDan, (x, y, w): (f32, f32, f32), badge_h: f32, (name, sub): (f32, f32), c: Color) {
        let ui = &self.ui;
        let mut tx = x;
        if let Some(t) = self.frame_badges.get(&self.dans.badge(cd)) {
            let bw = badge_h * t.width() / t.height().max(1.0);
            ui.image(&t, x, y - badge_h / 2.0, bw, badge_h, WHITE);
            tx += bw + 10.0;
        }
        let room = Some((x + w - tx).max(1.0));
        ui.text_ex(&format!("{} dan", crate::dans::name(cd)), tx, y - sub * 0.75, name, c, Align::Left, room, false);
        ui.text_ex(&crate::dans::detail(cd), tx, y + name * 0.6, sub, DIM, Align::Left, room, false);
    }

    /// The side panel's left edge and width in Rebirth's layout.
    pub(super) fn side_box(&self) -> (f32, f32) {
        let w = self.ui.w();
        let side = 786.0 * (w / 1920.0).min(1.0);
        (w - side, side)
    }

    // ------------------------------------------------------------ the lists

    /// "1-10/24", and the mouse wheel over the list turns its pages.
    fn pager(&self, p: &Pane, rows: usize, n: usize, y: f32, acts: &mut Vec<Act>) -> usize {
        let ui = &self.ui;
        let last = n.saturating_sub(1) / rows.max(1);
        let page = self.tabs.page.min(last);
        let first = page * rows;
        let shown = if n == 0 { "0-0/0".to_string() } else { format!("{}-{}/{n}", first + 1, (first + rows).min(n)) };
        ui.text_ex(&shown, p.right(), y, p.size * 0.85, p.text, Align::Right, None, false);
        if ui.hover(p.x - 10.0, p.y - 60.0, p.w + 20.0, p.bottom - p.y + 60.0) {
            let t = mouse_wheel().1;
            if t > 0.0 && page > 0 {
                acts.push(Act::Page(page - 1));
            } else if t < 0.0 && page < last {
                acts.push(Act::Page(page + 1));
            }
        }
        first
    }

    /// The choices over a list, spread from the left.
    fn choices(&self, p: &Pane, y: f32, names: Vec<(String, bool, Act)>, acts: &mut Vec<Act>) {
        let ui = &self.ui;
        let w = p.w / names.len().max(1) as f32;
        for (i, (name, on, act)) in names.into_iter().enumerate() {
            let cx = p.x + (i as f32 + 0.5) * w;
            if on {
                ui.rect(cx - w / 2.0 + 3.0, y - p.size * 0.7, w - 6.0, p.size * 1.4, alpha(looks::frames(), 0.8));
            }
            if ui.link(&name, cx, y, p.size, p.accent, Align::Center, Some(w - 10.0), on) {
                acts.push(act);
            }
        }
    }

    fn score_tab(&self, p: Pane, head: f32, acts: &mut Vec<Act>) {
        let ui = &self.ui;
        let t = &self.tabs;
        let mut names = vec![("Local".to_string(), !t.online, Act::Online(false)), ("Online".to_string(), t.online, Act::Online(true))];
        if t.online {
            names.push((if t.this_rate { "Current Rate" } else { "All Rates" }.into(), false, Act::ThisRate(!t.this_rate)));
        }
        self.choices(&Pane { w: p.w * 0.55, ..p }, head, names, acts);
        let Some(key) = self.chart_key() else {
            ui.text_ex("No Chart Selected", p.x + p.w / 2.0, p.y + 120.0, p.size * 1.3, p.text, Align::Center, None, false);
            return;
        };
        if t.online {
            return self.online_scores(p, head, &key, acts);
        }
        let mut all: Vec<&crate::scores::Score> = self.scores.for_chart(&key).iter().collect();
        if all.is_empty() {
            ui.text_ex(self.lang.get("TabScore", "NoScores", "No local scores recorded"), p.x + p.w / 2.0, p.y + 60.0, p.size * 1.3, p.text, Align::Center, None, false);
            return;
        }
        // this rate's first, best first
        all.sort_by(|a, b| crate::scores::same_rate(b.rate, self.rate).cmp(&crate::scores::same_rate(a.rate, self.rate)).then(b.rate.total_cmp(&a.rate)).then(b.wife_j4.total_cmp(&a.wife_j4)));
        let sel = t.score.min(all.len() - 1);
        let s = all[sel];
        // the chosen score in full
        let (_, g) = crate::judge::grade(s.wife_j4, self.cfg.prefs.use_mid_grades);
        let z = p.size;
        let mut y = p.y + z * 0.5;
        ui.text_ex(g, p.x, y, z * 1.9, looks::grade_color(g), Align::Left, Some(z * 5.0), false);
        ui.text_ex(&percent_text(s.wife), p.x + z * 5.5, y - z * 0.45, z * 1.15, p.text, Align::Left, None, false);
        let ssr = s.overall.unwrap_or(0.0);
        ui.text_ex(&format!("{ssr:.2}"), p.x + z * 11.0, y - z * 0.45, z * 1.15, crate::game::color_by_msd(ssr), Align::Left, None, false);
        ui.text_ex(&format!("{}  ·  {}", ui::rate_text(s.rate), judge_name(s.judge_scale)), p.x + z * 5.5, y + z * 0.75, z * 0.9, p.text, Align::Left, None, false);
        y += z * 2.3;
        let names = ["Marvelous", "Perfect", "Great", "Good", "Bad", "Miss"];
        for (i, name) in names.iter().enumerate() {
            ui.text_ex(name, p.x, y, z, ui::judge_color(i), Align::Left, None, false);
            ui.text_ex(&s.tns[i].to_string(), p.x + z * 8.0, y, z, p.text, Align::Right, None, false);
            y += z * 1.25;
        }
        for (name, v) in [("OK", s.held), ("NG", s.let_go)] {
            ui.text_ex(name, p.x, y, z, if name == "OK" { ui::judge_color(1) } else { ui::judge_color(5) }, Align::Left, None, false);
            ui.text_ex(&v.to_string(), p.x + z * 8.0, y, z, p.text, Align::Right, None, false);
            y += z * 1.25;
        }
        let breaks = s.tns[3] + s.tns[4] + s.tns[5];
        for l in [format!("Mods: {}", s.modifiers), format!("Max Combo: {}", s.max_combo), format!("Combo Breaks: {breaks}"), format!("Date Achieved: {}", s.datetime.get(..16).unwrap_or(&s.datetime))] {
            ui.text_ex(&l, p.x, y + z * 0.3, z * 0.85, p.text, Align::Left, Some(p.w * 0.46), false);
            y += z * 1.1;
        }
        if ui.link(self.lang.get("TabScore", "ShowReplay", "View Replay"), p.x, y + z * 0.5, z, p.accent, Align::Left, None, false) {
            acts.push(Act::Watch(s.key.clone()));
        }
        // the rest to pick from
        let l = Pane { x: p.x + p.w * 0.52, w: p.w * 0.48, ..p };
        let rows = l.rows();
        let first = self.pager(&l, rows, all.len(), head, acts);
        for (i, s) in all.iter().enumerate().skip(first).take(rows) {
            let y = l.at(i - first);
            let (_, g) = crate::judge::grade(s.wife_j4, self.cfg.prefs.use_mid_grades);
            if i == sel {
                ui.rect(l.x - 6.0, y - l.row / 2.0, l.w + 12.0, l.row - 2.0, alpha(WHITE, 0.14));
            }
            ui.text_ex(&ui::rate_text(s.rate), l.x, y, z, p.text, Align::Left, None, false);
            ui.text_ex(&percent_text(s.wife_j4), l.x + z * 3.0, y, z, looks::grade_color(g), Align::Left, Some(z * 4.2), false);
            let v = s.overall.unwrap_or(0.0);
            ui.text_ex(&format!("{v:.2}"), l.x + z * 8.0, y, z, crate::game::color_by_msd(v), Align::Left, None, false);
            ui.text_ex(s.datetime.get(..10).unwrap_or(""), l.right(), y, z * 0.8, p.text, Align::Right, Some((l.w - z * 10.8).max(40.0)), false);
            if ui.clicked(l.x - 6.0, y - l.row / 2.0, l.w + 12.0, l.row) {
                acts.push(Act::Score(i));
            }
        }
    }

    fn online_scores(&self, p: Pane, head: f32, key: &str, acts: &mut Vec<Act>) {
        let ui = &self.ui;
        let note = |t: &str| ui.text_ex(t, p.x + p.w / 2.0, p.y + 60.0, p.size * 1.3, p.text, Align::Center, Some(p.w), false);
        if !self.online.cfg().enabled {
            return note("Online is turned off in the settings");
        }
        if self.online.state.lock().unwrap().session.is_none() {
            return note(self.lang.get("NestedScores", "LoginToView", "Login to view scores"));
        }
        let Some(board) = self.online.board(key) else {
            return note(if self.online.board_failed(key) { "This chart isn't ranked" } else { self.lang.get("NestedScores", "RetrievingScores", "Retrieving scores...") });
        };
        let list: Vec<_> = board.iter().filter(|s| !self.tabs.this_rate || (s.rate - self.rate).abs() < 0.005).collect();
        if list.is_empty() {
            return note(self.lang.get("NestedScores", "NoScoresFound", "No scores found online..."));
        }
        let rows = p.rows();
        let first = self.pager(&p, rows, list.len(), head, acts);
        let z = p.size;
        for (i, s) in list.iter().enumerate().skip(first).take(rows) {
            let y = p.at(i - first);
            ui.rect(p.x - 6.0, y - p.row / 2.0, p.w + 12.0, p.row - 2.0, alpha(WHITE, 0.05));
            ui.text_ex(&format!("{}.", i + 1), p.x, y, z, p.text, Align::Left, None, false);
            ui.text_ex(&s.username, p.x + z * 2.0, y - z * 0.45, z, p.text, Align::Left, Some(p.w * 0.35), false);
            ui.text_ex(&format!("{:.2}  ·  {}", s.overall, ui::rate_text(s.rate)), p.x + z * 2.0, y + z * 0.45, z * 0.75, crate::game::color_by_msd(s.overall), Align::Left, None, false);
            let (_, g) = crate::judge::grade(s.wife, false);
            ui.text_ex(&percent_text(s.wife), p.right(), y - z * 0.45, z, looks::grade_color(g), Align::Right, None, false);
            let t = s.tns;
            ui.text_ex(&format!("{} | {} | {} | {} | {} | {} x{}", t[0], t[1], t[2], t[3], t[4], t[5], s.max_combo), p.right(), y + z * 0.45, z * 0.75, p.text, Align::Right, Some(p.w * 0.55), false);
        }
    }

    fn profile_tab(&self, p: Pane, head: f32, avatar: Option<Option<&Texture2D>>, acts: &mut Vec<Act>) {
        let ui = &self.ui;
        let rebirth = avatar.is_some();
        let mut names = vec![("Overall".to_string(), self.tabs.profile == ProfileList::Ratings, Act::Profile(ProfileList::Ratings))];
        names.extend((1..8).map(|i| (SKILLSETS[i].to_string(), self.tabs.profile == ProfileList::Skill(i), Act::Profile(ProfileList::Skill(i)))));
        let lists = [("Percent", ProfileList::Percent), ("Recent", ProfileList::Recent), ("Top Scores", ProfileList::Skill(0))];
        let ratings: [f32; 8] = match &self.online.state.lock().unwrap().user {
            Fetch::Done(Some(u)) => u.ratings,
            _ => self.own_ratings(),
        };
        self.choices(&p, if rebirth { head } else { head + 60.0 }, names, acts);
        if !rebirth {
            self.choices(&Pane { x: p.x + p.w * 0.3, w: p.w * 0.6, ..p }, head, lists.iter().map(|(n, l)| (n.to_string(), self.tabs.profile == *l, Act::Profile(*l))).collect(), acts);
        }
        if self.tabs.profile != ProfileList::Ratings {
            return self.top_scores(p, acts);
        }
        if !rebirth {
            for i in 1..8 {
                let y = 284.0 + (i - 1) as f32 * 73.7;
                ui.text_ex(&format!("{}:", SKILLSETS[i]), 146.0, y, 64.0, TEXT, Align::Left, None, false);
                ui.text_ex(&format!("{:.2}", ratings[i]), 774.0, y, 64.0, crate::game::color_by_msd(ratings[i]), Align::Right, None, false);
            }
            for (name, x, y, act) in [("Asset Settings", 58.0, 790.0, Act::Go(Screen::Assets)), ("Stats", 310.0, 790.0, Act::Go(Screen::Stats)), ("Dans", 430.0, 790.0, Act::Go(Screen::Dans)), ("Upload All Scores", 58.0, 838.0, Act::Upload), ("Profiles", 372.0, 838.0, Act::Go(Screen::Options(options::Page::Profiles)))] {
                if ui.link(name, x, y, 34.0, p.accent, Align::Left, None, false) {
                    acts.push(act);
                }
            }
            return;
        }
        let pr = &self.cfg.profile;
        if let Some(Some(t)) = avatar {
            ui.image_cover(t, p.x + 6.0, 550.0, 110.0, 110.0, WHITE);
        }
        let tx = p.x + 122.0;
        ui.text_ex(&self.player().0, tx, 560.0, 25.0, p.text, Align::Left, Some(250.0), false);
        let (_, songs) = self.matches();
        let mut lines = vec![format!("{songs} songs loaded"), format!("{} packs loaded", self.lib.packs.len()), judge_name(self.cfg.prefs.timing_window_scale), String::new(), "Top 3 Played Skillsets".into()];
        lines.extend(self.top_played().iter().map(|(s, n)| format!("{} ({n})", SKILLSETS[*s])));
        for (i, l) in lines.iter().enumerate() {
            ui.text_ex(l, tx, 619.0 + i as f32 * 26.0, 21.0, p.text, Align::Left, Some(280.0), false);
        }
        let rx = p.x + p.w * 0.53;
        ui.text_ex("Player Ratings:", rx, 560.0, 25.0, p.text, Align::Left, None, false);
        for i in 0..8 {
            let y = 596.0 + i as f32 * 51.0;
            ui.text_ex(&format!("{}:", if i == 0 { "Overall" } else { SKILLSETS[i] }), rx, y, 22.0, p.text, Align::Left, None, false);
            ui.text_ex(&format!("{:.2}", ratings[i]), rx, y + 25.0, 22.0, crate::game::color_by_msd(ratings[i]), Align::Left, None, false);
        }
        for (i, (name, act)) in [("Upload all scores", Act::Upload), (pr.display_name.as_str(), Act::Go(Screen::Options(options::Page::Profiles))), ("View Top Scores", Act::Profile(ProfileList::Skill(0))), ("View Recent Scores", Act::Profile(ProfileList::Recent)), ("View By Top Percent", Act::Profile(ProfileList::Percent))].into_iter().enumerate() {
            let name = if i == 1 { "Profiles" } else { name };
            if ui.link(name, p.x + 6.0, 882.0 + i as f32 * 30.0, 25.0, p.accent, Align::Left, Some(330.0), false) {
                acts.push(act);
            }
        }
    }

    /// The player's skillset ratings from their scores (Profile's
    /// CalcPlayerRating): overall as the game saved it.
    fn own_ratings(&self) -> [f32; 8] {
        let mut out = self.stats.data().map_or([0.0; 8], |d| d.rating);
        if let Some(r) = self.cfg.profile.player_rating {
            out[0] = r;
        }
        out
    }

    /// The three skillsets most of the plays were best at.
    fn top_played(&self) -> Vec<(usize, usize)> {
        let mut n = [0usize; 8];
        for s in self.scores.all() {
            if let Some(r) = &s.ssrs {
                if let Some(i) = (1..8).filter(|i| r[*i] > 0.0).max_by(|a, b| r[*a].total_cmp(&r[*b])) {
                    n[i] += 1;
                }
            }
        }
        let mut v: Vec<(usize, usize)> = n.into_iter().enumerate().filter(|x| x.1 > 0).collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        v.truncate(3);
        v
    }

    fn top_scores(&self, p: Pane, acts: &mut Vec<Act>) {
        let ui = &self.ui;
        let value = |s: &crate::scores::Score| match self.tabs.profile {
            ProfileList::Skill(i) => s.ssrs.map_or(if i == 0 { s.overall.unwrap_or(0.0) } else { 0.0 }, |r| r[i]),
            _ => s.overall.unwrap_or(0.0),
        };
        let mut all: Vec<&crate::scores::Score> = self.scores.all().filter(|s| s.valid).collect();
        match self.tabs.profile {
            ProfileList::Percent => all.sort_by(|a, b| b.wife_j4.total_cmp(&a.wife_j4)),
            ProfileList::Recent => all.sort_by(|a, b| b.datetime.cmp(&a.datetime)),
            _ => {
                all.retain(|s| value(s) > 0.0);
                all.sort_by(|a, b| value(b).total_cmp(&value(a)));
                // each chart's best only
                let mut seen = HashSet::new();
                all.retain(|s| seen.insert(s.chartkey.as_str()));
            }
        }
        let rows = p.rows();
        let first = self.pager(&p, rows, all.len(), p.bottom + p.size * 0.6, acts);
        let z = p.size;
        if all.is_empty() {
            ui.text_ex("No Scores Saved", p.x + p.w / 2.0, p.y + 60.0, z * 1.3, p.text, Align::Center, None, false);
        }
        for (i, s) in all.iter().enumerate().skip(first).take(rows) {
            let y = p.at(i - first);
            let v = value(s);
            if ui.hover(p.x, y - p.row / 2.0, p.w, p.row) {
                ui.rect(p.x - 6.0, y - p.row / 2.0, p.w + 12.0, p.row, alpha(WHITE, 0.1));
            }
            ui.text_ex(&format!("{}.", i + 1), p.x, y, z * 0.9, p.text, Align::Left, None, false);
            ui.text_ex(&format!("{v:.2}"), p.x + z * 2.2, y, z, crate::game::color_by_msd(v), Align::Left, None, false);
            let (_, g) = crate::judge::grade(s.wife_j4, self.cfg.prefs.use_mid_grades);
            ui.text_ex(&percent_text(s.wife_j4), p.x + z * 5.2, y, z, looks::grade_color(g), Align::Left, Some(z * 4.2), false);
            ui.text_ex(&ui::rate_text(s.rate), p.x + z * 10.0, y, z, p.text, Align::Left, None, false);
            ui.text_ex(&s.song, p.x + z * 13.0, y, z, p.accent, Align::Left, Some((p.w - z * 13.0).max(60.0)), false);
            if ui.clicked(p.x, y - p.row / 2.0, p.w, p.row) {
                acts.push(Act::GoTo(s.chartkey.clone(), s.rate));
            }
        }
    }

    fn goal_tab(&self, p: Pane, head: f32, acts: &mut Vec<Act>) {
        let ui = &self.ui;
        let z = p.size;
        let l = |k, d| self.lang.get("TabGoals", k, d).to_string();
        let filter = [l("FilterAll", "All Goals"), l("FilterCompleted", "Completed"), l("FilterIncomplete", "Incomplete")];
        let right = Pane { x: p.x + p.w * 0.3, w: p.w * 0.5, ..p };
        self.choices(&right, head, vec![("New Goal".into(), false, Act::NewGoal), (filter[self.tabs.goals as usize].clone(), false, Act::GoalFilter)], acts);
        let goals: Vec<(usize, &crate::collections::Goal)> = self.col.goals().iter().enumerate().filter(|(_, g)| self.tabs.goals == 0 || (self.tabs.goals == 1) == g.achieved.is_some()).collect();
        let p = Pane { row: p.row * 1.5, ..p };
        let rows = p.rows();
        let first = self.pager(&p, rows, goals.len(), head, acts);
        if goals.is_empty() {
            ui.text_ex("Ctrl+G sets a goal on the selected chart", p.x + p.w / 2.0, p.y + 60.0, z, p.text, Align::Center, Some(p.w), false);
        }
        // a value: left click up, right click down
        let value = |t: &str, x: f32, y: f32, c: Color, act: &mut dyn FnMut(f32)| {
            let w = ui.measure(t, z, false);
            if ui.link(t, x, y, z, c, Align::Left, None, false) {
                act(1.0);
            } else if is_mouse_button_pressed(MouseButton::Right) && ui.hover(x - 4.0, y - z / 2.0, w + 8.0, z) {
                act(-1.0);
            }
        };
        for (k, (i, g)) in goals.iter().enumerate().skip(first).take(rows) {
            let (y, i) = (p.at(k - first), *i);
            let found = self.find_chart(&g.key);
            ui.rect(p.x - 6.0, y - p.row / 2.0, p.w + 12.0, p.row - 3.0, if g.achieved.is_some() { alpha(ui::hex(0x66cc66), 0.22) } else { alpha(WHITE, 0.05) });
            let (y1, y2) = (y - z * 0.6, y + z * 0.6);
            value(&g.priority.to_string(), p.x, y1, p.accent, &mut |d| acts.push(Act::Goal(i, GoalEdit::Priority(d as i32))));
            value(&ui::rate_text(g.rate), p.x + z * 1.5, y1, p.accent, &mut |d| acts.push(Act::Goal(i, GoalEdit::Rate(d * 0.05))));
            let (_, gr) = crate::judge::grade(g.percent / 100.0, false);
            value(&format!("{}%", trim4(g.percent)), p.x + z * 5.0, y1, looks::grade_color(gr), &mut |d| acts.push(Act::Goal(i, GoalEdit::Percent(d))));
            let title = found.map_or("(not installed)", |(si, _)| self.lib.songs[si].title());
            if ui.link(title, p.x + z * 9.5, y1, z, p.accent, Align::Left, Some(p.w - z * 13.5), false) {
                acts.push(Act::GoTo(g.key.clone(), g.rate));
            }
            if let Some((_, c)) = found {
                let v = c.msd_at(g.rate, 0);
                ui.text_ex(&format!("{v:.2}"), p.right(), y1, z, crate::game::color_by_msd(v), Align::Right, None, false);
            }
            let date = match &g.achieved {
                Some(d) => format!("Achieved: {d}"),
                None => format!("Assigned: {}", g.assigned),
            };
            ui.text_ex(&date, p.x, y2, z * 0.8, p.text, Align::Left, None, false);
            let best = self.scores.pb_at(&g.key, g.rate).map_or("Best: none".to_string(), |s| format!("Best: {}", percent_text(s.wife_j4)));
            ui.text_ex(&best, p.x + z * 9.5, y2, z * 0.8, p.text, Align::Left, None, false);
            if ui.link("Del", p.right(), y2, z * 0.8, ui::hex(0xff9999), Align::Right, None, false) {
                acts.push(Act::Goal(i, GoalEdit::Delete));
            }
        }
    }

    fn playlist_tab(&self, p: Pane, head: f32, acts: &mut Vec<Act>) {
        let ui = &self.ui;
        let z = p.size;
        let lists = self.col.playlists();
        let top = Pane { x: p.x + p.w * 0.25, w: p.w * 0.58, ..p };
        let open = self.tabs.playlist.filter(|i| *i < lists.len());
        let rows = p.rows();
        let mut names = match open {
            Some(i) => vec![("Back".into(), false, Act::OpenList(None)), ("Add Chart".into(), false, Act::AddToList(i)), ("List Only These".into(), false, Act::OnlyList(i)), ("Delete".into(), false, Act::DeleteList(i))],
            None => vec![("New Playlist".into(), false, Act::NewList)],
        };
        if self.only_charts.is_some() {
            names.push(("List All".into(), false, Act::AllCharts));
        }
        self.choices(&top, head, names, acts);
        let Some(li) = open else {
            let first = self.pager(&p, rows, lists.len(), head, acts);
            if lists.is_empty() {
                ui.text_ex(self.lang.get("TabPlaylists", "ExplainNewPlaylist", "Ctrl+P to add a new playlist"), p.x + p.w / 2.0, p.y + 60.0, z, p.text, Align::Center, None, false);
            }
            for (i, l) in lists.iter().enumerate().skip(first).take(rows) {
                let y = p.at(i - first);
                if ui.link(&l.name, p.x, y, z * 1.15, p.accent, Align::Left, Some(p.w * 0.5), false) {
                    acts.push(Act::OpenList(Some(i)));
                }
                ui.text_ex(&format!("{} charts", l.charts.len()), p.x + p.w * 0.55, y, z * 0.9, p.text, Align::Left, None, false);
                let msd: Vec<f32> = l.charts.iter().filter_map(|e| self.find_chart(&e.key).map(|c| c.1.msd_at(e.rate, 0))).collect();
                if !msd.is_empty() {
                    let avg = msd.iter().sum::<f32>() / msd.len() as f32;
                    ui.text_ex(&format!("{avg:.2}"), p.right(), y, z, crate::game::color_by_msd(avg), Align::Right, None, false);
                }
            }
            return;
        };
        let l = &lists[li];
        let first = self.pager(&p, rows, l.charts.len(), head, acts);
        ui.text_ex(&l.name, p.x, p.bottom + z * 0.6, z, p.text, Align::Left, Some(p.w * 0.6), false);
        for (i, e) in l.charts.iter().enumerate().skip(first).take(rows) {
            let y = p.at(i - first);
            ui.text_ex(&format!("{}.", i + 1), p.x, y, z * 0.9, p.text, Align::Left, None, false);
            let found = self.find_chart(&e.key);
            let title = found.map_or("(not installed)", |(si, _)| self.lib.songs[si].title());
            if ui.link(title, p.x + z * 2.0, y, z, p.accent, Align::Left, Some(p.w - z * 12.5), false) {
                acts.push(Act::GoTo(e.key.clone(), e.rate));
            }
            let rate = ui::rate_text(e.rate);
            let rx = p.right() - z * 9.8;
            if ui.link(&rate, rx, y, z, p.text, Align::Left, None, false) {
                acts.push(Act::ListEntry(li, i, 0.05));
            } else if is_mouse_button_pressed(MouseButton::Right) && ui.hover(rx, y - z / 2.0, z * 2.5, z) {
                acts.push(Act::ListEntry(li, i, -0.05));
            }
            if let Some((_, c)) = found {
                let v = c.msd_at(e.rate, 0);
                ui.text_ex(&format!("{v:.2}"), p.right() - z * 6.4, y, z, crate::game::color_by_msd(v), Align::Left, None, false);
                ui.text_ex(diff_short(&c.difficulty), p.right() - z * 3.2, y, z, diff_color(&c.difficulty), Align::Left, None, false);
            }
            if ui.link("Del", p.right(), y, z * 0.8, ui::hex(0xff9999), Align::Right, None, false) {
                acts.push(Act::DropEntry(li, i));
            }
        }
    }

    fn tag_tab(&self, p: Pane, head: f32, acts: &mut Vec<Act>) {
        let ui = &self.ui;
        let z = p.size;
        let m = self.tabs.tags;
        let names = [("Assign", TagMode::Assign), ("Require Tag", TagMode::Need), ("Hide Tag", TagMode::Hide), ("Remove Tag", TagMode::Delete)];
        let mut names: Vec<(String, bool, Act)> = names.iter().map(|(n, t)| (n.to_string(), *t == m, Act::Tags(*t))).collect();
        names.push(("New".into(), false, Act::NewTag));
        names.push(("Reset".into(), false, Act::ResetTags));
        let y = if self.ui.look.kind == Kind::TilDeath { head + 60.0 } else { head };
        self.choices(&p, y, names, acts);
        let key = self.chart_key();
        let rows = p.rows();
        // two columns
        let tags: Vec<(&String, usize)> = self.col.tags().iter().map(|(n, c)| (n, c.len())).collect();
        let first = self.pager(&p, rows * 2, tags.len(), p.bottom + z * 0.6, acts);
        if tags.is_empty() {
            ui.text_ex("Ctrl+T adds a new tag", p.x + p.w / 2.0, p.y + 60.0, z, p.text, Align::Center, None, false);
        }
        for (i, (name, n)) in tags.iter().enumerate().skip(first).take(rows * 2) {
            let k = i - first;
            let (x, y) = (p.x + (k / rows) as f32 * p.w / 2.0, p.at(k % rows));
            let on = match m {
                TagMode::Assign => key.as_ref().is_some_and(|k| self.col.has_tag(name, k)),
                TagMode::Need => self.tag_need.contains(name),
                TagMode::Hide => self.tag_hide.contains(name),
                TagMode::Delete => false,
            };
            let w = p.w / 2.0 - 10.0;
            ui.rect(x, y - p.row / 2.0 + 2.0, w, p.row - 6.0, alpha(WHITE, if on { 0.25 } else { 0.06 }));
            ui.text_ex(name, x + 10.0, y, z, p.accent, Align::Left, Some(w - 70.0), on);
            ui.text_ex(&n.to_string(), x + w - 10.0, y, z * 0.8, p.text, Align::Right, None, false);
            if ui.clicked(x, y - p.row / 2.0, w, p.row) {
                acts.push(Act::Tag(name.to_string()));
            }
        }
    }
}

// ------------------------------------------------------------ text

/// A rate without its trailing zeros, one decimal at least: "1.0", "1.05".
fn trim(r: f32) -> String {
    let t = two(r);
    t.strip_suffix('0').map(str::to_string).unwrap_or(t)
}

fn two(r: f32) -> String {
    format!("{r:.2}")
}

fn trim4(v: f32) -> String {
    let t = format!("{v:.4}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub(super) fn percent_text(wife: f32) -> String {
    let p = wife * 100.0;
    // past 99 the themes show more digits
    if p >= 99.0 { format!("{p:.4}%") } else { format!("{p:.2}%") }
}

pub(super) fn length_text(secs: f32) -> String {
    let s = secs.max(0.0) as i64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

pub(super) fn bpm_text(lo: f32, hi: f32) -> String {
    if (hi - lo).abs() < 0.5 { format!("{hi:.0}") } else { format!("{lo:.0}-{hi:.0}") }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

pub(super) fn judge_name(scale: f32) -> String {
    const SCALES: [f32; 9] = [1.5, 1.33, 1.16, 1.0, 0.84, 0.66, 0.5, 0.33, 0.2];
    let i = (0..9).min_by(|&a, &b| (SCALES[a] - scale).abs().total_cmp(&(SCALES[b] - scale).abs())).unwrap_or(3);
    if i == 8 { "Judge: Justice".into() } else { format!("Judge: {}", i + 1) }
}

/// The skillsets close to the hardest one (GetRelevantSkillsetsByMSDRank):
/// at most three, within a tenth of it.
fn top_skills(msd: &[[f32; 8]], rate: f32) -> Vec<usize> {
    let v = |s: usize| crate::library::msd_at(msd, rate, s);
    let mut s: Vec<usize> = (1..8).filter(|&s| v(s) > 0.0).collect();
    s.sort_by(|&a, &b| v(b).total_cmp(&v(a)));
    let top = s.first().map_or(0.0, |&s| v(s));
    s.retain(|&s| v(s) >= top * 0.9);
    s.truncate(3);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_counts_to_search() {
        assert_eq!(super::key_choices(&["dance-single", "dance-double", "dance-threepanel"]), [0, 3, 4, 8]);
        assert_eq!(super::key_choices(&["dance-single"]), [0, 4]);
    }

    #[test]
    fn texts_look_like_the_themes() {
        assert_eq!([trim(1.0), trim(1.05), trim(1.1)], ["1.0", "1.05", "1.1"]);
        assert_eq!([percent_text(0.93), percent_text(0.99955)], ["93.00%", "99.9550%"]);
        assert_eq!([trim4(93.0), trim4(99.9935)], ["93", "99.9935"]);
        assert_eq!((length_text(175.0), bpm_text(120.0, 180.0), judge_name(0.84)), ("02:55".into(), "120-180".into(), "Judge: 5".into()));
        let mut m = [0.0; 8];
        (m[1], m[2], m[7]) = (20.0, 19.0, 12.0);
        assert_eq!(top_skills(&vec![m; 14], 1.0), [1, 2]);
    }
}
