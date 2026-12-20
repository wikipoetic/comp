//! comp's Lookup tab: an EtternaOnline player's dan estimate
//! (Scripts/40 comp_lookup.lua, BGAnimations/ScreenCompLookup overlay.lua).
//!
//! Their valid 4K scores come from EtternaOnline's public API
//! (online::PlayerLookup). A chart in your library gets the dan comp
//! worked out for it (comp_stats.db chart_dan), else one from comp's dan
//! index; a chart you don't have is rated from its MSD, calibrated on the
//! charts comp has rated. Then the usual credit and tile rules (dans.rs).

use crate::config::GameConfig;
use crate::dans::{self, ChartDan, Dans, Estimate, PlayIn};
use crate::dans_screen::{pressed, repeat, with, Pick, ViewOut};
use crate::library::{msd_at, Library};
use crate::online::{LookupStatus, PlayerLookup};
use crate::ui::{self, alpha, spaced, Align, Ui, BAD, DIM, FAINT, LINE, SURFACE, SURFACE2, TEXT};
use macroquad::prelude::*;
use std::collections::HashMap;

const TOP: f32 = 110.0;
const PAD: f32 = 28.0;
const GAP: f32 = 20.0;

/// EtternaOnline's skillset order -> comp's dan tiles
const TILE_OF: [Option<&str>; 8] = [None, Some("speed"), Some("speed"), Some("speed"), Some("stamina"), Some("jack"), Some("jack"), Some("tech")];

/// A finished lookup and the estimate made from it.
struct Done {
    st: LookupStatus,
    est: Option<Estimate>,
    /// plays given to the estimate: index into st.scores
    plays: Vec<usize>,
    /// per score: the song and difficulty when the chart is in the library
    local: Vec<Option<(usize, String)>>,
    exact: usize,
    indexed: usize,
    approx: usize,
}

pub struct LookupView {
    lookup: PlayerLookup,
    name: String,
    typing: bool,
    last_seen: f64,
    done: Option<Done>,
    /// generation `done` belongs to
    done_gen: u64,
    cursor: Option<usize>,
    first: usize,
}

impl Default for LookupView {
    fn default() -> Self {
        Self::new()
    }
}

/// L.danForMSD: the mean dan of the 25 rated charts nearest in MSD.
fn dan_for_msd(pts: &[(f32, f32)], msd: f32) -> f32 {
    if pts.len() < 30 {
        // too few rated charts: a rough line through dan-calc's results
        return ((msd - 9.0) / 2.05 + 1.0).max(0.5);
    }
    let lo = pts.partition_point(|p| p.0 < msd);
    let (mut a, mut b) = (lo as isize - 1, lo);
    let (mut n, mut sum) = (0, 0.0f32);
    while n < 25 && (a >= 0 || b < pts.len()) {
        let use_a = a >= 0 && (b >= pts.len() || (pts[a as usize].0 - msd).abs() <= (pts[b].0 - msd).abs());
        if use_a {
            sum += pts[a as usize].1;
            a -= 1;
        } else {
            sum += pts[b].1;
            b += 1;
        }
        n += 1;
    }
    let mut d = sum / n as f32;
    let (first, last) = (pts[0].0, pts[pts.len() - 1].0);
    if msd > last {
        d += (msd - last) / 2.05;
    }
    if msd < first {
        d -= (first - msd) / 2.05;
    }
    d.max(0.5)
}

impl LookupView {
    pub fn new() -> Self {
        LookupView { lookup: PlayerLookup::default(), name: String::new(), typing: false, last_seen: -1.0, done: None, done_gen: 0, cursor: None, first: 0 }
    }

