//! Customize Playfield: the play runs on autoplay while its parts are dragged
//! and resized with the mouse, or set to the point in a panel. Plugins add
//! parts of their own (plugins.rs, Element).
//!
//! A new part of the gameplay screen is a line in `PARTS`.

use crate::comp_theme::{PickOut, Picker};
use crate::config::profile::{ThemePlayerConfig, SIZE_DEFAULTS, XY_DEFAULTS};
use crate::config::GameConfig;
use crate::game::Field;
use crate::plugins::{Plugins, Prop, PropKind, Val};
use crate::ui::{alpha, hex, Align, Ui, DIM, LINE, SURFACE, SURFACE2, TEXT};
use macroquad::prelude::*;
use std::rc::Rc;

/// What a part's box is worked out from. Boxes are in screen pixels.
struct Geo<'a> {
    ui: &'a Ui,
    th: &'a ThemePlayerConfig,
    f: &'a Field,
    /// pixels per theme unit (1280x720), and the theme's left edge
    tu: f32,
    ox: f32,
    /// one judgment at zoom 1, in player units
    judgment: (f32, f32),
}

/// left, top, width and height from the part's own position
type Bounds = [f32; 4];

impl Geo<'_> {
    fn centred(w: f32, h: f32) -> Bounds {
        [-w / 2.0, -h / 2.0, w, h]
    }

    /// Text of `px` nominal pixels, hung like Ui::text_px does.
    fn text(&self, t: &str, px: f32, ha: f32, va: f32) -> Bounds {
        let (w, h) = (self.ui.measure_px(t, px), px * 0.8);
        [-w * ha, -h * va, w, h]
    }

    /// The right-aligned numbers (wife%, mean, EWMA, deviation).
    fn number(&self, t: &str, zoom: &str) -> Bounds {
        self.text(t, 21.6 * self.th.size(zoom) * self.tu, 1.0, 0.0)
    }

    fn bar(&self, w: f32, h: f32, id: &str) -> Bounds {
        let size = |k: &str| self.th.size(&format!("{id}{k}")) * self.tu;
        Self::centred(w * size("Width"), h * size("Height"))
    }

    fn card(&self, zoom: &str) -> Bounds {
        let z = self.th.size(zoom) * self.tu;
        Self::centred(210.0 * z, 48.0 * z)
    }
}

/// A part of the gameplay screen. Its position is `<id>X` and `<id>Y`.
struct Part {
    id: &'static str,
    name: &'static str,
    /// the playerConfig value that shows it; "" for always
    on: &'static str,
    /// placed from the player's centre, not in theme space
    field: bool,
    /// its size: one zoom, or a width and a height
    sizes: &'static [&'static str],
    /// further sizes that only the panel sets
    more: &'static [&'static str],
    bounds: fn(&Geo) -> Bounds,
}

