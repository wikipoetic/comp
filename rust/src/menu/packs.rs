//! The pack downloader: Rebirth's panel beside the wheel (comp's too) and
//! 'Til Death's full screen. Both are the same list, tags and downloads.

use super::*;
use crate::downloads::TagFilter;

/// Something a thread fetches.
type Fetched<T> = Arc<Mutex<Fetch<T>>>;
pub(super) type TagGroups = Vec<(String, Vec<String>)>;

/// One search's results so far.
#[derive(Default)]
struct Found {
    query: String,
    by_song: bool,
    filter: TagFilter,
    page: u32,
    found: u64,
    packs: Vec<PackInfo>,
    /// for a song search, the matching songs of each pack
    matches: Vec<Vec<String>>,
    loading: bool,
    error: Option<String>,
}

pub(super) struct Packs {
    query: String,
    /// what is typed is a song's name, not a pack's
    by_song: bool,
    /// when to search for what was typed
    search_at: Option<f64>,
    cursor: usize,
    /// the tags ticked; the search uses them once applied
    filter: TagFilter,
    applied: TagFilter,
    tag_page: usize,
    list: Arc<Mutex<Found>>,
    tags: Fetched<TagGroups>,
}

/// Any of the ticked tags, to start with.
fn any_tag() -> TagFilter {
    TagFilter { tags: Vec::new(), any: true }
}

impl Default for Packs {
    fn default() -> Self {
        Packs { query: String::new(), by_song: false, search_at: None, cursor: 0, filter: any_tag(), applied: any_tag(), tag_page: 0, list: Default::default(), tags: Default::default() }
    }
}

impl Packs {
    /// Every pack tag by kind; asked for once.
    pub(super) fn tag_groups(&self, base_url: &str) -> Fetch<TagGroups> {
        let mut t = self.tags.lock().unwrap();
        if matches!(*t, Fetch::Idle) {
            *t = Fetch::Loading;
            let (out, url) = (self.tags.clone(), base_url.to_string());
            std::thread::spawn(move || {
                let r = downloads::pack_tags(&url).map_or(Fetch::Failed, Fetch::Done);
                *out.lock().unwrap() = r;
            });
        }
        t.clone()
    }
}

/// How a pack stands: to get, here, or on its way.
enum Stand {
    New,
    Here,
    Coming(String),
}

impl App {
    /// Search EtternaOnline's packs on a thread (page 0 replaces, later
    /// pages append).
    fn search_packs(&mut self, page: u32) {
        let (q, filter, by_song) = (self.packs.query.clone(), self.packs.applied.clone(), self.packs.by_song);
        {
            let mut f = self.packs.list.lock().unwrap();
            if f.loading && f.query == q && f.page == page && f.filter == filter && f.by_song == by_song {
                return;
            }
            (f.loading, f.page, f.error) = (true, page, None);
            f.query.clone_from(&q);
            f.filter.clone_from(&filter);
            f.by_song = by_song;
        }
        let (prefs, out) = (self.dl.prefs().clone(), self.packs.list.clone());
        // the search's key mode, unless one is ticked here
        let keys = if filter.has_keys() { 0 } else { self.keys_wanted() };
        std::thread::spawn(move || {
            // with nothing typed, both list the most played packs
            let r = if by_song && !q.trim().is_empty() {
                downloads::search_songs(&prefs, &q, &filter, keys).map(|hits| {
                    let (packs, matches): (Vec<_>, Vec<_>) = hits.into_iter().unzip();
                    (packs.len() as u64, packs, matches)
                })
            } else {
                downloads::search_tagged(&prefs, &q, &filter, page, 45).map(|(found, packs)| (found, packs, Vec::new()))
            };
            let mut f = out.lock().unwrap();
            if f.query != q || f.page != page || f.filter != filter || f.by_song != by_song {
                return; // a newer search took over
            }
            f.loading = false;
            match r {
                Ok((found, packs, matches)) => {
                    f.found = found;
                    if page == 0 {
                        (f.packs, f.matches) = (packs, matches);
                    } else {
                        f.packs.extend(packs);
                    }
                }
                Err(e) => {
                    // what an older search found would pass for this one's
                    if page == 0 {
                        f.found = 0;
                        f.packs.clear();
                        f.matches.clear();
                    }
                    f.error = Some(format!("{e:#}"));
                }
            }
        });
    }