    /// L.estimate over a finished lookup.
    fn evaluate(st: LookupStatus, lib: &Library, d: &Dans) -> Done {
        // the library's charts by key
        let mut lib_charts: HashMap<&str, (usize, &str, &[[f32; 8]])> = HashMap::new();
        for (si, e) in lib.songs.iter().enumerate() {
            if let Some(Ok(m)) = &e.meta {
                for c in &m.charts {
                    lib_charts.entry(c.key.as_str()).or_insert((si, c.difficulty.as_str(), c.msd.as_slice()));
                }
            }
        }
        // L.calibration: MSD at a rate -> dan, from charts comp rated
        let mut pts: Vec<(f32, f32)> = d
            .rice_rated()
            .into_iter()
            .take(1500)
            .filter_map(|(k, r, dan)| lib_charts.get(k.as_str()).filter(|c| !c.2.is_empty()).map(|c| (msd_at(c.2, r, 0), dan)))
            .collect();
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));

        let local: Vec<Option<(usize, String)>> = st.scores.iter().map(|s| lib_charts.get(s.chartkey.as_str()).map(|c| (c.0, c.1.to_string()))).collect();
        let plays: Vec<usize> = (0..st.scores.len()).filter(|&i| {
            let s = &st.scores[i];
            s.keys == 4 && s.valid && !s.cc && s.rate >= 0.5
        }).collect();
        let input: Vec<PlayIn> = plays.iter().map(|&i| PlayIn { chartkey: st.scores[i].chartkey.clone(), rate: st.scores[i].rate, wife_j4: st.scores[i].wife as f64 }).collect();
        let (mut exact, mut indexed, mut approx) = (0, 0, 0);
        let idx = d.index();
        let est = dans::estimate_from(&input, |k| {
            let s = &st.scores[plays[k]];
            let here = lib_charts.get(s.chartkey.as_str());
            if let Some(c) = here {
                if let Some(cd) = d.chart(&s.chartkey, s.rate) {
                    exact += 1;
                    return Some((cd, false));
                }
                if let Some(cd) = idx.chart_dan(&s.chartkey, c.2, s.rate) {
                    indexed += 1;
                    return Some((cd, false));
                }
            }
            // not rated: from its MSD at the rate (MSD scales with rate)
            let msd = match here.map(|c| msd_at(c.2, s.rate, 0)).filter(|m| *m > 0.0) {
                Some(m) => m,
                None => s.msd * s.rate,
            };
            let top = (1..8).fold(1, |best, i| if s.ssr[i] > s.ssr[best] { i } else { best });
            approx += 1;
            Some((ChartDan { dan: dan_for_msd(&pts, msd), family: "rice".into(), tiles: TILE_OF[top].map(|t| vec![t.to_string()]).unwrap_or_default() }, true))
        });
        Done { est: Some(est), plays, local, exact, indexed, approx, st }
    }

    pub fn frame(&mut self, ui: &mut Ui, cfg: &GameConfig, lib: &Library, d: &Dans) -> ViewOut {
        let mut out = ViewOut::default();
        let km = &cfg.keymap;
        let now = get_time();
        let fresh = now - self.last_seen > 0.25;
        self.last_seen = now;
        let (running, pages, last_page, username, error, gen, done) = {
            let st = self.lookup.state.lock().unwrap();
            (st.running, st.pages, st.last_page, st.username.clone(), st.error.clone(), st.generation, st.done)
        };
        if fresh {
            // keys typed elsewhere don't belong to the name
            while get_char_pressed().is_some() {}
            // ask for a name unless a lookup is under way or done
            if gen == 0 {
                self.typing = true;
            }
        }
        if done && gen != self.done_gen {
            let st = self.lookup.state.lock().unwrap().clone();
            self.done_gen = gen;
            self.done = Some(Self::evaluate(st, lib, d));
            self.cursor = None;
            self.first = 0;
        }

        // ---- layout (ScreenCompLookup overlay.lua, under comp's top bar)
        let w = ui.w();
        let y1 = TOP + PAD + 44.0;
        let h1 = 230.0;
        let left_w = w * 0.3;
        let y2 = y1 + h1 + GAP;
        let h2 = 1080.0 - y2 - PAD;
        let row_h = 34.0;
        let rows = ((h2 - 70.0 - 30.0) / row_h).floor().max(1.0) as usize;
        let table_w = w - PAD * 2.0 - 48.0;
        let n = self.done.as_ref().and_then(|dn| dn.est.as_ref()).map_or(0, |e| e.list.len());

        // ---- input
        if self.typing {
            while let Some(ch) = get_char_pressed() {
                if !ch.is_control() && self.name.chars().count() < 64 {
                    self.name.push(ch);
                }
            }
            if repeat(&[KeyCode::Backspace]) {
                self.name.pop();
            }
            if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
                self.typing = false;
                let name = self.name.trim().to_string();
                if !name.is_empty() {
                    self.name = name.clone();
                    self.lookup.start(&name);
                    self.done = None;
                }
            } else if is_key_pressed(KeyCode::Escape) {
                self.typing = false;
            }
        } else {
            while get_char_pressed().is_some() {}
            let wheel = mouse_wheel().1;
            if n > 0 {
                if repeat(&with(KeyCode::Up, &km.menu_up)) || wheel > 0.0 {
                    self.cursor = Some(self.cursor.map_or(0, |c| c.saturating_sub(1)));
                }
                if repeat(&with(KeyCode::Down, &km.menu_down)) || wheel < 0.0 {
                    self.cursor = Some(self.cursor.map_or(0, |c| (c + 1).min(n - 1)));
                }
                if repeat(&[KeyCode::PageUp]) {
                    self.cursor = Some(self.cursor.unwrap_or(0).saturating_sub(rows));
                }
                if repeat(&[KeyCode::PageDown]) {
                    self.cursor = Some((self.cursor.unwrap_or(0) + rows).min(n - 1));
                }
            }
            let ok = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) || pressed(&km.start);
            if ok {
                match self.cursor {
                    Some(c) => out = self.pick(c),
                    None => self.typing = true,
                }
            }
            if is_key_pressed(KeyCode::Escape) || pressed(&km.back) {
                if self.cursor.is_some() {
                    self.cursor = None;
                } else {
                    out.back = true;
                }
            }
            if let Some(c) = self.cursor {
                if c < self.first {
                    self.first = c;
                } else if c >= self.first + rows {
                    self.first = c + 1 - rows;
                }
            }
            // a click on the player panel asks for a name; on a clear, goes to it
            if ui.clicked(PAD, y1, left_w, h1) {
                self.typing = true;
            }
            let ty = y2 + 56.0;
            if n > 0 && is_mouse_button_pressed(MouseButton::Left) && ui.hover(PAD, ty + row_h / 2.0, w - 2.0 * PAD, rows as f32 * row_h) {
                let (_, my) = mouse_position();
                let k = ((my / ui.s - ty - row_h / 2.0) / row_h).floor() as usize + self.first;
                if k < n {
                    if self.cursor == Some(k) {
                        out = self.pick(k);
                    }
                    self.cursor = Some(k);
                }
            }
        }

        // badge texture
        let badge = self.done.as_ref().and_then(|dn| dn.est.as_ref()).and_then(|e| e.dan.map(|v| d.badge_at(v as f32, e.dan_ln)));
        let badge_tex = badge.and_then(|p| ui.images.get(&p));
        let ui = &*ui;

        // ---- status line
        let status_y = TOP + PAD + 14.0;
        let (status, col) = if running {
            (format!("Fetching {username} from EtternaOnline…  page {} of {}", pages + 1, if last_page > 0 { last_page.to_string() } else { "?".into() }), DIM)
        } else if !error.is_empty() {
            (error.clone(), BAD)
        } else if let Some(dn) = &self.done {
            (
                format!(
                    "{}   ·   {} valid 4K scores: {} rated by comp, {} from comp's dan index, {} from their MSD",
                    dn.st.username,
                    dn.plays.len(),
                    dn.exact,
                    dn.indexed,
                    dn.approx
                ),
                DIM,
            )
        } else {
            ("Press Enter and type a username".to_string(), DIM)
        };
        ui.text_ex(&status, PAD, status_y, 18.0, col, Align::Left, Some(w - 2.0 * PAD - 360.0), false);
        ui.text_ex("Enter search a player   ·   ↑/↓ a clear, Enter go to it   ·   Esc back", w - PAD, status_y, 15.0, DIM, Align::Right, None, false);

        let panel = |x: f32, y: f32, pw: f32, ph: f32, label: &str| {
            ui.rect(x, y, pw, ph, SURFACE);
            ui.rect(x, y, 48.0f32.min(pw * 0.2), 3.0, ui.accent);
            ui.text_ex(&spaced(label), x + 18.0, y + 26.0, 14.0, DIM, Align::Left, None, false);
        };

        // ---- player
        panel(PAD, y1, left_w, h1, "Player");
        let ok_done = self.done.as_ref().filter(|dn| dn.st.error.is_empty());
        if let Some(dn) = ok_done {
            let st = &dn.st;
            ui.large(&st.username, PAD + 24.0, y1 + 84.0, 40.0, TEXT, Align::Left, Some(left_w - 48.0));
            ui.large(&format!("{:.2}", st.rating), PAD + 24.0, y1 + 148.0, 30.0, ui.accent, Align::Left, None);
            ui.text_ex("EtternaOnline rating", PAD + 24.0, y1 + 176.0, 13.0, DIM, Align::Left, None, false);
            let info = format!("{}{} valid scores fetched", if st.country.is_empty() { String::new() } else { format!("{}   ·   ", st.country) }, st.scores.len());
            ui.text_ex(&info, PAD + 24.0, y1 + 206.0, 14.0, DIM, Align::Left, Some(left_w - 48.0), false);
        }

        // ---- dan estimate
        let dan_x = PAD + left_w + GAP;
        let dan_w = w - dan_x - PAD;
        panel(dan_x, y1, dan_w, h1, "Dan estimate · 4K");
        if let Some(e) = ok_done.and_then(|dn| dn.est.as_ref()) {
            let badge_h = h1 * 0.6;
            if let Some(t) = &badge_tex {
                let bw = badge_h * t.width() / t.height().max(1.0);
                ui.image(t, dan_x + 24.0 + badge_h * 0.6 - bw / 2.0, y1 + h1 * 0.56 - badge_h / 2.0, bw, badge_h, WHITE);
            }
            let nx = dan_x + 40.0 + badge_h * 1.2;
            match e.dan {
                Some(v) => {
                    ui.large(&format!("{} dan", dans::name_at(v as f32, e.dan_ln)), nx, y1 + h1 * 0.46, 40.0, ui.accent, Align::Left, Some(dan_w * 0.4));
                    ui.text_ex(&format!("{v:.2}   ·   {} clears count", e.clears), nx, y1 + h1 * 0.68, 15.0, DIM, Align::Left, Some(dan_w * 0.4), false);
                }
                None => {
                    ui.large("Not enough clears", nx, y1 + h1 * 0.46, 40.0, ui.accent, Align::Left, Some(dan_w * 0.4));
                    ui.text_ex(&format!("{} clears count; an estimate needs 4", e.clears), nx, y1 + h1 * 0.68, 15.0, DIM, Align::Left, Some(dan_w * 0.4), false);
                }
            }
            // the four tiles as a web
            let values: Vec<Option<f32>> = e.tiles.iter().map(|t| t.value.map(|v| v as f32)).collect();
            crate::stats_screen::radar(ui, dan_x + dan_w * 0.76, y1 + h1 * 0.55, h1 * 0.27, &dans::TILE_NAMES, &values, e.weakest, 14.0);
        }

        // ---- the clears the estimate rests on
        panel(PAD, y2, w - PAD * 2.0, h2, "Best clears");
        ui.text_ex("~ = chart not rated by comp, dan read from its MSD   ·   click a clear twice to go to it", w - PAD - 24.0, y2 + 26.0, 12.0, FAINT, Align::Right, None, false);
        const COLS: [(&str, f32); 6] = [("Song", 0.0), ("Difficulty", 0.42), ("Rate", 0.56), ("Wife3", 0.63), ("Chart dan", 0.72), ("Credit", 0.86)];
        let cx = PAD + 24.0;
        for (label, f) in COLS {
            ui.text_ex(label, cx + table_w * f, y2 + 56.0, 13.0, FAINT, Align::Left, None, false);
        }
        if let Some(dn) = ok_done {
            if let Some(e) = &dn.est {
                for (k, c) in e.list.iter().enumerate().skip(self.first).take(rows) {
                    let y = y2 + 56.0 + (k - self.first + 1) as f32 * row_h;
                    let si = dn.plays[c.play];
                    let s = &dn.st.scores[si];
                    let local = dn.local[si].is_some();
                    let hot = ui.hover(PAD, y - row_h / 2.0, w - 2.0 * PAD, row_h);
                    if self.cursor == Some(k) {
                        ui.rect(PAD + 8.0, y - row_h / 2.0, w - 2.0 * PAD - 16.0, row_h, alpha(ui.accent, 0.14));
                        ui.rect(PAD + 8.0, y - row_h / 2.0, 3.0, row_h, ui.accent);
                    } else if hot {
                        ui.rect(PAD + 8.0, y - row_h / 2.0, w - 2.0 * PAD - 16.0, row_h, alpha(SURFACE2, 0.8));
                    }
                    let song = if s.artist.is_empty() { s.song.clone() } else { format!("{}  ·  {}", s.song, s.artist) };
                    ui.text_ex(&song, cx, y, 15.0, if local { TEXT } else { DIM }, Align::Left, Some(table_w * 0.4), false);
                    ui.text_ex(&s.difficulty, cx + table_w * 0.42, y, 15.0, DIM, Align::Left, Some(table_w * 0.13), false);
                    ui.text_ex(&ui::rate_text(s.rate), cx + table_w * 0.56, y, 15.0, DIM, Align::Left, None, false);
                    ui.text_ex(&format!("{:.2}%", s.wife * 100.0), cx + table_w * 0.63, y, 15.0, TEXT, Align::Left, None, false);
                    let dan = format!("{}{}", if c.approx { "~ " } else { "" }, dans::name_at(c.chart_dan, c.ln));
                    ui.text_ex(&dan, cx + table_w * 0.72, y, 15.0, ui.accent, Align::Left, None, false);
                    ui.text_ex(&format!("{:.2}", c.credit), cx + table_w * 0.86, y, 15.0, TEXT, Align::Left, None, false);
                }
                if e.list.len() > rows {
                    ui.text_ex(&format!("{}-{} of {}", self.first + 1, (self.first + rows).min(e.list.len()), e.list.len()), w - PAD - 24.0, y2 + h2 - 20.0, 12.0, FAINT, Align::Right, None, false);
                }
            }
        }

        // ---- the name entry (comp's ScreenTextEntry)
        if self.typing {
            ui.rect(0.0, TOP, w, 1080.0 - TOP, alpha(ui::BASE, 0.7));
            let (bw, bh) = (900.0f32.min(w - 2.0 * PAD), 170.0);
            let (bx, by) = ((w - bw) / 2.0, 1080.0 * 0.4 - bh / 2.0);
            ui.rect(bx, by, bw, bh, SURFACE2);
            ui.rect(bx, by, bw, 3.0, ui.accent);
            ui.text_ex("EtternaOnline username (as in etternaonline.com/users/NAME)", bx + 28.0, by + 38.0, 16.0, DIM, Align::Left, Some(bw - 56.0), false);
            ui.rect(bx + 28.0, by + 66.0, bw - 56.0, 52.0, SURFACE);
            ui.rect(bx + 28.0, by + 117.0, bw - 56.0, 1.0, LINE);
            let caret = if (now * 2.0) as i64 % 2 == 0 { "_" } else { "" };
            ui.text_ex(&format!("{}{caret}", self.name), bx + 44.0, by + 92.0, 22.0, TEXT, Align::Left, Some(bw - 88.0), false);
            ui.text_ex("Enter look up   ·   Esc cancel", bx + bw - 28.0, by + 146.0, 13.0, FAINT, Align::Right, None, false);
        }
        out
    }

    fn pick(&self, k: usize) -> ViewOut {
        let mut out = ViewOut::default();
        let Some(dn) = &self.done else { return out };
        let Some(c) = dn.est.as_ref().and_then(|e| e.list.get(k)) else { return out };
        let si = dn.plays[c.play];
        match &dn.local[si] {
            Some((song, diff)) => out.pick = Some(Pick { song: *song, difficulty: diff.clone(), rate: Some(dn.st.scores[si].rate) }),
            None => out.toast = Some((format!("{} isn't in your library", dn.st.scores[si].song), true)),
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn msd_calibration() {
        assert!((dan_for_msd(&[], 21.3) - 7.0).abs() < 0.01);
        let pts: Vec<(f32, f32)> = (0..100).map(|i| (10.0 + i as f32 * 0.2, 1.0 + i as f32 * 0.1)).collect();
        let d = dan_for_msd(&pts, 20.0);
        assert!((d - 6.0).abs() < 0.2, "{d}");
        // past the top keeps the slope
        assert!(dan_for_msd(&pts, 40.0) > dan_for_msd(&pts, 30.0));
    }
}