const fn part(id: &'static str, name: &'static str, on: &'static str, sizes: &'static [&'static str], bounds: fn(&Geo) -> Bounds) -> Part {
    Part { id, name, on, field: false, sizes, more: &[], bounds }
}

const PARTS: &[Part] = &[
    Part {
        field: true,
        more: &["NoteFieldSpacing"],
        ..part("NoteField", "Notefield", "", &["NoteFieldWidth", "NoteFieldHeight"], |g| {
            let cols = g.f.cols as f32;
            Geo::centred(g.f.p * (cols * 64.0 * g.f.m * g.f.zw + (cols - 1.0) * g.f.spacing * g.f.m), g.f.p * 300.0 * g.f.m * g.f.zh)
        })
    },
    Part {
        field: true,
        ..part("Judgment", "Judgment", "JudgmentText", &["JudgmentZoom"], |g| {
            let z = g.th.size("JudgmentZoom") * g.f.p;
            Geo::centred(g.judgment.0 * z, g.judgment.1 * z)
        })
    },
    Part {
        field: true,
        ..part("Combo", "Combo", "ComboText", &["ComboZoom"], |g| {
            let z = g.th.size("ComboZoom") * 1.25;
            let n = g.text("100", 48.0 * (z - 0.1).max(0.1) * g.f.p, 1.0, 0.5);
            let label = g.text("Combo", 24.0 * z * g.f.p, 0.0, 0.5);
            [n[0] - 4.0 * g.f.p, n[1].min(label[1]), n[2] + 4.0 * g.f.p + label[2], n[3].max(label[3])]
        })
    },
    part("ErrorBar", "Error bar", "ErrorBar", &["ErrorBarWidth", "ErrorBarHeight"], |g| g.bar(1.0, 1.0, "ErrorBar")),
    part("DisplayPercent", "Wife %", "DisplayPercent", &["DisplayPercentZoom"], |g| g.number("100.00%", "DisplayPercentZoom")),
    part("DisplayMean", "Mean", "DisplayMean", &["DisplayMeanZoom"], |g| g.number("-10.00ms", "DisplayMeanZoom")),
    part("DisplayEWMA", "EWMA", "DisplayEWMA", &["DisplayEWMAZoom"], |g| g.number("-10.00ms", "DisplayEWMAZoom")),
    part("DisplayStdDev", "Deviation", "DisplayStdDev", &["DisplayStdDevZoom"], |g| g.number("10.00ms", "DisplayStdDevZoom")),
    part("TargetTracker", "Target tracker", "TargetTracker", &["TargetTrackerZoom"], |g| g.text("-5.20 (93.00%)", 24.0 * g.th.size("TargetTrackerZoom") * g.tu, 0.0, 1.0)),
    Part {
        more: &["JudgeCounterSpacing"],
        ..part("JudgeCounter", "Judge counter", "JudgeCounter", &["JudgeCounterWidth", "JudgeCounterHeight"], |g| {
            g.bar(89.93, 135.0 * g.th.size("JudgeCounterSpacing"), "JudgeCounter")
        })
    },
    part("NPSDisplay", "NPS", "NPSDisplay", &["NPSDisplayZoom"], |g| g.text("20 NPS (Peak 30)", 72.0 * g.th.size("NPSDisplayZoom") * g.tu, 0.0, 0.0)),
    part("NPSGraph", "NPS graph", "NPSGraph", &["NPSGraphWidth", "NPSGraphHeight"], |g| {
        let b = g.bar(140.0 / 854.0 * g.th.theme_width, 100.0 / 480.0 * g.th.theme_height, "NPSGraph");
        [0.0, 0.0, b[2], b[3]]
    }),
    part("PlayerInfo", "Player info", "PlayerInfo", &["PlayerInfoZoom"], |g| {
        let z = g.th.size("PlayerInfoZoom") * g.tu;
        [0.0, 0.0, 392.4 * z, 75.0 * z]
    }),
    part("LifeP1", "Life bar", "", &["LifeP1Width", "LifeP1Height"], |g| {
        let b = g.bar(200.0, 5.0, "LifeP1");
        [b[0] - 35.0 * g.th.size("LifeP1Width") * g.tu, b[1], b[2], b[3]]
    }),
    part("FullProgressBar", "Progress bar", "FullProgressBar", &["FullProgressBarWidth", "FullProgressBarHeight"], |g| g.bar(490.1, 14.4, "FullProgressBar")),
    part("MiniProgressBar", "Small progress bar", "MiniProgressBar", &["MiniProgressBarWidth", "MiniProgressBarHeight"], |g| g.bar(51.0, 6.0, "MiniProgressBar")),
    part("BPMText", "BPM", "BPMDisplay", &["BPMTextZoom"], |g| g.text("180.00", 14.4 * g.th.size("BPMTextZoom") * g.tu, 0.5, 0.5)),
    part("MusicRate", "Rate", "RateDisplay", &["MusicRateZoom"], |g| g.text("1.00x", 12.6 * g.th.size("MusicRateZoom") * g.tu, 0.5, 0.5)),
    Part {
        more: &["LeaderboardSpacing"],
        ..part("Leaderboard", "Leaderboard", "Leaderboard", &["LeaderboardWidth", "LeaderboardHeight"], |g| {
            let b = g.bar(0.3 * g.th.theme_width, 35.0 / 480.0 * g.th.theme_height * 7.5, "Leaderboard");
            [b[2] / 5.0, 0.0, b[2], b[3]]
        })
    },
    part("MeasureCounter", "Measure counter", "MeasureCounter", &["MeasureCounterZoom"], |g| g.text("12 / 32", 24.0 * g.th.size("MeasureCounterZoom") * g.tu, 0.5, 0.5)),
    part("CompChartDan", "Chart dan", "CompChartDan", &["CompChartDanZoom"], |g| g.card("CompChartDanZoom")),
    part("CompPlayerStats", "Player stats", "CompPlayerStats", &["CompPlayerStatsZoom"], |g| g.card("CompPlayerStatsZoom")),
    part("CompLiveMSD", "Live MSD", "CompLiveMSD", &["CompLiveMSDZoom"], |g| g.text("25.00", 20.16 * g.th.size("CompLiveMSDZoom") * g.tu, 0.5, 0.5)),
];

fn default_of(key: &str) -> f32 {
    let xy = XY_DEFAULTS.iter().find(|d| d.0 == key);
    xy.or_else(|| SIZE_DEFAULTS.iter().find(|d| d.0 == key)).map_or(1.0, |d| d.1)
}

/// The panel's line for one of comp's sizes.
fn size_prop(th: &ThemePlayerConfig, key: &str) -> Prop {
    let (title, min, max, step) = match key {
        "ErrorBarWidth" => ("Width", 10.0, 1280.0, 1.0),
        "ErrorBarHeight" => ("Height", 1.0, 200.0, 1.0),
        k if k.ends_with("NoteFieldSpacing") || k == "LeaderboardSpacing" => ("Spacing", -50.0, 100.0, 1.0),
        k if k.ends_with("Spacing") => ("Spacing", 0.1, 4.0, 0.01),
        k if k.ends_with("Width") => ("Width", 0.1, 4.0, 0.01),
        k if k.ends_with("Height") => ("Height", 0.1, 4.0, 0.01),
        _ => ("Size", 0.1, 4.0, 0.01),
    };
    Prop { key: key.into(), title: title.into(), kind: PropKind::Num { value: th.size(key), min, max, step } }
}

#[derive(Clone, PartialEq, Debug)]
enum Id {
    Part(usize),
    /// the plugin's index and its name for it
    Plugin(usize, String),
}

/// Something that can be dragged, this frame. In 1080p units.
struct Item {
    id: Id,
    name: String,
    rect: Rect,
    /// what stays put while it's resized; None: the opposite corner
    anchor: Option<Vec2>,
    /// one size for both ways
    keep: bool,
    /// how many sizes it has
    sizes: usize,
    props: Vec<Prop>,
}

enum Grip {
    Move,
    /// the point that stays put
    Size(Vec2),
}

struct Drag {
    grip: Grip,
    /// where the mouse went down
    from: Vec2,
    rect: Rect,
    /// the part's X, Y and sizes at the start
    values: Vec<f32>,
    moved: bool,
    /// it was selected before: a click without a drag picks what is under it
    again: bool,
}

/// How Customize Playfield ends.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Exit {
    Done,
    /// on to this plugin's page
    Page(usize),
}

