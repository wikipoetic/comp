//! The gameplay screen: window, input, notefield drawing, results.

use crate::audio::Audio;
use crate::chart::{Chart, NoteKind, Song};
use crate::config::{GameConfig, ScrollSpeed};
use crate::judge::{self, Tns, Windows};
use crate::noteskin::{NoteSkinSpec, Part, SpriteSpec};
use crate::play::{HoldResult, PlayState, Stats};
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

/// SM's 480-line screen; everything is laid out in these units.
const SCREEN_UNITS: f32 = 480.0;
const ARROW_SIZE: f32 = 64.0;
const RECEPTOR_Y_STANDARD: f32 = -144.0;
const RECEPTOR_Y_REVERSE: f32 = 144.0;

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

struct Skin {
    spec: NoteSkinSpec,
    tex: HashMap<PathBuf, Tex>,
}

impl Skin {
    fn load(spec: NoteSkinSpec) -> Self {
        let mut tex = HashMap::new();
        let mut want: Vec<&SpriteSpec> = Vec::new();
        for c in &spec.columns {
            for p in [&c.tap, &c.receptor, &c.hold_head, &c.hold_body, &c.hold_cap, &c.roll_head, &c.roll_body, &c.roll_cap, &c.mine, &c.lift] {
                want.extend(p.sprite.iter());
                want.extend(p.overlay.iter());
            }
        }
        for s in want {
            if tex.contains_key(&s.path) {
                continue;
            }
            match std::fs::read(&s.path).ok().and_then(|b| Image::from_file_with_format(&b, None).ok()) {
                Some(img) => {
                    let t = Texture2D::from_image(&img);
                    t.set_filter(FilterMode::Linear);
                    tex.insert(s.path.clone(), Tex { tex: t });
                }
                None => eprintln!("noteskin: could not load {}", s.path.display()),
            }
        }
        Skin { spec, tex }
    }

    /// Draw a part centred at (x, y), `size` px square.
    #[allow(clippy::too_many_arguments)]
    fn draw(&self, part: &Part, overlay: bool, x: f32, y: f32, size: f32, quant: usize, anim: f32, tint: Color, flip: bool) -> bool {
        let sprite = if overlay { part.overlay.as_ref() } else { part.sprite.as_ref() };
        let Some(sp) = sprite else { return false };
        let Some(t) = self.tex.get(&sp.path) else { return false };
        let (tw, th) = (t.tex.width(), t.tex.height());
        let fw = tw / sp.cols as f32;
        let fh = th / sp.rows as f32;
        let frames = sp.cols * sp.rows;
        let mut frame = if frames > 1 && sp.color_spacing_y == 0.0 {
            ((anim.rem_euclid(1.0)) * frames as f32) as u32 % frames
        } else {
            0
        };
        let mut sy = 0.0;
        if sp.color_spacing_y > 0.0 {
            sy = (quant as f32 * sp.color_spacing_y * th).rem_euclid(th);
            frame = 0;
        }
        let fx = (frame % sp.cols) as f32 * fw;
        let fy = (frame / sp.cols) as f32 * fh + sy;
        // keep the sprite's aspect; width = size
        let h = size * fh / fw;
        draw_texture_ex(
            &t.tex,
            x - size / 2.0,
            y - h / 2.0,
            tint,
            DrawTextureParams {
                dest_size: Some(vec2(size, h)),
                source: Some(Rect::new(fx, fy.min(th - fh), fw, fh)),
                rotation: part.rotation.to_radians(),
                flip_y: flip,
                ..Default::default()
            },
        );
        true
    }

