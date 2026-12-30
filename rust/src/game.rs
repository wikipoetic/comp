//! The gameplay screen: window, input, notefield drawing, results.

use crate::audio::Audio;
use crate::chart::{Chart, NoteKind, Song};
use crate::config::{GameConfig, ScrollSpeed};
use crate::judge::{self, Tns, Windows};
use crate::noteskin::{NoteSkinSpec, Part, SpriteSpec};
use crate::play::{HoldResult, PlayState, Stats};
use crate::plugins::{Facts, Hook, Plugins};
use crate::style::Style;
use anyhow::Result;
use macroquad::prelude::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub struct PlayArgs {
    pub cfg: GameConfig,
    pub song: Song,
    pub chart: usize,
    pub rate: f32,
    pub autoplay: bool,
    pub start: f32,
}

/// A saved play to watch: gameplay runs on its presses instead of the
/// keyboard (PlayerReplay). InputData when there is one, else ReplaysV2.
#[derive(Clone)]
pub struct Watch {
    pub input: Option<crate::replay::InputData>,
    pub replay: Option<crate::replay::Replay>,
    pub mirror: bool,
    /// the judge it was played on
    pub judge_scale: f32,
}

impl Watch {
    /// A saved score's replay; None if neither file is there.
    pub fn load(cfg: &GameConfig, sc: &crate::scores::Score) -> Option<Watch> {
        let input = crate::replay::load_input(cfg, &sc.key).filter(|d| !d.events.is_empty());
        let replay = if input.is_none() { crate::replay::load(cfg, &sc.key).filter(|r| !r.taps.is_empty()) } else { None };
        if input.is_none() && replay.is_none() {
            return None;
        }
        Some(Watch { input, replay, mirror: sc.modifiers.contains("Mirror"), judge_scale: sc.judge_scale })
    }

    fn playback(&self, st: &PlayState) -> crate::replay::Playback {
        match (&self.input, &self.replay) {
            (Some(d), _) => crate::replay::Playback::from_input(d, st.shift),
            (None, Some(r)) => crate::replay::Playback::from_v2(r, st),
            _ => Default::default(),
        }
    }
}

/// Practice mode (Rebirth's _gameplaypractice.lua): a bookmark or loop
/// region, seeking from the density graph, rate changes and pause.
#[derive(Debug, Default, Clone, PartialEq)]
struct Practice {
    loop_start: Option<f32>,
    loop_end: Option<f32>,
    /// music time it's paused at
    paused: Option<f32>,
    /// the pause position moved (mouse wheel): resuming seeks
    moved: bool,
}

impl Practice {
    /// handleRegionSetting: the first mark is a bookmark, the second makes
    /// a region, later ones move its nearer end; a mark on an end resets
    /// to a bookmark there.
    fn set_region(&mut self, pos: f32) {
        if pos < 0.0 {
            return;
        }
        let Some(start) = self.loop_start else {
            self.loop_start = Some(pos);
            return;
        };
        if pos == start || Some(pos) == self.loop_end {
            self.loop_start = Some(pos);
            self.loop_end = None;
            return;
        }
        match self.loop_end {
            None if start < pos => self.loop_end = Some(pos),
            None => {
                self.loop_end = Some(start);
                self.loop_start = Some(pos);
            }
            Some(end) => {
                if (pos - start).abs() < (pos - end).abs() {
                    self.loop_start = Some(pos);
                } else {
                    self.loop_end = Some(pos);
                }
            }
        }
    }
}

const ARROW_SIZE: f32 = 64.0;
/// Rebirth [Player] ReceptorArrowsYStandard / Reverse.
const RECEPTOR_Y: f32 = 164.0;

/// Where the notefield sits on screen, following the actor chain
/// Player (centre, zoom H/480) -> NoteField (NoteFieldX/Y, Mini) ->
/// column (NoteFieldWidth/Height, NoteFieldSpacing), as in ArrowEffects.
pub struct Field {
    /// player centre in screen pixels
    pub cx: f32,
    pub cy: f32,
    /// screen pixels per player unit (H/480)
    pub p: f32,
    /// 1 - mini/2 (ReceptorSize/100)
    pub m: f32,
    pub zw: f32,
    pub zh: f32,
    pub nfx: f32,
    /// down the screen with either scroll: Rebirth means to turn it around
    /// with reverse, but never does (_gameplayelements.lua), and players have
    /// set their hit position by what they see
    pub nfy: f32,
    pub spacing: f32,
    pub reverse: bool,
    pub cols: usize,
}

impl Field {
    pub fn new(cfg: &GameConfig, style: &Style, sw: f32, sh: f32) -> Field {
        let th = &cfg.profile.theme;
        // Rebirth sets Mini = 2 - ReceptorSize/50 at gameplay start
        let mini = 2.0 - th.receptor_size / 50.0;
        Field {
            cx: if cfg.prefs.center_1player { sw / 2.0 } else { sw / 4.0 },
            cy: sh / 2.0,
            p: sh / 480.0,
            m: (1.0 - mini * 0.5).max(0.05),
            zw: th.size("NoteFieldWidth"),
            zh: th.size("NoteFieldHeight"),
            nfx: th.notefield_x,
            nfy: th.notefield_y,
            spacing: th.size("NoteFieldSpacing"),
            reverse: cfg.modifiers.reverse >= 0.5,
            cols: style.cols(),
        }
    }
    /// Screen y of an ArrowEffects y_pos (notefield-local, reverse applied).
    pub fn y_at(&self, y_pos: f32) -> f32 {
        self.cy + self.p * (self.nfy + self.m * self.zh * y_pos)
    }
    /// Screen x of an ArrowEffects x_pos (fXOffset plus the mods' shift).
    pub fn x_at(&self, c: usize, x_pos: f32) -> f32 {
        let col_x = (c as f32 + 1.0 - (self.cols / 2) as f32 - 1.0) * self.spacing;
        self.cx + self.p * (self.nfx + self.m * (col_x + self.zw * x_pos))
    }
    /// Left edge and width of the dark lane behind the notes.
    pub fn board(&self) -> (f32, f32) {
        let spaced = (self.cols - self.cols % 2) as f32;
        let w = ((ARROW_SIZE * self.cols as f32 + 20.0) * self.zw + self.spacing * spaced) * self.m * self.p;
        // the spacing moves an even number of columns half a step to the left
        let off = if self.cols % 2 == 0 { self.spacing / 2.0 * self.m * self.p } else { 0.0 };
        (self.cx + self.p * self.nfx - off - w / 2.0, w)
    }
    pub fn arrow_w(&self) -> f32 {
        ARROW_SIZE * self.m * self.zw * self.p
    }
    pub fn arrow_h(&self) -> f32 {
        ARROW_SIZE * self.m * self.zh * self.p
    }
}

pub fn tns_color(t: Tns) -> Color {
    // Til Death / comp judgment colours.
    match t {
        Tns::W1 => Color::from_hex(0x99ccff),
        Tns::W2 => Color::from_hex(0xf2cb30),
        Tns::W3 => Color::from_hex(0x14cc8f),
        Tns::W4 => Color::from_hex(0x1ab2ff),
        Tns::W5 => Color::from_hex(0xff1ab3),
        Tns::Miss => Color::from_hex(0xcc2929),
        Tns::HitMine => Color::from_hex(0xbbbbbb),
    }
}

/// SM NoteType from a row: 4th, 8th, 12th, 16th, 24th, 32nd, 48th, 64th, 192nd.
pub fn note_type(row: i32) -> usize {
    let r = row.rem_euclid(48);
    for (i, d) in [48, 24, 16, 12, 8, 6, 4, 3].iter().enumerate() {
        if r % d == 0 {
            return i;
        }
    }
    8
}

pub fn summary(song: &Song, chart: &Chart, rate: f32, s: &Stats, cfg: &GameConfig) -> String {
    let pct = s.wife_percent();
    let (tier, grade) = judge::grade(pct, cfg.prefs.use_mid_grades);
    let w = Windows::from_prefs(&cfg.prefs);
    format!(
        "{} - {} [{} {}] {:.2}x\n{:.2}% {} ({}) {}  max combo {}\nW1 {}  W2 {}  W3 {}  W4 {}  W5 {}  Miss {}  | held {} let go {} missed {} | mines hit {}\nmean {:+.2}ms  sd {:.2}ms",
        song.artist,
        song.display_title(),
        chart.difficulty,
        chart.meter,
        rate,
        pct * 100.0,
        grade,
        tier,
        w.judge_name(),
        s.max_combo,
        s.tns[0], s.tns[1], s.tns[2], s.tns[3], s.tns[4], s.tns[5],
        s.held, s.let_go, s.missed_hold, s.tns[6],
        s.mean_ms(),
        s.sd_ms()
    )
}

struct Tex {
    tex: Texture2D,
}

pub(crate) struct Skin {
    spec: NoteSkinSpec,
    tex: HashMap<PathBuf, Tex>,
    /// NoteFieldHeight / NoteFieldWidth: sprites stretch with the column
    hs: f32,
    /// a comp skin's look (receptors on the hit line, lane colour, ...)
    look: Option<crate::osk::Look>,
}

impl Skin {
    fn load(spec: NoteSkinSpec) -> Self {
        Self::load_with(spec, HashMap::new(), None)
    }

    /// The noteskin the player chose for `game`: a comp skin, or one in the
    /// game's NoteSkins folder.
    pub(crate) fn for_cfg(cfg: &GameConfig, game: &str, buttons: &[&str]) -> Option<Self> {
        let name = cfg.modifiers.noteskin.clone().unwrap_or_default();
        let s = match crate::osk::find(&name) {
            Some(comp) => {
                let fb = cfg.game_dir.join("NoteSkins").join("dance").join("default");
                let fb = fb.is_dir().then(|| NoteSkinSpec::load(&fb, buttons, false));
                let b = crate::osk::build(&comp, buttons.len(), fb.as_ref())?;
                Self::load_with(b.spec, b.images, Some(b.look))
            }
            None => Skin::load(NoteSkinSpec::load(&cfg.noteskin_dir_for(game)?, buttons, cfg.modifiers.reverse >= 0.5)),
        };
        let th = &cfg.profile.theme;
        let mut s = s;
        s.hs = th.size("NoteFieldHeight") / th.size("NoteFieldWidth").max(0.01);
        Some(s)
    }

    pub(crate) fn load_with(spec: NoteSkinSpec, images: HashMap<PathBuf, Image>, look: Option<crate::osk::Look>) -> Self {
        let mut tex = HashMap::new();
        for (p, img) in images {
            let t = Texture2D::from_image(&img);
            t.set_filter(FilterMode::Linear);
            tex.insert(p, Tex { tex: t });
        }
        let mut want: Vec<&SpriteSpec> = Vec::new();
        for c in &spec.columns {
            for p in [&c.tap, &c.receptor, &c.hold_head, &c.hold_body, &c.hold_cap, &c.roll_head, &c.roll_body, &c.roll_cap, &c.mine, &c.lift, &c.tap_explosion, &c.hold_explosion] {
                want.extend(p.sprite.iter());
                want.extend(p.overlay.iter());
            }
        }
        if let Some(l) = &look {
            want.extend(l.hint.iter().flatten());
        }
        for s in want {
            if tex.contains_key(&s.path) {
                continue;
            }
            match s.image() {
                Some(img) => {
                    let t = Texture2D::from_image(&img);
                    t.set_filter(FilterMode::Linear);
                    tex.insert(s.path.clone(), Tex { tex: t });
                }
                None => eprintln!("noteskin: could not load {}", s.path.display()),
            }
        }
        Skin { spec, tex, hs: 1.0, look }
    }

    pub(crate) fn set_hs(&mut self, hs: f32) {
        self.hs = hs;
    }

    /// Drawn size of a sprite's frame in a column `size` px wide.
    fn dims(&self, sp: &SpriteSpec, tex: &Texture2D, size: f32) -> (f32, f32) {
        match sp.units {
            Some((w, h)) => (size * w / crate::osk::UNIT, size * h / crate::osk::UNIT * self.hs),
            None => {
                let (fw, fh) = (tex.width() / sp.cols as f32, tex.height() / sp.rows as f32);
                (size, size * fh / fw.max(1.0) * self.hs)
            }
        }
    }

    /// Drawn height of a part in a column `size` px wide (0 without a picture).
    fn part_h(&self, part: &Part, size: f32) -> f32 {
        let Some(sp) = &part.sprite else { return 0.0 };
        let Some(t) = self.tex.get(&sp.path) else { return 0.0 };
        self.dims(sp, &t.tex, size).1
    }

    /// A note's size and centre: comp skins scale notes, and with the osu!
    /// anchor a note lands with its edge on the line. `dir`: the side notes
    /// come from (+1 below, -1 above).
    fn note_at(&self, part: &Part, y: f32, size: f32, dir: f32) -> (f32, f32) {
        match &self.look {
            Some(l) => {
                let size = size * l.note_zoom;
                let y = if l.osu_anchor { y + dir * self.part_h(part, size) / 2.0 } else { y };
                (y, size)
            }
            None => (y, size),
        }
    }

    /// Long note body width.
    fn body_size(&self, size: f32) -> f32 {
        size * self.look.as_ref().map(|l| l.body_scale).unwrap_or(1.0)
    }

    /// Hit lighting width: tap (false) or hold (true).
    fn light_size(&self, size: f32, hold: bool) -> f32 {
        size * self.look.as_ref().map(|l| if hold { l.light_l } else { l.light_n }).unwrap_or(1.0)
    }

    /// The lane behind column `c` (comp skins' lane colour), full height.
    fn draw_lane(&self, x: f32, size: f32, alpha: f32) {
        if let Some(c) = self.look.as_ref().and_then(|l| l.lane) {
            draw_rectangle(x - size / 2.0, 0.0, size, screen_height(), Color::new(c.r, c.g, c.b, c.a * alpha));
        }
    }

    /// The receptor of column `c` at hit line `ry`. A comp skin's key sits
    /// with its own point on the line (turned over when notes rise), with its
    /// hit line picture; hidden receptors draw nothing (true).
    #[allow(clippy::too_many_arguments)]
    fn draw_receptor(&self, c: usize, x: f32, ry: f32, size: f32, pressed: bool, anim: f32, tint: Color, rot: f32, dir: f32) -> bool {
        let part = &self.spec.columns[c.min(self.spec.columns.len() - 1)].receptor;
        let pressed = pressed && part.overlay.is_some();
        let Some(l) = &self.look else {
            // a noteskin's press picture lies over the receptor
            let drew = !(pressed && part.overlay_replaces) && self.draw_rot(part, false, x, ry, size, 0, anim, tint, false, rot);
            return (pressed && self.draw_rot(part, true, x, ry, size, 0, anim, tint, false, rot)) || drew;
        };
        if !l.show_keys {
            return true;
        }
        if let Some(Some(h)) = l.hint.get(c) {
            let hp = Part { sprite: Some(h.clone()), ..Default::default() };
            self.draw(&hp, false, x, ry, size, 0, 0.0, tint, false);
        }
        let ks = size * l.key_zoom;
        let kh = self.part_h(part, ks);
        let kv = l.key_v.get(c).copied().unwrap_or(0.5);
        let y = ry - dir * (0.5 - kv) * kh - dir * l.key_offset * size;
        self.draw_rot(part, pressed, x, y, ks, 0, anim, tint, dir > 0.0, rot)
    }

    /// Draw a part centred at (x, y), `size` px square.
    #[allow(clippy::too_many_arguments)]
    fn draw(&self, part: &Part, overlay: bool, x: f32, y: f32, size: f32, quant: usize, anim: f32, tint: Color, flip: bool) -> bool {
        self.draw_rot(part, overlay, x, y, size, quant, anim, tint, flip, 0.0)
    }

    /// `draw` turned by `rot` more degrees (Confusion, Dizzy).
    #[allow(clippy::too_many_arguments)]
    fn draw_rot(&self, part: &Part, overlay: bool, x: f32, y: f32, size: f32, quant: usize, anim: f32, tint: Color, flip: bool, rot: f32) -> bool {
        let sprite = if overlay { part.overlay.as_ref() } else { part.sprite.as_ref() };
        let Some(sp) = sprite else { return false };
        let Some(t) = self.tex.get(&sp.path) else { return false };
        let (tw, th) = (t.tex.width(), t.tex.height());
        let fw = tw / sp.cols as f32;
        let fh = th / sp.rows as f32;
        let frame = sp.frame(anim);
        let mut sy = 0.0;
        if sp.color_spacing_y > 0.0 {
            // NoteColorType_Denominator clamps to the last colour (NoteDisplay)
            let last = ((1.0 / sp.color_spacing_y).round() as usize).max(1) - 1;
            sy = (quant.min(last) as f32 * sp.color_spacing_y * th).rem_euclid(th);
        }
        let fx = (frame % sp.cols) as f32 * fw;
        let fy = (frame / sp.cols) as f32 * fh + sy;
        let (w, h) = self.dims(sp, &t.tex, size);
        draw_texture_ex(
            &t.tex,
            x - w / 2.0,
            y - h / 2.0,
            tint,
            DrawTextureParams {
                dest_size: Some(vec2(w, h)),
                source: Some(Rect::new(fx, fy.min(th - fh), fw, fh)),
                rotation: (part.rotation + rot).to_radians(),
                flip_y: flip,
                ..Default::default()
            },
        );
        true
    }