pub struct Editor {
    pub cfg: GameConfig,
    /// `cfg` for the keymode being played; None after a change
    live: Option<Rc<GameConfig>>,
    keymode: &'static str,
    selected: Option<Id>,
    drag: Option<Drag>,
    /// the slider held in the panel
    slide: Option<String>,
    /// the colour whose picker is open
    picking: Option<String>,
    picker: Picker,
    /// where the player dragged the panel, and the drag
    panel_at: Option<Vec2>,
    panel_drag: Option<Vec2>,
    panel_left: bool,
    /// changed but not saved yet
    unsaved: bool,
    /// how it ended
    pub exit: Exit,
}

const PANEL_W: f32 = 440.0;
const HEAD: f32 = 48.0;
const INSET: f32 = 24.0;
const PICKER: f32 = 200.0;
/// Half a corner handle.
const HANDLE: f32 = 8.0;
/// How near the middle of the screen a dragged thing jumps to it.
const SNAP: f32 = 7.0;

fn row_height(p: &Prop, picking: bool) -> f32 {
    match p.kind {
        PropKind::Num { .. } => 44.0,
        PropKind::Color(_) if picking => 36.0 + PICKER + 24.0,
        _ => 36.0,
    }
}

fn number(v: f32, step: f32) -> String {
    let places = if step >= 1.0 { 0 } else if step >= 0.1 { 1 } else { 2 };
    format!("{v:.places$}")
}

/// `to` from `from` on each axis, as a share of where the drag began.
fn stretch(anchor: Vec2, from: Vec2, to: Vec2) -> Vec2 {
    let one = |a: f32, f: f32, t: f32| if (f - a).abs() < 1.0 { 1.0 } else { ((t - a) / (f - a)).max(0.02) };
    vec2(one(anchor.x, from.x, to.x), one(anchor.y, from.y, to.y))
}

impl Editor {
    pub fn new(cfg: &GameConfig) -> Editor {
        Editor {
            cfg: cfg.clone(),
            live: None,
            keymode: "4K",
            selected: None,
            drag: None,
            slide: None,
            picking: None,
            picker: Picker::default(),
            panel_at: None,
            panel_drag: None,
            panel_left: false,
            unsaved: false,
            exit: Exit::Done,
        }
    }

    /// The settings to play with now.
    pub fn live(&mut self, keymode: &'static str) -> Rc<GameConfig> {
        self.keymode = keymode;
        self.live.get_or_insert_with(|| Rc::new(self.cfg.for_keymode(keymode))).clone()
    }