    /// Hold body from y0 to y1 (y0 nearer the receptor), tiled; cap past y1.
    #[allow(clippy::too_many_arguments)]
    fn draw_hold(&self, body: &Part, cap: &Part, x: f32, y0: f32, y1: f32, size: f32, tint: Color, dir: f32) {
        let draw_rect = |sp: &SpriteSpec, top: f32, len: f32, flip: bool| -> f32 {
            let Some(t) = self.tex.get(&sp.path) else { return 0.0 };
            let (tw, th) = (t.tex.width(), t.tex.height());
            let fw = tw / sp.cols as f32;
            let fh = th / sp.rows as f32;
            let seg = size * fh / fw; // px height of one tile
            if len <= 0.0 {
                return seg;
            }
            let mut drawn = 0.0;
            while drawn < len {
                let l = (len - drawn).min(seg);
                let frac = l / seg;
                draw_texture_ex(
                    &t.tex,
                    x - size / 2.0,
                    top + drawn,
                    tint,
                    DrawTextureParams {
                        dest_size: Some(vec2(size, l)),
                        source: Some(Rect::new(0.0, 0.0, fw, fh * frac)),
                        flip_y: flip,
                        ..Default::default()
                    },
                );
                drawn += l;
            }
            seg
        };
        let (top, bot) = if y0 < y1 { (y0, y1) } else { (y1, y0) };
        let flip = dir < 0.0;
        match &body.sprite {
            Some(sp) => {
                draw_rect(sp, top, bot - top, flip);
            }
            None => draw_rectangle(x - size * 0.3, top, size * 0.6, bot - top, Color::new(tint.r, tint.g, tint.b, 0.6 * tint.a)),
        }
        if let Some(sp) = &cap.sprite {
            if let Some(t) = self.tex.get(&sp.path) {
                let fw = t.tex.width() / sp.cols as f32;
                let fh = t.tex.height() / sp.rows as f32;
                let ch = size * fh / fw;
                let cy = if dir > 0.0 { y1 } else { y1 - ch };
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

struct Session {
    state: PlayState,
    t0: Instant,
    /// music time at t0
    music_t0: f32,
    last_real: f32,
    phase: Phase,
    printed: bool,
}

pub fn run(args: PlayArgs) -> Result<Option<String>> {
    let p = &args.cfg.prefs;
    let conf = Conf {
        window_title: format!("etterna-rs - {}", args.song.display_title()),
        window_width: if p.windowed { 1280 } else { p.display_width as i32 },
        window_height: if p.windowed { 720 } else { p.display_height as i32 },
        fullscreen: !p.windowed,
        high_dpi: false,
        window_resizable: true,
        platform: macroquad::miniquad::conf::Platform {
            swap_interval: Some(if p.vsync { 1 } else { 0 }),
            ..Default::default()
        },
        ..Default::default()
    };
    let out: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let out2 = out.clone();
    macroquad::Window::from_config(conf, async move {
        if let Err(e) = gameplay(args, out2).await {
            eprintln!("error: {e:#}");
        }
    });
    let r = out.lock().unwrap().take();
    Ok(r)
}

async fn gameplay(args: PlayArgs, out: Arc<Mutex<Option<String>>>) -> Result<()> {
    let PlayArgs { cfg, song, chart: ci, mut rate, autoplay, start } = args;
    let chart = &song.charts[ci];
    let td = chart.timing(&song).clone();
    let notes = chart.notes();
    let columns = chart.columns();
    let windows = Windows::from_prefs(&cfg.prefs);
    let mods = cfg.modifiers.clone();
    let theme = cfg.profile.theme.clone();

    let skin = cfg
        .noteskin_dir()
        .map(|d| Skin::load(NoteSkinSpec::load(&d, &crate::config::keymaps::DANCE_LANES[..columns.min(4)])));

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

    let new_session = |audio: &mut Option<Audio>, rate: f32| -> Result<Session> {
        let state = PlayState::new(&notes, &td, columns, rate, windows, cfg.prefs.global_offset_seconds, mods.mirror);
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
        Ok(Session { state, t0, music_t0: music_start, last_real: 0.0, phase: Phase::Playing, printed: false })
    };

    let mut sess = new_session(&mut audio, rate)?;
    let km = cfg.keymap.clone();
    let any_pressed = |keys: &[KeyCode]| keys.iter().any(|k| is_key_pressed(*k));
    let mut lane_down = vec![false; columns];
    let mut lane_flash = vec![0.0f32; columns];
    let mut judge_anim = 0.0f32;

    loop {
        let real = sess.t0.elapsed().as_secs_f32();
        let t = sess.music_t0 + real * rate;
        let dt_real = (real - sess.last_real).max(0.0);
        sess.last_real = real;

        // ---- input
        if any_pressed(&km.restart) {
            sess = new_session(&mut audio, rate)?;
            continue;
        }
        match sess.phase {
            Phase::Playing => {
                if any_pressed(&km.back) {
                    if let Some(a) = audio.as_mut() {
                        a.stop();
                    }
                    sess.phase = Phase::Results { gave_up: true };
                }
                if autoplay {
                    sess.state.autoplay(t);
                    for c in 0..columns {
                        lane_down[c] = sess.state.held[c];
                    }
                } else {
                    for (c, keys) in km.lanes.iter().enumerate().take(columns) {
                        let down = keys.iter().any(|k| is_key_down(*k));
                        let pressed = keys.iter().any(|k| is_key_pressed(*k));
                        let released = keys.iter().any(|k| is_key_released(*k)) && !down;
                        if pressed {
                            sess.state.step(c, t, true);
                            lane_flash[c] = 1.0;
                        } else if released {
                            sess.state.step(c, t, false);
                        }
                        sess.state.held[c] = down;
                        lane_down[c] = down;
                    }
                }
                let before = sess.state.events.len();
                sess.state.update(t, dt_real);
                if sess.state.events.len() != before || sess.state.last_event.is_some() && judge_anim <= 0.0 {
                    judge_anim = 1.0;
                }
                let done = sess.state.finished(t) && audio.as_ref().map(|a| a.finished()).unwrap_or(true)
                    || sess.state.finished(t - 3.0 * rate);
                if done {
                    if let Some(a) = audio.as_mut() {
                        a.stop();
                    }
                    sess.phase = Phase::Results { gave_up: false };
                }
            }
            Phase::Results { .. } => {
                if !sess.printed {
                    let s = summary(&song, chart, rate, &sess.state.stats, &cfg);
                    println!("{s}");
                    *out.lock().unwrap() = None;
                    sess.printed = true;
                }
                if any_pressed(&km.back) {
                    break;
                }
                if any_pressed(&km.start) || is_key_pressed(KeyCode::Enter) {
                    sess = new_session(&mut audio, rate)?;
                    continue;
                }
                if any_pressed(&km.effect_up) || any_pressed(&km.menu_right) {
                    rate = ((rate + 0.05) * 100.0).round() / 100.0;
                    sess = new_session(&mut audio, rate)?;
                    continue;
                }
                if (any_pressed(&km.effect_down) || any_pressed(&km.menu_left)) && rate > 0.3 {
                    rate = ((rate - 0.05) * 100.0).round() / 100.0;
                    sess = new_session(&mut audio, rate)?;
                    continue;
                }
            }
        }

        // ---- draw
        clear_background(BLACK);
        let sw = screen_width();
        let sh = screen_height();
        let u = sh / SCREEN_UNITS; // px per SM unit
        let tu = sh / theme.theme_height.max(1.0); // px per theme unit

        if let Some(bg) = &bg {
            let b = cfg.prefs.bg_brightness.clamp(0.0, 1.0);
            let (tw, th) = (bg.width(), bg.height());
            let scale = (sw / tw).max(sh / th);
            draw_texture_ex(bg, (sw - tw * scale) / 2.0, (sh - th * scale) / 2.0, Color::new(b, b, b, 1.0),
                DrawTextureParams { dest_size: Some(vec2(tw * scale, th * scale)), ..Default::default() });
        }

        if let Phase::Results { gave_up } = sess.phase {
            draw_results(&song, chart, rate, &sess.state, &cfg, gave_up);
            next_frame().await;
            continue;
        }

        let zoom = theme.receptor_size / 100.0 * (1.0 - 0.5 * mods.mini);
        let size = ARROW_SIZE * zoom * u;
        let spacing = size;
        let field_cx = sw / 2.0 + theme.notefield_x * tu;
        let reverse = mods.reverse >= 0.5;
        let dir = if reverse { -1.0 } else { 1.0 };
        let receptor_y = sh / 2.0 + if reverse { RECEPTOR_Y_REVERSE } else { RECEPTOR_Y_STANDARD } * u + theme.notefield_y * tu;
        let col_x = |c: usize| field_cx + (c as f32 - (columns as f32 - 1.0) / 2.0) * spacing;

        // screen filter
        if theme.screen_filter > 0.0 {
            let w = spacing * columns as f32 + 8.0 * u;
            draw_rectangle(field_cx - w / 2.0, 0.0, w, sh, Color::new(0.0, 0.0, 0.0, theme.screen_filter.clamp(0.0, 1.0)));
        }

        let t_vis = t - cfg.prefs.visual_delay_seconds * rate;
        let (cur_beat, _, _) = td.beat_at_time(t_vis + rate * cfg.prefs.global_offset_seconds);
        let x_speed = match mods.speed {
            ScrollSpeed::X(x) => x,
            ScrollSpeed::M(m) => m / max_bpm.max(1.0),
            ScrollSpeed::C(_) => 0.0,
        };
        let y_of = |time: f32, beat: f32| -> f32 {
            let off = match mods.speed {
                ScrollSpeed::C(c) => (time - t_vis) * c / 60.0 / rate,
                _ => (beat - cur_beat) * x_speed,
            };
            receptor_y + dir * off * ARROW_SIZE * zoom * u
        };
        let on_screen = |y: f32| y > -size * 2.0 && y < sh + size * 2.0;
        let anim_beat = cur_beat;

        // receptors
        for c in 0..columns {
            let x = col_x(c);
            lane_flash[c] = (lane_flash[c] - dt_real * 8.0).max(0.0);
            let drawn = skin.as_ref().map(|s| {
                let part = &s.spec.columns[c.min(s.spec.columns.len() - 1)].receptor;
                let pressed = lane_down[c] && part.overlay.is_some();
                s.draw(part, pressed, x, receptor_y, size, 0, anim_beat, WHITE, false)
            });
            if drawn != Some(true) {
                let a = if lane_down[c] { 0.9 } else { 0.4 };
                fallback_arrow(x, receptor_y, size, c, columns, Color::new(0.8, 0.8, 0.8, a));
            }
            if lane_down[c] {
                draw_rectangle(x - size / 2.0, receptor_y - size / 2.0, size, size, Color::new(1.0, 1.0, 1.0, 0.08));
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
        for n in sess.state.notes.iter().rev() {
            let y = y_of(n.time, n.beat);
            let x = col_x(n.col);
            let cs = skin.as_ref().map(|s| &s.spec.columns[n.col.min(s.spec.columns.len() - 1)]);
            if let Some(h) = &n.hold {
                let y_end = y_of(h.end_time, h.end_beat);
                if h.result == Some(HoldResult::Held) || h.result.is_some() && !on_screen(y_end) {
                    continue;
                }
                let y_head = if h.active { receptor_y } else { y };
                if !(on_screen(y_head) || on_screen(y_end) || (y_head - receptor_y) * (y_end - receptor_y) < 0.0) {
                    continue;
                }
                let dead = matches!(h.result, Some(HoldResult::LetGo | HoldResult::Missed)) || n.tns == Some(Tns::Miss);
                let tint = if dead { Color::new(0.45, 0.45, 0.45, 1.0) } else { WHITE };
                if let (Some(s), Some(cs)) = (&skin, cs) {
                    let (body, cap) = if h.roll { (&cs.roll_body, &cs.roll_cap) } else { (&cs.hold_body, &cs.hold_cap) };
                    s.draw_hold(body, cap, x, y_head, y_end, size, tint, dir);
                    let head = if h.roll { &cs.roll_head } else { &cs.hold_head };
                    if !s.draw(head, false, x, y_head, size, note_type(n.row), anim_beat, tint, false) {
                        fallback_arrow(x, y_head, size, n.col, columns, tint);
                    }
                } else {
                    let w = size * 0.5;
                    draw_rectangle(x - w / 2.0, y_head.min(y_end), w, (y_end - y_head).abs(), Color::new(0.3, 0.8, 0.3, 0.7 * tint.a));
                    fallback_arrow(x, y_head, size, n.col, columns, tint);
                }
                continue;
            }
            if !on_screen(y) {
                continue;
            }
            match n.tns {
                Some(Tns::HitMine) => continue,
                Some(tns) if tns <= hide_at || n.kind == NoteKind::Mine => continue,
                _ => {}
            }
            let quant = note_type(n.row);
            let drawn = match (&skin, cs) {
                (Some(s), Some(cs)) => {
                    let part = match n.kind {
                        NoteKind::Mine => &cs.mine,
                        NoteKind::Lift => &cs.lift,
                        _ => &cs.tap,
                    };
                    s.draw(part, false, x, y, size, quant, anim_beat, WHITE, false)
                }
                _ => false,
            };
            if !drawn {
                if n.kind == NoteKind::Mine {
                    draw_circle(x, y, size * 0.3, Color::new(0.9, 0.2, 0.2, 0.9));
                } else {
                    const Q: [u32; 9] = [0xff3030, 0x3070ff, 0xb040ff, 0xffe030, 0xff60c0, 0xff9020, 0x40e0ff, 0x40ff60, 0x909090];
                    fallback_arrow(x, y, size, n.col, columns, Color::from_hex(Q[quant]));
                }
            }
        }

        // judgment, combo, percent
        judge_anim = (judge_anim - dt_real * 2.0).max(0.0);
        if let Some(ev) = sess.state.last_event {
            if theme.judgment_text && judge_anim > 0.0 {
                let txt = ev.tns.name();
                let fs = (40.0 * u).max(16.0);
                let tw = measure_text(txt, None, fs as u16, 1.0).width;
                let jx = field_cx;
                let jy = sh / 2.0;
                let mut c = tns_color(ev.tns);
                c.a = judge_anim.min(1.0);
                draw_text(txt, jx - tw / 2.0, jy, fs, c);
                if ev.tns != Tns::Miss && ev.tns != Tns::HitMine {
                    let ms = format!("{:+.1}ms", ev.offset * 1000.0);
                    let mw = measure_text(&ms, None, (18.0 * u) as u16, 1.0).width;
                    draw_text(&ms, jx - mw / 2.0, jy + 22.0 * u, 18.0 * u, Color::new(c.r, c.g, c.b, c.a * 0.8));
                }
            }
        }
        let st = &sess.state.stats;
        if st.combo >= 4 {
            let txt = format!("{}", st.combo);
            let fs = 30.0 * u;
            let tw = measure_text(&txt, None, fs as u16, 1.0).width;
            draw_text(&txt, field_cx - tw / 2.0, sh / 2.0 + 40.0 * u, fs, Color::new(1.0, 1.0, 1.0, 0.9));
        }
        if theme.display_percent {
            let txt = format!("{:.2}%", st.current_percent() * 100.0);
            let fs = 28.0 * u;
            let tw = measure_text(&txt, None, fs as u16, 1.0).width;
            draw_text(&txt, field_cx + spacing * columns as f32 / 2.0 + 16.0 * u, sh / 2.0, fs, WHITE);
            let _ = tw;
        }
        if theme.judge_counter {
            let x = field_cx - spacing * columns as f32 / 2.0 - 110.0 * u;
            let names = ["MA", "PR", "GR", "GD", "BD", "MS"];
            for (i, nm) in names.iter().enumerate() {
                let tns = [Tns::W1, Tns::W2, Tns::W3, Tns::W4, Tns::W5, Tns::Miss][i];
                let y = sh / 2.0 - 50.0 * u + i as f32 * 18.0 * u;
                draw_text(nm, x, y, 18.0 * u, tns_color(tns));
                draw_text(&format!("{}", st.tns[i]), x + 40.0 * u, y, 18.0 * u, WHITE);
            }
        }
        // error bar: recent offsets
        {
            let bw = 240.0 * u;
            let by = sh / 2.0 + 70.0 * u;
            draw_line(field_cx, by - 8.0 * u, field_cx, by + 8.0 * u, 1.0, Color::new(1.0, 1.0, 1.0, 0.5));
            for ev in sess.state.events.iter().rev().take(30) {
                if matches!(ev.tns, Tns::Miss | Tns::HitMine) {
                    continue;
                }
                let x = field_cx + (ev.offset / 0.18).clamp(-1.0, 1.0) * bw / 2.0;
                let mut c = tns_color(ev.tns);
                c.a = 0.7;
                draw_line(x, by - 6.0 * u, x, by + 6.0 * u, 2.0, c);
            }
        }
        // progress
        let len = (sess.state.last_time - sess.state.first_time).max(1.0);
        let prog = ((t - sess.state.first_time) / len).clamp(0.0, 1.0);
        draw_rectangle(0.0, sh - 4.0, sw * prog, 4.0, Color::new(1.0, 1.0, 1.0, 0.35));
        let info = format!("{} - {}  [{} {}]  {:.2}x  {}", song.artist, song.display_title(), chart.difficulty, chart.meter, rate,
            if autoplay { "AUTOPLAY" } else { "" });
        draw_text(&info, 10.0, sh - 12.0, 16.0 * u.max(1.0), Color::new(1.0, 1.0, 1.0, 0.6));
        draw_text(&format!("{} fps", get_fps()), sw - 80.0, 20.0, 18.0, Color::new(1.0, 1.0, 1.0, 0.4));

        next_frame().await;
    }
    Ok(())
}

fn draw_results(song: &Song, chart: &Chart, rate: f32, st: &PlayState, cfg: &GameConfig, gave_up: bool) {
    let sw = screen_width();
    let sh = screen_height();
    let u = sh / SCREEN_UNITS;
    let s = &st.stats;
    let pct = s.wife_percent();
    let (_, grade) = judge::grade(pct, cfg.prefs.use_mid_grades);
    let w = Windows::from_prefs(&cfg.prefs);
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.6));
    let x = 40.0 * u;
    let mut y = 50.0 * u;
    draw_text(&format!("{} - {}", song.artist, song.display_title()), x, y, 26.0 * u, WHITE);
    y += 26.0 * u;
    draw_text(&format!("{} {}  {:.2}x  {}{}", chart.difficulty, chart.meter, rate, w.judge_name(), if gave_up { "  (gave up)" } else { "" }), x, y, 20.0 * u, GRAY);
    y += 60.0 * u;
    draw_text(&format!("{:.2}%", pct * 100.0), x, y, 64.0 * u, WHITE);
    draw_text(grade, x + 260.0 * u, y, 64.0 * u, Color::from_hex(0xf2cb30));
    y += 40.0 * u;
    let rows = [
        ("Marvelous", s.tns[0], Tns::W1),
        ("Perfect", s.tns[1], Tns::W2),
        ("Great", s.tns[2], Tns::W3),
        ("Good", s.tns[3], Tns::W4),
        ("Bad", s.tns[4], Tns::W5),
        ("Miss", s.tns[5], Tns::Miss),
    ];
    for (name, n, t) in rows {
        draw_text(name, x, y, 22.0 * u, tns_color(t));
        draw_text(&n.to_string(), x + 140.0 * u, y, 22.0 * u, WHITE);
        y += 24.0 * u;
    }
    y += 10.0 * u;
    draw_text(&format!("Holds {}/{}   Mines hit {}   Max combo {}", s.held, s.held + s.let_go + s.missed_hold, s.tns[6], s.max_combo), x, y, 20.0 * u, WHITE);
    y += 24.0 * u;
    draw_text(&format!("Mean {:+.2}ms   SD {:.2}ms", s.mean_ms(), s.sd_ms()), x, y, 20.0 * u, WHITE);

    // offset plot
    let px = sw * 0.5;
    let pw = sw * 0.45;
    let py = 120.0 * u;
    let ph = 220.0 * u;
    draw_rectangle(px, py, pw, ph, Color::new(1.0, 1.0, 1.0, 0.05));
    draw_line(px, py + ph / 2.0, px + pw, py + ph / 2.0, 1.0, Color::new(1.0, 1.0, 1.0, 0.3));
    let span = (st.last_time - st.first_time).max(1.0);
    for (i, &(time, off)) in s.offsets.iter().enumerate() {
        let xx = px + ((time - st.first_time) / span).clamp(0.0, 1.0) * pw;
        if off >= 1.0 {
            draw_line(xx, py, xx, py + ph, 1.0, Color::new(0.8, 0.16, 0.16, 0.5));
            continue;
        }
        let yy = py + ph / 2.0 + (off / 0.18).clamp(-1.0, 1.0) * ph / 2.0;
        let tns = st.windows.judge(off).unwrap_or(Tns::Miss);
        draw_circle(xx, yy, 1.5, tns_color(tns));
        let _ = i;
    }
    draw_text("Enter: retry   =/-: rate +/- and retry   `: restart   Esc: quit", x, sh - 20.0 * u, 18.0 * u, GRAY);
}