    /// Hold body from the head at y0 to the end at y1, tiled; cap past y1.
    /// `dir`: the side the end lies on (+1 below the head, -1 above).
    #[allow(clippy::too_many_arguments)]
    fn draw_hold(&self, body: &Part, cap: &Part, x: f32, y0: f32, y1: f32, size: f32, tint: Color, dir: f32) {
        // an end that has passed the head (held on after it) leaves no body,
        // not one turned over on the far side of the receptor
        let y1 = if (y1 - y0) * dir < 0.0 { y0 } else { y1 };
        let len = (y1 - y0).abs();
        let flip = dir < 0.0;
        match body.sprite.as_ref().map(|sp| (sp, self.tex.get(&sp.path))) {
            Some((sp, Some(t))) => {
                let fw = t.tex.width() / sp.cols as f32;
                let fh = t.tex.height() / sp.rows as f32;
                let (w, seg) = self.dims(sp, &t.tex, size); // seg: px height of one tile
                if len > 0.0 && seg > 0.0 {
                    // Tiles count from the end (NoteDisplay anchors the body
                    // there): the pattern meets the cap whole and moves with
                    // the notes, and the cut tile hides under the head. Only
                    // the tiles on screen are drawn.
                    let sh = screen_height();
                    let from = if dir > 0.0 { y1 - sh } else { -y1 }; // px from the end to the screen's edge
                    let first = (from / seg).floor().max(0.0);
                    let last = ((from + sh) / seg).ceil().min((len / seg).ceil());
                    let mut k = first;
                    while k < last {
                        let (a, b) = (k * seg, ((k + 1.0) * seg).min(len));
                        let part = (b - a) / seg;
                        draw_texture_ex(
                            &t.tex,
                            x - w / 2.0,
                            if dir > 0.0 { y1 - b } else { y1 + a },
                            tint,
                            DrawTextureParams {
                                dest_size: Some(vec2(w, b - a)),
                                // the tile's end side: the picture's bottom
                                source: Some(Rect::new(0.0, fh * (1.0 - part), fw, fh * part)),
                                flip_y: flip,
                                ..Default::default()
                            },
                        );
                        k += 1.0;
                    }
                }
            }
            Some((_, None)) => {}
            None => draw_rectangle(x - size * 0.3, y0.min(y1), size * 0.6, len, Color::new(tint.r, tint.g, tint.b, 0.6 * tint.a)),
        }
        if let Some(sp) = &cap.sprite {
            if let Some(t) = self.tex.get(&sp.path) {
                let fw = t.tex.width() / sp.cols as f32;
                let fh = t.tex.height() / sp.rows as f32;
                let (size, ch) = self.dims(sp, &t.tex, size);
                // comp skins centre the tail on the end unless it hangs past it
                let cy = match &self.look {
                    Some(l) if !l.tail_attached => y1 - ch / 2.0,
                    _ if dir > 0.0 => y1,
                    _ => y1 - ch,
                };
                draw_texture_ex(
                    &t.tex,
                    x - size / 2.0,
                    cy,
                    tint,
                    DrawTextureParams { dest_size: Some(vec2(size, ch)), source: Some(Rect::new(0.0, 0.0, fw, fh)), flip_y: flip, ..Default::default() },
                );
            }
        }
    }
}

fn fallback_arrow(x: f32, y: f32, size: f32, col: usize, columns: usize, color: Color) {
    let r = size * 0.42;
    let angle: f32 = if columns == 4 { [90.0f32, 0.0, 180.0, -90.0][col] } else { 0.0 };
    let a = angle.to_radians();
    let rot = |px: f32, py: f32| vec2(x + px * a.cos() - py * a.sin(), y + px * a.sin() + py * a.cos());
    // down-pointing triangle, rotated
    draw_triangle(rot(-r, -r * 0.5), rot(r, -r * 0.5), rot(0.0, r), color);
}

enum Phase {
    Playing,
    Results { gave_up: bool },
}

/// What the HUD remembers between frames (Rebirth's element state).
struct Hud {
    seen: usize,
    /// real time of each judge event, parallel to PlayState::events
    ev_times: Vec<f32>,
    life: f32,
    /// (real time, life) at each change, for the results' life graph
    life_log: Vec<(f32, f32)>,
    held_seen: u32,
    let_go_seen: u32,
    flashes: Vec<Option<(f32, crate::noteskin::Flash)>>,
    /// (tns, late, real time)
    judgment: Option<(Tns, bool, f32)>,
    combo_at: f32,
    taps: std::collections::VecDeque<f32>,
    peak_nps: f32,
    ewma: f32,
    /// Rebirth's NPS graph: a sample every 0.2 s, newest last
    nps_samples: std::collections::VecDeque<f32>,
    nps_graph_peak: f32,
    next_sample: f32,
    offs: crate::elements::OffsetStats,
    measures: crate::elements::MeasureCounter,
    board: Option<crate::elements::Leaderboard>,
}

impl Hud {
    fn new(columns: usize) -> Hud {
        Hud {
            seen: 0,
            ev_times: Vec::new(),
            life: 0.5,
            life_log: vec![(0.0, 0.5)],
            held_seen: 0,
            let_go_seen: 0,
            flashes: vec![None; columns],
            judgment: None,
            combo_at: -10.0,
            taps: Default::default(),
            peak_nps: 0.0,
            ewma: 0.0,
            nps_samples: Default::default(),
            nps_graph_peak: 10.0,
            next_sample: 0.0,
            offs: Default::default(),
            measures: Default::default(),
            board: None,
        }
    }

    fn update(&mut self, st: &PlayState, real: f32, skin: Option<&Skin>) {
        for ev in &st.events[self.seen.min(st.events.len())..] {
            self.ev_times.push(real);
            // LifeMeterBar deltas (Rebirth metrics)
            self.life += match ev.tns {
                Tns::W1 | Tns::W2 => 0.008,
                Tns::W3 => 0.004,
                Tns::W4 => 0.0,
                Tns::W5 => -0.04,
                Tns::Miss => -0.08,
                Tns::HitMine => -0.16,
            };
            if ev.tns == Tns::HitMine {
                continue;
            }
            self.judgment = Some((ev.tns, ev.offset > 0.0, real));
            if ev.tns != Tns::Miss {
                self.ewma = 0.07 * ev.offset + 0.93 * self.ewma;
                self.taps.push_back(real);
                self.combo_at = real;
                if let Some(fl) = skin.and_then(|s| s.spec.flashes[ev.tns.index().min(4)]) {
                    if ev.col < self.flashes.len() {
                        self.flashes[ev.col] = Some((real, fl));
                    }
                }
            }
        }
        self.seen = st.events.len();
        self.offs.update(&st.events);
        let s = &st.stats;
        self.life += 0.008 * (s.held - self.held_seen) as f32 - 0.08 * (s.let_go - self.let_go_seen) as f32;
        self.held_seen = s.held;
        self.let_go_seen = s.let_go;
        self.life = self.life.clamp(0.0, 1.0);
        if self.life_log.last().map(|l| l.1) != Some(self.life) {
            self.life_log.push((real, self.life));
        }
        while self.taps.front().map(|t| real - t > 1.0).unwrap_or(false) {
            self.taps.pop_front();
        }
        if real > 1.0 {
            self.peak_nps = self.peak_nps.max(self.taps.len() as f32);
        }
        // npsdisplay.lua GraphUpdate: 100 samples, 0.2 s apart; the scale
        // only grows (from 10)
        if real >= self.next_sample {
            self.next_sample = real + 0.2;
            let nps = self.taps.len() as f32;
            self.nps_graph_peak = self.nps_graph_peak.max(nps);
            self.nps_samples.push_back(nps);
            if self.nps_samples.len() > 100 {
                self.nps_samples.pop_front();
            }
        }
    }
}

struct Session {
    hud: Hud,
    state: PlayState,
    t0: Instant,
    /// music time at t0
    music_t0: f32,
    last_real: f32,
    phase: Phase,
    printed: bool,
    /// what saving this play did (None: not saved)
    saved: Option<crate::scores::Saved>,
    /// judge the results screen shows (index into judge::JUDGES)
    view_judge: usize,
    /// what the other looks' results screens remember
    view: crate::results::View,
    /// watching a replay: what drives the play
    playback: Option<crate::replay::Playback>,
}

/// comp's logo for the window and the taskbar, from the pictures in the exe's
/// icon. Without one miniquad shows its own logo.
fn window_icon() -> Option<macroquad::miniquad::conf::Icon> {
    const ICO: &[u8] = include_bytes!("../comp.ico");
    let at = |i: usize, n: usize| ICO.get(i..i + n).map(|b| b.iter().rev().fold(0usize, |v, b| v << 8 | *b as usize));
    // an .ico starts with a list of its pictures: width, ..., size, offset
    let picture = |px: usize| {
        let entry = (0..at(4, 2)?).map(|k| 6 + 16 * k).find(|&e| at(e, 1) == Some(px))?;
        let (size, offset) = (at(entry + 8, 4)?, at(entry + 12, 4)?);
        Some(image::load_from_memory(ICO.get(offset..offset + size)?).ok()?.to_rgba8().into_raw())
    };
    Some(macroquad::miniquad::conf::Icon { small: picture(16)?.try_into().ok()?, medium: picture(32)?.try_into().ok()?, big: picture(64)?.try_into().ok()? })
}

/// Seconds from `t0` to `at`, negative when `at` came first.
fn real_since(t0: Instant, at: Instant) -> f32 {
    match at.checked_duration_since(t0) {
        Some(d) => d.as_secs_f32(),
        None => -(t0 - at).as_secs_f32(),
    }
}

/// Feed timestamped key events to the lanes bound to their keys, keeping
/// `key_down` (per lane, per key) current; `on(lane, key, down, at, lane_held)`
/// gets each change, `lane_held` being whether any key of the lane is down after it.
fn apply_key_events(events: &[crate::raw_input::KeyEvent], lanes: &[Vec<KeyCode>], key_down: &mut [Vec<bool>], mut on: impl FnMut(usize, usize, bool, Instant, bool)) {
    for ev in events {
        for (c, keys) in lanes.iter().enumerate() {
            for (i, k) in keys.iter().enumerate() {
                if *k == ev.key && key_down[c][i] != ev.down {
                    key_down[c][i] = ev.down;
                    let held = key_down[c].iter().any(|d| *d);
                    on(c, i, ev.down, ev.at, held);
                }
            }
        }
    }
}