    /// A position or size for this keymode, saved once the mouse lets go.
    fn set(&mut self, key: &str, v: f32) {
        let table = if XY_DEFAULTS.iter().any(|d| d.0 == key) { "GameplayXYCoordinates" } else { "GameplaySizes" };
        self.cfg.overrides.player.insert(format!("{table}.{}.{key}", self.keymode), format!("{}", (v * 1000.0).round() / 1000.0));
        self.live = None;
        self.unsaved = true;
    }

    fn show_part(&mut self, p: &Part, on: bool) {
        // the error bar's value is which kind
        self.cfg.set_player(p.on, if p.on == "ErrorBar" || p.on == "Leaderboard" { (on as u32).to_string() } else { on.to_string() });
        self.live = None;
    }

    fn items(&self, g: &Geo, plugins: &mut Plugins) -> Vec<Item> {
        let s = g.ui.s;
        let mut v: Vec<Item> = PARTS
            .iter()
            .enumerate()
            .filter(|(_, p)| p.on.is_empty() || g.th.on(p.on))
            .map(|(i, p)| {
                let (kx, ky) = (format!("{}X", p.id), format!("{}Y", p.id));
                let (x, y) = (g.th.xy(&kx), g.th.xy(&ky));
                let at = if p.field { vec2(g.f.cx + g.f.p * x, g.f.cy + g.f.p * y * Self::down(p, g.f)) } else { vec2(g.ox + x * g.tu, y * g.tu) };
                let b = (p.bounds)(g);
                let axis = |key: String, title: &str, value: f32, size: f32| {
                    let (min, max) = if p.field { (-size / 2.0, size / 2.0) } else { (0.0, size) };
                    Prop { key, title: title.into(), kind: PropKind::Num { value, min, max, step: 1.0 } }
                };
                let space = if p.field { (854.0, 480.0) } else { (g.th.theme_width, g.th.theme_height) };
                let mut props = vec![axis(kx, "Across", x, space.0), axis(ky, "Down", y, space.1)];
                props.extend(p.sizes.iter().chain(p.more).map(|k| size_prop(g.th, k)));
                props.push(Prop { key: "reset".into(), title: "Reset".into(), kind: PropKind::Button });
                if !p.on.is_empty() {
                    props.push(Prop { key: "hide".into(), title: "Hide".into(), kind: PropKind::Button });
                }
                Item {
                    id: Id::Part(i),
                    name: p.name.into(),
                    rect: Rect::new((at.x + b[0]) / s, (at.y + b[1]) / s, b[2] / s, b[3] / s),
                    anchor: Some(at / s),
                    keep: p.sizes.len() == 1,
                    sizes: p.sizes.len(),
                    props,
                }
            })
            .collect();
        v.extend(plugins.elements(g.ui.w()).into_iter().map(|(i, e)| Item {
            id: Id::Plugin(i, e.id),
            name: e.name,
            rect: Rect::new(e.x, e.y, e.w, e.h),
            anchor: None,
            keep: e.keep,
            sizes: 2,
            props: e.props,
        }));
        v
    }

    /// The notefield's Y counts up the screen with reverse scroll.
    fn down(p: &Part, f: &Field) -> f32 {
        if p.id == "NoteField" { f.dir() } else { 1.0 }
    }

    /// Change `it` the way the panel names it.
    fn change(&mut self, it: &Item, key: &str, to: Val, plugins: &mut Plugins, w: f32) {
        match &it.id {
            Id::Plugin(i, id) => plugins.edit(*i, id, vec![(key.into(), to)], w),
            Id::Part(i) => {
                let p = &PARTS[*i];
                match (key, to) {
                    ("reset", _) => {
                        for k in [format!("{}X", p.id), format!("{}Y", p.id)].iter().map(String::as_str).chain(p.sizes.iter().chain(p.more).copied()) {
                            self.set(k, default_of(k));
                        }
                    }
                    ("hide", _) => {
                        self.show_part(p, false);
                        self.selected = None;
                    }
                    (k, Val::Num(v)) => self.set(k, v as f32),
                    _ => {}
                }
            }
        }
    }

