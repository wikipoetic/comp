//! "Search and Filters" beside the wheel (Rebirth's, and comp's Search tab):
//! six search fields, a range for every filter and the rate choices. 'Til
//! Death has these as tabs (tabs.rs).

use super::tabs::FilterAct;
use super::*;

const FIELDS: [(&str, &str); 6] = [("OmniSearch", "Any Search"), ("TitleSearch", "Title Search"), ("SubtitleSearch", "Subtitle Search"), ("ArtistSearch", "Artist Search"), ("AuthorSearch", "Author Search"), ("GroupSearch", "Group Search")];
/// The right ends of the sliders: skillsets, length in seconds, clear %.
const fn top_of(row: usize) -> f32 {
    match row {
        0..=7 => 40.0,
        8 => 600.0,
        _ => 100.0,
    }
}

#[derive(Default)]
pub(super) struct SearchPanel {
    field: usize,
    /// the slider end being dragged (row, bound)
    drag: Option<(usize, usize)>,
}

impl App {
    pub(super) async fn search_screen(&mut self) -> Next {
        if self.ui.look.kind == Kind::TilDeath {
            self.tabs.show(tabs::Tab::Search);
            return Some(Some(Screen::Select));
        }
        if let Wheel::Played = self.wheel_frame(false).await {
            return None;
        }
        if self.sync_filter_rate() && self.filters.active() {
            self.relist();
        }
        self.draw_wheel_side();
        let (x, w) = self.side_box();
        let k = w / 786.0;

        let editing = self.tabs.is_editing();
        self.filter_typing();
        let (mut ok, mut back) = (false, false);
        if !editing {
            let mut changed = false;
            let f = &mut self.search_panel.field;
            if repeat(&[KeyCode::Down, KeyCode::Tab]) {
                *f = (*f + 1) % FIELDS.len();
            }
            if repeat(&[KeyCode::Up]) {
                *f = (*f + FIELDS.len() - 1) % FIELDS.len();
            }
            let f = *f;
            while let Some(c) = self.typed() {
                self.search.fields[f].push(c);
                changed = true;
            }
            if repeat(&[KeyCode::Backspace]) {
                changed |= self.search.fields[f].pop().is_some();
            }
            if changed {
                self.relist();
            }
            ok = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
            back = is_key_pressed(KeyCode::Escape);
        }

        let l = |k: &str, d: &str| self.lang.get("SearchFilter", k, d).trim_end_matches(':').to_string();
        let ui = &self.ui;
        let glass = alpha(ui::hex(0x111111), 0.75);
        ui.rect(x, 109.0, w, 971.0, glass);
        ui.rect(x, 109.0, w, 46.0, glass);
        ui.text_ex(&l("Title", "Search and Filters"), x + 12.0, 131.0, 28.0, TEXT, Align::Left, None, false);
        let mut pick = None;
        for (i, (key, d)) in FIELDS.iter().enumerate() {
            let y = 183.0 + i as f32 * 62.4;
            let on = i == self.search_panel.field && !editing;
            let label = format!("{}:", l(key, d));
            let c = if on { TEXT } else { alpha(WHITE, 0.6) };
            ui.text_ex(&label, x + 12.0, y, 31.0, c, Align::Left, None, on);
            let tx = x + 24.0 + ui.measure(&label, 31.0, on);
            let text = format!("{}{}", self.search.fields[i], if on && get_time().fract() < 0.5 { "_" } else { "" });
            ui.text_ex(&text, tx, y, 31.0, TEXT, Align::Left, Some(x + w - 12.0 - tx), false);
            if ui.clicked(x, y - 31.0, w, 62.0) {
                pick = Some(i);
            }
        }
        ui.rect(x + 12.0, 543.0, w - 24.0, 2.0, if ui.look.kind == Kind::Comp { ui.accent } else { alpha(WHITE, 0.6) });

        // the ranges: a line with a diamond at each end
        let mut acts: Vec<FilterAct> = Vec::new();
        let (sx, sw) = (x + 195.0 * k, 193.0 * k);
        let names = ["OverallFilter", "SteamFilter", "JumpstreamFilter", "HandstreamFilter", "StaminaFilter", "JackSpeedFilter", "ChordjacksFilter", "TechnicalFilter", "LengthFilter", "ClearPercentFilter"];
        let mut set = None;
        for (i, key) in names.iter().enumerate() {
            let y = 611.0 + i as f32 * 43.7;
            let top = top_of(i);
            ui.text_ex(&l(key, crate::filter::ROWS[i]), x + 12.0, y, 30.0, TEXT, Align::Left, Some(175.0 * k), false);
            let range = self.filters.range[i];
            let at = |b: usize| if range[b] <= 0.0 { b as f32 } else { (range[b] / top).clamp(0.0, 1.0) };
            ui.rect(sx, y - 5.0, sw, 10.0, alpha(BLACK, 0.8));
            ui.rect(sx + at(0) * sw, y - 1.5, (at(1) - at(0)).max(0.0) * sw, 3.0, alpha(ui.accent, 0.6));
            for b in 0..2 {
                let cx = sx + at(b) * sw;
                let s = ui.s;
                draw_poly(cx * s, y * s, 4, 8.0 * s, 0.0, ui.accent);
                let typed_here = self.tabs.editing_at() == Some((i, b));
                if range[b] > 0.0 || typed_here {
                    ui.text_ex(&self.filter_text(i, b), cx, y - 17.0, 17.0, TEXT, Align::Center, None, false);
                }
            }
            let (mx, _) = mouse_position();
            let t = ((mx / ui.s - sx) / sw).clamp(0.0, 1.0);
            if ui.hover(sx - 12.0, y - 20.0, sw + 24.0, 40.0) {
                let near = ((t - at(1)).abs() < (t - at(0)).abs() || at(0) == at(1) && t > at(1)) as usize;
                if is_mouse_button_pressed(MouseButton::Left) {
                    set = Some((i, near));
                } else if is_mouse_button_pressed(MouseButton::Right) {
                    acts.push(FilterAct::Edit(i, near));
                }
            }
        }
        let on = |b: bool| if b { l("On", "ON") } else { l("Off", "OFF") };
        let f = &self.filters;
        let choices = [
            (format!("{}: {}", l("UpperBoundRate", "Max Rate"), ui::rate_text(f.max_rate)), FilterAct::MaxRate(0.1), FilterAct::MaxRate(-0.1)),
            (format!("{}: {}", l("LowerBoundRate", "Min Rate"), ui::rate_text(f.min_rate)), FilterAct::MinRate(0.1), FilterAct::MinRate(-0.1)),
            (format!("{}: {}", l("AnyAllMode", "Mode"), if f.all { l("All", "AND") } else { l("Any", "OR") }), FilterAct::Mode, FilterAct::Mode),
            (format!("{}: {}", l("HighestSkillsetOnly", "Highest Skillset Only"), on(f.highest_skill_only)), FilterAct::HighestSkill, FilterAct::HighestSkill),
            (format!("{}: {}", l("HardestChartOnly", "Highest Difficulty Only"), on(f.highest_difficulty_only)), FilterAct::HighestDifficulty, FilterAct::HighestDifficulty),
            (format!("Top Skill: {}", f.top_skill_name()), FilterAct::TopSkill(1), FilterAct::TopSkill(-1)),
            (format!("Keys: {}", self.keys_name()), FilterAct::Keys(1), FilterAct::Keys(-1)),
        ];
        let (cx, cw) = (x + 408.0 * k, 370.0 * k);
        for (i, (t, left, right)) in choices.into_iter().enumerate() {
            let y = 611.0 + i as f32 * 43.7;
            let off = (i == 3 || i == 4) && f.all;
            if ui.link(&t, cx, y, 30.0, if off { alpha(WHITE, 0.3) } else { TEXT }, Align::Left, Some(cw), false) {
                acts.push(left);
            }
            if is_mouse_button_pressed(MouseButton::Right) && ui.hover(cx, y - 20.0, cw, 40.0) {
                acts.push(right);
            }
        }
        let reset = ui.link(&l("Reset", "Reset"), cx, 611.0 + 7.0 * 43.7, 30.0, TEXT, Align::Left, None, false);
        let apply = ui.link(&l("Apply", "Apply"), cx, 611.0 + 8.0 * 43.7, 30.0, TEXT, Align::Left, None, false);
        let (n, all) = self.matches();
        ui.text_ex(&format!("{}: {n}/{all}", l("Results", "Results")), cx, 611.0 + 9.0 * 43.7, 30.0, TEXT, Align::Left, Some(cw), false);
        ui.text_ex("Drag an end, or right click it to type a number", x + 12.0, 1056.0, 19.0, alpha(WHITE, 0.5), Align::Left, Some(w - 24.0), false);

        if let Some(i) = pick {
            self.search_panel.field = i;
        }
        if set.is_some() && !editing {
            self.search_panel.drag = set;
        }
        if let Some((i, b)) = self.search_panel.drag {
            let t = ((mouse_position().0 / self.ui.s - sx) / sw).clamp(0.0, 1.0);
            let step = if i == 8 { 5.0 } else { 1.0 };
            let v = (t * top_of(i) / step).round() * step;
            // an end pushed all the way out is no bound
            let v = if b == 1 && t >= 1.0 { 0.0 } else { v };
            if self.filters.range[i][b] != v {
                self.filters.range[i][b] = v;
                let other = self.filters.range[i][1 - b];
                if other > 0.0 && v > 0.0 && (b == 0) == (v > other) {
                    self.filters.range[i][1 - b] = v;
                }
                self.relist();
            }
            if !is_mouse_button_down(MouseButton::Left) {
                self.search_panel.drag = None;
            }
        }
        for a in acts {
            self.filter_act(a);
        }
        if reset {
            self.search.clear();
            self.filter_act(FilterAct::Reset);
        }
        let next = self.top_bar(Screen::Search);
        if ok || back || apply {
            return Some(Some(Screen::Select));
        }
        next
    }
}