    /// Switch the search box between pack names and song names.
    fn search_by(&mut self, by_song: bool) {
        if self.packs.by_song == by_song {
            return;
        }
        self.packs.by_song = by_song;
        (self.packs.search_at, self.packs.cursor) = (None, 0);
        {
            let mut f = self.packs.list.lock().unwrap();
            f.found = 0;
            f.packs.clear();
            f.matches.clear();
        }
        self.search_packs(0);
    }

    fn stand(&self, p: &PackInfo, jobs: &[Arc<downloads::Job>]) -> Stand {
        if let Some(j) = jobs.iter().rev().find(|j| j.pack.id == p.id) {
            match j.state() {
                JobState::Queued => return Stand::Coming("queued".into()),
                JobState::Downloading => return Stand::Coming(format!("{:.0}%", j.progress() * 100.0)),
                JobState::Extracting => return Stand::Coming("unzip".into()),
                _ => {}
            }
        }
        if downloads::installed_dir(&self.dl.prefs().dest, &p.name).is_some() || self.lib.packs.iter().any(|x| x.eq_ignore_ascii_case(&p.name)) {
            Stand::Here
        } else {
            Stand::New
        }
    }

    /// Cancel the running and waiting downloads, or only the running one.
    fn cancel_downloads(&mut self, all: bool) {
        let jobs = self.dl.jobs();
        let mut live: Vec<_> = jobs.iter().filter(|j| matches!(j.state(), JobState::Queued | JobState::Downloading)).collect();
        if !all {
            live.sort_by_key(|j| !matches!(j.state(), JobState::Downloading));
            live.truncate(1);
        }
        for j in &live {
            j.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let n = live.len();
        self.toast(if n == 0 { "Nothing is downloading".to_string() } else { format!("Cancelled {n} download{}", if n == 1 { "" } else { "s" }) }, false);
    }

    pub(super) async fn downloads(&mut self) -> Next {
        let full = self.ui.look.kind == Kind::TilDeath;
        if !full {
            if let Wheel::Played = self.wheel_frame(false).await {
                return None;
            }
            self.draw_wheel_side();
        }
        let rows = if full { 15 } else { 12 };
        if matches!(&*self.packs.list.lock().unwrap(), f if !f.loading && f.error.is_none() && f.packs.is_empty() && f.query.is_empty() && f.found == 0) {
            self.search_packs(0);
        }

        if is_key_pressed(KeyCode::Tab) {
            self.search_by(!self.packs.by_song);
        }

        // typing searches after a short pause
        let mut typed = false;
        while let Some(c) = self.typed() {
            self.packs.query.push(c);
            typed = true;
        }
        if repeat(&[KeyCode::Backspace]) {
            typed |= self.packs.query.pop().is_some();
        }
        if typed {
            self.packs.search_at = Some(get_time() + 0.35);
            self.packs.cursor = 0;
        }
        if self.packs.search_at.is_some_and(|t| get_time() > t) {
            self.packs.search_at = None;
            self.search_packs(0);
        }
        let (count, found, loading, page) = {
            let f = self.packs.list.lock().unwrap();
            (f.packs.len(), f.found as usize, f.loading, f.page)
        };
        let (px, pw) = self.side_box();
        let k = if full { self.ui.w() / 1920.0 } else { pw / 786.0 };
        let (tx, tw, ty, step) = if full { (744.0 * k, 1145.0 * k, 298.0, 51.3) } else { (px, pw, 213.0, 28.4) };
        let over = self.ui.hover(tx, ty - step, tw, step * (rows as f32 + 1.0));
        let turn = if over { mouse_wheel().1 } else { 0.0 };
        let mut cur = self.packs.cursor as i64;
        cur += repeat(&[KeyCode::Down]) as i64 - repeat(&[KeyCode::Up]) as i64;
        cur += rows as i64 * ((repeat(&[KeyCode::PageDown]) || turn < 0.0) as i64 - (repeat(&[KeyCode::PageUp]) || turn > 0.0) as i64);
        self.packs.cursor = cur.clamp(0, count.max(1) as i64 - 1) as usize;
        let first = self.packs.cursor / rows * rows;
        // the next page's packs, before they are needed
        if count > 0 && first + 2 * rows > count && count < found && !loading {
            self.search_packs(page + 1);
        }
        let mut get = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
        for i in first..(first + rows).min(count) {
            if self.ui.clicked(tx, ty + (i - first) as f32 * step - step / 2.0, tw, step) {
                // the arrow or "Download" gets it at once, the rest of the row picks it
                let button = if full { 1730.0 * k } else { px + 675.0 * k };
                get |= self.packs.cursor == i || mouse_position().0 / self.ui.s > button;
                self.packs.cursor = i;
            }
        }
        if get {
            let pack = self.packs.list.lock().unwrap().packs.get(self.packs.cursor).cloned();
            if let Some(p) = pack {
                match self.dl.enqueue(p.clone()) {
                    Ok(_) => self.toast(format!("Downloading {}", p.name), false),
                    Err(e) => self.toast(format!("{e:#}"), true),
                }
            }
        }
        if is_key_pressed(KeyCode::Delete) {
            self.cancel_downloads(false);
        }

        let groups = self.packs.tag_groups(&OnlineConfig::from_cfg(&self.cfg).base_url);
        let back = is_key_pressed(KeyCode::Escape);
        let acts = if full { self.draw_packs_screen(first, rows, &groups) } else { self.draw_packs_panel((px, pw), first, rows, &groups) };
        for a in acts {
            match a {
                PackAct::Tag(t) => {
                    let v = &mut self.packs.filter.tags;
                    match v.iter().position(|x| *x == t) {
                        Some(i) => drop(v.remove(i)),
                        None => v.push(t),
                    }
                }
                PackAct::Songs(by_song) => self.search_by(by_song),
                PackAct::Mode => self.packs.filter.any = !self.packs.filter.any,
                PackAct::TagPage(p) => self.packs.tag_page = p,
                PackAct::Reset | PackAct::Apply => {
                    if matches!(a, PackAct::Reset) {
                        self.packs.filter = any_tag();
                    }
                    self.packs.applied = self.packs.filter.clone();
                    self.packs.cursor = 0;
                    self.search_packs(0);
                }
                PackAct::Cancel(all) => self.cancel_downloads(all),
            }
        }
        if full && self.packs.query.is_empty() && self.dl.active() == 0 {
            self.ui.text_ex("Esc goes back", 341.0 * k, 1066.0, 22.0, alpha(WHITE, 0.5), Align::Center, None, false);
        }
        let next = if full { None } else { self.top_bar(Screen::Downloads) };
        if back {
            if !self.packs.query.is_empty() {
                self.packs.query.clear();
                self.packs.cursor = 0;
                self.search_packs(0);
                return next;
            }
            return Some(Some(self.packs_from));
        }
        next
    }

    /// The "Packs | Songs" switch, each half `w` wide.
    fn draw_search_switch(&self, (x, y, w, h): (f32, f32, f32, f32), size: f32, acts: &mut Vec<PackAct>) {
        let ui = &self.ui;
        for (i, (t, by_song)) in [("Packs", false), ("Songs", true)].into_iter().enumerate() {
            let x = x + i as f32 * w;
            let on = self.packs.by_song == by_song;
            ui.rect(x + 1.0, y, w - 2.0, h, if on { alpha(ui.accent, 0.55) } else { alpha(WHITE, 0.12) });
            let lit = on || ui.hover(x, y, w, h);
            ui.text_ex(t, x + w / 2.0, y + h / 2.0, size, if lit { WHITE } else { alpha(WHITE, 0.6) }, Align::Center, Some(w - 8.0), on);
            if ui.clicked(x, y, w, h) {
                acts.push(PackAct::Songs(by_song));
            }
        }
    }

    /// What is typed, or in an empty box what it searches.
    fn draw_query(&self, x: f32, y: f32, size: f32, max: f32) {
        let ui = &self.ui;
        let cursor = if get_time().fract() < 0.5 { "_" } else { "" };
        if self.packs.query.is_empty() {
            ui.text_ex(cursor, x, y, size, WHITE, Align::Left, None, false);
            let hint = if self.packs.by_song { "Type a song name (Tab: packs)" } else { "Type a pack name (Tab: songs)" };
            ui.text_ex(hint, x + size * 0.7, y, size * 0.85, alpha(WHITE, 0.5), Align::Left, Some(max - size * 0.7), false);
        } else {
            ui.text_ex(&format!("{}{cursor}", self.packs.query), x, y, size, WHITE, Align::Left, Some(max), false);
        }
    }

    /// The tag buttons of one page, in `cols` columns under `y`.
    fn draw_tags(&self, groups: &Fetch<TagGroups>, (x, y, w, h): (f32, f32, f32, f32), cols: usize, size: f32, acts: &mut Vec<PackAct>) -> (usize, usize, usize) {
        let ui = &self.ui;
        let tags: Vec<&String> = match groups {
            Fetch::Done(g) => g.iter().flat_map(|g| &g.1).collect(),
            Fetch::Failed => {
                ui.text_ex("The tags couldn't be loaded", x + w / 2.0, y + 40.0, size, DIM, Align::Center, Some(w), false);
                return (0, 0, 0);
            }
            _ => return (0, 0, 0),
        };
        let row = size * 1.45;
        let per = ((h / row) as usize).max(1) * cols;
        let last = tags.len().saturating_sub(1) / per;
        let page = self.packs.tag_page.min(last);
        let cw = w / cols as f32;
        for (i, t) in tags.iter().enumerate().skip(page * per).take(per) {
            let i = i - page * per;
            let (cx, cy) = (x + (i % cols) as f32 * cw, y + (i / cols) as f32 * row);
            let on = self.packs.filter.tags.contains(*t);
            if on {
                ui.rect(cx + 2.0, cy, cw - 4.0, row - 2.0, alpha(ui.accent, 0.35));
            }
            if ui.link(t, cx + cw / 2.0, cy + row / 2.0, size, if on { WHITE } else { alpha(WHITE, 0.75) }, Align::Center, Some(cw - 10.0), on) {
                acts.push(PackAct::Tag((*t).clone()));
            }
        }
        if ui.hover(x, y, w, h) && mouse_wheel().1 != 0.0 {
            let p = if mouse_wheel().1 > 0.0 { page.saturating_sub(1) } else { (page + 1).min(last) };
            acts.push(PackAct::TagPage(p));
        }
        (page * per + 1, ((page + 1) * per).min(tags.len()), tags.len())
    }

    fn draw_packs_panel(&self, (x, w): (f32, f32), first: usize, rows: usize, groups: &Fetch<TagGroups>) -> Vec<PackAct> {
        let ui = &self.ui;
        let k = w / 786.0;
        let mut acts = Vec::new();
        let glass = alpha(ui::hex(0x111111), 0.75);
        ui.rect(x, 109.0, w, 971.0, glass);
        ui.rect(x, 109.0, w, 44.0, glass);
        ui.text_ex("Pack Downloader", x + 12.0, 130.0, 25.0, TEXT, Align::Left, None, false);
        let (bx, bw) = (x + 240.0 * k, 356.0 * k);
        ui.rect(bx, 113.0, bw, 30.0, ui::hex(0x555555));
        if let Some(t) = ui.pic("Rebirth/searchIcon.png") {
            ui.image(&t, bx + 8.0, 118.0, 20.0, 20.0, WHITE);
        }
        self.draw_query(bx + 36.0, 128.0, 22.0, bw - 44.0);
        self.draw_search_switch((x + 604.0 * k, 113.0, 86.0 * k, 30.0), 21.0, &mut acts);
        let f = self.packs.list.lock().unwrap();
        let n = f.packs.len();
        for (t, at, align) in [("#", 12.0, Align::Left), ("Name", 46.0, Align::Left), ("Avg", 492.0, Align::Center), ("Size", 588.0, Align::Center)] {
            ui.text_ex(t, x + at * k, 173.0, 32.0, TEXT, align, None, false);
        }
        let shown = if f.found == 0 { if f.loading { "searching".to_string() } else { "0/0".into() } } else { format!("{}-{}/{}", first + 1, (first + rows).min(f.found as usize), f.found) };
        ui.text_ex(&shown, x + w - 20.0 * k, 169.0, 18.0, TEXT, Align::Right, None, false);
        if let Some(e) = &f.error {
            ui.text_ex(e, x + 12.0, 240.0, 22.0, BAD, Align::Left, Some(w - 24.0), false);
        }
        let jobs = self.dl.jobs();
        for (i, p) in f.packs.iter().enumerate().skip(first).take(rows) {
            let y = 213.0 + (i - first) as f32 * 28.4;
            if i == self.packs.cursor {
                ui.rect(x, y - 14.2, w, 28.4, alpha(WHITE, 0.12));
            }
            ui.text_ex(&(i + 1).to_string(), x + 34.0 * k, y, 24.0, TEXT, Align::Right, Some(34.0 * k), false);
            match f.matches.get(i).and_then(|m| match_label(m)) {
                Some(song) => {
                    ui.text_ex(&p.name, x + 46.0 * k, y, 24.0, TEXT, Align::Left, Some(230.0 * k), false);
                    ui.text_ex(&song, x + 286.0 * k, y, 19.0, ui.accent, Align::Left, Some(164.0 * k), false);
                }
                None => ui.text_ex(&p.name, x + 46.0 * k, y, 24.0, TEXT, Align::Left, Some(404.0 * k), false),
            }
            ui.text_ex(&format!("{:.2}", p.overall), x + 492.0 * k, y, 24.0, crate::game::color_by_msd(p.overall), Align::Center, None, false);
            ui.text_ex(&format!("{}MB", p.bytes / 1_000_000), x + 634.0 * k, y, 24.0, tabs::pack_size_color(p.bytes), Align::Right, None, false);
            let cx = x + 699.0 * k;
            match self.stand(p, &jobs) {
                Stand::New => {
                    if let Some(t) = ui.pic("Rebirth/packdlIcon.png") {
                        ui.image(&t, cx - 11.0, y - 11.0, 22.0, 22.0, alpha(WHITE, if ui.hover(cx - 20.0, y - 14.0, 40.0, 28.0) { 0.6 } else { 1.0 }));
                    } else {
                        ui.text_ex("get", cx, y, 20.0, TEXT, Align::Center, None, false);
                    }
                }
                Stand::Here => ui.text_ex("have it", cx, y, 18.0, GOOD, Align::Center, None, false),
                Stand::Coming(s) => ui.text_ex(&s, cx, y, 19.0, ui.accent, Align::Center, None, false),
            }
        }
        if let Some(m) = f.matches.get(self.packs.cursor) {
            ui.text_ex(&m.join("  ·  "), x + w / 2.0, 550.0, 20.0, WHITE, Align::Center, Some(w - 24.0), false);
        } else if let Some(p) = f.packs.get(self.packs.cursor).filter(|p| !p.tags.is_empty()) {
            ui.text_ex(&p.tags.join("  ·  "), x + w / 2.0, 550.0, 20.0, DIM, Align::Center, Some(w - 24.0), false);
        }
        if n == 0 && f.error.is_none() {
            let t = match (f.loading, f.by_song && !f.query.is_empty()) {
                (true, _) => "Searching…",
                (false, true) => "No packs with a song by that name",
                (false, false) => "No packs found",
            };
            ui.text_ex(t, x + w / 2.0, 330.0, 30.0, DIM, Align::Center, Some(w - 24.0), false);
        }
        drop(f);

        ui.rect(x, 572.0, w, 1.0, alpha(WHITE, 0.25));
        ui.text_ex("Select tags to filter packs", x + w / 2.0, 612.0, 32.0, TEXT, Align::Center, None, false);
        let (a, b, all) = self.draw_tags(groups, (x + 12.0, 640.0, w - 24.0, 280.0), 4, 23.0, &mut acts);
        if all > 0 {
            ui.text_ex(&format!("{a}-{b}/{all}"), x + w - 16.0, 612.0, 18.0, DIM, Align::Right, None, false);
        }
        for (i, (t, act)) in [(if self.packs.filter.any { "OR" } else { "AND" }, PackAct::Mode), ("Reset", PackAct::Reset), ("Apply", PackAct::Apply)].into_iter().enumerate() {
            let cx = x + w / 2.0 + (i as f32 - 1.0) * 150.0 * k;
            ui.rect(cx - 60.0 * k, 936.0, 120.0 * k, 32.0, alpha(WHITE, 0.1));
            if ui.link(t, cx, 952.0, 25.0, TEXT, Align::Center, None, false) {
                acts.push(act);
            }
        }
        self.draw_progress(x + 12.0, 990.0, w - 24.0, &jobs);
        ui.rect(x, 1028.0, w, 52.0, alpha(WHITE, 0.06));
        if ui.link("Cancel All Downloads", x + w / 2.0, 1053.0, 32.0, TEXT, Align::Center, None, false) {
            acts.push(PackAct::Cancel(true));
        }
        acts
    }

    /// The running download's name and bar.
    fn draw_progress(&self, x: f32, y: f32, w: f32, jobs: &[Arc<downloads::Job>]) {
        let ui = &self.ui;
        let live = |j: &&Arc<downloads::Job>| matches!(j.state(), JobState::Downloading | JobState::Extracting);
        let Some(j) = jobs.iter().find(live) else {
            // the newest one that failed says why
            if let Some((j, JobState::Failed(e))) = jobs.last().map(|j| (j, j.state())) {
                ui.text_ex(&format!("{}: {e}", j.pack.name), x, y + 8.0, 20.0, BAD, Align::Left, Some(w), false);
            }
            return;
        };
        let waiting = jobs.iter().filter(|j| matches!(j.state(), JobState::Queued)).count();
        let state = if matches!(j.state(), JobState::Extracting) { "unzipping".to_string() } else { format!("{:.0}%  ·  {:.1} MB/s", j.progress() * 100.0, j.speed() / 1e6) };
        ui.text_ex(&j.pack.name, x, y + 4.0, 20.0, WHITE, Align::Left, Some(w * 0.5), false);
        ui.text_ex(&format!("{state}  ·  {waiting} waiting"), x + w, y + 4.0, 20.0, WHITE, Align::Right, Some(w * 0.48), false);
        ui.rect(x, y + 20.0, w, 8.0, alpha(WHITE, 0.15));
        ui.rect(x, y + 20.0, w * j.progress(), 8.0, ui.accent);
    }

    fn draw_packs_screen(&self, first: usize, rows: usize, groups: &Fetch<TagGroups>) -> Vec<PackAct> {
        let ui = &self.ui;
        let k = ui.w() / 1920.0;
        let mut acts = Vec::new();
        let (dark, mid) = (ui::hex(0x2b2b2b), ui::hex(0x6e6e6e));
        ui.rect(0.0, 0.0, ui.w(), 1080.0, BLACK);
        ui.text_ex("Pack Downloads", 341.0 * k, 66.0, 48.0, WHITE, Align::Center, None, false);
        ui.text_ex(if self.packs.by_song { "Song:" } else { "Name:" }, 950.0 * k, 91.0, 59.0, WHITE, Align::Right, None, false);
        ui.rect(958.0 * k, 66.0, 931.0 * k, 49.0, ui::hex(0x444444));
        self.draw_query(968.0 * k, 91.0, 43.0, 910.0 * k);
        self.draw_search_switch((958.0 * k, 126.0, 150.0 * k, 44.0), 32.0, &mut acts);
        let jobs = self.dl.jobs();
        for (t, x, all) in [("Cancel all downloads", 22.0, true), ("Cancel current dl", 350.0, false)] {
            ui.rect(x * k, 192.0, 307.0 * k, 66.0, mid);
            if ui.link(t, (x + 153.5) * k, 226.0, 43.0, WHITE, Align::Center, Some(295.0 * k), false) {
                acts.push(PackAct::Cancel(all));
            }
        }
        ui.rect(22.0 * k, 290.0, 636.0 * k, 759.0, dark);
        ui.text_ex("Select tags to filter packs", 340.0 * k, 335.0, 48.0, WHITE, Align::Center, Some(610.0 * k), false);
        let (a, b, all) = self.draw_tags(groups, (30.0 * k, 470.0, 620.0 * k, 480.0), 2, 32.0, &mut acts);
        ui.text_ex(&format!("{}-{b} of {all}", a.max(1)), 644.0 * k, 388.0, 22.0, WHITE, Align::Right, None, false);
        for (i, (t, act)) in [("Apply", PackAct::Apply), ("Reset", PackAct::Reset), (if self.packs.filter.any { "OR" } else { "AND" }, PackAct::Mode)].into_iter().enumerate() {
            let x = (26.0 + i as f32 * 207.0) * k;
            ui.rect(x, 402.0, 202.0 * k, 56.0, mid);
            if ui.link(t, x + 101.0 * k, 430.0, 48.0, WHITE, Align::Center, None, false) {
                acts.push(act);
            }
        }
        self.draw_progress(34.0 * k, 985.0, 612.0 * k, &jobs);

        ui.text_ex("Packs 2gb+ must be manually extracted into the Songs/ folder", 754.0 * k, 193.0, 30.0, WHITE, Align::Left, Some(1130.0 * k), false);
        ui.rect(744.0 * k, 211.0, 1145.0 * k, 850.0, mid);
        let f = self.packs.list.lock().unwrap();
        let col = |x: f32| x * k;
        ui.rect(col(754.0), 222.0, 1125.0 * k, 46.0, BLACK);
        for (t, x, al) in [(f.found.to_string().as_str(), 763.0, Align::Left), ("Name", 842.0, Align::Left), ("Avg", 1370.0, Align::Right), ("Size", 1495.0, Align::Right), ("Plays", 1630.0, Align::Right), ("Songs", 1645.0, Align::Left)] {
            ui.text_ex(t, col(x), 245.0, 29.5, WHITE, al, None, false);
        }
        for i in first..first + rows {
            let y = 298.0 + (i - first) as f32 * 51.3;
            ui.rect(col(754.0), y - 23.0, 1125.0 * k, 46.0, if i == self.packs.cursor && i < f.packs.len() { ui::hex(0x333333) } else { BLACK });
            let Some(p) = f.packs.get(i) else { continue };
            // the name in the colour of a difficulty about as hard
            let d = ["Beginner", "Easy", "Medium", "Hard", "Challenge"][[10.0, 15.0, 21.0, 25.0].iter().filter(|m| p.overall >= **m).count()];
            ui.text_ex(&format!("{}.", i + 1), col(763.0), y, 29.5, WHITE, Align::Left, Some(74.0 * k), false);
            match f.matches.get(i).and_then(|m| match_label(m)) {
                Some(song) => {
                    ui.text_ex(&p.name, col(842.0), y - 10.0, 26.0, diff_color(d), Align::Left, Some(440.0 * k), false);
                    ui.text_ex(&song, col(842.0), y + 12.0, 19.0, alpha(WHITE, 0.7), Align::Left, Some(440.0 * k), false);
                }
                None => ui.text_ex(&p.name, col(842.0), y, 29.5, diff_color(d), Align::Left, Some(440.0 * k), false),
            }
            ui.text_ex(&format!("{:.2}", p.overall), col(1370.0), y, 29.5, crate::game::color_by_msd(p.overall), Align::Right, None, false);
            ui.text_ex(&format!("{}MB", p.bytes / 1_000_000), col(1495.0), y, 29.5, tabs::pack_size_color(p.bytes), Align::Right, None, false);
            ui.text_ex(&p.plays.to_string(), col(1630.0), y, 29.5, WHITE, Align::Right, None, false);
            ui.text_ex(&p.songs.to_string(), col(1723.0), y, 29.5, WHITE, Align::Right, None, false);
            let (t, c) = match self.stand(p, &jobs) {
                Stand::New => ("Download".to_string(), WHITE),
                Stand::Here => ("Installed".to_string(), GOOD),
                Stand::Coming(s) => (s, ui.accent),
            };
            let hot = ui.hover(col(1733.0), y - 23.0, 140.0 * k, 46.0);
            ui.text_ex(&t, col(1735.0), y, 29.5, alpha(c, if hot { 0.6 } else { 1.0 }), Align::Left, Some(138.0 * k), false);
        }
        if let Some(m) = f.matches.get(self.packs.cursor) {
            ui.text_ex(&m.join("  ·  "), col(1316.0), 1050.0, 20.0, WHITE, Align::Center, Some(1125.0 * k), false);
        }
        let none = if f.by_song && !f.query.is_empty() { "No packs with a song by that name" } else { "No packs found" };
        if let Some(t) = f.error.as_deref().or((f.packs.is_empty()).then_some(if f.loading { "Searching…" } else { none })) {
            ui.text_ex(t, col(1316.0), 560.0, 36.0, WHITE, Align::Center, Some(1060.0 * k), false);
        }
        acts
    }
}

/// A row's matching song, and how many more there are.
fn match_label(songs: &[String]) -> Option<String> {
    let first = songs.first()?;
    Some(match songs.len() {
        1 => first.clone(),
        n => format!("+{}  {first}", n - 1),
    })
}

enum PackAct {
    Tag(String),
    Songs(bool),
    Mode,
    TagPage(usize),
    Reset,
    Apply,
    Cancel(bool),
}