    /// Put `it` at `rect`, or resized from how it was when the drag began.
    fn drag_to(&mut self, it: &Item, d: &Drag, mouse: Vec2, g: &Geo, plugins: &mut Plugins) -> [bool; 2] {
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        let w = g.ui.w();
        let mut snapped = [false; 2];
        match d.grip {
            Grip::Move => {
                let mut by = mouse - d.from;
                if !ctrl {
                    let off = vec2(w / 2.0, 540.0) - (d.rect.center() + by);
                    snapped = [off.x.abs() < SNAP, off.y.abs() < SNAP];
                    by += vec2(if snapped[0] { off.x } else { 0.0 }, if snapped[1] { off.y } else { 0.0 });
                }
                match &it.id {
                    Id::Part(i) => {
                        let p = &PARTS[*i];
                        let unit = if p.field { g.f.p } else { g.tu } / g.ui.s;
                        self.set(&format!("{}X", p.id), d.values[0] + by.x / unit);
                        self.set(&format!("{}Y", p.id), d.values[1] + by.y / unit * Self::down(p, g.f));
                    }
                    Id::Plugin(i, id) => {
                        let to = d.rect.point() + by;
                        plugins.edit(*i, id, vec![("x".into(), to.x.into()), ("y".into(), to.y.into())], w);
                    }
                }
            }
            Grip::Size(anchor) => {
                let mut k = stretch(anchor, d.from, mouse);
                if it.keep != (shift && it.sizes > 1) {
                    k = Vec2::splat(k.x.max(k.y));
                }
                match &it.id {
                    Id::Part(i) => {
                        for (n, key) in PARTS[*i].sizes.iter().enumerate() {
                            let PropKind::Num { min, max, .. } = size_prop(g.th, key).kind else { continue };
                            self.set(key, (d.values[2 + n] * if n == 0 { k.x } else { k.y }).clamp(min, max));
                        }
                    }
                    Id::Plugin(i, id) => {
                        // both ways by the same share, so that a small side doesn't change the shape
                        let least = (12.0 / d.rect.w.min(d.rect.h).max(1.0)).min(1.0);
                        let k = k.max(Vec2::splat(least));
                        let size = d.rect.size() * k;
                        let at = vec2(if anchor.x > d.rect.x { anchor.x - size.x } else { anchor.x }, if anchor.y > d.rect.y { anchor.y - size.y } else { anchor.y });
                        let to = [("x", at.x), ("y", at.y), ("w", size.x), ("h", size.y)];
                        plugins.edit(*i, id, to.map(|(k, v)| (k.to_string(), v.into())).to_vec(), w);
                    }
                }
            }
        }
        snapped
    }

    /// Corners that resize `it`, each with the point that stays put.
    fn handles(it: &Item) -> Vec<(Vec2, Vec2)> {
        let r = it.rect;
        let corners = [vec2(r.x, r.y), vec2(r.right(), r.y), vec2(r.x, r.bottom()), vec2(r.right(), r.bottom())];
        let opposite = |c: Vec2| vec2(r.x + r.right() - c.x, r.y + r.bottom() - c.y);
        match it.anchor {
            None => corners.iter().map(|c| (*c, opposite(*c))).collect(),
            // a corner the part hangs from can't move
            Some(a) => corners.iter().filter(|c| (c.x - a.x).abs() > 4.0 && (c.y - a.y).abs() > 1.0).map(|c| (*c, a)).collect(),
        }
    }