/// Window settings from Preferences.ini.
pub fn window_conf(cfg: &GameConfig, title: String) -> Conf {
    let p = &cfg.prefs;
    Conf {
        window_title: title,
        window_width: if p.windowed { 1280 } else { p.display_width as i32 },
        window_height: if p.windowed { 720 } else { p.display_height as i32 },
        fullscreen: !p.windowed,
        high_dpi: false,
        window_resizable: true,
        icon: window_icon(),
        platform: macroquad::miniquad::conf::Platform {
            swap_interval: Some(if p.vsync { 1 } else { 0 }),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Play one chart in its own window (the `play` command).
pub fn run(args: PlayArgs) -> Result<Option<String>> {
    let conf = window_conf(&args.cfg, format!("etterna-rs - {}", args.song.display_title()));
    let out: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let out2 = out.clone();
    macroquad::Window::from_config(conf, async move {
        let PlayArgs { cfg, song, chart, mut rate, autoplay, start } = args;
        let mut ui = crate::ui::Ui::new(crate::ui::accent_from_save(&cfg.save_dir));
        ui.set_theme(&cfg);
        let mut scores = crate::scores::ScoreDb::load(&cfg);
        let mut plugins = Plugins::load(&cfg);
        plugins.set_chart(Some(crate::discord::ChartFacts::of(&song, chart, &song.charts[chart].chart_key(&song), &[])));
        match gameplay(&cfg, &song, chart, &mut rate, autoplay, start, &mut ui, &mut scores, &mut plugins, None, false, None).await {
            Ok(r) => *out2.lock().unwrap() = r,
            Err(e) => eprintln!("error: {e:#}"),
        }
    });
    let r = out.lock().unwrap().take();
    Ok(r)
}

/// Gameplay and results inside an open window. Returns when the player
/// leaves the results (or quits mid-song and leaves those); `rate` keeps
/// any rate change made on the results screen. The result is the summary
/// of the last finished play. With `watch` it plays a saved replay back;
/// with `editor` the play only runs to customize the playfield over it.
#[allow(clippy::too_many_arguments)]
pub async fn gameplay(
    cfg: &GameConfig,
    song: &Song,
    ci: usize,
    rate_io: &mut f32,
    autoplay: bool,
    start: f32,
    ui: &mut crate::ui::Ui,
    scores: &mut crate::scores::ScoreDb,
    plugins: &mut Plugins,
    watch: Option<Watch>,
    practice: bool,
    mut editor: Option<&mut crate::customize::Editor>,
) -> Result<Option<String>> {
    // pack downloads drop to the gameplay speed limit until we return
    struct Flag;
    impl Drop for Flag {
        fn drop(&mut self) {
            crate::downloads::IN_GAMEPLAY.store(false, std::sync::atomic::Ordering::Relaxed);
        }
    }
    crate::downloads::IN_GAMEPLAY.store(true, std::sync::atomic::Ordering::Relaxed);
    let _flag = Flag;
    let mut last_summary = None;
    let mut snow = crate::comp_theme::Snow::new();
    let chart = &song.charts[ci];
    let style = Style::for_steps_type(&chart.steps_type).unwrap_or(&crate::style::STYLES[0]);
    // Rebirth keeps positions and sizes per keymode
    let keyed;
    let cfg = if style.keymode == "4K" {
        cfg
    } else {
        keyed = cfg.for_keymode(style.keymode);
        &keyed
    };
    let chartkey = chart.chart_key(song);
    let td = chart.timing(&song).clone();
    let chart_notes = chart.notes();
    // Turn and Transform mods (NoteDataUtil); the chartkey stays the chart's
    let mut notes = chart_notes.clone();
    if crate::transform::any(&cfg.modifiers) {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
        crate::transform::apply(&mut notes, chart.columns().min(style.cols()), &cfg.modifiers, chart.timing(song), seed);
    }
    let valid = crate::transform::score_valid(
        &cfg.modifiers,
        chart_notes.iter().any(|n| n.kind == NoteKind::Mine),
        chart_notes.iter().any(|n| matches!(n.kind, NoteKind::Hold { .. })),
    );
    let columns = chart.columns().min(style.cols());
    let windows = Windows::from_prefs(&cfg.prefs);
    let mods = cfg.modifiers.clone();

    let skin = Skin::for_cfg(cfg, style.game, &style.buttons());
    let mut hud_assets = HudAssets::load(cfg);

    let bg = if cfg.prefs.show_backgrounds {
        song.background
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| Image::from_file_with_format(&b, None).ok())
            .map(|i| Texture2D::from_image(&i))
    } else {
        None
    };

    let mut audio = Audio::new().ok();
    let (_, max_bpm) = td.min_max_bpm();
    let measure_lines = cfg.theme_on("MeasureLines");
    let last_beat = notes.iter().map(|n| crate::chart::timing::row_to_beat(n.row)).fold(0.0f32, f32::max) + 4.0;
    let measure_beats = td.measure_beats(last_beat);

    let mut watching = watch;
    let mut practice = practice.then(Practice::default);
    let density = crate::nps::NoteRows::new(&notes, &td);
    let theme = &cfg.profile.theme;
    let loot = if theme.on("MeasureCounter") { crate::elements::nps_per_measure(&chart_notes, &td) } else { Vec::new() };
    // Leaderboard: 1 online (the chart's board at this rate), 2 local
    let board_mode = theme.num("Leaderboard") as i32;
    let online = (board_mode == 1).then(|| crate::online::Online::new(crate::online::OnlineConfig::from_cfg(cfg))).filter(|o| o.resume_session());
    if let Some(o) = &online {
        o.request_board(&chartkey);
    }
    // `start`: music time to begin at (a practice seek, or the --start option)
    let new_session = |audio: &mut Option<Audio>, rate: f32, watch: Option<&Watch>, start: f32| -> Result<Session> {
        let (windows, mirror) = match watch {
            Some(w) => (Windows::at_scale(w.judge_scale), w.mirror),
            None => (windows, mods.mirror),
        };
        let state = PlayState::new(&notes, &td, columns, rate, windows, cfg.prefs.global_offset_seconds, mirror);
        let playback = watch.map(|w| w.playback(&state));
        // Lead-in: at least 2 real seconds before the first note.
        let first = state.first_time.max(start);
        let music_start = (first - 2.0 * rate).min(start);
        let lead_in = (-music_start / rate).max(0.0);
        let t0 = match (audio.as_mut(), &song.music) {
            (Some(a), Some(m)) => a
                .play(m, rate, lead_in, music_start.max(0.0), cfg.prefs.gameplay_music_volume())
                .unwrap_or_else(|e| {
                    eprintln!("audio: {e:#}");
                    Instant::now()
                }),
            _ => Instant::now(),
        };
        let mut state = state;
        if start > 0.0 {
            // skip notes before the start point
            for n in state.notes.iter_mut() {
                if n.time < music_start {
                    n.tns = Some(Tns::W1);
                    if let Some(h) = n.hold.as_mut() {
                        h.result = Some(HoldResult::Held);
                    }
                }
            }
            state.stats.total_taps = state.notes.iter().filter(|n| n.time >= music_start && n.judgable && n.kind.is_scored_tap()).count() as u32;
        }
        let mut hud = Hud::new(columns);
        hud.measures = crate::elements::MeasureCounter::new(&loot);
        Ok(Session { hud, state, t0, music_t0: music_start, last_real: 0.0, phase: Phase::Playing, printed: false, saved: None, view_judge: judge_index(windows.scale), view: Default::default(), playback })
    };

    let mut sess = new_session(&mut audio, *rate_io, watching.as_ref(), start)?;
    let km = cfg.keymap.clone();
    let lanes = km.lanes_for(style);
    let any_pressed = |keys: &[KeyCode]| keys.iter().any(|k| is_key_pressed(*k));
    let mut lane_down = vec![false; columns];
    // ArrowEffects: Mini comes from ReceptorSize as Rebirth sets it
    let mut effects = crate::arrow_effects::ArrowEffects::new(&mods, columns, &style.x, 2.0 - cfg.profile.theme.receptor_size / 50.0);
    effects.read_bpm = max_bpm.min(600.0).max(1.0);
    effects.no_glow = cfg.prefs.raw.get("NoGlow").is_some_and(|v| v.trim() == "1");
    // InputFilter's InputDebounceTime, per key
    let debounce = cfg.prefs.raw.get("InputDebounceTime").and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(0.0).max(0.0);
    let mut debouncers: Vec<Vec<crate::elements::Debounce>> = lanes.iter().map(|k| vec![Default::default(); k.len()]).collect();
    // keys timestamped as they happen (raw_input.rs), else read once a frame
    let listener = lanes.iter().flatten().all(|k| crate::raw_input::knows(*k)).then(crate::raw_input::listen).flatten();
    let mut key_events = Vec::new();
    let mut key_down: Vec<Vec<bool>> = lanes.iter().map(|k| k.iter().map(|k| is_key_down(*k)).collect()).collect();
    // what Discord was last told: (on results, the session's start, rate)
    let mut presence: Option<(bool, Instant, f32)> = None;
    // A key press started a new session without a frame in between: the press
    // still reads as new, so it must not be acted on a second time.
    let mut input_used = false;

    loop {
        let fresh_input = !std::mem::take(&mut input_used);
        ui.begin();
        plugins.tick(ui);
        // what is being customized shows at once
        let edited = editor.as_mut().map(|e| e.live(style.keymode));
        let cfg = edited.as_deref().unwrap_or(cfg);
        let rate = *rate_io;
        let real = sess.t0.elapsed().as_secs_f32();
        let paused_at = practice.as_ref().and_then(|p| p.paused);
        let t = paused_at.unwrap_or(sess.music_t0 + real * rate);
        let dt_real = (real - sess.last_real).max(0.0);
        sess.last_real = real;
        if let Some(l) = &listener {
            l.drain(&mut key_events);
        }

        // ---- input
        if fresh_input && any_pressed(&km.restart) && editor.is_none() {
            if let Some(p) = practice.as_mut() {
                p.paused = None;
            }
            sess = new_session(&mut audio, *rate_io, watching.as_ref(), start)?;
            input_used = true;
            continue;
        }
        match sess.phase {
            Phase::Playing => {
                if any_pressed(&km.back) && editor.is_none() {
                    if let Some(a) = audio.as_mut() {
                        a.stop();
                    }
                    sess.phase = Phase::Results { gave_up: true };
                }
                if let Some(pr) = practice.as_mut().filter(|_| fresh_input) {
                    match practice_input(pr, cfg, &km, t, density.last_time(), rate, &mut sess) {
                        PracticeAct::None => {}
                        PracticeAct::Seek(pos) => {
                            sess = new_session(&mut audio, *rate_io, None, pos)?;
                            input_used = true;
                            continue;
                        }
                        PracticeAct::Rate(d) => {
                            *rate_io = (((*rate_io + d) * 100.0).round() / 100.0).clamp(0.05, 3.0);
                            sess = new_session(&mut audio, *rate_io, None, t)?;
                            input_used = true;
                            continue;
                        }
                        PracticeAct::Pause => {
                            if let Some(a) = audio.as_mut() {
                                a.stop();
                            }
                        }
                        PracticeAct::Resume(pos) => {
                            // music_t0 so that `t` carries on from `pos` now
                            if let (Some(a), Some(m)) = (audio.as_mut(), &song.music) {
                                if let Err(e) = a.play(m, rate, 0.0, pos.max(0.0), cfg.prefs.gameplay_music_volume()) {
                                    eprintln!("audio: {e:#}");
                                }
                            }
                            sess.music_t0 = pos - sess.t0.elapsed().as_secs_f32() * rate;
                        }
                    }
                    if pr.paused.is_some() {
                        sess.last_real = real;
                        lane_down.iter_mut().for_each(|d| *d = false);
                    }
                }
                if paused_at.is_some() {
                    // frozen: draw only
                } else if let Some(pb) = sess.playback.as_mut() {
                    pb.drive(&mut sess.state, t);
                    lane_down.copy_from_slice(&sess.state.held[..columns]);
                } else if autoplay {
                    sess.state.autoplay(t);
                    for c in 0..columns {
                        lane_down[c] = sess.state.held[c];
                    }
                } else if listener.is_some() {
                    let t0 = sess.t0;
                    let mt = |at: Instant| sess.music_t0 + real_since(t0, at) * rate;
                    if debounce > 0.0 {
                        // per lane the earliest reported press, else release, as below
                        let mut press_at: Vec<Option<f32>> = vec![None; columns];
                        let mut release_at: Vec<Option<f32>> = vec![None; columns];
                        let mut note = |c: usize, rep: Option<(bool, f32)>| {
                            if let Some((v, at)) = rep {
                                let slot = if v { &mut press_at[c] } else { &mut release_at[c] };
                                *slot = Some(slot.map_or(at, |s: f32| s.min(at)));
                            }
                        };
                        apply_key_events(&key_events, &lanes, &mut key_down, |c, i, down, at, _| {
                            if c < columns {
                                note(c, debouncers[c][i].feed(down, real_since(t0, at), debounce));
                            }
                        });
                        for c in 0..columns {
                            for (d, &raw) in debouncers[c].iter_mut().zip(&key_down[c]) {
                                note(c, d.feed(raw, real, debounce));
                            }
                        }
                        for c in 0..columns {
                            let down = debouncers[c].iter().any(|d| d.reported);
                            if let Some(at) = press_at[c] {
                                sess.state.step(c, sess.music_t0 + at * rate, true);
                            } else if let Some(at) = release_at[c].filter(|_| !down) {
                                sess.state.step(c, sess.music_t0 + at * rate, false);
                            }
                            sess.state.held[c] = down;
                            lane_down[c] = down;
                        }
                    } else {
                        let state = &mut sess.state;
                        apply_key_events(&key_events, &lanes, &mut key_down, |c, _, down, at, lane_held| {
                            if c < columns && (down || !lane_held) {
                                state.step(c, mt(at), down);
                            }
                        });
                        for c in 0..columns {
                            let down = key_down[c].iter().any(|d| *d);
                            sess.state.held[c] = down;
                            lane_down[c] = down;
                        }
                    }
                } else {
                    for (c, keys) in lanes.iter().enumerate().take(columns) {
                        if debounce > 0.0 {
                            let mut press_at: Option<f32> = None;
                            let mut release_at: Option<f32> = None;
                            for (k, d) in keys.iter().zip(debouncers[c].iter_mut()) {
                                let raw = is_key_down(*k);
                                let mut feed = |v: bool| {
                                    if let Some((v, at)) = d.feed(v, real, debounce) {
                                        let slot = if v { &mut press_at } else { &mut release_at };
                                        *slot = Some(slot.map_or(at, |s: f32| s.min(at)));
                                    }
                                };
                                if is_key_pressed(*k) && !raw {
                                    // tapped within one frame
                                    feed(true);
                                }
                                feed(raw);
                            }
                            let down = debouncers[c].iter().any(|d| d.reported);
                            let mt = |at: f32| sess.music_t0 + at * rate;
                            if let Some(at) = press_at {
                                sess.state.step(c, mt(at), true);
                            } else if let Some(at) = release_at.filter(|_| !down) {
                                sess.state.step(c, mt(at), false);
                            }
                            sess.state.held[c] = down;
                            lane_down[c] = down;
                            continue;
                        }
                        let down = keys.iter().any(|k| is_key_down(*k));
                        let pressed = keys.iter().any(|k| is_key_pressed(*k));
                        let released = keys.iter().any(|k| is_key_released(*k)) && !down;
                        if pressed {
                            sess.state.step(c, t, true);
                        } else if released {
                            sess.state.step(c, t, false);
                        }
                        sess.state.held[c] = down;
                        lane_down[c] = down;
                    }
                }
                if listener.is_some() && (paused_at.is_some() || autoplay || sess.playback.is_some()) {
                    // not played by hand: only keep track of which keys are down
                    apply_key_events(&key_events, &lanes, &mut key_down, |_, _, _, _, _| {});
                }
                if paused_at.is_none() {
                    sess.state.update(t, dt_real);
                    let judged = sess.hud.seen;
                    sess.hud.update(&sess.state, real, skin.as_ref());
                    if plugins.wants(Hook::Judge) {
                        for ev in &sess.state.events[judged.min(sess.state.events.len())..] {
                            plugins.call(Hook::Judge, judge_facts(ev), None);
                        }
                    }
                    sess.hud.measures.update(td.beat_at_time(t).0);
                }
                if board_mode != 0 && sess.hud.board.is_none() {
                    let entry = |name: String, wife: f32, ssr: Option<f32>, tns: [u32; 6], combo: u32| crate::elements::Entry { name, wife, ssr, tns, combo, me: false };
                    let list = if board_mode == 2 {
                        let mut v: Vec<_> = scores
                            .for_chart(&chartkey)
                            .iter()
                            .filter(|sc| crate::scores::same_rate(sc.rate, rate))
                            .map(|sc| entry(cfg.profile.display_name.clone(), sc.wife, sc.overall, [sc.tns[0], sc.tns[1], sc.tns[2], sc.tns[3], sc.tns[4], sc.tns[5]], sc.max_combo))
                            .collect();
                        v.sort_by(|a, b| b.wife.total_cmp(&a.wife));
                        Some(v)
                    } else {
                        online.as_ref().and_then(|o| o.board(&chartkey)).map(|b| {
                            let mut v: Vec<_> = b
                                .iter()
                                .filter(|sc| crate::scores::same_rate(sc.rate, rate))
                                .map(|sc| entry(sc.username.clone(), sc.wife, Some(sc.overall), sc.tns.map(|n| n.max(0) as u32), sc.max_combo.max(0) as u32))
                                .collect();
                            v.sort_by(|a, b| b.wife.total_cmp(&a.wife));
                            v
                        })
                    };
                    let me = if board_mode == 2 { cfg.profile.display_name.clone() } else { cfg.profile.online_user.clone().unwrap_or_default() };
                    if let Some(list) = list {
                        sess.hud.board = Some(crate::elements::Leaderboard::new(list, &me));
                    } else if online.as_ref().is_some_and(|o| o.board_failed(&chartkey)) {
                        sess.hud.board = Some(crate::elements::Leaderboard::new(Vec::new(), &me));
                    }
                }
                if let Some(b) = sess.hud.board.as_mut() {
                    let st = &sess.state.stats;
                    b.update(st.current_percent(), [st.tns[0], st.tns[1], st.tns[2], st.tns[3], st.tns[4], st.tns[5]], st.combo);
                }
                let done = paused_at.is_none()
                    && (sess.state.finished(t) && audio.as_ref().map(|a| a.finished()).unwrap_or(true) || sess.state.finished(t - 3.0 * rate));
                if done && editor.is_some() {
                    sess = new_session(&mut audio, rate, None, 0.0)?;
                    continue;
                }
                if done {
                    if let Some(a) = audio.as_mut() {
                        a.stop();
                    }
                    sess.phase = Phase::Results { gave_up: false };
                }
            }
            Phase::Results { .. } => {
                if !sess.printed {
                    let s = summary(song, chart, *rate_io, &sess.state.stats, cfg);
                    println!("{s}");
                    last_summary = Some(s);
                    sess.printed = true;
                    let gave_up = matches!(sess.phase, Phase::Results { gave_up: true });
                    if watching.is_none() && practice.is_none() && save_allowed(autoplay, gave_up, *rate_io, start, &sess.state.stats) {
                        let pack = song.dir.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let played = (sess.state.last_time - sess.state.first_time) / *rate_io;
                        let mut sc = crate::scores::from_play(
                            &sess.state.stats,
                            &chartkey,
                            *rate_io,
                            windows.scale,
                            cfg.prefs.use_mid_grades,
                            mods.to_mod_string(),
                            &pack,
                            &song.display_title(),
                            &chart.difficulty,
                            played,
                        );
                        sc.valid = valid;
                        crate::scores::set_ssrs(&mut sc, chart, song);
                        let key = sc.key.clone();
                        let upload = crate::upload::should_upload(cfg).then(|| sc.clone());
                        let saved = scores.add(sc);
                        if saved.error.is_none() {
                            let r = crate::replay::Replay::from_stats(&sess.state.stats);
                            if let Err(e) = crate::replay::save_to(&crate::replay::own_dir(), &key, &r) {
                                eprintln!("saving replay: {e}");
                            }
                            let d = crate::replay::InputData::from_play(&sess.state, &chartkey, &key, td.offset, cfg.prefs.global_offset_seconds, &mods.to_mod_string());
                            if let Err(e) = crate::replay::save_input_to(&crate::replay::own_input_dir(), &d) {
                                eprintln!("saving input data: {e}");
                            }
                            // EtternaOnline: the score with its replay, as Etterna sends it
                            if let Some(score) = upload {
                                let timestamps = r.taps.iter().map(|t| td.time_at_row(t.row) / *rate_io).collect();
                                let notes = sess.state.notes.iter().filter(|n| n.judgable && n.kind.is_scored_tap()).count();
                                let top_score = crate::upload::top_score(scores, &chartkey, &key);
                                crate::upload::submit(cfg, crate::upload::Job { score, replay: r, timestamps, input: Some(d), notes, top_score });
                            }
                        }
                        if let Some(e) = &saved.error {
                            eprintln!("saving score: {e}");
                        }
                        sess.saved = Some(saved);
                    }
                }
                if any_pressed(&km.back) || sess.view.leave {
                    if let Some(a) = audio.as_mut() {
                        a.stop();
                    }
                    break;
                }
                if any_pressed(&km.start) || is_key_pressed(KeyCode::Enter) {
                    watching = None;
                    if let Some(p) = practice.as_mut() {
                        p.paused = None;
                    }
                    sess = new_session(&mut audio, *rate_io, None, start)?;
                    continue;
                }
                // watch the play just finished (or the replay again)
                if is_key_pressed(KeyCode::R) && !sess.state.stats.input_data.is_empty() {
                    if watching.is_none() {
                        let d = crate::replay::InputData::from_play(&sess.state, &chartkey, "", td.offset, cfg.prefs.global_offset_seconds, "");
                        watching = Some(Watch { input: Some(d), replay: None, mirror: mods.mirror, judge_scale: sess.state.windows.scale });
                    }
                    sess = new_session(&mut audio, *rate_io, watching.as_ref(), start)?;
                    continue;
                }
                // comp_accuracy: Up/Down pick the accuracy system; EffectUp/Down
                // rejudge the play (Wife3, as in Rebirth) or step the judge / OD
                let played_j = judge_index(windows.scale) as i32 + 1;
                // the accuracy systems are comp's; the other looks highlight columns
                let own = ui.look.kind == crate::look::Kind::Comp;
                for (keys, d) in [(&km.menu_up, -1), (&km.menu_down, 1)] {
                    if any_pressed(keys) {
                        if own {
                            crate::accuracy::step(d, 0, played_j);
                        } else {
                            sess.view.highlight(d, columns);
                        }
                    }
                }
                let wife3_view = !own || crate::accuracy::current(played_j).0 == crate::accuracy::Measure::Wife3;
                if any_pressed(&km.effect_up) {
                    if !wife3_view {
                        crate::accuracy::step(0, 1, played_j);
                    } else if sess.view_judge + 1 < judge::JUDGES.len() {
                        sess.view_judge += 1;
                    }
                }
                if any_pressed(&km.effect_down) {
                    if !wife3_view {
                        crate::accuracy::step(0, -1, played_j);
                    } else if sess.view_judge > 0 {
                        sess.view_judge -= 1;
                    }
                }
                // a replay keeps its rate; changing it starts a normal play
                if any_pressed(&km.menu_right) {
                    *rate_io = ((*rate_io + 0.05) * 100.0).round() / 100.0;
                    watching = None;
                    sess = new_session(&mut audio, *rate_io, None, start)?;
                    continue;
                }
                if any_pressed(&km.menu_left) && *rate_io > 0.3 {
                    *rate_io = ((*rate_io - 0.05) * 100.0).round() / 100.0;
                    watching = None;
                    sess = new_session(&mut audio, *rate_io, None, start)?;
                    continue;
                }
            }
        }

        // Discord: each new play (restart, seek, replay, rate change) and the results
        let on_results = matches!(sess.phase, Phase::Results { .. });
        let news = editor.is_none() && presence != Some((on_results, sess.t0, *rate_io));
        if news {
            presence = Some((on_results, sess.t0, *rate_io));
            if on_results {
                let wife = sess.saved.as_ref().filter(|s| s.error.is_none()).map(|_| sess.state.stats.wife_percent());
                crate::discord::results(cfg, *rate_io, wife);
            } else {
                let prefix = if watching.is_some() {
                    "Replaying: "
                } else if practice.is_some() {
                    "Practicing: "
                } else {
                    ""
                };
                let length = (sess.state.last_time - sess.music_t0) / *rate_io;
                crate::discord::playing(cfg, *rate_io, prefix, sess.t0.elapsed().as_secs_f32(), length);
            }
        }

        let kind = if editor.is_some() {
            "customize"
        } else if watching.is_some() {
            "replay"
        } else if practice.is_some() {
            "practice"
        } else if autoplay {
            "autoplay"
        } else {
            "play"
        };
        if news {
            let h = if on_results { Hook::Finish } else { Hook::Start };
            if plugins.wants(h) {
                let facts = play_facts(&sess, plugins.chart(*rate_io), cfg, *rate_io, t, kind);
                plugins.call(h, facts, None);
            }
        }

        // ---- draw
        clear_background(BLACK);
        let sw = screen_width();
        let sh = screen_height();

        if let Some(bg) = &bg {
            // the other looks' results show it as dim as their themes do
            let b = match (&sess.phase, ui.look.kind) {
                (Phase::Results { .. }, crate::look::Kind::TilDeath) => 0.4,
                (Phase::Results { .. }, crate::look::Kind::Rebirth) => 0.3,
                _ => cfg.prefs.bg_brightness.clamp(0.0, 1.0),
            };
            let (tw, th) = (bg.width(), bg.height());
            let scale = (sw / tw).max(sh / th);
            draw_texture_ex(bg, (sw - tw * scale) / 2.0, (sh - th * scale) / 2.0, Color::new(b, b, b, 1.0),
                DrawTextureParams { dest_size: Some(vec2(tw * scale, th * scale)), ..Default::default() });
        }
        // the skin's snow: always on results, in gameplay only with SnowInGameplay (dimmed like the background)
        let on_results = matches!(sess.phase, Phase::Results { .. });
        if crate::comp_theme::snow_on(cfg, !on_results) {
            snow.draw(if on_results { 1.0 } else { cfg.prefs.bg_brightness.clamp(0.0, 1.0) });
        }

        if let Phase::Results { gave_up } = sess.phase {
            let mode = if watching.is_some() {
                Some("Replay")
            } else if practice.is_some() {
                Some("Practice")
            } else {
                None
            };
            let view_scale = judge::JUDGES[sess.view_judge].0;
            if ui.look.kind == crate::look::Kind::Comp {
                // what the play was worth, as EtternaOnline rates it
                let ssr = sess.saved.as_ref().and_then(|sv| scores.for_chart(&chartkey).iter().find(|s| s.key == sv.key)?.overall).filter(|v| *v > 0.0);
                draw_results(ui, song, chart, rate, &sess.state, cfg, gave_up, autoplay, mode, sess.saved.as_ref(), scores.pb_at(&chartkey, rate), view_scale, &chartkey, ssr, plugins.msd(rate));
            } else {
                let status = save_status(rate, gave_up, autoplay, mode, sess.saved.as_ref(), scores.pb_at(&chartkey, rate));
                crate::results::Results {
                    song,
                    chart,
                    rate,
                    st: &sess.state,
                    cfg,
                    mode,
                    status: &status,
                    scores: scores.for_chart(&chartkey),
                    key: sess.saved.as_ref().map(|s| s.key.as_str()),
                    msd: plugins.msd(rate),
                    life: &sess.hud.life_log,
                    music_t0: sess.music_t0,
                    view_scale,
                }
                .draw(ui, &mut sess.view);
            }
            if plugins.wants(Hook::Results) {
                let facts = play_facts(&sess, plugins.chart(rate), cfg, rate, t, kind);
                plugins.call(Hook::Results, facts, Some(&mut *ui));
            }
            crate::ui::check_shot();
            crate::frame_limit::wait_menu(cfg.prefs.frame_limit);
            next_frame().await;
            continue;
        }

        if plugins.wants(Hook::Behind) {
            let facts = play_facts(&sess, plugins.chart(rate), cfg, rate, t, kind);
            plugins.call(Hook::Behind, facts, Some(&mut *ui));
        }

        let f = Field::new(cfg, style, sw, sh);
        let t_vis = t - cfg.prefs.visual_delay_seconds * rate;
        let (cur_beat, _, _) = td.beat_at_time(t_vis + rate * cfg.prefs.global_offset_seconds);
        effects.music_rate = rate;
        effects.update(cur_beat, t_vis, real);
        let ae = &effects;
        use crate::arrow_effects::Y_REVERSE_OFFSET_PIXELS as REV;
        // column pixels past the receptor (speed and acceleration mods)
        let y_off = |col: usize, time: f32, beat: f32| -> f32 { ae.get_y_offset(col, beat, time) };
        let ypos = |col: usize, off: f32| f.y_at(ae.get_y_pos(col, off, REV, true));
        let xpos = |col: usize, off: f32| f.x_at(col, ae.get_x_pos(col, off));
        let col_dir = |col: usize| if ae.get_reverse_percent_for_column(col) > 0.5 { -1.0 } else { 1.0 };
        let (_, draw_before) = ae.draw_distances(crate::arrow_effects::DRAW_DISTANCE_AFTER_TARGETS_PIXELS, crate::arrow_effects::DRAW_DISTANCE_BEFORE_TARGETS_PIXELS);
        let alpha = |col: usize, off: f32| ae.get_alpha(col, off, None, REV, draw_before, crate::arrow_effects::FADE_BEFORE_TARGETS_PERCENT);
        let on_screen = |y: f32| y > -f.arrow_h() * 2.0 && y < sh + f.arrow_h() * 2.0;
        let anim_beat = cur_beat;
        let theme = &cfg.profile.theme;

        // screen filter (Notefield board.lua)
        if theme.screen_filter > 0.0 {
            let (x, w) = f.board();
            draw_rectangle(x, 0.0, w, sh, Color::new(0.0, 0.0, 0.0, theme.screen_filter.clamp(0.0, 1.0)));
        }

        // measure lines (NoteField::DrawBeatBars; Rebirth: BarMeasureAlpha
        // 0.4, the 4th/8th/16th bars at 0). In Etterna the bars ignore the
        // column zoom (NoteFieldHeight) and drift off the notes; here they
        // stay on the notes. #TIMESIGNATURES decide the spacing.
        if measure_lines {
            let rs = col_dir(0);
            let half = style.width() * f.m / 2.0;
            let (x0, x1) = (f.cx + f.p * (f.nfx - f.m * half), f.cx + f.p * (f.nfx + f.m * half));
            let first = measure_beats.partition_point(|&b| b < cur_beat).saturating_sub(1);
            for &beat in &measure_beats[first..] {
                let time = td.time_at_beat(beat);
                let off = y_off(0, time, beat);
                let y = ypos(0, off);
                if (rs > 0.0 && y > sh + 10.0) || (rs < 0.0 && y < -10.0) || off > 4000.0 {
                    break;
                }
                let bh = 8.0 * f.m * f.p;
                draw_rectangle(x0, y - bh / 2.0, x1 - x0, bh, Color::new(1.0, 1.0, 1.0, 0.4));
            }
        }

        // Tiny shrinks the notes, not the field
        let size = f.arrow_w() * ae.get_zoom();
        let receptor_rot = ae.receptor_get_rotation_z();
        // receptors (Dark hides them)
        let recep_a = ae.receptor_alpha(None);
        for c in 0..columns {
            if recep_a <= 0.0 {
                break;
            }
            let (x, ry) = (xpos(c, 0.0), ypos(c, 0.0));
            let drawn = skin.as_ref().map(|s| {
                s.draw_lane(x, size, recep_a);
                s.draw_receptor(c, x, ry, size, lane_down[c], anim_beat, Color::new(1.0, 1.0, 1.0, recep_a), receptor_rot, col_dir(c))
            });
            if drawn != Some(true) {
                let a = if lane_down[c] { 0.9 } else { 0.4 };
                fallback_arrow(x, ry, size, c, columns, Color::new(0.8, 0.8, 0.8, a * recep_a));
            }
        }

        // notes, far ones first
        let hide_at = match cfg.prefs.min_tns_to_hide_notes.as_str() {
            "W1" => Tns::W1,
            "W2" => Tns::W2,
            "W4" => Tns::W4,
            "W5" => Tns::W5,
            "Miss" | "None" => Tns::Miss,
            _ => Tns::W3,
        };
        let gray = skin.as_ref().map(|s| s.spec.let_go_gray).unwrap_or(0.25);
        let tail_off = skin.as_ref().map(|s| s.spec.hold_body_tail_offset).unwrap_or(0.0);
        let mut holding = vec![false; columns];
        // Long notes go under the taps, each over the end of the one before
        // (NoteField: holds first, in order); then the taps, far ones first.
        let count = sess.state.notes.len();
        for (long, i) in (0..count).map(|i| (true, i)).chain((0..count).rev().map(|i| (false, i))) {
            let n = &sess.state.notes[i];
            if n.hold.is_some() != long {
                continue;
            }
            let off = y_off(n.col, n.time, n.beat);
            let y = ypos(n.col, off);
            let x = xpos(n.col, off);
            let a = alpha(n.col, off);
            let cs = skin.as_ref().map(|s| &s.spec.columns[n.col.min(s.spec.columns.len() - 1)]);
            if let Some(h) = &n.hold {
                if h.active {
                    holding[n.col] = true;
                }
                let receptor_y = ypos(n.col, 0.0);
                let end_off = y_off(n.col, h.end_time, h.end_beat);
                let y_end = ypos(n.col, end_off);
                if h.result == Some(HoldResult::Held) || h.result.is_some() && !on_screen(y_end) {
                    continue;
                }
                let (y_head, x, a) = if h.active { (receptor_y, xpos(n.col, 0.0), alpha(n.col, 0.0)) } else { (y, x, a) };
                if !(on_screen(y_head) || on_screen(y_end) || (y_head - receptor_y) * (y_end - receptor_y) < 0.0) {
                    continue;
                }
                // NoteDisplay: colour = lerp(HoldLetGoGrayPercent, 1, life)
                let dead = matches!(h.result, Some(HoldResult::LetGo | HoldResult::Missed)) || n.tns == Some(Tns::Miss);
                let life = if dead { 0.0 } else { h.life.clamp(0.0, 1.0) };
                let v = gray + (1.0 - gray) * life;
                let tint = Color::new(v, v, v, a);
                let dir = col_dir(n.col);
                // the body stops StopDrawingHoldBodyOffsetFromTail short of the tail
                let y_body_end = y_end + dir * tail_off * f.m * f.zh * f.p;
                if let (Some(s), Some(cs)) = (&skin, cs) {
                    let (body, cap) = if h.roll { (&cs.roll_body, &cs.roll_cap) } else { (&cs.hold_body, &cs.hold_cap) };
                    s.draw_hold(body, cap, x, y_head, y_body_end, s.body_size(size), tint, dir);
                    let head = if h.roll { &cs.roll_head } else { &cs.hold_head };
                    let rot = ae.get_rotation_z(n.beat, true);
                    let (hy, hs) = s.note_at(head, y_head, size, dir);
                    if !s.draw_rot(head, false, x, hy, hs, note_type(n.row), anim_beat, tint, false, rot) {
                        fallback_arrow(x, y_head, size, n.col, columns, tint);
                    }
                } else {
                    let w = size * 0.5;
                    draw_rectangle(x - w / 2.0, y_head.min(y_end), w, (y_end - y_head).abs(), Color::new(0.3, 0.8, 0.3, 0.7 * tint.a));
                    fallback_arrow(x, y_head, size, n.col, columns, tint);
                }
                continue;
            }
            if !on_screen(y) || a <= 0.0 {
                continue;
            }
            match n.tns {
                Some(Tns::HitMine) => continue,
                Some(tns) if tns <= hide_at || n.kind == NoteKind::Mine => continue,
                _ => {}
            }
            let quant = note_type(n.row);
            let rot = ae.get_rotation_z(n.beat, false);
            let drawn = match (&skin, cs) {
                (Some(s), Some(cs)) => {
                    let part = match n.kind {
                        NoteKind::Mine => &cs.mine,
                        NoteKind::Lift => &cs.lift,
                        _ => &cs.tap,
                    };
                    let (ny, ns) = if n.kind == NoteKind::Mine { (y, size) } else { s.note_at(part, y, size, col_dir(n.col)) };
                    s.draw_rot(part, false, x, ny, ns, quant, anim_beat, Color::new(1.0, 1.0, 1.0, a), false, rot)
                }
                _ => false,
            };
            if !drawn {
                if n.kind == NoteKind::Mine {
                    draw_circle(x, y, size * 0.3, Color::new(0.9, 0.2, 0.2, 0.9 * a));
                } else {
                    const Q: [u32; 9] = [0xff3030, 0x3070ff, 0xb040ff, 0xffe030, 0xff60c0, 0xff9020, 0x40e0ff, 0x40ff60, 0x909090];
                    let mut c = Color::from_hex(Q[quant]);
                    c.a = a;
                    fallback_arrow(x, y, size, n.col, columns, c);
                }
            }
        }

        // ghost arrows: the hit flash and the held glow sit over the notes
        if let Some(s) = &skin {
            for c in 0..columns {
                let cs = &s.spec.columns[c.min(s.spec.columns.len() - 1)];
                let (x, receptor_y) = (xpos(c, 0.0), ypos(c, 0.0));
                if holding[c] {
                    s.draw(&cs.hold_explosion, false, x, receptor_y, s.light_size(size, true), 0, real * 8.0, WHITE, false);
                }
                if let Some((at, fl)) = sess.hud.flashes[c] {
                    let e = real - at;
                    let (zoom, a) = if e < fl.grow {
                        (fl.zoom_from + (fl.zoom_to - fl.zoom_from) * e / fl.grow.max(1e-4), 1.0)
                    } else {
                        (fl.zoom_to, 1.0 - (e - fl.grow) / fl.fade.max(1e-4))
                    };
                    if a > 0.0 {
                        let col = Color::new(fl.color[0], fl.color[1], fl.color[2], fl.color[3] * a);
                        s.draw(&cs.tap_explosion, false, x, receptor_y, s.light_size(size, false) * zoom, 0, 0.0, col, false);
                    } else {
                        sess.hud.flashes[c] = None;
                    }
                }
            }
        }

        if theme.num("LaneCover") != 0.0 {
            let bpm = td.bpm_at_row(crate::chart::timing::beat_to_row(cur_beat)) * rate;
            let speed = match mods.speed {
                ScrollSpeed::X(x) => x * bpm,
                ScrollSpeed::C(c) => c,
                ScrollSpeed::M(m) => m * bpm / max_bpm.max(1.0),
            };
            draw_lane_cover(ui, theme, &f, real, speed);
        }

        let badge = if watching.is_some() {
            Some("REPLAY")
        } else if practice.is_some() {
            Some("PRACTICE")
        } else if autoplay {
            Some("AUTOPLAY")
        } else {
            None
        };
        let table_msd = plugins.msd(rate);
        hud_assets.comp.update(cfg, scores, song, chart, &chartkey, rate, table_msd, sess.state.windows.scale, style.keymode == "4K" && columns == 4);
        draw_hud(ui, cfg, song, chart, rate, table_msd, badge, &sess, &f, t, real, &hud_assets, &td);
        if let Some(pr) = &practice {
            draw_practice_graph(ui, cfg, &density, columns, rate, t, pr, real, &td);
            if pr.paused.is_some() {
                draw_frame_paused(ui);
            }
        }
        if plugins.wants(Hook::Play) {
            let facts = play_facts(&sess, plugins.chart(rate), cfg, rate, t, kind);
            plugins.call(Hook::Play, facts, Some(&mut *ui));
        }
        if let Some(ed) = editor.as_mut() {
            let judgment = hud_assets.judgment.as_ref().map_or((164.0, 40.0), |(t, c, r, dbl)| {
                let unit = if *dbl { 0.5 } else { 1.0 };
                (t.width() / *c as f32 * unit, t.height() / *r as f32 * unit)
            });
            if let Some(exit) = ed.frame(ui, &f, judgment, plugins) {
                ed.exit = exit;
                if let Some(a) = audio.as_mut() {
                    a.stop();
                }
                break;
            }
        }

        crate::ui::check_shot();
        crate::frame_limit::wait_gameplay(cfg.prefs.frame_limit_gameplay, listener.is_some());
        next_frame().await;
    }
    Ok(last_summary)
}

/// Judgments as plugins know them, in Tns order.
const JUDGMENTS: [&str; 7] = ["marvelous", "perfect", "great", "good", "bad", "miss", "mine"];

/// What plugins are told about a play or its results.
fn play_facts(sess: &Session, chart: Facts, cfg: &GameConfig, rate: f32, t: f32, kind: &'static str) -> Facts {
    let (st, s) = (&sess.state, &sess.state.stats);
    let (results, gave_up) = match sess.phase {
        Phase::Playing => (false, false),
        Phase::Results { gave_up } => (true, gave_up),
    };
    // the whole chart once it's over, the notes so far before that
    let wife = if results { s.wife_percent() } else { s.current_percent() };
    let judgments: Facts = JUDGMENTS.iter().zip(s.tns).map(|(k, n)| (*k, n.into())).collect();
    vec![
        ("chart", chart.into()),
        ("kind", kind.into()),
        ("player", cfg.profile.display_name.as_str().into()),
        ("rate", rate.into()),
        ("time", (t / rate).into()),
        ("first", (st.first_time / rate).into()),
        ("last", (st.last_time / rate).into()),
        ("wife", (wife * 100.0).into()),
        ("grade", judge::grade(wife, cfg.prefs.use_mid_grades).1.into()),
        ("combo", s.combo.into()),
        ("max_combo", s.max_combo.into()),
        ("judgments", judgments.into()),
        ("held", s.held.into()),
        ("dropped", (s.let_go + s.missed_hold).into()),
        ("life", sess.hud.life.into()),
        ("nps", (sess.hud.taps.len() as u32).into()),
        ("gave_up", gave_up.into()),
    ]
}

fn judge_facts(ev: &crate::play::JudgeEvent) -> Facts {
    let mut f: Facts = vec![("column", (ev.col as u32 + 1).into()), ("judgment", JUDGMENTS[ev.tns.index()].into())];
    // a miss has no timing
    if ev.tns < Tns::Miss {
        f.push(("offset", (ev.offset * 1000.0).into()));
    }
    f
}

/// What a frame of practice input asks for.
enum PracticeAct {
    None,
    /// start over from this music time
    Seek(f32),
    /// change the rate by this much, carrying on from here
    Rate(f32),
    Pause,
    /// carry on from this music time
    Resume(f32),
}

/// Rebirth's practice graph rect in screen pixels (PracticeCDGraph X/Y,
/// 280 x 53/555 of the screen height, times its sizes).
fn practice_graph_rect(cfg: &GameConfig) -> Rect {
    let th = &cfg.profile.theme;
    let tu = screen_height() / th.theme_height.max(1.0);
    let ox = (screen_width() - th.theme_width * tu) / 2.0;
    let w = 280.0 * th.size("PracticeCDGraphWidth");
    let h = 53.0 / 555.0 * th.theme_height * th.size("PracticeCDGraphHeight");
    Rect::new(ox + th.xy("PracticeCDGraphX") * tu, th.xy("PracticeCDGraphY") * tu, w * tu, h * tu)
}

/// _gameplaypractice.lua's input: click the graph to seek (ctrl-click or
/// right-click marks a bookmark/region), Insert marks one at the song
/// position, Backspace goes back to it, EffectUp/Down change the rate,
/// right-click elsewhere pauses, the wheel nudges a paused song. Passing
/// the end of a region loops back to its start.
#[allow(clippy::too_many_arguments)]
fn practice_input(pr: &mut Practice, cfg: &GameConfig, km: &crate::config::Keymap, t: f32, last: f32, rate: f32, sess: &mut Session) -> PracticeAct {
    let pressed = |keys: &[KeyCode]| keys.iter().any(|k| is_key_pressed(*k));
    let r = practice_graph_rect(cfg);
    let (mx, my) = mouse_position();
    let on_graph = r.contains(vec2(mx, my));
    let pos_at = |x: f32| ((x - r.x) / r.w).clamp(0.0, 1.0) * last.max(1.0);
    let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
    if pressed(&km.effect_up) {
        return PracticeAct::Rate(0.05);
    }
    if pressed(&km.effect_down) && rate > 0.1 {
        return PracticeAct::Rate(-0.05);
    }
    if is_key_pressed(KeyCode::Backspace) {
        return PracticeAct::Seek(pr.loop_start.unwrap_or(0.0));
    }
    if is_key_pressed(KeyCode::Insert) {
        pr.set_region(t);
    }
    if is_mouse_button_pressed(MouseButton::Left) && on_graph {
        if ctrl {
            pr.set_region(pos_at(mx));
        } else {
            pr.paused = None;
            return PracticeAct::Seek(pos_at(mx));
        }
    }
    if is_mouse_button_pressed(MouseButton::Right) {
        if on_graph {
            pr.set_region(pos_at(mx));
        } else if let Some(p) = pr.paused.take() {
            if pr.moved {
                pr.moved = false;
                return PracticeAct::Seek(p);
            }
            return PracticeAct::Resume(p);
        } else {
            pr.paused = Some(t);
            pr.moved = false;
            return PracticeAct::Pause;
        }
    }
    if let Some(p) = pr.paused.as_mut() {
        let wheel = mouse_wheel().1;
        if wheel != 0.0 {
            // up goes back in time, unless the field is reversed
            let dir = if cfg.modifiers.reverse >= 0.5 { 1.0 } else { -1.0 };
            *p = (*p + wheel.signum() * dir * 0.05).max(sess.state.first_time - 2.0 * rate);
            pr.moved = true;
        }
        return PracticeAct::None;
    }
    if let (Some(a), Some(b)) = (pr.loop_start, pr.loop_end) {
        if t >= b {
            return PracticeAct::Seek(a);
        }
    }
    PracticeAct::None
}

fn draw_frame_paused(ui: &crate::ui::Ui) {
    let (sw, sh) = (screen_width(), screen_height());
    let px = sh / 720.0;
    ui.text_px("PAUSED  ·  right-click to carry on  ·  wheel to move", sw / 2.0, sh / 2.0, 24.0 * px, Color::new(1.0, 1.0, 1.0, 0.85), 0.5, 0.5, None, false);
}

/// Rebirth's chord density graph (chordDensityGraph.lua) as practice mode
/// shows it: bars per second, darker for bigger chords, mines pulsing red,
/// the NPS line at 75% of the peak, progress, bookmark/region and a hover
/// readout.
#[allow(clippy::too_many_arguments)]
fn draw_practice_graph(ui: &crate::ui::Ui, cfg: &GameConfig, rows: &crate::nps::NoteRows, columns: usize, rate: f32, t: f32, pr: &Practice, real: f32, td: &crate::chart::timing::TimingData) {
    let r = practice_graph_rect(cfg);
    let tu = screen_height() / cfg.profile.theme.theme_height.max(1.0);
    let last = rows.last_time().max(1.0);
    draw_rectangle(r.x, r.y, r.w, r.h, WHITE);
    let vecs = rows.cd_graph(columns, rate);
    if let Some(nps) = vecs.first() {
        let n = nps.len().max(1) as f32;
        let col_w = r.w / n;
        let peak = nps.iter().map(|&v| v as f32 * 2.0).fold(0.0f32, f32::max).max(1.0);
        let hs = r.h / peak;
        let bottom = r.y + r.h;
        for (density, v) in vecs.iter().enumerate() {
            // lerp from GraphLowestDensityBar (white) to the highest (black)
            let k = 1.0 - (density + 1) as f32 / columns.max(1) as f32;
            let c = Color::new(k, k, k, 1.0);
            for (i, &x) in v.iter().enumerate() {
                if x > 0 {
                    let h = x as f32 * 2.0 * hs;
                    let right = ((i + 1) as f32 * col_w).min(r.w);
                    draw_rectangle(r.x + right - col_w, bottom - h, col_w, h, c);
                }
            }
        }
        // mines: diffuseshift between clear and red, 2 s period
        let a = 0.5 - 0.5 * (real * std::f32::consts::PI).cos();
        for (i, &x) in rows.mines(rate).iter().enumerate() {
            if x > 0 {
                let h = (x as f32 * 2.0 * hs).min(r.h);
                let right = ((i + 1) as f32 * col_w).min(r.w);
                draw_rectangle(r.x + right - col_w, bottom - h, col_w, h, Color::new(1.0, 0.0, 0.0, a));
            }
        }
        // the NPS line marks 75% of the peak
        let line = hexc(0x666699, 1.0);
        let thick = 1.5 * tu;
        draw_rectangle(r.x, r.y + r.h * 0.25 - thick / 2.0, r.w, thick, line);
        let label = format!("{}NPS", trim_float(peak / 2.0 * 0.7));
        ui.text_px(&label, r.x, r.y + r.h * 0.25 - thick * 0.75, 24.0 * 0.45 * tu, line, 0.0, 1.0, Some(r.w - 5.0 * tu), false);
    }
    // progress
    let prog = (t / last).clamp(0.0, 1.0) * r.w;
    draw_rectangle(r.x, r.y, prog, r.h, Color::new(0.0, 1.0, 0.0, 0.5));
    // bookmark or region
    if let Some(a) = pr.loop_start {
        let x = r.x + a / last * r.w;
        match pr.loop_end {
            Some(b) => draw_rectangle(x, r.y, (b - a) / last * r.w, r.h, hexc(0xc010c0, 0.5)),
            None => draw_rectangle(x, r.y, (screen_width() / 1080.0).max(1.0), r.h, hexc(0x1080ff, 1.0)),
        }
    }
    // hover: seek line and time / NPS / BPM
    let (mx, my) = mouse_position();
    if r.contains(vec2(mx, my)) {
        draw_rectangle(mx - 0.75 * tu, r.y, 1.5 * tu, r.h, hexc(0x666699, 1.0));
        let frac = ((mx - r.x) / r.w).clamp(0.0, 1.0);
        let secs = frac * last / rate;
        let nps = rows.nps(rate);
        let i = ((nps.len() as f32 * frac).ceil() as usize).clamp(1, nps.len().max(1)) - 1;
        let (beat, _, _) = td.beat_at_time(frac * last);
        let bpm = td.bpm_at_row(crate::chart::timing::beat_to_row(beat)) * rate;
        let text = format!("{}:{:02}   {} NPS   {:.0} BPM", secs as i64 / 60, secs as i64 % 60, nps.get(i).copied().unwrap_or(0), bpm);
        ui.text_px(&text, mx + 10.0 * tu, my - 6.0 * tu, 24.0 * 0.5 * tu, WHITE, 0.0, 1.0, None, true);
    }
}

/// Lua's tostring for a float: no ".0" on whole numbers.
fn trim_float(v: f32) -> String {
    if (v - v.round()).abs() < 1e-4 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    }
}

/// Textures the HUD needs, loaded once per song.
struct HudAssets {
    /// judgment sheet: texture, columns, rows, doubleres
    judgment: Option<(Texture2D, u32, u32, bool)>,
    avatar: Option<Texture2D>,
    comp: CompHud,
}

/// The target tracker's PB (Player::Init: wifescorepersonalbest, pbReplay).
#[derive(Default)]
struct Tracker {
    /// PB wife at this rate, when the mode follows the PB and there is one
    pb: Option<f32>,
    /// PB (Replay): the PB replay's (row, points, max points) so far
    snaps: Vec<(i32, f32, f32)>,
}

impl Tracker {
    fn new(cfg: &GameConfig, scores: &crate::scores::ScoreDb, chartkey: &str, rate: f32, scale: f32) -> Tracker {
        let mode = cfg.profile.theme.num("TargetTrackerMode") as i32;
        // Grade_Failed and worse don't count
        let pb = scores.pb_at(chartkey, rate).filter(|p| p.grade != "Failed" && mode != 0);
        let snaps = match pb {
            Some(p) if mode == 2 => crate::replay::load(cfg, &p.key).map(|r| r.snapshots(scale)).unwrap_or_default(),
            _ => Vec::new(),
        };
        Tracker { pb: pb.map(|p| p.wife), snaps }
    }

    /// (wife points ahead of the target, target wife) for a play at `cur`
    /// of `max` points whose last judgment was on `row`
    fn diff(&self, goal: f32, cur: f32, max: f32, row: Option<i32>) -> (f32, f32) {
        if !self.snaps.is_empty() {
            // ReplaySnapshot for the row: the last one at or before it
            let i = row.map(|r| self.snaps.partition_point(|s| s.0 <= r)).unwrap_or(0);
            let (_, pc, pm) = if i == 0 { (0, 0.0, 0.0) } else { self.snaps[i - 1] };
            return (cur - pc, if pm > 0.0 { pc / pm } else { self.pb.unwrap_or(goal) });
        }
        let target = self.pb.unwrap_or(goal);
        (cur - max * target, target)
    }
}

/// CompLiveMSD's wife goals (CompLiveMSD.cpp): denser near the top, ending
/// at the calc's cap.
const LIVE_GOALS: [f32; 17] = [0.30, 0.40, 0.50, 0.60, 0.70, 0.75, 0.80, 0.84, 0.87, 0.90, 0.92, 0.93, 0.94, 0.95, 0.955, 0.96, 0.965];

/// What comp's gameplay elements show (33 comp_elements.lua): the chart's
/// dan, its MSD at the rate and the Live MSD curve (worked out on a thread).
#[derive(Default)]
struct CompHud {
    tracker: Tracker,
    /// (scores, rate) the tracker was made for
    tracker_for: Option<(usize, i32)>,
    chart_dan: Option<crate::dans::ChartDan>,
    dan_for: Option<i32>,
    /// chart MSD at the rate, then the Live MSD curve's SSRs
    calc: Arc<Mutex<(Option<f32>, Option<Vec<f32>>)>>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    /// (rate, with the Live MSD curve) `calc` was started for
    calc_for: Option<(i32, bool)>,
    badge_dir: PathBuf,
    badges: HashMap<PathBuf, Option<Texture2D>>,
}

impl Drop for CompHud {
    fn drop(&mut self) {
        self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

impl CompHud {
    #[allow(clippy::too_many_arguments)]
    fn update(&mut self, cfg: &GameConfig, scores: &crate::scores::ScoreDb, song: &Song, chart: &Chart, chartkey: &str, rate: f32, table_msd: Option<f32>, scale: f32, four_key: bool) {
        let th = &cfg.profile.theme;
        let rk = (rate * 1000.0).round() as i32;
        if th.on("TargetTracker") && self.tracker_for != Some((scores.count(), rk)) {
            self.tracker = Tracker::new(cfg, scores, chartkey, rate, scale);
            self.tracker_for = Some((scores.count(), rk));
        }
        // D.chartDan, asked until it is in (and again at a new rate)
        if th.on("CompChartDan") && four_key && (self.chart_dan.is_none() || self.dan_for != Some(rk)) {
            crate::dans::pump();
            self.chart_dan = crate::dans::want(chartkey, rate, &song.dir);
            self.dan_for = Some(rk);
        }
        // PlayerInfo only needs it when the library has no MSD for the chart
        let live = th.on("CompLiveMSD");
        let wanted = live || th.on("CompPlayerStats") || (th.on("PlayerInfo") && table_msd.is_none());
        if wanted && self.calc_for != Some((rk, live)) {
            self.calc_for = Some((rk, live));
            self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            self.cancel = Arc::default();
            self.calc = Arc::default();
            if let Some(keys) = crate::chart::columns_for(&chart.steps_type) {
                let rows = crate::minacalc::note_rows(chart, song);
                let (out, cancel) = (self.calc.clone(), self.cancel.clone());
                let rate = rate.clamp(0.05, 3.0);
                std::thread::spawn(move || {
                    if rows.len() <= 1 {
                        return;
                    }
                    let msd = crate::minacalc::Calc::new().msd(&rows, rate, keys as u32)[0];
                    out.lock().unwrap().0 = Some(msd);
                    if !live {
                        return;
                    }
                    let mut v = Vec::with_capacity(LIVE_GOALS.len());
                    for g in LIVE_GOALS {
                        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                            return;
                        }
                        v.push(crate::minacalc::Calc::new().ssr(&rows, rate, g, keys as u32)[0]);
                    }
                    out.lock().unwrap().1 = Some(v);
                });
            }
        }
        // badge textures, read once
        if self.badge_dir.as_os_str().is_empty() {
            self.badge_dir = crate::dans::badge_dir(cfg);
        }
        let mut want = Vec::new();
        if let Some(cd) = &self.chart_dan {
            want.push(crate::dans::badge_in(&self.badge_dir, cd.dan, cd.family == "ln"));
        }
        if th.on("CompPlayerStats") {
            if let Some((d, ln)) = crate::dans::player_dan() {
                want.push(crate::dans::badge_in(&self.badge_dir, d, ln));
            }
        }
        for p in want {
            self.badges.entry(p.clone()).or_insert_with(|| load_tex(&p));
        }
    }

    fn badge(&self, dan: f32, ln: bool) -> Option<&Texture2D> {
        self.badges.get(&crate::dans::badge_in(&self.badge_dir, dan, ln)).and_then(Option::as_ref)
    }

    /// ssrAt: the SSR at a wife (0-1) on the curve, linear between samples,
    /// the top sample above the cap, falling to 0 at 0%
    fn live_msd(&self, wife: f32) -> Option<f32> {
        let c = self.calc.lock().unwrap();
        let v = c.1.as_ref()?;
        let g = &LIVE_GOALS;
        let n = v.len();
        if n == 0 {
            return Some(0.0);
        }
        Some(if wife >= g[n - 1] {
            v[n - 1]
        } else if wife <= 0.0 {
            0.0
        } else if wife <= g[0] {
            v[0] * wife / g[0]
        } else {
            let hi = g[..n].partition_point(|x| *x <= wife).min(n - 1);
            let lo = hi - 1;
            v[lo] + (v[hi] - v[lo]) * (wife - g[lo]) / (g[hi] - g[lo])
        })
    }
}

/// comp_elements.lua card: badge (or the faded comp logo) and two lines,
/// centred on (x, y).
fn comp_card(ui: &crate::ui::Ui, x: f32, y: f32, z: f32, badge: Option<&Texture2D>, l1: &str, l2: &str) {
    let (p1, p2) = (24.0 * 0.62 * z, 24.0 * 0.46 * z);
    let tw = ui.measure_px(l1, p1).max(ui.measure_px(l2, p2));
    let tex = badge.unwrap_or(&ui.logo);
    let bh = 44.0 * z;
    let bw = bh * tex.width() / tex.height().max(1.0);
    let w = 8.0 * z + bw + 8.0 * z + tw + 8.0 * z;
    let left = x - w / 2.0;
    let a = if badge.is_some() { 1.0 } else { 0.3 };
    draw_texture_ex(tex, left + 8.0 * z, y - bh / 2.0, Color::new(1.0, 1.0, 1.0, a), DrawTextureParams { dest_size: Some(vec2(bw, bh)), ..Default::default() });
    let lx = left + 16.0 * z + bw;
    ui.text_px(l1, lx, y - 1.0 * z, p1, ui.accent, 0.0, 1.0, None, false);
    ui.text_px(l2, lx, y + 2.0 * z, p2, hexc(0xc8c8ce, 1.0), 0.0, 0.0, None, false);
}

fn load_tex(p: &std::path::Path) -> Option<Texture2D> {
    let img = Image::from_file_with_format(&std::fs::read(p).ok()?, None).ok()?;
    let t = Texture2D::from_image(&img);
    t.set_filter(FilterMode::Linear);
    Some(t)
}

impl HudAssets {
    fn load(cfg: &GameConfig) -> HudAssets {
        let judgment = cfg.asset("judgment").and_then(|p| {
            let stem = p.file_stem()?.to_string_lossy().to_lowercase();
            let (mut c, mut r) = (1, 1);
            for w in stem.split(|ch: char| ch == ' ' || ch == '(' || ch == ')') {
                if let Some((a, b)) = w.split_once('x') {
                    if let (Ok(a), Ok(b)) = (a.parse(), b.parse()) {
                        c = a;
                        r = b;
                    }
                }
            }
            Some((load_tex(&p)?, c, r, stem.contains("doubleres")))
        });
        HudAssets { judgment, avatar: cfg.profile.avatar.as_deref().and_then(load_tex), comp: CompHud::default() }
    }
}

fn hexc(v: u32, a: f32) -> Color {
    let c = Color::from_hex(v);
    Color::new(c.r, c.g, c.b, a)
}

/// SM's "smooth" tween.
fn smooth(t: f32) -> f32 {
    (1.0 - (std::f32::consts::PI * t.clamp(0.0, 1.0)).cos()) / 2.0
}

/// Rebirth colorByMSD: hue 95 - x/40*150 degrees, s 0.9, v 0.9.
pub fn color_by_msd(x: f32) -> Color {
    let h = (95.0 - x / 40.0 * 150.0).max(-50.0).rem_euclid(360.0) / 60.0;
    let (s, v) = (0.9, 0.9);
    let c = v * s;
    let xx = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r, g, b) = match h as i32 {
        0 => (c, xx, 0.0),
        1 => (xx, c, 0.0),
        2 => (0.0, c, xx),
        3 => (0.0, xx, c),
        4 => (xx, 0.0, c),
        _ => (c, 0.0, xx),
    };
    Color::new(r + v - c, g + v - c, b + v - c, 1.0)
}

/// Rebirth's difficulty colours.
fn rebirth_diff_color(d: &str) -> Color {
    Color::from_hex(match d {
        "Beginner" => 0x66ccff,
        "Easy" => 0x099948,
        "Medium" => 0xddaa00,
        "Hard" => 0xff6666,
        "Challenge" => 0xc97bff,
        _ => 0x666666,
    })
}

/// A quad that fades to clear over `edge` of its width on both sides (fadeleft/faderight).
fn faded_rect(x: f32, y: f32, w: f32, h: f32, c: Color, edge: f32) {
    let e = w * edge;
    let clear = Color::new(c.r, c.g, c.b, 0.0);
    let quad = |x0: f32, x1: f32, c0: Color, c1: Color| {
        use macroquad::models::Vertex;
        draw_mesh(&Mesh {
            vertices: vec![
                Vertex::new2(vec3(x0, y, 0.0), vec2(0.0, 0.0), c0),
                Vertex::new2(vec3(x1, y, 0.0), vec2(0.0, 0.0), c1),
                Vertex::new2(vec3(x1, y + h, 0.0), vec2(0.0, 0.0), c1),
                Vertex::new2(vec3(x0, y + h, 0.0), vec2(0.0, 0.0), c0),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: None,
        });
    };
    quad(x, x + e, clear, c);
    draw_rectangle(x + e, y, w - 2.0 * e, h, c);
    quad(x + w - e, x + w, c, clear);
}

/// The Rebirth gameplay overlay (ScreenGameplay overlay/elements) plus
/// comp's card, placed from playerConfig's 4K coordinates and sizes.
#[allow(clippy::too_many_arguments)]
fn draw_hud(ui: &crate::ui::Ui, cfg: &GameConfig, song: &Song, chart: &Chart, rate: f32, table_msd: Option<f32>, badge: Option<&str>, sess: &Session, f: &Field, t: f32, real: f32, assets: &HudAssets, td: &crate::chart::timing::TimingData) {
    let th = &cfg.profile.theme;
    let st = &sess.state;
    let s = &st.stats;
    let hud = &sess.hud;
    let (sw, sh) = (screen_width(), screen_height());
    // theme space (CurrentWidth x CurrentHeight, 1280x720), centred
    let tu = sh / th.theme_height.max(1.0);
    let ox = (sw - th.theme_width * tu) / 2.0;
    let tp = |k: &str| (ox + th.xy(&format!("{k}X")) * tu, th.xy(&format!("{k}Y")) * tu);
    let white = WHITE;
    let bgc = |a: f32| hexc(0x111111, a);
    let jcol = |i: usize| tns_color([Tns::W1, Tns::W2, Tns::W3, Tns::W4, Tns::W5, Tns::Miss][i.min(5)]);

    // Blind hides judgment and combo
    let blind = cfg.modifiers.extra("Blind").is_some_and(|v| v > 0.0);
    // ---- judgment (Player child)
    if th.on("JudgmentText") && !blind {
        if let (Some((tns, late, at)), Some((tex, cols, rows, dbl))) = (hud.judgment, &assets.judgment) {
            let e = real - at;
            let z = th.size("JudgmentZoom");
            let (mut zx, mut zy, mut a) = (1.0, 1.0, 1.0);
            if th.on("JudgmentTweens") {
                let z0 = match tns {
                    Tns::W1 | Tns::W2 => 1.3,
                    Tns::W3 => 1.2,
                    Tns::W4 => 1.1,
                    _ => 1.0,
                };
                if e < 0.05 {
                    zx = z0 + (1.0 - z0) * e / 0.05;
                    zy = zx;
                } else if e > 0.85 {
                    let k = ((e - 0.85) / 0.1).min(1.0);
                    zx = 1.0 - 0.5 * k;
                    zy = 1.0 + k;
                    a = 1.0 - k;
                }
            }
            if a > 0.0 {
                let fw = tex.width() / *cols as f32;
                let fh = tex.height() / *rows as f32;
                let unit = if *dbl { 0.5 } else { 1.0 };
                let (w, h) = (fw * unit * z * zx * f.p, fh * unit * z * zy * f.p);
                let row = tns.index().min(5).min(*rows as usize - 1);
                let col = if *cols >= 2 && late { 1 } else { 0 };
                let (x, y) = (f.cx + f.p * th.judgment_x, f.cy + f.p * th.judgment_y);
                draw_texture_ex(tex, x - w / 2.0, y - h / 2.0, Color::new(1.0, 1.0, 1.0, a), DrawTextureParams {
                    dest_size: Some(vec2(w, h)),
                    source: Some(Rect::new(col as f32 * fw, row as f32 * fh, fw, fh)),
                    ..Default::default()
                });
            }
        }
    }

    // ---- combo (Player child)
    if th.on("ComboText") && s.combo >= 2 && !blind {
        let cz = th.size("ComboZoom");
        let mut nz = (cz * 1.25 - 0.1).max(0.0);
        if th.on("ComboTweens") {
            let e = real - hud.combo_at;
            let k = (s.combo as f32 / 100.0 * 0.2 + 0.9).clamp(0.9, 1.1);
            nz *= if e < 0.05 { 1.125 + (k - 1.125) * e / 0.05 } else { k };
        }
        let (x, y) = (f.cx + f.p * th.combo_x, f.cy + f.p * th.combo_y);
        let fc = |n: usize| s.tns[n..6].iter().all(|&v| v == 0);
        let color = if fc(1) {
            hexc(0x00aeef, 1.0)
        } else if fc(2) {
            hexc(0xfff568, 1.0)
        } else if fc(3) {
            hexc(0xa4ff00, 1.0)
        } else {
            white
        };
        let num = s.combo.to_string();
        if th.on("ComboLabel") {
            ui.text_px(&num, x - 4.0 * f.p, y, 48.0 * nz * f.p, color, 1.0, 0.5, None, true);
            ui.text_px("Combo", x, y, 24.0 * cz * 1.25 * f.p, hexc(0x00aeef, 1.0), 0.0, 0.5, None, false);
        } else {
            ui.text_px(&num, x - 24.0 * f.p, y, 48.0 * nz * f.p, color, 0.5, 0.5, None, true);
        }
    }

    // ---- DisplayPercent
    if th.on("DisplayPercent") {
        let (x, y) = tp("DisplayPercent");
        let z = th.size("DisplayPercentZoom");
        let pct = (s.current_percent() * 10000.0).floor() / 100.0;
        let txt = format!("{pct:05.2}%");
        let px = 48.0 * 0.45 * z * tu;
        let w = ui.measure_px(&txt, px);
        draw_rectangle(x + 2.0 * tu - w - 4.0 * tu, y - 2.0 * tu, w + 4.0 * tu, px * 0.85 + 4.0 * tu, bgc(0.4));
        ui.text_px(&txt, x, y, px, white, 1.0, 0.0, None, false);
    }
    if th.on("DisplayMean") {
        let (x, y) = tp("DisplayMean");
        let px = 48.0 * 0.45 * th.size("DisplayMeanZoom") * tu;
        ui.text_px(&format!("{:.2}ms", s.mean_ms()), x, y, px, white, 1.0, 0.0, None, false);
    }
    hud.offs.draw(ui, th, tu, ox);
    if th.on("MeasureCounter") {
        hud.measures.draw(ui, th, tu, ox);
    }
    if let Some(b) = &hud.board {
        b.draw(ui, th, tu, ox, cfg.prefs.use_mid_grades);
    }

    // ---- JudgeCounter
    if th.on("JudgeCounter") {
        let (x, y) = tp("JudgeCounter");
        let w = 89.93 * th.size("JudgeCounterWidth") * tu;
        let sp = 15.0 * th.size("JudgeCounterSpacing") * th.size("JudgeCounterHeight") * tu;
        draw_rectangle(x - w / 2.0, y - 4.5 * sp, w, 9.0 * sp, bgc(0.4));
        let labels = ["MA", "PR", "GR", "GD", "BD", "MS", "OK", "NG"];
        let vals = [s.tns[0], s.tns[1], s.tns[2], s.tns[3], s.tns[4], s.tns[5], s.held, s.let_go];
        for i in 0..8 {
            let yy = y - 4.5 * sp + (i + 1) as f32 * sp;
            let c = match i {
                6 => hexc(0xf2cb30, 1.0),
                7 => hexc(0xcc2929, 1.0),
                _ => jcol(i),
            };
            ui.text_px(labels[i], x - w / 2.0 + 5.0 * tu, yy, 24.0 * 0.6 * tu, c, 0.0, 0.5, None, false);
            ui.text_px(&vals[i].to_string(), x + w / 2.0 - 5.0 * tu, yy, 24.0 * 0.525 * tu, white, 1.0, 0.5, None, false);
        }
    }

    // ---- NPSDisplay
    if th.on("NPSDisplay") {
        let (x, y) = tp("NPSDisplay");
        let px = 24.0 * 3.0 * th.size("NPSDisplayZoom") * tu;
        ui.text_px(&format!("{:.0} NPS (Peak {:.0})", hud.taps.len(), hud.peak_nps), x, y, px, white, 0.0, 0.0, None, false);
    }

    // ---- NPSGraph (npsdisplay.lua): the last 100 samples, newest at the
    // right edge, over a dark quad that fades out to the top
    if th.on("NPSGraph") && hud.nps_samples.len() > 1 {
        let (x, y) = tp("NPSGraph");
        let w = 140.0 / 854.0 * th.theme_width * th.size("NPSGraphWidth") * tu;
        let h = 100.0 / 480.0 * th.theme_height * th.size("NPSGraphHeight") * tu;
        use macroquad::models::Vertex;
        let (top, bot) = (hexc(0x333333, 0.0), hexc(0x333333, 0.8));
        draw_mesh(&Mesh {
            vertices: vec![
                Vertex::new2(vec3(x, y, 0.0), vec2(0.0, 0.0), top),
                Vertex::new2(vec3(x + w, y, 0.0), vec2(0.0, 0.0), top),
                Vertex::new2(vec3(x + w, y + h, 0.0), vec2(0.0, 0.0), bot),
                Vertex::new2(vec3(x, y + h, 0.0), vec2(0.0, 0.0), bot),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: None,
        });
        draw_rectangle(x, y + h - 0.5, w, 1.0, Color::new(1.0, 1.0, 1.0, 0.5));
        draw_rectangle(x, y - 0.5, w, 1.0, Color::new(1.0, 1.0, 1.0, 0.2));
        let n = hud.nps_samples.len();
        let step = w / 100.0;
        let pt = |i: usize, v: f32| vec2(x + w - (n - 1 - i) as f32 * step, y + h - v / hud.nps_graph_peak * h);
        for (i, pair) in hud.nps_samples.iter().zip(hud.nps_samples.iter().skip(1)).enumerate() {
            let (a, b) = (pt(i, *pair.0), pt(i + 1, *pair.1));
            draw_line(a.x, a.y, b.x, b.y, 1.0, WHITE);
        }
    }

    // ---- PlayerInfo
    if th.on("PlayerInfo") {
        let (x, y) = tp("PlayerInfo");
        let z = th.size("PlayerInfoZoom") * tu;
        draw_rectangle(x, y, 392.4 * z, 75.0 * z, bgc(0.1));
        match &assets.avatar {
            Some(a) => draw_texture_ex(a, x, y, WHITE, DrawTextureParams { dest_size: Some(vec2(75.0 * z, 75.0 * z)), ..Default::default() }),
            None => draw_rectangle(x, y, 75.0 * z, 75.0 * z, bgc(0.6)),
        }
        let win = Windows::from_prefs(&cfg.prefs);
        let judge = win.judge_name().trim_start_matches('J').to_string();
        ui.text_px(&format!("Judge: {judge}"), x + 80.0 * z, y + 3.125 * z, 24.0 * 0.675 * z, white, 0.0, 0.0, None, false);
        ui.text_px("Scoring: Wife", x + 80.0 * z, y + 28.125 * z, 24.0 * 0.675 * z, white, 0.0, 1.0, None, false);
        // the library's MSD at the rate, as song select shows it, else the one worked out here
        let (msd, msd_color) = match table_msd.or_else(|| assets.comp.calc.lock().unwrap().0) {
            Some(m) => (format!("{m:05.2}"), color_by_msd(m)),
            None => ("...".to_string(), ui.accent),
        };
        let mw = ui.text_px(&msd, x + 80.0 * z, y + 73.0 * z, 48.0 * 1.47 * z * 0.7, msd_color, 0.0, 1.0, Some(57.0 * z), false);
        ui.text_px(&chart.difficulty, x + 80.0 * z + mw + 2.0 * z, y + 32.5 * z, 48.0 * 0.825 * z * 0.7, rebirth_diff_color(&chart.difficulty), 0.0, 0.0, Some(179.9 * z), false);
        let mut mods = cfg.modifiers.to_mod_string();
        match badge {
            Some("REPLAY") => mods.push_str(", Replay"),
            Some("PRACTICE") => mods.push_str(", Practice"),
            Some(_) => mods.push_str(", Autoplay"),
            None => {}
        }
        ui.text_px(&mods, x + 80.0 * z + mw + 5.0 * z, y + 73.0 * z, 24.0 * 0.675 * z, white, 0.0, 1.0, Some(256.0 * z), false);
    }

    // ---- life pill (LifeMeterBar StreamDisplay only)
    {
        let (x, y) = tp("LifeP1");
        let (lw, lh) = (th.size("LifeP1Width"), th.size("LifeP1Height"));
        let (w, h) = (200.0 * lw * tu, 5.0 * lh * tu);
        let cx = x - 35.0 * lw * tu;
        let c = if hud.life >= 0.3 { hexc(0x00c2ef, 1.0) } else { hexc(0xd61856, 1.0) };
        draw_rectangle(cx - w / 2.0, y - h / 2.0, w * hud.life, h, c);
    }

    // ---- ErrorBar
    let eb = th.num("ErrorBar") as i32;
    if eb > 0 {
        let (x, y) = tp("ErrorBar");
        let (w, h) = (th.size("ErrorBarWidth") * tu, th.size("ErrorBarHeight") * tu);
        draw_rectangle(x - 1.0 * tu, y - h / 2.0, 2.0 * tu, h, hexc(0x614080, 1.0));
        if eb == 1 {
            let count = th.num("ErrorBarCount").max(1.0) as usize;
            let dur = if count > 50 { count as f32 / 50.0 } else { 0.75 };
            let mut shown = 0;
            for (i, ev) in st.events.iter().enumerate().rev() {
                if shown >= count {
                    break;
                }
                if matches!(ev.tns, Tns::Miss | Tns::HitMine) {
                    continue;
                }
                shown += 1;
                let age = real - hud.ev_times.get(i).copied().unwrap_or(real);
                let a = 1.0 - age / dur;
                if a <= 0.0 {
                    continue;
                }
                let xx = x + (ev.offset * 1000.0) * w / 180.0;
                let mut c = tns_color(ev.tns);
                c.a = a;
                draw_rectangle(xx - 1.5 * tu, y - h / 2.0, 3.0 * tu, h, c);
            }
        } else {
            let xx = x + hud.ewma * 1000.0 * w / 180.0;
            draw_rectangle(xx - 1.5 * tu, y - h / 2.0, 3.0 * tu, h, hexc(0x4cbb17, 1.0));
        }
    }

    // ---- progress, BPM, rate, target
    let len = (st.last_time - st.first_time).max(1.0);
    let prog = ((t - st.first_time) / len).clamp(0.0, 1.0);
    if th.on("FullProgressBar") {
        let (x, y) = tp("FullProgressBar");
        let (w, h) = (490.1 * th.size("FullProgressBarWidth") * tu, 14.4 * th.size("FullProgressBarHeight") * tu);
        draw_rectangle(x - w / 2.0, y - h / 2.0, w, h, hexc(0x666666, 0.7));
        draw_rectangle(x - w / 2.0, y - h / 2.0, w * prog, h, hexc(0x614080, 0.7));
        ui.text_px(&song.display_title(), x, y, 24.0 * 0.675 * tu, white, 0.5, 0.5, Some(w * 0.8), false);
        let secs = (len / rate) as i64;
        ui.text_px(&format!("{}:{:02}", secs / 60, secs % 60), x + w / 2.0, y, 24.0 * 0.675 * tu, white, 1.0, 0.5, None, false);
    }
    if th.on("MiniProgressBar") {
        let (x, y) = tp("MiniProgressBar");
        let (w, h) = (51.0 * th.size("MiniProgressBarWidth") * tu, 6.0 * th.size("MiniProgressBarHeight") * tu);
        draw_rectangle(x - w / 2.0, y - h / 2.0, w, h, hexc(0x666666, 0.3));
        draw_rectangle(x - w / 2.0, y - h / 2.0, w * prog, h, hexc(0x614080, 1.0));
        draw_rectangle(x + w / 2.0 - 1.0, y - h / 2.0, 1.0, h, hexc(0x555555, 1.0));
    }
    if th.on("BPMDisplay") {
        let (x, y) = tp("BPMText");
        let (beat, _, _) = td.beat_at_time(t);
        let bpm = td.bpm_at_row(crate::chart::timing::beat_to_row(beat)) * rate;
        ui.text_px(&format!("{bpm:5.2}"), x, y, 24.0 * 0.6 * th.size("BPMTextZoom") * tu, white, 0.5, 0.5, None, false);
    }
    if th.on("RateDisplay") {
        let (x, y) = tp("MusicRate");
        ui.text_px(&crate::ui::rate_text(rate), x, y, 24.0 * 0.525 * th.size("MusicRateZoom") * tu, white, 0.5, 0.5, None, false);
    }
    if th.on("TargetTracker") {
        let (x, y) = tp("TargetTracker");
        // targettracker.lua: points ahead of the goal, or of the PB (its
        // percent, or its replay row by row) in the PB modes
        let goal = th.num("TargetGoal") as f32 / 100.0;
        let row = s.replay_taps.last().map(|t| t.row);
        let (diff, target) = if th.num("TargetTrackerMode") as i32 == 0 {
            (s.wife_points - goal * s.wife_max_so_far, goal)
        } else {
            assets.comp.tracker.diff(goal, s.wife_points, s.wife_max_so_far, row)
        };
        let c = if diff >= 0.0 { hexc(0x9654fd, 1.0) } else { hexc(0xff9999, 1.0) };
        if s.wife_max_so_far > 0.0 {
            ui.text_px(&format!("{diff:5.2} ({:5.2}%)", target * 100.0), x, y, 48.0 * th.size("TargetTrackerZoom") * tu * 0.5, c, 0.0, 1.0, None, false);
        }
    }

    // ---- comp elements (33 comp_elements.lua)
    let comp = &assets.comp;
    let rate_txt = crate::ui::rate_text(rate);
    if th.on("CompChartDan") && chart.columns() == 4 {
        let (x, y) = tp("CompChartDan");
        let cd = comp.chart_dan.as_ref();
        let tile = cd.and_then(|c| c.tiles.first()).map(|t| {
            let mut c = t.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() + " · "
        });
        let l1 = cd.map(|c| format!("{} dan", crate::dans::name(c))).unwrap_or_else(|| "No dan".into());
        let l2 = format!("{}{rate_txt}", tile.unwrap_or_default());
        comp_card(ui, x, y, th.size("CompChartDanZoom") * tu, cd.and_then(|c| comp.badge(c.dan, c.family == "ln")), &l1, &l2);
    }
    if th.on("CompPlayerStats") {
        let (x, y) = tp("CompPlayerStats");
        let pd = crate::dans::player_dan();
        let dan = pd.map(|(d, ln)| format!("{} dan", crate::dans::name_at(d, ln))).unwrap_or_else(|| "No dan yet".into());
        let l1 = format!("{dan} · {:.2}", cfg.profile.player_rating.unwrap_or(0.0));
        let msd = comp.calc.lock().unwrap().0;
        let l2 = msd.map(|m| format!("Chart {m:.2} MSD at {rate_txt}")).unwrap_or_default();
        comp_card(ui, x, y, th.size("CompPlayerStatsZoom") * tu, pd.and_then(|(d, ln)| comp.badge(d, ln)), &l1, &l2);
    }
    if th.on("CompLiveMSD") {
        let (x, y) = tp("CompLiveMSD");
        // 100% until the first judgment
        let wife = if s.wife_max_so_far > 0.0 { s.current_percent() } else { 1.0 };
        let (txt, c) = match comp.live_msd(wife) {
            Some(v) => (format!("{v:.2}"), color_by_msd(v)),
            None => ("...".to_string(), ui.accent),
        };
        ui.text_px(&txt, x, y, 48.0 * 0.42 * th.size("CompLiveMSDZoom") * tu, c, 0.5, 0.5, None, false);
    }

    // ---- title splash (titlesplash.lua)
    let e = real;
    if e < 2.6 {
        let fade = |peak: f32| -> f32 {
            if e < 0.5 {
                peak * smooth(e / 0.5)
            } else if e < 1.5 {
                peak
            } else {
                peak * (1.0 - smooth((e - 1.5) / 0.7))
            }
        };
        let (cx, cy) = (ox + 640.0 * tu, 360.0 * tu);
        let w = th.theme_width / 3.0 * tu;
        faded_rect(cx - w / 2.0, cy - 150.0 * tu, w, 150.0 * tu, hexc(0x111111, fade(0.7)), 0.4);
        let a = fade(1.0);
        let c = Color::new(1.0, 1.0, 1.0, a);
        ui.text_px(&song.title, cx, 260.0 * tu, 48.0 * 0.8 * tu * 0.7, c, 0.5, 0.5, Some(w), false);
        ui.text_px(&song.subtitle, cx, 285.0 * tu, 24.0 * 0.75 * tu, c, 0.5, 0.5, Some(w), false);
        ui.text_px(&song.artist, cx, 300.0 * tu, 24.0 * 0.75 * tu, c, 0.5, 0.5, Some(w), false);
        let credit = if chart.credit.is_empty() { &song.credit } else { &chart.credit };
        if !credit.is_empty() {
            ui.text_px(&format!("By: {credit}"), cx, 315.0 * tu, 24.0 * 0.6 * tu, c, 0.5, 0.5, Some(w), false);
        }
    }
    if let Some(b) = badge {
        ui.text_px(b, sw / 2.0, sh - 30.0 * tu, 24.0 * 0.6 * tu, Color::new(1.0, 1.0, 1.0, 0.5), 0.5, 0.5, None, false);
    }
}

/// Rebirth's lane cover (Graphics/NoteField cover.lua), a NoteField child:
/// Sudden covers where notes come in, Hidden the receptor end. The height
/// (white) and green number show for a second at the start.
fn draw_lane_cover(ui: &crate::ui::Ui, theme: &crate::config::profile::ThemePlayerConfig, f: &Field, real: f32, speed: f32) {
    let mode = theme.num("LaneCover");
    let h = theme.size("CoverHeight");
    // a Hidden cover sits on the receptor side
    let flip = f.reverse != (mode == 2.0);
    let cols = f.cols as f32;
    let even_cols = (f.cols - f.cols % 2) as f32;
    let width = 64.0 * cols * f.zw + f.spacing * even_cols;
    let cx_nf = if f.cols % 2 == 0 { -f.spacing / 2.0 } else { 0.0 };
    // getNoteFieldHeight: SCREEN_CENTER_Y - ReceptorArrowsYStandard / mini
    let nfh = 240.0 + RECEPTOR_Y / f.m;
    let sx = |x: f32| f.cx + f.p * (f.nfx + f.m * x);
    let sy = |y: f32| f.cy + f.p * (f.nfy + f.m * y);
    // the cover plus the quad past it out to the screen edge
    let (y0, y1) = if flip { (sy(-nfh / 2.0) - 2.0 * f.p * 480.0, sy(-nfh / 2.0 + h)) } else { (sy(nfh / 2.0 - h), sy(nfh / 2.0) + 2.0 * f.p * 480.0) };
    let (x0, x1) = (sx(cx_nf - (width + 20.0) / 2.0), sx(cx_nf + (width + 20.0) / 2.0));
    let (top, bottom) = (y0.min(y1).max(0.0), y0.max(y1).min(screen_height()));
    if bottom > top {
        draw_rectangle(x0, top, x1 - x0, bottom - top, crate::ui::SURFACE);
    }
    let a = if real < 0.25 { 1.0 } else { 1.0 - smoothstep(((real - 0.25) / 0.75).clamp(0.0, 1.0)) };
    if a <= 0.0 {
        return;
    }
    let (ty, va) = if flip { (h - 5.0 - nfh / 2.0, 1.0) } else { (nfh / 2.0 - h + 5.0, 0.0) };
    let size = 24.0 * 0.5 * f.m * f.p;
    let green = if mode == 1.0 {
        // getScrollSpeed: 22 is "the edge of the screen"
        let lc = h - 22.0;
        if lc < nfh { speed * nfh / (nfh - lc) } else { 0.0 }
    } else {
        speed
    };
    ui.text_px(&format!("{}", h.floor()), sx(-width / 8.0), sy(ty), size, Color::new(1.0, 1.0, 1.0, a), 0.5, va, None, false);
    ui.text_px(&format!("{}", green.floor()), sx(width / 8.0), sy(ty), size, Color::new(0.298, 0.733, 0.09, a), 0.5, va, None, false);
}

/// Etterna's `smooth` tween curve.
fn smoothstep(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

/// The JUDGES entry nearest a timing scale.
fn judge_index(scale: f32) -> usize {
    (0..judge::JUDGES.len()).min_by(|&a, &b| (judge::JUDGES[a].0 - scale).abs().total_cmp(&(judge::JUDGES[b].0 - scale).abs())).unwrap_or(3)
}

/// Etterna keeps scores unless they're autoplay, below 0.5x or abandoned;
/// a play started part way in (the `--start` option) isn't a full score.
fn save_allowed(autoplay: bool, gave_up: bool, rate: f32, start: f32, st: &Stats) -> bool {
    !autoplay && !gave_up && rate >= 0.5 && start <= 0.0 && st.total_taps > 0
}

/// What became of the score, and whether that's bad news.
fn save_status(rate: f32, gave_up: bool, autoplay: bool, mode: Option<&str>, saved: Option<&crate::scores::Saved>, pb: Option<&crate::scores::Score>) -> (String, bool) {
    if let Some(m) = mode {
        return (format!("{m}: not saved"), false);
    }
    if autoplay {
        return ("Autoplay: not saved".into(), true);
    }
    if gave_up {
        return ("Quit early: not saved".into(), true);
    }
    if rate < 0.5 {
        return ("Not saved under 0.5x".into(), true);
    }
    let Some(sv) = saved else { return ("Not saved".into(), true) };
    if sv.error.is_some() {
        return ("Couldn't save the score".into(), true);
    }
    let text = match (sv.new_pb, sv.previous_best, pb) {
        (true, Some((w, _)), _) => format!("Saved  ·  new PB at this rate (was {:.2}% J4)", w * 100.0),
        (true, None, _) => "Saved  ·  first score at this rate".to_string(),
        (false, _, Some(p)) => format!("Saved  ·  PB at this rate {:.2}% J4", p.wife_j4 * 100.0),
        (false, _, None) => "Saved".to_string(),
    };
    (text, false)
}

/// comp's results screen (ScreenEvaluation decorations/default.lua).
#[allow(clippy::too_many_arguments)]
fn draw_results(
    ui: &crate::ui::Ui,
    song: &Song,
    chart: &Chart,
    rate: f32,
    st: &PlayState,
    cfg: &GameConfig,
    gave_up: bool,
    autoplay: bool,
    mode: Option<&str>,
    saved: Option<&crate::scores::Saved>,
    pb: Option<&crate::scores::Score>,
    view_scale: f32,
    chartkey: &str,
    ssr: Option<f32>,
    msd: Option<f32>,
) {
    use crate::ui::{alpha, judge_color, spaced, Align, BASE, BAD, DIM, LINE, SURFACE, TEXT};
    let w = ui.w();
    let s = &st.stats;
    let played = Windows::from_prefs(&cfg.prefs);
    // the judge it was played on keeps its own counts; others are rescored
    let rejudged = (view_scale - played.scale).abs() > 0.005;
    let win = if rejudged { Windows::at_scale(view_scale) } else { played };
    let pct = if rejudged { s.wife_at(view_scale) } else { s.wife_percent() };
    let counts: [u32; 6] = if rejudged {
        crate::replay::Replay::from_stats(s).judgments_at(view_scale)
    } else {
        s.tns[..6].try_into().unwrap()
    };
    let (_, grade) = judge::grade(pct, cfg.prefs.use_mid_grades);
    ui.rect(0.0, 0.0, w, 1080.0, alpha(BASE, 0.82));

    // header
    ui.rect(0.0, 0.0, w, 92.0, SURFACE);
    ui.rect(0.0, 90.0, w, 2.0, ui.accent);
    ui.image(&ui.logo, 28.0, 23.0, 46.0, 46.0, WHITE);
    ui.text_ex("Results", 88.0, 46.0, 32.0, TEXT, Align::Left, None, false);
    ui.text_ex(
        &format!("{} - {}   ·   {} {}", song.display_title(), song.artist, chart.difficulty, chart.meter),
        0.3 * w, 46.0, 20.0, DIM, Align::Left, Some(0.45 * w), false,
    );
    ui.text_ex("Enter retry   ·   R replay   ·   ←/→ rate   ·   -/= judge or OD   ·   ↑/↓ accuracy system   ·   Esc back", w - 28.0, 46.0, 15.0, DIM, Align::Right, None, false);

    let panel = |x: f32, y: f32, pw: f32, ph: f32, label: &str| {
        ui.rect(x, y, pw, ph, SURFACE);
        ui.rect(x, y, (0.2 * pw).min(48.0), 3.0, ui.accent);
        ui.text_ex(&spaced(label), x + 18.0, y + 26.0, 14.0, DIM, Align::Left, None, false);
    };

    // score
    let lw = 0.36 * w;
    let (lx, gap) = (28.0, 20.0);
    panel(lx, 120.0, lw, 330.0, "score");
    // the score in the picked accuracy system (comp_accuracy)
    let (measure, setting) = crate::accuracy::current(judge_index(played.scale) as i32 + 1);
    let acc = crate::accuracy::PlayData::from_stats(s);
    let wife3_view = measure == crate::accuracy::Measure::Wife3;
    let shown = if wife3_view { (pct * 10000.0).floor() / 100.0 } else { (measure.compute(&acc, setting) * 100.0).floor() / 100.0 };
    let score = format!("{shown:.2}%");
    ui.large(&score, lx + lw - 24.0, 228.0, 56.0, TEXT, Align::Right, None);
    // long grades (AAAAA) keep clear of it
    let room = lw - 48.0 - 20.0 - ui.measure(&score, 112.0, false);
    ui.large(grade, lx + 24.0, 232.0, 84.0, ui.accent, Align::Left, Some(room));
    let judge_label = if !wife3_view {
        format!("{} · {}   ‹ ›", measure.name(), measure.label(setting))
    } else if rejudged {
        format!("Wife3 · {} (played on {})   ‹ ›", win.judge_name(), played.judge_name())
    } else {
        format!("Wife3 · {}   ‹ ›", win.judge_name())
    };
    ui.text_ex(&judge_label, lx + lw - 24.0, 280.0, 15.0, DIM, Align::Right, None, false);
    // every judge / OD of the picked system at a glance; the picked one lit
    {
        let lit = if wife3_view { judge_index(view_scale) as i32 + 1 } else { setting };
        let set = measure.settings();
        let step = if set.len() > 6 { 2 } else { 1 };
        let cells: Vec<(bool, String)> = set.iter().step_by(step).map(|&v| (v == lit, format!("{} {:.2}", measure.label(v), measure.compute(&acc, v)))).collect();
        let gap_c = 14.0;
        let widths: Vec<f32> = cells.iter().map(|c| ui.measure(&c.1, 12.0, false)).collect();
        let total = widths.iter().sum::<f32>() + gap_c * cells.len() as f32;
        let squeeze = ((lw - 48.0) / total).min(1.0);
        let mut x = lx + 24.0;
        for (c, cw) in cells.iter().zip(&widths) {
            ui.text_ex(&c.1, x, 306.0, 12.0, if c.0 { ui.accent } else { crate::ui::FAINT }, Align::Left, Some(cw * squeeze), false);
            x += (cw + gap_c) * squeeze;
        }
    }
    let (status, bad) = save_status(rate, gave_up, autoplay, mode, saved, pb);
    ui.text_ex(&status, lx + 24.0, 334.0, 16.0, if bad { BAD } else { DIM }, Align::Left, Some(lw - 48.0), false);
    // EtternaOnline upload of the score just saved
    if let Some(up) = saved.filter(|sv| sv.error.is_none() && mode.is_none()).and_then(|sv| crate::upload::status(&sv.key)) {
        ui.text_ex(&up.text(), lx + 24.0, 355.0, 14.0, if up.bad() { BAD } else { DIM }, Align::Left, Some(lw - 48.0), false);
    }
    let facts = [
        (ssr.map_or("-".into(), |v| format!("{v:.2}")), "Rating", ssr.map_or(DIM, color_by_msd)),
        (crate::ui::rate_text(rate), "Rate", TEXT),
        (format!("{:+.1}", s.mean_ms()), "Mean ms", TEXT),
        (format!("{:.1}", s.sd_ms()), "SD ms", TEXT),
        (s.max_combo.to_string(), "Max combo", TEXT),
    ];
    let fw = (lw - 48.0) / facts.len() as f32;
    for (i, (v, l, c)) in facts.iter().enumerate() {
        let fx = lx + 24.0 + i as f32 * fw;
        ui.large(v, fx, 397.0, 24.0, *c, Align::Left, Some(fw - 8.0));
        ui.text_ex(l, fx, 427.0, 13.0, DIM, Align::Left, None, false);
    }

    // judgments
    let jy = 120.0 + 330.0 + gap;
    let jh = 1080.0 - jy - 28.0;
    panel(lx, jy, lw, jh, "judgments");
    let total: u32 = counts.iter().sum::<u32>().max(1);
    let names = ["Marvelous", "Perfect", "Great", "Good", "Bad", "Miss"];
    let row_h = (jh - 70.0) / 6.0;
    for (i, name) in names.iter().enumerate() {
        let y = jy + 56.0 + i as f32 * row_h;
        let n = counts[i];
        let frac = n as f32 / total as f32;
        ui.text_ex(name, lx + 24.0, y + 0.3 * row_h, 17.0, judge_color(i), Align::Left, None, false);
        ui.text_ex(&format!("{n}   {:5.1}%", frac * 100.0), lx + lw - 24.0, y + 0.3 * row_h, 17.0, TEXT, Align::Right, None, false);
        ui.rect(lx + 24.0, y + 0.62 * row_h, lw - 48.0, 6.0, crate::ui::SURFACE2);
        ui.rect(lx + 24.0, y + 0.62 * row_h, (lw - 48.0) * frac, 6.0, judge_color(i));
    }

    // timing plot
    let rx = lx + lw + gap;
    let rw = w - rx - 28.0;
    panel(rx, 120.0, rw, 330.0, "timing");
    ui.text_ex(&format!("mean {:+.1} ms   ·   SD {:.1} ms   ·   late above", s.mean_ms(), s.sd_ms()), rx + rw - 24.0, 146.0, 14.0, DIM, Align::Right, None, false);
    let (gx, gy, gw, gh) = (rx + 24.0, 168.0, rw - 48.0, 254.0);
    let mid = gy + gh / 2.0;
    for ms in [-90.0f32, -45.0, 45.0, 90.0] {
        ui.rect(gx, mid - ms / 180.0 * gh / 2.0, gw, 1.0, alpha(LINE, 0.5));
    }
    ui.rect(gx, mid, gw, 1.0, LINE);
    let span = (st.last_time - st.first_time).max(1.0);
    for &(time, off) in &s.offsets {
        let xx = gx + ((time - st.first_time) / span).clamp(0.0, 1.0) * gw;
        if off >= 1.0 {
            ui.rect(xx, gy, 1.0, gh, alpha(judge_color(5), 0.35));
            continue;
        }
        let c = judge_color(win.judge(off).map(|j| j.index().min(5)).unwrap_or(5));
        // late (positive) draws above the line
        let yy = mid - (off / 0.18).clamp(-1.0, 1.0) * gh / 2.0;
        ui.rect(xx - 1.5, yy - 1.5, 3.0, 3.0, c);
    }

    // this play
    let ty = 120.0 + 330.0 + gap;
    panel(rx, ty, rw, 1080.0 - ty - 28.0, "this play");
    let holds = s.held + s.let_go + s.missed_hold;
    let mut rows = vec![
        ("Notes", format!("{}", s.total_taps)),
        ("Holds", format!("{} / {}", s.held, holds)),
        ("Mines hit", format!("{}", s.tns[6])),
        ("Judge", win.judge_name().to_string()),
        ("Chart", format!("{} {}", chart.difficulty, chart.meter)),
        ("Song length", { let l = (st.last_time - st.first_time) / rate; format!("{}:{:02}", l as i64 / 60, l as i64 % 60) }),
    ];
    if let Some(v) = msd {
        rows.push(("Chart rating", format!("{v:.2}")));
    }
    for (i, (l, v)) in rows.iter().enumerate() {
        let y = ty + 60.0 + i as f32 * 46.0;
        ui.text_ex(l, rx + 24.0, y, 15.0, DIM, Align::Left, None, false);
        ui.text_ex(v, rx + rw - 24.0, y, 17.0, TEXT, Align::Right, None, false);
    }
    // comp: the player's dan after this play, the chart's dan
    let mut dan_rows: Vec<(&str, String, bool)> = Vec::new();
    if saved.is_some_and(|sv| sv.error.is_none()) && mode.is_none() && chart.steps_type.eq_ignore_ascii_case("dance-single") {
        if let Some((t, up)) = crate::dans::results_text(chartkey, rate, s.wife_at(1.0) as f64, &song.dir) {
            dan_rows.push(("Dan", t, up));
        }
    }
    if let Some(cd) = crate::dans::cached(chartkey, rate) {
        dan_rows.push(("Chart dan", crate::dans::name(&cd), false));
    }
    for (i, (l, v, up)) in dan_rows.iter().enumerate() {
        let y = ty + 60.0 + (rows.len() + i) as f32 * 46.0;
        ui.text_ex(l, rx + 24.0, y, 15.0, DIM, Align::Left, None, false);
        ui.text_ex(v, rx + rw - 24.0, y, 17.0, if *up { ui.accent } else { TEXT }, Align::Right, None, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn practice_regions_follow_rebirth() {
        let mut p = Practice::default();
        p.set_region(10.0);
        assert_eq!((p.loop_start, p.loop_end), (Some(10.0), None));
        // a mark before the bookmark becomes the start
        p.set_region(4.0);
        assert_eq!((p.loop_start, p.loop_end), (Some(4.0), Some(10.0)));
        // later marks move the nearer end
        p.set_region(9.0);
        assert_eq!((p.loop_start, p.loop_end), (Some(4.0), Some(9.0)));
        p.set_region(5.0);
        assert_eq!((p.loop_start, p.loop_end), (Some(5.0), Some(9.0)));
        // marking an end again drops back to a bookmark there
        p.set_region(9.0);
        assert_eq!((p.loop_start, p.loop_end), (Some(9.0), None));
        p.set_region(-1.0);
        assert_eq!(p.loop_start, Some(9.0));
    }

    /// Measured in the C++ version at 1280x720, downscroll, with a noteskin
    /// of 90 unit wide pictures.
    #[test]
    fn downscroll_field_matches_the_cpp_version() {
        let f = Field { cx: 640.0, cy: 360.0, p: 1.5, m: 1.0, zw: 1.0, zh: 1.0, nfx: 13.0, nfy: -22.0, spacing: 26.0, reverse: true, cols: 4 };
        assert_eq!(f.y_at(RECEPTOR_Y), 573.0);
        assert_eq!(f.board(), (355.0, 570.0));
        let xs = crate::style::STYLES[0].x;
        assert_eq!([0, 1, 2, 3].map(|c| f.x_at(c, xs[c])), [437.5, 572.5, 707.5, 842.5]);
    }

    #[test]
    fn field_matches_rebirth_for_the_users_layout() {
        // 4K: NoteFieldX -0.4445, NoteFieldY 53.9675, width/height 1.4, ReceptorSize 100, 1080p
        let f = Field { cx: 960.0, cy: 540.0, p: 1080.0 / 480.0, m: 1.0, zw: 1.4, zh: 1.4, nfx: -0.444498, nfy: 53.967528, spacing: 0.0, reverse: false, cols: 4 };
        let xs = crate::style::STYLES[0].x;
        let want = [437.73, 572.13, 706.53, 840.93];
        for (c, w) in want.iter().enumerate() {
            assert!((f.x_at(c, xs[c]) - w * 1.5).abs() < 0.1, "col {c}: {}", f.x_at(c, xs[c]));
        }
        let ry = f.y_at(-RECEPTOR_Y / f.m);
        assert!((ry - 96.55 * 1.5).abs() < 0.1, "receptor y {ry}");
        assert!((f.arrow_w() - 201.6).abs() < 0.01);
    }
}

// ---------------------------------------------------------------- skin preview

/// The skin editor's demo (comp's ScreenCompSkin): {beat, lane (1 = leftmost;
/// negative counts from the right), hold beats}. Taps by snap, then long
/// notes and chords.
const DEMO: &[(f32, i32, f32)] = &[
    (0.0, 1, 0.0), (1.0, 2, 0.0), (2.0, -2, 0.0), (3.0, -1, 0.0),
    (4.0, 1, 0.0), (4.5, 2, 0.0), (5.0, -2, 0.0), (5.5, -1, 0.0),
    (6.0, 1, 0.0), (6.0 + 1.0 / 3.0, 2, 0.0), (6.0 + 2.0 / 3.0, -2, 0.0), (7.0, -1, 0.0),
    (7.5, 1, 0.0), (7.75, 2, 0.0), (8.0, -2, 0.0), (8.25, -1, 0.0),
    (9.0, 1, 0.0), (9.0 + 1.0 / 6.0, 2, 0.0), (9.0 + 2.0 / 6.0, -2, 0.0), (9.5, -1, 0.0),
    (10.0, 1, 0.0), (10.125, 2, 0.0), (10.25, -2, 0.0), (10.375, -1, 0.0),
    (11.0, 1, 3.0), (11.5, -1, 0.0), (12.0, -2, 0.0), (12.5, -1, 0.0), (13.0, -2, 0.0),
    (14.5, -1, 1.5), (14.5, 2, 0.0), (15.0, 1, 0.0), (15.5, 2, 0.0),
    (17.0, 1, 1.0), (17.0, 2, 1.0), (17.0, -2, 1.0), (17.0, -1, 1.0),
    (18.5, 1, 0.0), (18.5, -1, 0.0), (19.0, 2, 2.0), (19.5, -1, 0.0), (20.0, 1, 0.0), (20.5, -1, 0.0),
];
const DEMO_END: f32 = 22.5;
const DEMO_LEAD: f32 = 4.0;
const DEMO_BPM: f32 = 150.0;

/// Draws `skin`'s field playing the demo, `cols` columns centred on `cx`,
/// between `top` and `top + h` (pixels), columns `size` px wide.
/// `t`: seconds since the preview started.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_preview(skin: &Skin, cols: usize, cx: f32, top: f32, h: f32, size: f32, t: f32, reverse: bool) {
    let spb = 60.0 / DEMO_BPM;
    let beat = (t / spb).rem_euclid(DEMO_END + DEMO_LEAD) - DEMO_LEAD;
    let dir = if reverse { -1.0 } else { 1.0 };
    let ry = if reverse { top + h * 0.8 } else { top + h * 0.2 };
    let ppb = h * 0.75 / 3.0; // pixels per beat: about 3 beats on screen
    let x_of = |c: usize| cx + (c as f32 - (cols as f32 - 1.0) / 2.0) * size;
    let notes: Vec<(f32, usize, f32)> = DEMO
        .iter()
        .filter_map(|&(b, l, len)| {
            let c = if l < 0 { cols as i32 + l } else { l - 1 };
            (c >= 0 && (c as usize) < cols).then_some((b, c as usize, len))
        })
        .collect();
    // lanes pressed: a hit in the last 0.08 s or a long note held
    let mut down = vec![false; cols];
    let mut holding = vec![false; cols];
    let mut last_hit = vec![f32::MIN; cols];
    for &(b, c, len) in &notes {
        if b <= beat {
            last_hit[c] = last_hit[c].max(b);
            if beat < b + len.max(0.08 / spb) {
                down[c] = true;
                holding[c] = len > 0.0;
            }
        }
    }
    let alive = |y: f32| y > top - size && y < top + h + size;
    for c in 0..cols {
        skin.draw_lane(x_of(c), size, 1.0);
        skin.draw_receptor(c, x_of(c), ry, size, down[c], beat, WHITE, 0.0, dir);
    }
    // long notes under the taps, as in play
    for &(b, c, len) in notes.iter().filter(|n| n.2 > 0.0).chain(notes.iter().rev().filter(|n| n.2 <= 0.0)) {
        let x = x_of(c);
        let cs = &skin.spec.columns[c.min(skin.spec.columns.len() - 1)];
        let quant = note_type((b * 48.0).round() as i32);
        if len > 0.0 {
            if beat > b + len {
                continue;
            }
            let held = beat >= b;
            let y_head = if held { ry } else { ry + dir * (b - beat) * ppb };
            let y_end = ry + dir * (b + len - beat) * ppb;
            if !alive(y_head) && !alive(y_end) {
                continue;
            }
            skin.draw_hold(&cs.hold_body, &cs.hold_cap, x, y_head, y_end, skin.body_size(size), WHITE, dir);
            let (hy, hs) = skin.note_at(&cs.hold_head, y_head, size, dir);
            skin.draw(&cs.hold_head, false, x, hy, hs, quant, beat, WHITE, false);
        } else {
            if b <= beat {
                continue;
            }
            let y = ry + dir * (b - beat) * ppb;
            if alive(y) {
                let (ny, ns) = skin.note_at(&cs.tap, y, size, dir);
                skin.draw(&cs.tap, false, x, ny, ns, quant, beat, WHITE, false);
            }
        }
    }
    // hit lighting
    for c in 0..cols {
        let cs = &skin.spec.columns[c.min(skin.spec.columns.len() - 1)];
        if holding[c] {
            skin.draw(&cs.hold_explosion, false, x_of(c), ry, skin.light_size(size, true), 0, beat * 8.0, WHITE, false);
        }
        let e = (beat - last_hit[c]) * spb;
        if let Some(fl) = skin.spec.flashes[0] {
            if (0.0..fl.grow + fl.fade).contains(&e) {
                let (zoom, a) = if e < fl.grow { (fl.zoom_from + (fl.zoom_to - fl.zoom_from) * e / fl.grow.max(1e-4), 1.0) } else { (fl.zoom_to, 1.0 - (e - fl.grow) / fl.fade.max(1e-4)) };
                let col = Color::new(fl.color[0], fl.color[1], fl.color[2], fl.color[3] * a);
                skin.draw(&cs.tap_explosion, false, x_of(c), ry, skin.light_size(size, false) * zoom, 0, 0.0, col, false);
            }
        }
    }
}