    /// Input and drawing over the play. `judgment` is one judgment's size.
    pub fn frame(&mut self, ui: &Ui, f: &Field, judgment: (f32, f32), plugins: &mut Plugins) -> Option<Exit> {
        let live = self.live(self.keymode);
        let th = &live.profile.theme;
        let tu = screen_height() / th.theme_height.max(1.0);
        let g = Geo { ui, th, f, tu, ox: (screen_width() - th.theme_width * tu) / 2.0, judgment };
        let items = self.items(&g, plugins);
        let mouse = Vec2::from(mouse_position()) / ui.s;
        let (down, pressed) = (is_mouse_button_down(MouseButton::Left), is_mouse_button_pressed(MouseButton::Left));
        // what is selected may be gone (hidden, or removed by its plugin)
        let at = items.iter().position(|i| Some(&i.id) == self.selected.as_ref());
        if at.is_none() {
            self.selected = None;
        }
        let sel = at.map(|i| &items[i]);

        // ---- the panel, which is on top
        let pages: Vec<(usize, String)> = plugins.list.iter().enumerate().filter(|(_, p)| p.running()).filter_map(|(i, p)| Some((i, p.page.clone()?))).collect();
        let rows = match sel {
            Some(it) => it.props.clone(),
            None => self.general(th, &pages),
        };
        let height = HEAD + 12.0 + rows.iter().map(|p| row_height(p, self.picking.as_ref() == Some(&p.key))).sum::<f32>() + 66.0;
        // it stays put while the mouse holds something, in it or on the playfield
        if let (Some(it), None, false) = (sel, &self.drag, down) {
            self.panel_left = it.rect.center().x > ui.w() / 2.0;
        }
        let spot = self.panel_at.unwrap_or(vec2(if self.panel_left { INSET } else { ui.w() - PANEL_W - INSET }, INSET));
        let spot = vec2(spot.x.clamp(0.0, ui.w() - PANEL_W), spot.y.clamp(0.0, (1080.0 - height).max(0.0)));
        let panel = Rect::new(spot.x, spot.y, PANEL_W, height);
        let on_panel = panel.contains(mouse) && self.drag.is_none();
        if pressed && on_panel && mouse.y < panel.y + HEAD {
            self.panel_drag = Some(mouse - spot);
        }
        match self.panel_drag {
            Some(by) if down => self.panel_at = Some(mouse - by),
            _ => self.panel_drag = None,
        }

        // ---- the parts
        let under = |r: &Rect| Rect::new(r.x - 5.0, r.y - 5.0, r.w + 10.0, r.h + 10.0).contains(mouse);
        let mut hits: Vec<&Item> = if on_panel { Vec::new() } else { items.iter().filter(|i| under(&i.rect)).collect() };
        // the smallest is the hardest to reach otherwise
        hits.sort_by(|a, b| a.rect.size().element_product().total_cmp(&b.rect.size().element_product()));
        let handle = sel.filter(|_| !on_panel).and_then(|it| Self::handles(it).into_iter().find(|(c, _)| (*c - mouse).abs().max_element() < HANDLE + 5.0));
        if pressed && !on_panel {
            let again = sel.is_some_and(|it| under(&it.rect));
            let it = if handle.is_some() || again { sel } else { hits.first().copied() };
            if it.map(|i| &i.id) != self.selected.as_ref() {
                self.picking = None;
            }
            self.selected = it.map(|i| i.id.clone());
            self.drag = it.map(|it| Drag {
                grip: handle.map_or(Grip::Move, |h| Grip::Size(h.1)),
                from: mouse,
                rect: it.rect,
                values: it.props.iter().map_while(|p| if let PropKind::Num { value, .. } = p.kind { Some(value) } else { None }).collect(),
                moved: false,
                again: again && handle.is_none(),
            });
        }
        let mut guides = [false; 2];
        if let Some(mut d) = self.drag.take() {
            let it = items.iter().find(|i| Some(&i.id) == self.selected.as_ref());
            d.moved |= (mouse - d.from).length() > 3.0;
            if down {
                if let Some(it) = it.filter(|_| d.moved) {
                    guides = self.drag_to(it, &d, mouse, &g, plugins);
                }
                self.drag = Some(d);
            } else if d.again && !d.moved && !hits.is_empty() {
                let next = hits.iter().position(|h| Some(&h.id) == self.selected.as_ref()).map_or(0, |i| (i + 1) % hits.len());
                self.selected = Some(hits[next].id.clone());
                self.picking = None;
            }
        }
        if !down && self.unsaved && self.slide.is_none() {
            self.unsaved = false;
            self.cfg.save_changes();
        }

        let exit = self.keys(&items, at, &g, plugins);

        // ---- drawing
        for (on, r) in [(guides[0], Rect::new(ui.w() / 2.0 - 0.75, 0.0, 1.5, 1080.0)), (guides[1], Rect::new(0.0, 539.25, ui.w(), 1.5))] {
            if on {
                ui.rect(r.x, r.y, r.w, r.h, alpha(ui.accent, 0.8));
            }
        }
        for it in &items {
            let chosen = Some(&it.id) == self.selected.as_ref();
            let hot = self.drag.is_none() && hits.first().is_some_and(|h| h.id == it.id);
            let r = it.rect;
            let a = if chosen { 1.0 } else if hot { 0.85 } else { 0.28 };
            ui.rect_lines(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, if chosen { 4.0 } else { 3.0 }, alpha(if chosen { ui.accent } else { WHITE }, a));
            if chosen || hot {
                let tw = ui.measure(&it.name, 17.0, false).min(320.0) + 16.0;
                let (tx, ty) = (r.x.clamp(0.0, (ui.w() - tw).max(0.0)), if r.y > 32.0 { r.y - 31.0 } else { r.bottom().min(1052.0) + 5.0 });
                ui.rect(tx, ty, tw, 26.0, alpha(SURFACE, 0.9));
                ui.text_ex(&it.name, tx + 8.0, ty + 13.0, 17.0, TEXT, Align::Left, Some(320.0), false);
            }
            if chosen {
                for (c, _) in Self::handles(it) {
                    ui.rect(c.x - HANDLE - 1.5, c.y - HANDLE - 1.5, 2.0 * HANDLE + 3.0, 2.0 * HANDLE + 3.0, hex(0x000000));
                    ui.rect(c.x - HANDLE, c.y - HANDLE, 2.0 * HANDLE, 2.0 * HANDLE, ui.accent);
                }
            }
        }
        let title = sel.map_or("Customize Playfield", |i| i.name.as_str());
        let set = self.panel(ui, panel, title, &rows, on_panel);
        if let Some((key, v)) = set {
            match sel {
                Some(it) => self.change(it, &key, v, plugins, ui.w()),
                None if key == "done" => return Some(Exit::Done),
                None => {
                    if let Some(i) = key.strip_prefix("page ").and_then(|i| i.parse().ok()) {
                        return Some(Exit::Page(i));
                    }
                    if let (Some(p), Val::On(on)) = (PARTS.iter().find(|p| p.on == key), v) {
                        self.show_part(p, on);
                    }
                }
            }
        }
        exit
    }

    /// The panel while nothing is selected: what is shown, and the way out.
    fn general(&self, th: &ThemePlayerConfig, pages: &[(usize, String)]) -> Vec<Prop> {
        let button = |key: String, title: &str| Prop { key, title: title.into(), kind: PropKind::Button };
        let mut v: Vec<Prop> = PARTS.iter().filter(|p| !p.on.is_empty()).map(|p| Prop { key: p.on.into(), title: p.name.into(), kind: PropKind::On(th.on(p.on)) }).collect();
        v.extend(pages.iter().map(|(i, t)| button(format!("page {i}"), t)));
        v.push(button("done".into(), "Done"));
        v
    }

    fn keys(&mut self, items: &[Item], at: Option<usize>, g: &Geo, plugins: &mut Plugins) -> Option<Exit> {
        if self.picker.typing() {
            return None;
        }
        if is_key_pressed(KeyCode::Escape) {
            if self.selected.take().is_none() {
                return Some(Exit::Done);
            }
            self.drag = None;
        }
        if is_key_pressed(KeyCode::Tab) && !items.is_empty() {
            let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
            let n = items.len();
            let next = at.map_or(0, |i| if shift { i + n - 1 } else { i + 1 } % n);
            self.selected = Some(items[next].id.clone());
            self.picking = None;
            return None;
        }
        let it = &items[at?];
        if is_key_pressed(KeyCode::Delete) {
            if let Some(p) = it.props.iter().find(|p| matches!(p.key.as_str(), "remove" | "hide") && p.kind == PropKind::Button) {
                self.change(it, &p.key, Val::On(true), plugins, g.ui.w());
            }
            return None;
        }
        let step = |k| crate::menu::repeat(&[k]) as i32 as f32;
        let by = vec2(step(KeyCode::Right) - step(KeyCode::Left), step(KeyCode::Down) - step(KeyCode::Up));
        if by != Vec2::ZERO && self.drag.is_none() {
            let far = if is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl) { 10.0 } else { 1.0 };
            match &it.id {
                Id::Part(i) => {
                    let p = &PARTS[*i];
                    let (kx, ky) = (format!("{}X", p.id), format!("{}Y", p.id));
                    self.set(&kx, g.th.xy(&kx) + by.x * far);
                    self.set(&ky, g.th.xy(&ky) + by.y * far * Self::down(p, g.f));
                }
                Id::Plugin(i, id) => {
                    let to = it.rect.point() + by * far;
                    plugins.edit(*i, id, vec![("x".into(), to.x.into()), ("y".into(), to.y.into())], g.ui.w());
                }
            }
        }
        None
    }

    /// Draw the panel; what the player set in it.
    fn panel(&mut self, ui: &Ui, r: Rect, title: &str, rows: &[Prop], hot: bool) -> Option<(String, Val)> {
        let mut set = None;
        let click = hot && is_mouse_button_pressed(MouseButton::Left);
        let down = is_mouse_button_down(MouseButton::Left);
        let wheel = if hot { mouse_wheel().1 } else { 0.0 };
        let mouse = Vec2::from(mouse_position()) / ui.s;
        if !down {
            self.slide = None;
        }
        ui.rect(r.x, r.y, r.w, r.h, alpha(SURFACE, 0.95));
        ui.rect(r.x, r.y, r.w, HEAD, SURFACE2);
        ui.rect(r.x, r.y, 48.0, 3.0, ui.accent);
        ui.text_ex(title, r.x + INSET, r.y + HEAD / 2.0, 22.0, TEXT, Align::Left, Some(r.w - 2.0 * INSET), false);
        let (x, w) = (r.x + INSET, r.w - 2.0 * INSET);
        let mut y = r.y + HEAD + 6.0;
        for (n, p) in rows.iter().enumerate() {
            let open = self.picking.as_ref() == Some(&p.key);
            let h = row_height(p, open);
            let over = hot && mouse.y >= y && mouse.y < y + h.min(44.0);
            let title_color = if over { TEXT } else { DIM };
            match &p.kind {
                PropKind::Num { value, min, max, step } => {
                    ui.text_ex(&p.title, x, y + 15.0, 17.0, title_color, Align::Left, Some(w * 0.6), false);
                    ui.text_ex(&number(*value, *step), x + w, y + 15.0, 17.0, TEXT, Align::Right, None, false);
                    let k = ((value - min) / (max - min).max(1e-6)).clamp(0.0, 1.0);
                    ui.rect(x, y + 31.0, w, 5.0, SURFACE2);
                    ui.rect(x, y + 31.0, w * k, 5.0, ui.accent);
                    ui.rect(x + w * k - 4.0, y + 26.0, 8.0, 15.0, TEXT);
                    if click && over {
                        self.slide = Some(p.key.clone());
                    }
                    let to = if self.slide.as_ref() == Some(&p.key) {
                        Some(min + ((mouse.x - x) / w).clamp(0.0, 1.0) * (max - min))
                    } else if over && wheel != 0.0 {
                        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
                        Some((value + wheel.signum() * step * if ctrl { 10.0 } else { 1.0 }).clamp(*min, *max))
                    } else {
                        None
                    };
                    if let Some(to) = to.map(|v| (v / step).round() * step).filter(|v| (v - value).abs() > step * 0.01) {
                        set = Some((p.key.clone(), to.into()));
                    }
                }
                PropKind::On(on) => {
                    ui.text_ex(&p.title, x, y + 18.0, 17.0, title_color, Align::Left, Some(w - 70.0), false);
                    ui.rect(x + w - 44.0, y + 8.0, 44.0, 20.0, if *on { ui.accent } else { SURFACE2 });
                    ui.rect(x + w - if *on { 20.0 } else { 42.0 }, y + 10.0, 18.0, 16.0, if *on { SURFACE } else { DIM });
                    if click && over {
                        set = Some((p.key.clone(), Val::On(!on)));
                    }
                }
                PropKind::Color(c) => {
                    ui.text_ex(&p.title, x, y + 18.0, 17.0, title_color, Align::Left, Some(w * 0.6), false);
                    ui.text_ex(c, x + w - 54.0, y + 18.0, 17.0, TEXT, Align::Right, None, false);
                    ui.rect(x + w - 44.0, y + 6.0, 44.0, 24.0, LINE);
                    ui.rect(x + w - 42.0, y + 8.0, 40.0, 20.0, crate::comp_theme::parse_hex(c).unwrap_or(WHITE));
                    if open {
                        if let PickOut::Set(c) = self.picker.frame(ui, x, y + 42.0, PICKER, n, c) {
                            set = Some((p.key.clone(), Val::Text(c)));
                        }
                    }
                    if click && mouse.y >= y && mouse.y < y + 36.0 {
                        self.picking = if open { None } else { Some(p.key.clone()) };
                    }
                }
                PropKind::Button => {
                    ui.rect(x, y + 4.0, w, 28.0, if over { alpha(ui.accent, 0.35) } else { SURFACE2 });
                    ui.text_ex(&p.title, x + w / 2.0, y + 18.0, 17.0, TEXT, Align::Center, Some(w - 16.0), false);
                    if click && over {
                        set = Some((p.key.clone(), Val::On(true)));
                    }
                }
            }
            y += h;
        }
        let help = [
            "Drag to move, pull a corner to resize (Shift: the other way round).",
            "Arrows nudge, Tab picks the next one, Delete takes it away, Esc goes back.",
        ];
        for (i, l) in help.iter().enumerate() {
            ui.text_ex(l, x, r.bottom() - 44.0 + i as f32 * 22.0, 13.0, DIM, Align::Left, Some(w), false);
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_has_its_settings() {
        for p in PARTS {
            for k in ["X", "Y"] {
                assert!(XY_DEFAULTS.iter().any(|d| d.0 == format!("{}{k}", p.id)), "{}{k}", p.id);
            }
            for k in p.sizes.iter().chain(p.more) {
                assert!(SIZE_DEFAULTS.iter().any(|d| d.0 == *k), "{k}");
            }
            assert!(p.on.is_empty() || crate::config::profile::PLAYER_DEFAULTS.iter().any(|d| d.0 == p.on), "{}", p.on);
        }
    }

    #[test]
    fn resizing_follows_the_mouse() {
        let k = stretch(vec2(100.0, 100.0), vec2(200.0, 150.0), vec2(300.0, 125.0));
        assert_eq!(k, vec2(2.0, 0.5));
        // past the corner that stays put it stops, not flips
        assert_eq!(stretch(vec2(0.0, 0.0), vec2(100.0, 0.5), vec2(-50.0, 70.0)), vec2(0.02, 1.0));
    }
}
