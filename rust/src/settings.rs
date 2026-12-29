//! comp's settings panel (Rebirth playerInfoFrame/settings.lua with comp's
//! Presets page from Scripts/21 comp_settings.lua): page tabs, accordion
//! categories, ◄ value ► rows, multi-choice rows, buttons, a small text
//! prompt, a cursor in the accent colour and an explanation line. Changes
//! apply at once and are kept in the port's own settings file
//! (config/overrides.rs); presets live in config/presets.rs.

use crate::config::{presets, GameConfig, Modifiers, ScrollSpeed};
use crate::plugins::{self, Plugin};
use crate::ui::{alpha, hex, Ui};
use macroquad::prelude::*;
use std::borrow::Cow;
use std::rc::Rc;
use std::sync::OnceLock;

type Get = Box<dyn Fn(&GameConfig) -> String>;
/// (config, direction, Ctrl held) -> message to show
type Change = Box<dyn Fn(&mut GameConfig, i32, bool) -> Option<String>>;
type Run = Box<dyn Fn(&mut GameConfig) -> Option<String>>;

/// One choice of a MultiChoice row.
struct Choice {
    name: &'static str,
    on: Box<dyn Fn(&GameConfig) -> bool>,
    toggle: Box<dyn Fn(&mut GameConfig)>,
}

/// A button that asks for a line of text first (askForInputStringWithFunction).
struct Prompt {
    /// the question, or a message saying why it can't be asked now
    ask: Box<dyn Fn(&GameConfig) -> Result<String, String>>,
    max: usize,
    check: Box<dyn Fn(&GameConfig, &str) -> Result<(), String>>,
    done: Box<dyn Fn(&mut GameConfig, &str) -> Option<String>>,
}

enum Kind {
    Value(Get, Change),
    Button(Run),
    /// a screen or mode the menu opens (Out::open)
    Open(&'static str),
    /// a plugin's page, by the plugin's index
    Page(usize),
    Multi(Vec<Choice>),
    Prompt(Prompt),
}

pub struct Opt {
    title: String,
    explain: Cow<'static, str>,
    /// what to tell the menu when this changes
    pub key: &'static str,
    kind: Kind,
}

struct Category {
    title: &'static str,
    opts: Vec<Opt>,
}

struct Page {
    title: &'static str,
    cats: Vec<Category>,
}

struct Typing {
    at: (usize, usize, usize),
    question: String,
    text: String,
    error: String,
}

pub struct Settings {
    pages: Vec<Page>,
    page: usize,
    /// open category per page
    open: Vec<usize>,
    cursor: usize,
    scroll: usize,
    /// highlighted choice in a MultiChoice row
    sub: usize,
    typing: Option<Typing>,
    /// the noteskin, while its row is selected
    preview: crate::skin_preview::SkinPreview,
    /// last message (SCREENMAN:SystemMessage) and when it came
    msg: Option<(String, f64)>,
}

/// What a frame of the panel did.
#[derive(Default)]
pub struct Out {
    pub changed: Vec<&'static str>,
    pub close: bool,
    /// A screen or mode a button asks for: "practice", "customize",
    /// "keybinds", "colorconfig", "assets", "calibrate", "testinput",
    /// "theme", "discord", "lookup", "import-etterna", "import-maps", "upload",
    /// "plugins-folder", "plugins-reload".
    pub open: Option<&'static str>,
    /// The plugin whose page a button asks for.
    pub page: Option<usize>,
}

// ------------------------------------------------------------------ option builders

fn raw<'a>(cfg: &'a GameConfig, key: &str) -> Option<&'a str> {
    cfg.prefs.raw.get(key).map(|s| s.trim())
}
fn pref_bool(cfg: &GameConfig, key: &str, d: bool) -> bool {
    raw(cfg, key).map(|v| v == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(d)
}
fn pref_f(cfg: &GameConfig, key: &str, d: f32) -> f32 {
    raw(cfg, key).and_then(|v| v.parse().ok()).unwrap_or(d)
}
fn on_off(b: bool) -> String {
    if b { "On" } else { "Off" }.into()
}

fn opt(title: &str, explain: &'static str, key: &'static str, value: Get, change: impl Fn(&mut GameConfig, i32, bool) + 'static) -> Opt {
    opt_msg(title, explain, key, value, move |c, d, b| {
        change(c, d, b);
        None
    })
}

fn opt_msg(title: &str, explain: &'static str, key: &'static str, value: Get, change: impl Fn(&mut GameConfig, i32, bool) -> Option<String> + 'static) -> Opt {
    Opt { title: title.to_string(), explain: explain.into(), key, kind: Kind::Value(value, Box::new(change)) }
}

fn button(title: &str, explain: &'static str, key: &'static str, run: impl Fn(&mut GameConfig) -> Option<String> + 'static) -> Opt {
    Opt { title: title.to_string(), explain: explain.into(), key, kind: Kind::Button(Box::new(run)) }
}

fn open_button(title: &str, explain: &'static str, target: &'static str) -> Opt {
    Opt { title: title.to_string(), explain: explain.into(), key: target, kind: Kind::Open(target) }
}

#[allow(clippy::too_many_arguments)]
fn prompt(
    title: &str,
    explain: &'static str,
    key: &'static str,
    max: usize,
    ask: impl Fn(&GameConfig) -> Result<String, String> + 'static,
    check: impl Fn(&GameConfig, &str) -> Result<(), String> + 'static,
    done: impl Fn(&mut GameConfig, &str) -> Option<String> + 'static,
) -> Opt {
    Opt { title: title.to_string(), explain: explain.into(), key, kind: Kind::Prompt(Prompt { ask: Box::new(ask), max, check: Box::new(check), done: Box::new(done) }) }
}

fn step_choice(n: usize, cur: usize, dir: i32) -> usize {
    ((cur as i32 + dir).rem_euclid(n as i32)) as usize
}

/// playerConfig On/Off.
fn pc_toggle(title: &str, key: &'static str, explain: &'static str) -> Opt {
    opt(title, explain, key, Box::new(move |c| on_off(c.profile.theme.on(key))), move |c, _, _| {
        let v = !c.profile.theme.on(key);
        c.set_player(key, if v { "true" } else { "false" });
    })
}

/// playerConfig number picked from a list.
fn pc_list(title: &str, key: &'static str, explain: &'static str, choices: Vec<(String, f64)>) -> Opt {
    let choices = Rc::new(choices);
    let ch = choices.clone();
    let cur = move |c: &GameConfig, ch: &[(String, f64)]| {
        let v = c.profile.theme.num(key);
        ch.iter().enumerate().min_by(|a, b| (a.1 .1 - v).abs().total_cmp(&(b.1 .1 - v).abs())).map(|x| x.0).unwrap_or(0)
    };
    opt(title, explain, key, Box::new(move |c| ch[cur(c, &ch)].0.clone()), move |c, d, _| {
        let i = step_choice(choices.len(), cur(c, &choices), d);
        c.set_player(key, choices[i].1.to_string());
    })
}

fn pc_choice(title: &str, key: &'static str, explain: &'static str, choices: &'static [(&'static str, f64)]) -> Opt {
    pc_list(title, key, explain, choices.iter().map(|c| (c.0.to_string(), c.1)).collect())
}

/// A number in playerConfig (`key` may be `GameplayXYCoordinates.X` / `GameplaySizes.X`).
#[allow(clippy::too_many_arguments)]
fn pc_num(title: &str, key: &'static str, explain: &'static str, min: f32, max: f32, step: f32, big: f32, decimals: usize, wrap: bool) -> Opt {
    let get = move |c: &GameConfig| -> f32 {
        let th = &c.profile.theme;
        if let Some(k) = key.strip_prefix("GameplayXYCoordinates.") {
            th.xy(k)
        } else if let Some(k) = key.strip_prefix("GameplaySizes.") {
            th.size(k)
        } else {
            th.num(key) as f32
        }
    };
    opt(title, explain, key, Box::new(move |c| format!("{:.*}", decimals, get(c))), move |c, d, b| {
        let mut v = get(c) + d as f32 * if b { big } else { step };
        if wrap {
            if v > max + 1e-4 {
                v = min;
            } else if v < min - 1e-4 {
                v = max;
            }
        }
        let v = v.clamp(min, max);
        let p = 10f32.powi(decimals as i32 + 1);
        c.set_player(key, format!("{}", (v * p).round() / p));
    })
}

/// themeConfig switch with its two labels; `invert`: the first label means false.
fn theme_toggle(title: &str, key: &'static str, explain: &'static str, labels: (&'static str, &'static str), invert: bool) -> Opt {
    opt(title, explain, key, Box::new(move |c| if c.theme_on(key) != invert { labels.0 } else { labels.1 }.into()), move |c, _, _| {
        let v = !c.theme_on(key);
        c.set_theme(key, if v { "true" } else { "false" });
    })
}

/// themeConfig number picked from a list.
fn theme_choice(title: &str, key: &'static str, explain: &'static str, choices: Vec<(String, f64)>) -> Opt {
    let choices = Rc::new(choices);
    let ch = choices.clone();
    let cur = move |c: &GameConfig, ch: &[(String, f64)]| {
        let v = c.theme_num(key);
        ch.iter().position(|x| (x.1 - v).abs() < 1e-6).unwrap_or(0)
    };
    opt(title, explain, key, Box::new(move |c| ch[cur(c, &ch)].0.clone()), move |c, d, _| {
        let i = step_choice(choices.len(), cur(c, &choices), d);
        c.set_theme(key, choices[i].1.to_string());
    })
}

fn pref_toggle(title: &str, key: &'static str, default: bool, explain: &'static str) -> Opt {
    pref_toggle_ex(title, key, default, explain, ("On", "Off"), false)
}

/// Preference switch with its two labels; `invert`: the first label means false.
fn pref_toggle_ex(title: &str, key: &'static str, default: bool, explain: &'static str, labels: (&'static str, &'static str), invert: bool) -> Opt {
    opt(title, explain, key, Box::new(move |c| if pref_bool(c, key, default) != invert { labels.0 } else { labels.1 }.into()), move |c, _, _| {
        let v = !pref_bool(c, key, default);
        c.set_pref(key, if v { "1" } else { "0" });
    })
}

fn pref_choice(title: &str, key: &'static str, explain: &'static str, default: &'static str, choices: &'static [(&'static str, &'static str)]) -> Opt {
    pref_list(title, key, explain, default, choices.iter().map(|c| (c.0.to_string(), c.1.to_string())).collect())
}

fn pref_list(title: &str, key: &'static str, explain: &'static str, default: &'static str, choices: Vec<(String, String)>) -> Opt {
    let choices = Rc::new(choices);
    let ch = choices.clone();
    let cur = move |c: &GameConfig, choices: &[(String, String)]| {
        let v = raw(c, key).unwrap_or(default).to_string();
        let v = if v.is_empty() { default.to_string() } else { v };
        choices
            .iter()
            .position(|x| x.1.eq_ignore_ascii_case(&v) || v.rsplit('_').next().is_some_and(|s| x.1.eq_ignore_ascii_case(s)))
            .or_else(|| {
                let f: f32 = v.parse().ok()?;
                choices
                    .iter()
                    .enumerate()
                    .min_by(|a, b| {
                        let fa: f32 = a.1 .1.parse().unwrap_or(0.0);
                        let fb: f32 = b.1 .1.parse().unwrap_or(0.0);
                        (fa - f).abs().total_cmp(&(fb - f).abs())
                    })
                    .map(|x| x.0)
            })
            .unwrap_or(0)
    };
    opt(title, explain, key, Box::new(move |c| ch.get(cur(c, &ch)).map(|x| x.0.clone()).unwrap_or_default()), move |c, d, _| {
        if choices.is_empty() {
            return;
        }
        let i = step_choice(choices.len(), cur(c, &choices), d);
        c.set_pref(key, choices[i].1.clone());
    })
}

/// A float preference, shown as seconds or percent.
#[allow(clippy::too_many_arguments)]
fn pref_num(title: &str, key: &'static str, explain: &'static str, default: f32, min: f32, max: f32, step: f32, big: f32, percent: bool) -> Opt {
    opt(
        title,
        explain,
        key,
        Box::new(move |c| {
            let v = pref_f(c, key, default);
            if percent { format!("{:.0}%", v * 100.0) } else { format!("{v:.3}s") }
        }),
        move |c, d, b| {
            let mut v = pref_f(c, key, default) + d as f32 * if b { big } else { step };
            if v > max + 1e-5 {
                v = min;
            } else if v < min - 1e-5 {
                v = max;
            }
            c.set_pref(key, format!("{:.6}", (v * 1000.0).round() / 1000.0));
        },
    )
}

/// FrameLimit / FrameLimitGameplay: 0 (unlimited) or 30..1000.
fn pref_framelimit(title: &str, key: &'static str, explain: &'static str) -> Opt {
    opt(title, explain, key, Box::new(move |c| format!("{}", pref_f(c, key, 0.0) as i32)), move |c, d, b| {
        let mut x = pref_f(c, key, 0.0) as i32;
        let step = if b { 50 } else { 1 };
        if d < 0 {
            x = if x < 30 { 1000 } else { x - step };
            if x < 30 {
                x = 0;
            }
        } else {
            x = if x < 30 { 30 } else { x + step };
            if x > 1000 {
                x = 0;
            }
        }
        c.set_pref(key, x.to_string());
    })
}

/// compConfig switch.
fn comp_toggle(title: &str, key: &'static str, default: bool, explain: &'static str) -> Opt {
    opt(title, explain, key, Box::new(move |c| on_off(c.comp_on(key, default))), move |c, _, _| {
        let v = !c.comp_on(key, default);
        c.set_comp(key, if v { "true" } else { "false" });
    })
}

/// compConfig text value picked from (label, value).
fn comp_list(title: &str, key: &'static str, explain: &'static str, default: &'static str, choices: &'static [(&'static str, &'static str)]) -> Opt {
    let cur = move |c: &GameConfig| {
        let v = c.comp_str(key).unwrap_or_else(|| default.into());
        choices.iter().position(|x| x.1.eq_ignore_ascii_case(&v)).unwrap_or(0)
    };
    opt(title, explain, key, Box::new(move |c| choices[cur(c)].0.to_string()), move |c, d, _| {
        c.set_comp(key, choices[step_choice(choices.len(), cur(c), d)].1);
    })
}

// ---- player options (the modifier string)

fn with_mods(c: &mut GameConfig, f: impl FnOnce(&mut Modifiers)) {
    let mut m = c.modifiers.clone();
    f(&mut m);
    c.set_modifiers(&m);
}

/// MultiChoice of mods switched on (1) and off (0) (floatSettingChoice/booleanSettingChoice).
fn mod_multi(title: &str, explain: &'static str, choices: &'static [(&'static str, &'static str)]) -> Opt {
    let choices = choices
        .iter()
        .map(|&(name, token)| Choice {
            name,
            on: Box::new(move |c: &GameConfig| c.modifiers.extra(token).is_some_and(|v| v != 0.0)),
            toggle: Box::new(move |c: &mut GameConfig| {
                let on = c.modifiers.extra(token).is_some_and(|v| v != 0.0);
                with_mods(c, |m| m.set_extra(token, (!on).then_some(1.0)));
            }),
        })
        .collect();
    Opt { title: title.to_string(), explain: explain.into(), key: "mods", kind: Kind::Multi(choices) }
}

/// SingleChoice over mods: each choice is the set of mods it turns on
/// (an empty set is the default when none of the others is on).
fn mod_choice(title: &str, explain: &'static str, choices: &'static [(&'static str, &'static [&'static str])]) -> Opt {
    let cur = move |c: &GameConfig| {
        choices
            .iter()
            .position(|(_, toks)| !toks.is_empty() && toks.iter().all(|t| c.modifiers.extra(t).is_some_and(|v| v != 0.0)))
            .or_else(|| choices.iter().position(|(_, toks)| toks.is_empty()))
            .unwrap_or(0)
    };
    opt(title, explain, "mods", Box::new(move |c| choices[cur(c)].0.to_string()), move |c, d, _| {
        let i = step_choice(choices.len(), cur(c), d);
        with_mods(c, |m| {
            for (_, toks) in choices {
                for t in *toks {
                    m.set_extra(t, None);
                }
            }
            for t in choices[i].1 {
                m.set_extra(t, Some(1.0));
            }
        });
    })
}

/// Hidden/Sudden Offset: -200%..200%, turning the mod on when not 0.
fn mod_offset(title: &str, explain: &'static str, base: &'static str, offset: &'static str) -> Opt {
    let get = move |c: &GameConfig| if c.modifiers.extra(base).is_some_and(|v| v != 0.0) { c.modifiers.extra(offset).unwrap_or(0.0) } else { 0.0 };
    opt(title, explain, "mods", Box::new(move |c| format!("{:.0}%", get(c) * 100.0)), move |c, d, b| {
        let step = if b { 5 } else { 1 } * d;
        let mut v = (get(c) * 100.0).round() as i32 + step;
        if v > 200 {
            v = -200;
        } else if v < -200 {
            v = 200;
        }
        with_mods(c, |m| {
            if v != 0 {
                m.set_extra(base, Some(1.0));
                m.set_extra(offset, Some(v as f32 / 100.0));
            } else {
                m.set_extra(offset, None);
            }
        });
    })
}

const PERSPECTIVES: &[(&str, &[&str])] = &[("Overhead", &[]), ("Incoming", &["Incoming"]), ("Space", &["Space"]), ("Hallway", &["Hallway"]), ("Distant", &["Distant"])];

fn perspective_intensity() -> Opt {
    let active = |c: &GameConfig| PERSPECTIVES.iter().skip(1).map(|p| p.0).find(|p| c.modifiers.extra(p).is_some());
    opt(
        "Perspective Intensity",
        "Controls the intensity of the tilt/skew of the NoteField.",
        "mods",
        Box::new(move |c| match active(c) {
            None => "--".into(),
            Some(p) => format!("{:.0}%", c.modifiers.extra(p).unwrap_or(1.0) * 100.0),
        }),
        move |c, d, b| {
            let Some(p) = active(c) else { return };
            let mut v = (c.modifiers.extra(p).unwrap_or(1.0) * 100.0).round() as i32 + if b { 5 } else { 1 } * d;
            if v > 200 {
                v = 1;
            } else if v < 1 {
                v = 200;
            }
            with_mods(c, |m| m.set_extra(p, Some(v as f32 / 100.0)));
        },
    )
}

fn speed_value(s: ScrollSpeed) -> f32 {
    match s {
        ScrollSpeed::X(x) => x * 100.0,
        ScrollSpeed::C(v) | ScrollSpeed::M(v) => v,
    }
}

// ---- lists read once from the install

/// THEME:GetLanguages: the language files of the themes comp uses.
pub fn language_list(cfg: &GameConfig) -> &'static [(String, String)] {
    static L: OnceLock<Vec<(String, String)>> = OnceLock::new();
    L.get_or_init(|| {
        let mut v: Vec<String> = Vec::new();
        for t in ["comp", "Rebirth", "_fallback"] {
            if let Ok(rd) = std::fs::read_dir(cfg.game_dir.join("Themes").join(t).join("Languages")) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ini")) {
                        if let Some(s) = p.file_stem() {
                            let s = s.to_string_lossy().to_lowercase();
                            if !v.contains(&s) {
                                v.push(s);
                            }
                        }
                    }
                }
            }
        }
        if v.is_empty() {
            v.push("en".into());
        }
        v.sort();
        v.into_iter().map(|l| (l.to_uppercase(), l)).collect()
    })
}

/// A preference picked from a list only known with the config at hand.
fn pref_dynamic(title: &str, key: &'static str, explain: &'static str, default: &'static str, list: fn(&GameConfig) -> Vec<(String, String)>) -> Opt {
    let cur = move |c: &GameConfig, l: &[(String, String)]| {
        let v = raw(c, key).filter(|v| !v.is_empty()).unwrap_or(default).to_string();
        l.iter().position(|x| x.1.eq_ignore_ascii_case(&v)).unwrap_or(0)
    };
    opt(
        title,
        explain,
        key,
        Box::new(move |c| {
            let l = list(c);
            l.get(cur(c, &l)).map(|x| x.0.clone()).unwrap_or_default()
        }),
        move |c, d, _| {
            let l = list(c);
            if !l.is_empty() {
                let i = step_choice(l.len(), cur(c, &l), d);
                c.set_pref(key, l[i].1.clone());
            }
        },
    )
}

// ---- comp

const ACCENTS: &[(&str, &str)] = &[
    ("Pink", "#F4B6C8"),
    ("Lilac", "#C9B6F4"),
    ("Sky", "#A8D4F5"),
    ("Mint", "#A8E6C8"),
    ("Peach", "#F7C9A4"),
    ("Lemon", "#EFE3A0"),
    ("Coral", "#F49A9A"),
    ("White", "#FFFFFF"),
];
const DEFAULT_ACCENT: &str = "#F4B6C8";

pub fn accent_of(cfg: &GameConfig) -> Option<Color> {
    let h = cfg.overrides.comp.get("AccentColor")?;
    let v = u32::from_str_radix(h.trim().trim_start_matches('#'), 16).ok()?;
    Some(hex(v))
}

fn accent_hex(c: &GameConfig) -> String {
    c.comp_str("AccentColor").unwrap_or_else(|| DEFAULT_ACCENT.into()).to_uppercase()
}

fn hex_answer(s: &str) -> Option<String> {
    let s = s.trim();
    let h = s.strip_prefix('#').unwrap_or(s);
    (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{}", h.to_uppercase()))
}

fn cycle_preset(c: &mut GameConfig, d: i32) -> Option<String> {
    presets::ensure_default(c);
    let names = presets::list(c);
    if names.is_empty() {
        return None;
    }
    let active = presets::active(c);
    let i = names.iter().position(|n| *n == active).map(|i| step_choice(names.len(), i, d)).unwrap_or(if d < 0 { names.len() - 1 } else { 0 });
    Some(match presets::select(c, &names[i]) {
        Ok(()) => format!("Playfield preset: {}", names[i]),
        Err(e) => e,
    })
}

fn preset_options() -> Vec<Opt> {
    vec![
        opt_msg(
            "Playfield Preset",
            "Switch between saved playfields: HUD layout, notefield, noteskin, scroll speed and HUD toggles. Applies right away.",
            "mods",
            Box::new(|c| {
                let a = presets::active(c);
                if a.is_empty() { "(unsaved)".into() } else { a }
            }),
            |c, d, _| cycle_preset(c, d),
        ),
        button("Save Preset", "Save your current playfield into the active preset. Use Save As New for the Default preset.", "preset", |c| {
            let active = presets::active(c);
            if active.is_empty() || active == presets::DEFAULT_NAME {
                return Some("Use Save As New to keep the Default preset unchanged.".into());
            }
            Some(match presets::save_current_as(c, &active) {
                Ok(n) => format!("Saved playfield preset {n}"),
                Err(e) => e,
            })
        }),
        prompt(
            "Save As New",
            "Save your current playfield as a new preset.",
            "preset",
            48,
            |_| Ok("Name for the new playfield preset:".into()),
            |_, a| if presets::safe_name(a).is_empty() { Err("Type a name.".into()) } else { Ok(()) },
            |c, a| {
                Some(match presets::save_current_as(c, &presets::safe_name(a)) {
                    Ok(n) => format!("Saved playfield preset {n}"),
                    Err(e) => e,
                })
            },
        ),
        button("Export Preset", "Copy the active preset to the Exports folder in the port's data folder, to share or back it up.", "preset", |c| {
            let active = presets::active(c);
            if active.is_empty() {
                return Some("Save the playfield as a preset first.".into());
            }
            Some(match presets::export(c, &active) {
                Ok(p) => format!("Exported to {}", p.display()),
                Err(e) => e,
            })
        }),
        button(
            "Import Presets",
            "Add every .compreset file from the Exports folders (the port's and comp's). Presets with the same name are replaced.",
            "preset",
            |c| {
                let (done, skipped) = presets::import_all(c);
                let mut msg = format!("Imported {} preset(s)", done.len());
                if !done.is_empty() {
                    msg += &format!(": {}", done.join(", "));
                }
                for (f, why) in skipped {
                    msg += &format!(". Skipped {f} ({why})");
                }
                Some(msg)
            },
        ),
        prompt(
            "Delete Preset",
            "Delete the active preset. Your current playfield stays as it is.",
            "preset",
            48,
            |c| {
                let active = presets::active(c);
                if active.is_empty() || active == presets::DEFAULT_NAME {
                    Err("The Default preset can't be deleted.".into())
                } else {
                    Ok(format!("Type the preset name to delete it: {active}"))
                }
            },
            |c, a| if a.trim() == presets::active(c) { Ok(()) } else { Err("The name doesn't match.".into()) },
            |c, _| {
                let active = presets::active(c);
                Some(match presets::delete(c, &active) {
                    Ok(()) => format!("Deleted playfield preset {active}"),
                    Err(e) => e,
                })
            },
        ),
    ]
}

/// Which of the built-in looks the game wears (look.rs).
fn look_option() -> Opt {
    pref_dynamic(
        "Theme",
        "Theme",
        "comp's own look, or one in the style of Etterna's themes Til Death or Rebirth. Everything comp adds works in each.",
        "comp",
        |_| crate::look::LOOKS.iter().map(|l| (l.name.to_string(), l.name.to_string())).collect(),
    )
}

fn comp_appearance() -> Vec<Opt> {
    const FONTS: &[(&str, &str)] = &[("Inter", "inter"), ("Manrope · clean", "manrope"), ("Montserrat · bold", "montserrat"), ("Plus Jakarta Sans · bold, clean", "jakarta")];
    const SKINS: &[(&str, &str)] = &[("Default", "Default"), ("Christmas", "Christmas")];
    vec![
        open_button("Theme Colours", "Make your own: up to four colours, still or moving gradients, with a colour picker.", "theme"),
        open_button("Skin Editor", "Change how notes and receptors look: colour lanes or snaps, receptor size, long note width, hit lighting, playfield width. Save a copy of any noteskin to edit it.", "skin"),
        comp_toggle("Theme's Own Colour", crate::look::OWN_COLORS, true, "Til Death and Rebirth: keep the theme's highlight colour. Off: use the colours you picked. comp's theme always uses yours."),
        comp_list("Font", "Font", "The font for every comp screen: Inter, Manrope (clean), Montserrat (bold) or Plus Jakarta Sans (bold and clean). The screen reloads to switch.", "inter", FONTS),
        comp_list("Skin", "Skin", "Christmas: snow falls behind the menus and accents turn white. Your accent colour comes back when you switch to Default.", "Default", SKINS),
        comp_toggle("Snow In Gameplay", "SnowInGameplay", false, "With the Christmas skin, also show snow behind the notefield, dimmed like the song background."),
        comp_toggle("Auto Christmas", "ChristmasInDecember", false, "Turn the Christmas skin on by itself from 1 December to 6 January."),
        opt(
            "Accent Colour",
            "The one colour comp uses for highlights, the cursor, progress bars and the error bar centre.",
            "AccentColor",
            Box::new(|c| {
                let cur = accent_hex(c);
                ACCENTS.iter().find(|a| a.1.eq_ignore_ascii_case(&cur)).map(|a| a.0.to_string()).unwrap_or(cur)
            }),
            |c, d, _| {
                let cur = accent_hex(c);
                let i = ACCENTS.iter().position(|a| a.1.eq_ignore_ascii_case(&cur)).map(|i| step_choice(ACCENTS.len(), i, d)).unwrap_or(0);
                crate::comp_theme::set_accent(c, ACCENTS[i].1);
            },
        ),
        prompt(
            "Custom Accent",
            "Type any colour as a hex code, like #F4B6C8.",
            "AccentColor",
            9,
            |_| Ok("Accent colour as a hex code (#RRGGBB):".into()),
            |_, a| hex_answer(a).map(|_| ()).ok_or_else(|| "Use six hex digits, like #F4B6C8.".into()),
            |c, a| {
                if let Some(h) = hex_answer(a) {
                    crate::comp_theme::set_accent(c, &h);
                }
                None
            },
        ),
        button("Reset Accent", "Back to comp's pastel pink.", "AccentColor", |c| {
            c.set_comp("AccentColor", DEFAULT_ACCENT);
            None
        }),
    ]
}

const PLUGINS: &str = "Plugins";

/// A switch for each plugin, then its own options.
fn plugin_options(list: &[Plugin]) -> Vec<Opt> {
    let mut v = Vec::new();
    for (i, p) in list.iter().enumerate() {
        let (key, failed) = (plugins::on_key(&p.id), p.error.is_some());
        let shown = key.clone();
        let mut o = opt(
            &p.name,
            "",
            "plugins",
            Box::new(move |c| {
                let on = c.comp_on(&shown, true);
                if on && failed { "Stopped (see below)".into() } else { on_off(on) }
            }),
            move |c, _, _| {
                let on = c.comp_on(&key, true);
                c.set_comp(&key, (!on).to_string());
            },
        );
        o.explain = match &p.error {
            Some(e) => e.clone(),
            None if p.explain.is_empty() => "A plugin from the plugins folder.".into(),
            None => p.explain.clone(),
        }
        .into();
        v.push(o);
        if let Some(t) = p.page.as_ref().filter(|_| p.error.is_none()) {
            v.push(Opt { title: format!("  {t}"), explain: format!("Opens the page of {}.", p.name).into(), key: "plugins", kind: Kind::Page(i) });
        }
        for po in &p.options {
            let (id, get, set) = (p.id.clone(), po.clone(), po.clone());
            let shown = id.clone();
            let mut o = opt(
                &format!("  {}", po.title),
                "",
                "plugins",
                Box::new(move |c| get.choices[get.chosen(c, &shown)].label()),
                move |c, d, _| set.choose(c, &id, step_choice(set.choices.len(), set.chosen(c, &id), d)),
            );
            o.explain = po.explain.clone().into();
            v.push(o);
        }
    }
    v.push(open_button("Open Plugins Folder", "Put a plugin (a .lua file, or a folder with a main.lua) in here, then use Reload Plugins.", "plugins-folder"));
    v.push(open_button("Reload Plugins", "Read the plugins folder again: new plugins, changed ones, and those that stopped.", "plugins-reload"));
    v
}

fn pages() -> Vec<Page> {
    const JUDGES: &[(&str, &str)] = &[("4", "1.000000"), ("5", "0.840000"), ("6", "0.660000"), ("7", "0.500000"), ("8", "0.330000"), ("Justice", "0.200000")];
    const HIDE: &[(&str, &str)] = &[("Miss", "Miss"), ("Bad", "W5"), ("Good", "W4"), ("Great", "W3"), ("Perfect", "W2"), ("Marvelous", "W1")];
    const FILTER: &[(&str, f64)] = &[("0%", 0.0), ("10%", 0.1), ("20%", 0.2), ("30%", 0.3), ("40%", 0.4), ("50%", 0.5), ("60%", 0.6), ("70%", 0.7), ("80%", 0.8), ("90%", 0.9), ("100%", 1.0)];
    const COVER: &[(&str, f64)] = &[("Hidden", 2.0), ("Sudden", 1.0), ("Off", 0.0)];
    const ERRBAR: &[(&str, f64)] = &[("Regular", 1.0), ("EWMA", 2.0), ("Off", 0.0)];
    const LEADERBOARD: &[(&str, f64)] = &[("Off", 0.0), ("Online", 1.0), ("Local", 2.0)];
    const TRACKER_MODE: &[(&str, f64)] = &[("Personal Best", 1.0), ("PB (Replay)", 2.0), ("Goal Percent", 0.0)];
    const RES: &[(&str, &str)] = &[("1280x720", "1280"), ("1600x900", "1600"), ("1920x1080", "1920"), ("2560x1440", "2560"), ("3840x2160", "3840")];
    const ASPECT: &[(&str, &str)] = &[("4:3", "1.333333"), ("5:4", "1.250000"), ("3:2", "1.500000"), ("16:10", "1.600000"), ("16:9", "1.777778"), ("21:9", "2.333333")];
    const REFRESH: &[(&str, &str)] = &[("Default", "0"), ("60", "60"), ("75", "75"), ("120", "120"), ("144", "144"), ("165", "165"), ("240", "240"), ("360", "360")];
    const DEPTH: &[(&str, &str)] = &[("16bit", "16"), ("32bit", "32")];
    const HIRES: &[(&str, &str)] = &[("Auto", "Auto"), ("Force On", "ForceOn"), ("Force Off", "ForceOff")];
    const TEXRES: &[(&str, &str)] = &[("256", "256"), ("512", "512"), ("1024", "1024"), ("2048", "2048"), ("4096", "4096"), ("8192", "8192"), ("Unlimited", "1048576")];
    const BGFIT: &[(&str, &str)] = &[("Distort", "CoverDistort"), ("Preserve", "CoverPreserve"), ("Fit", "FitInside"), ("Avoid Letter", "FitInsideAvoidLetter"), ("Avoid Pillar", "FitInsideAvoidPillar")];

    let mut goals: Vec<(String, f64)> = (50..=96).map(|i| (i.to_string(), i as f64)).collect();
    for g in [96.5, 97.0, 98.0, 99.0, 99.25, 99.5, 99.7, 99.8, 99.9, 99.955, 99.97, 99.98, 99.9935] {
        goals.push((format!("{g}"), g));
    }

    let essential = vec![
        opt(
            "Scroll Type",
            "XMod - BPM multiplier based scrolling. CMod - Constant scrolling. MMod - BPM based with a max speed.",
            "mods",
            Box::new(|c| match c.modifiers.speed {
                ScrollSpeed::X(_) => "XMod",
                ScrollSpeed::C(_) => "CMod",
                ScrollSpeed::M(_) => "MMod",
            }
            .into()),
            |c, d, _| {
                with_mods(c, |m| {
                    let v = speed_value(m.speed);
                    // left: X -> M -> C -> X
                    m.speed = match (m.speed, d < 0) {
                        (ScrollSpeed::X(_), true) | (ScrollSpeed::C(_), false) => ScrollSpeed::M(v),
                        (ScrollSpeed::M(_), true) | (ScrollSpeed::X(_), false) => ScrollSpeed::C(v),
                        _ => ScrollSpeed::X(v / 100.0),
                    };
                });
            },
        ),
        opt(
            "Scroll Speed",
            "Change scroll speed value/modifier in increments of 1 or 50.",
            "mods",
            Box::new(|c| match c.modifiers.speed {
                ScrollSpeed::X(x) => format!("X{x:.2}"),
                ScrollSpeed::C(v) => format!("C{v:.0}"),
                ScrollSpeed::M(v) => format!("M{v:.0}"),
            }),
            |c, d, b| {
                with_mods(c, |m| {
                    let v = (speed_value(m.speed) + d as f32 * if b { 50.0 } else { 1.0 }).max(1.0);
                    m.speed = match m.speed {
                        ScrollSpeed::X(_) => ScrollSpeed::X(v / 100.0),
                        ScrollSpeed::C(_) => ScrollSpeed::C(v),
                        ScrollSpeed::M(_) => ScrollSpeed::M(v),
                    };
                });
            },
        ),
        opt(
            "Scroll Direction",
            "Direction of note scrolling: up or down.",
            "mods",
            Box::new(|c| if c.modifiers.reverse >= 0.5 { "Downscroll" } else { "Upscroll" }.into()),
            |c, _, _| with_mods(c, |m| m.reverse = if m.reverse >= 0.5 { 0.0 } else { 1.0 }),
        ),
        opt(
            NOTESKIN,
            "Skin of the notes.",
            "mods",
            Box::new(|c| c.modifiers.noteskin.clone().unwrap_or_else(|| "default".into()).to_uppercase()),
            |c, d, _| {
                if c.noteskins.is_empty() {
                    return;
                }
                let cur = c.modifiers.noteskin.as_ref().and_then(|n| c.noteskins.iter().position(|x| x.eq_ignore_ascii_case(n))).unwrap_or(0);
                let ns = c.noteskins[step_choice(c.noteskins.len(), cur, d)].clone();
                with_mods(c, |m| m.noteskin = Some(ns));
            },
        ),
        opt(
            "Receptor Size",
            "Size of receptors and notes. 50% Receptor Size may be called 100% Mini.",
            "ReceptorSize",
            Box::new(|c| format!("{:.0}%", c.profile.theme.receptor_size)),
            |c, d, b| {
                let mut v = c.profile.theme.receptor_size as i32 + d * if b { 10 } else { 1 };
                if v > 200 {
                    v = 1;
                } else if v < 1 {
                    v = 200;
                }
                c.set_player("ReceptorSize", v.to_string());
            },
        ),
        pref_choice("Judge Difficulty", "TimingWindowScale", "Timing Window Difficulty. Higher is harder. All scores are converted to Judge 4 later.", "1.000000", JUDGES),
        opt("Mirror", "Horizontally flip Notedata.", "mods", Box::new(|c| on_off(c.modifiers.mirror)), |c, _, _| with_mods(c, |m| m.mirror = !m.mirror)),
        pref_num("Global Offset", "GlobalOffsetSeconds", "Global Audio Offset in seconds. Negative numbers are early.", 0.0, -5.0, 5.0, 0.001, 0.01, false),
        pref_num("Visual Delay", "VisualDelaySeconds", "Visual Note Delay in seconds. May be referred to as Judge Offset. Negative numbers are early.", 0.0, -5.0, 5.0, 0.001, 0.01, false),
        mod_choice(
            "Fail Type",
            "Toggle failure in Gameplay. Setting Fail Off invalidates scores if a fail would have actually occurred.",
            &[("Immediate", &[]), ("Delayed", &["FailImmediateContinue"]), ("Off", &["FailOff"])],
        ),
        open_button("Customize Playfield", "Drag and resize everything on the gameplay screen, while the selected song plays by itself.", "customize"),
        open_button("Customize Keybinds", "Customize Keybinds.", "keybinds"),
        open_button("Enter Practice Mode", "Enter Practice Mode", "practice"),
    ];
    let appearance = vec![
        mod_multi(
            "Appearance",
            "Hidden - Notes disappear before receptor. Sudden - Notes appear later than usual. Stealth - Invisible notes. Blink - Notes flash.",
            &[("Hidden", "Hidden"), ("Sudden", "Sudden"), ("Stealth", "Stealth"), ("Blink", "Blink")],
        ),
        mod_offset("Hidden Offset", "Offset the Hidden position. Hidden hides notes just before they reach the receptors.", "Hidden", "HiddenOffset"),
        mod_offset("Sudden Offset", "Offset the Sudden position. Sudden hides notes until they pass a certain distance across the screen.", "Sudden", "SuddenOffset"),
        mod_choice("Perspective", "Controls tilt/skew of the NoteField.", PERSPECTIVES),
        perspective_intensity(),
        mod_multi("Hide Player UI", "Hide certain sets of elements from the Gameplay UI.", &[("Hide Receptors", "Dark"), ("Hide Judgment & Combo", "Blind")]),
        pref_choice("Hidenote Judgment", "MinTNSToHideNotes", "Notes must be hit with this judgment or better to disappear.", "W3", HIDE),
        pref_toggle_ex("Default Centered NoteField", "Center1Player", true, "Horizontally center the NoteField in Gameplay (Legacy Shortcut).", ("Yes", "No"), false),
        pc_choice("NoteField BG Opacity", "ScreenFilter", "Set the opacity of the board behind the NoteField in Gameplay.", FILTER),
        pref_num("Background Brightness", "BGBrightness", "Set the brightness of the background in Gameplay. 0% will disable background loading.", 0.2, 0.0, 1.0, 0.1, 0.1, true),
        pref_toggle("Replay Mod Emulation", "ReplaysUseScoreMods", true, "Toggle temporarily using compatible mods that replays used when watching them."),
        pref_toggle("Replay Offset Display", "ReplaysShowOffsets", false, "Toggle displaying offsets of taps on the Notefield during replays."),
        mod_multi("Extra Scroll Mods", "Change scroll direction in more interesting ways.", &[("Split", "Split"), ("Alternate", "Alternate"), ("Cross", "Cross"), ("Centered", "Centered")]),
        mod_multi(
            "Fun Effects",
            "Visual scroll mods that are not for practical use.",
            &[
                ("Drunk", "Drunk"), ("Confusion", "Confusion"), ("Tiny", "Tiny"), ("Flip", "Flip"), ("Invert", "Invert"), ("Tornado", "Tornado"),
                ("Tipsy", "Tipsy"), ("Bumpy", "Bumpy"), ("Beat", "Beat"), ("Twirl", "Twirl"), ("Roll", "Roll"),
            ],
        ),
        mod_multi(
            "Acceleration",
            "Scroll speed mods usually not for practical use.",
            &[("Boost", "Boost"), ("Brake", "Brake"), ("Wave", "Wave"), ("Expand", "Expand"), ("Boomerang", "Boomerang")],
        ),
    ];
    let invalidating = vec![
        mod_choice("Mines", "Toggle Mines. Extra Mines will replace entire rows of notes with mines.", &[("On", &[]), ("Off", &["NoMines"]), ("Extra Mines", &["Mines"])]),
        mod_multi(
            "Turn",
            "Modify Notedata by either shifting all notes or randomizing them.",
            &[
                ("Backwards", "Backwards"), ("Left", "Left"), ("Right", "Right"), ("Shuffle", "Shuffle"), ("Soft Shuffle", "SoftShuffle"),
                ("Super Shuffle", "SuperShuffle"), ("H-Ran Shuffle", "HRanShuffle"),
            ],
        ),
        mod_multi(
            "Pattern Transform",
            "Modify Notedata by inserting extra notes to create certain patterns.",
            &[("Echo", "Echo"), ("Stomp", "Stomp"), ("Jack JS", "JackJS"), ("Anchor JS", "AnchorJS"), ("IcyWorld", "IcyWorld")],
        ),
        mod_multi("Hold Transform", "Modify holds in Notedata.", &[("Planted", "Planted"), ("Floored", "Floored"), ("Twister", "Twister"), ("Holds To Rolls", "HoldRolls")]),
        mod_multi(
            "Remove",
            "Remove certain notes, patterns, or types of notes.",
            &[
                ("No Holds", "NoHolds"), ("No Rolls", "NoRolls"), ("No Jumps", "NoJumps"), ("No Hands", "NoHands"), ("No Lifts", "NoLifts"),
                ("No Fakes", "NoFakes"), ("No Quads", "NoQuads"), ("No Stretch", "NoStretch"), ("Little", "Little"),
            ],
        ),
        mod_multi(
            "Insert",
            "Modify Notedata by inserting extra notes to provide a certain feeling.",
            &[("Wide", "Wide"), ("Big", "Big"), ("Quick", "Quick"), ("BMR-ize", "BMRize"), ("Skippy", "Skippy")],
        ),
        mod_choice("Hold Releases", "When on, hold regrabs are disabled and must be either held fully or released within the CB window.", &[("On", &["HoldReleases"]), ("Off", &[])]),
    ];
    // the port's stand-in for Customize Playfield
    let layout = vec![
        pc_num("NoteField X", "GameplayXYCoordinates.NoteFieldX", "Horizontal notefield offset. Ctrl for steps of 10.", -640.0, 640.0, 1.0, 10.0, 1, false),
        pc_num("NoteField Y", "GameplayXYCoordinates.NoteFieldY", "Vertical notefield offset. Ctrl for steps of 10.", -360.0, 360.0, 1.0, 10.0, 1, false),
        pc_num("NoteField Width", "GameplaySizes.NoteFieldWidth", "Column width multiplier.", 0.1, 4.0, 0.01, 0.1, 2, false),
        pc_num("NoteField Height", "GameplaySizes.NoteFieldHeight", "Column height multiplier.", 0.1, 4.0, 0.01, 0.1, 2, false),
        pc_num("NoteField Spacing", "GameplaySizes.NoteFieldSpacing", "Extra gap between columns.", -100.0, 100.0, 1.0, 10.0, 0, false),
        pc_num("Judgment X", "GameplayXYCoordinates.JudgmentX", "Judgment position, from the centre.", -640.0, 640.0, 1.0, 10.0, 1, false),
        pc_num("Judgment Y", "GameplayXYCoordinates.JudgmentY", "Judgment position, from the centre.", -360.0, 360.0, 1.0, 10.0, 1, false),
        pc_num("Judgment Zoom", "GameplaySizes.JudgmentZoom", "Judgment size.", 0.1, 3.0, 0.01, 0.1, 2, false),
        pc_num("Combo X", "GameplayXYCoordinates.ComboX", "Combo position, from the centre.", -640.0, 640.0, 1.0, 10.0, 1, false),
        pc_num("Combo Y", "GameplayXYCoordinates.ComboY", "Combo position, from the centre.", -360.0, 360.0, 1.0, 10.0, 1, false),
        pc_num("Combo Zoom", "GameplaySizes.ComboZoom", "Combo size.", 0.1, 3.0, 0.01, 0.1, 2, false),
        pc_num("Error Bar X", "GameplayXYCoordinates.ErrorBarX", "Error bar position.", 0.0, 1280.0, 1.0, 10.0, 1, false),
        pc_num("Error Bar Y", "GameplayXYCoordinates.ErrorBarY", "Error bar position.", 0.0, 720.0, 1.0, 10.0, 1, false),
        pc_num("Lane Cover Height", "GameplaySizes.CoverHeight", "How much of the lane the cover hides.", 0.0, 480.0, 1.0, 10.0, 0, false),
    ];
    let elements1 = vec![
        open_button("Customize Playfield", "Drag and resize everything on the gameplay screen, while the selected song plays by itself.", "customize"),
        pc_toggle("BPM Display", "BPMDisplay", "Toggle the BPM display."),
        pc_toggle("Rate Display", "RateDisplay", "Toggle the music rate display."),
        pc_toggle("Percent Display", "DisplayPercent", "Toggle the wife percent display."),
        pc_toggle("Mean Display", "DisplayMean", "Toggle the tap mean display."),
        pc_toggle("EWMA Display", "DisplayEWMA", "Toggle the exponential weighted moving average display. This is a moving average of all your hits."),
        pc_toggle("Standard Deviation Display", "DisplayStdDev", "Toggle the standard deviation display. This displays the current SD of your whole play."),
        pc_choice("Error Bar", "ErrorBar", "Toggle the error bar. Regular displays your recent tap offsets. EWMA displays the exponential weighted moving average of recent taps.", ERRBAR),
        pc_num("Error Bar Count", "ErrorBarCount", "Choose either how many taps are allowed to show for the Regular error bar, or how many taps are considered for the EWMA error bar.", 1.0, 200.0, 1.0, 10.0, 0, true),
        pc_toggle("Full Progress Bar", "FullProgressBar", "Toggle the large progress bar."),
        pc_toggle("Mini Progress Bar", "MiniProgressBar", "Toggle the small progress bar."),
        pc_choice("Leaderboard", "Leaderboard", "Toggle the gameplay leaderboard. Online shows only yourself and the online scores. Local shows only your own scores on the current rate.", LEADERBOARD),
        pc_toggle("Player Info", "PlayerInfo", "Toggle the miscellaneous player info display."),
        pc_toggle("Measure Counter", "MeasureCounter", "Toggle the measure counter. This shows up for longer runs of relatively high NPS."),
        theme_toggle("Measure Lines", "MeasureLines", "Toggle showing a line on the NoteField for every measure.", ("On", "Off"), false),
    ];
    let elements2 = vec![
        pc_toggle("Target Tracker", "TargetTracker", "Toggle the target tracker. This displays your score and points relative to a target."),
        pc_choice(
            "Target Tracker Mode",
            "TargetTrackerMode",
            "Toggle the target tracker mode. PB uses your PB unless it is does not exist. Then it falls back to Goal Percent. PB (Replay) follows your PB Replay row by row in gameplay.",
            TRACKER_MODE,
        ),
        pc_list("Target Tracker Goal", "TargetGoal", "Pick a goal percent for the target tracker.", goals),
        pc_choice("Lane Cover", "LaneCover", "Toggle the lane cover. Hidden is on top of the receptors. Sudden is away from the receptors.", COVER),
        pc_toggle("Judge Counter", "JudgeCounter", "Toggle the judgment counter."),
        pc_toggle("Judgment Text", "JudgmentText", "Toggle the judgment text."),
        pc_toggle("Judgment Animations", "JudgmentTweens", "Toggle the judgment text animations."),
        pc_toggle("Combo Text", "ComboText", "Toggle the combo text."),
        pc_toggle("Combo Glow", "ComboGlow", "Toggle the extra white glow on the Combo numbers during MFCs and PFCs."),
        pc_toggle("Combo Label", "ComboLabel", "Toggle the word 'Combo' as part of the combo text."),
        pc_toggle("Combo Animations", "ComboTweens", "Toggle the combo text animations."),
        pc_toggle("Combo-Breaker Highlights", "CBHighlight", "Toggle showing which column a combo breaker occurs."),
        pc_toggle("NPS Display", "NPSDisplay", "Toggle the notes per second display. Displays just NPS and max NPS."),
        pc_toggle("NPS Graph", "NPSGraph", "Toggle the notes per second graph. Displays the NPS over time."),
    ];
    let global1 = vec![
        pref_dynamic("Language", "Language", "Modify the game language.", "en", |c| language_list(c).to_vec()),
        look_option(),
        opt(
            "Display Mode",
            "Change the game display mode. Borderless requires that you select your native fullscreen resolution.",
            "Windowed",
            Box::new(|c| {
                if c.prefs.windowed {
                    "Windowed"
                } else if pref_bool(c, "FullscreenIsBorderlessWindow", false) {
                    "Borderless"
                } else {
                    "Fullscreen"
                }
                .into()
            }),
            |c, d, _| {
                let cur = if c.prefs.windowed { 0 } else if pref_bool(c, "FullscreenIsBorderlessWindow", false) { 2 } else { 1 };
                let (w, b) = [("1", "0"), ("0", "0"), ("0", "1")][step_choice(3, cur, d)];
                c.set_pref("FullscreenIsBorderlessWindow", b);
                c.set_pref("Windowed", w);
            },
        ),
        pref_choice("Aspect Ratio", "DisplayAspectRatio", "Change the game aspect ratio.", "1.777778", ASPECT),
        opt(
            "Display Resolution",
            "Change the game display resolution.",
            "DisplayWidth",
            Box::new(|c| format!("{}x{}", c.prefs.display_width, c.prefs.display_height)),
            |c, d, _| {
                let cur = RES.iter().position(|r| r.0 == format!("{}x{}", c.prefs.display_width, c.prefs.display_height)).unwrap_or(2);
                let (w, h) = RES[step_choice(RES.len(), cur, d)].0.split_once('x').unwrap();
                c.set_pref("DisplayWidth", w);
                c.set_pref("DisplayHeight", h);
            },
        ),
        pref_choice(
            "Refresh Rate",
            "RefreshRate",
            "Change the game refresh rate. Set to default in most cases. Changes the refresh rate, but not the FPS cap. Only applies in exclusive fullscreen.",
            "0",
            REFRESH,
        ),
        pref_toggle("VSync", "Vsync", false, "Restrict the game refresh rate and FPS to the refresh rate you have set."),
        pref_choice("Display Color Depth", "DisplayColorDepth", "Change the color depth of the game according to your display. Usually not worth changing.", "32", DEPTH),
        pref_choice("Force High Resolution Textures", "HighResolutionTextures", "Force high resolution textures. Turning this off disables the (doubleres) image tag.", "Auto", HIRES),
        pref_choice("Texture Resolution", "MaxTextureResolution", "Modify general texture resolution. Lower number will lower quality but may increase FPS.", "2048", TEXRES),
        pref_choice("Texture Color Depth", "TextureColorDepth", "Change the color depth of the textures in the game. Usually not worth changing.", "32", DEPTH),
        pref_choice("Movie Color Depth", "MovieColorDepth", "Change the color depth of the movie textures in the game. Usually not worth changing.", "32", DEPTH),
    ];
    let global2 = vec![
        pref_toggle("Fast Note Rendering", "FastNoteRendering", false, "Optimize gameplay note rendering. Disable snap based noteskin features (not snaps themselves). Major boost to FPS."),
        pref_toggle_ex("Tap Glow", "NoGlow", false, "Show a white flash before notes disappear when using Hidden or Sudden.", ("On", "Off"), true),
        pref_toggle_ex("Show Backgrounds", "ShowBackgrounds", true, "Toggle showing backgrounds everywhere.", ("Yes", "No"), false),
        theme_toggle("Show Banners", "ShowBanners", "Toggle showing banners everywhere.", ("Yes", "No"), false),
        pref_toggle("Show Stats", "ShowStats", false, "Show FPS display on screen."),
        pref_framelimit("Frame Limit", "FrameLimit", "Set the FPS Cap for the game outside of gameplay. 0 is unlimited. Only works when VSync is off."),
        pref_framelimit("Frame Limit Gameplay", "FrameLimitGameplay", "Set the FPS Cap for the game inside of gameplay only. 0 is unlimited. Only works when VSync is off."),
    ];
    let theme1 = vec![
        comp_toggle(
            "Chart Preview",
            "ChartPreview",
            true,
            "Watch the chart scroll with the music before you play: the Preview tab in song select, Space, or click the density graph. Off hides it.",
        ),
        pref_toggle("4K Only", "Comp4KOnly", false, "On: hide every chart that isn't 4K (5K, 6K, 7K, 8K, ...). Songs with no 4K chart leave the wheel. Off shows every keymode."),
        theme_toggle("Music Wheel Position", "WheelPosition", "Set the side of the screen for the music wheel.", ("Left", "Right"), false),
        theme_toggle("Music Wheel Banners", "WheelBanners", "Toggle the banners on the music wheel.", ("On", "Off"), false),
        theme_choice("Music Wheel Speed", "WheelSpeed", "Set the spin speed of the music wheel.", (5..=50).map(|i| (i.to_string(), i as f64)).collect()),
        theme_toggle("Video Banners", "VideoBanners", "Toggle allowing video banners to play at all on the wheel and other locations in music select.", ("On", "Off"), false),
        theme_toggle(
            "BG Fallback to Banner Color",
            "FallbackToAverageColorBG",
            "Toggle using the average color of the pack or song banner when the background is not available. Only applies to music select.",
            ("Yes", "No"),
            false,
        ),
        theme_toggle("Allow Background Changes", "StaticBackgrounds", "Toggle gameplay backgrounds changing.", ("On", "Off"), true),
        pref_toggle("Easter Eggs & Toasties", "EasterEggs", true, "Toggle showing secret jokes and toasties."),
        pref_toggle("Multi-Toasty", "MultiToasty", false, "Toggle showing your toasty multiple times in gameplay instead of just once."),
        theme_toggle("Music Visualizer", "ShowVisualizer", "Toggle showing the visualizer in the song select screen.", ("On", "Off"), false),
        pref_toggle("Mid Grades", "UseMidGrades", false, "Toggle showing the grades in between the major grades. Requires game restart."),
        pref_toggle(
            "SSRNorm Sort",
            "SortBySSRNormPercent",
            false,
            "Toggle automatically sorting by and defaulting to the SSRNorm globally. The SSRNorm is the Judge 4 value of a highscore. Requires game restart.",
        ),
        open_button("Color Config", "Modify the colors of this theme.", "colorconfig"),
        open_button("Asset Settings", "Set your avatar, judgments, and toasty.", "assets"),
    ];
    let theme2 = vec![
        pref_toggle("Show Lyrics", "ShowLyrics", true, "Toggle showing lyrics for songs which contain compatible .lrc files."),
        pref_toggle("Transliteration", "ShowNativeLanguage", true, "Toggle showing author-defined translations on song metadata fields."),
        theme_choice(
            "Tip Type",
            "TipType",
            "Change the quips shown at the bottom of the evaluation screen.",
            vec![("Tips".into(), 1.0), ("Quotes".into(), 2.0), ("Grade Counter".into(), 3.0), ("Nothing".into(), 4.0)],
        ),
        pref_choice("Set BG Fit Mode", "BackgroundFitMode", "Change the cropping strategy of background images.", "CoverPreserve", BGFIT),
        open_button("Color Config", "Modify the colors of this theme.", "colorconfig"),
        open_button("Asset Settings", "Set your avatar, judgments, and toasty.", "assets"),
    ];
    let sound = vec![
        pref_num("Master Volume", "SoundVolumeMaster", "All sound volume. This is the only thing that controls gameplay music volume.", 1.0, 0.0, 1.0, 0.01, 0.1, true),
        pref_num("Action Volume", "SoundVolumeActions", "Control the volume of sounds caused by input, like menu sounds. Applied on top of Master Volume.", 1.0, 0.0, 1.0, 0.01, 0.1, true),
        pref_num("BGM Volume", "SoundVolumeBGM", "Control the volume of the Background Music in the menus. Applied on top of Master Volume.", 0.4, 0.0, 1.0, 0.01, 0.1, true),
        pref_toggle_ex("Menu Sounds", "MuteActions", false, "Toggle sounds on menu items.", ("On", "Off"), true),
        pref_toggle("Mine Sounds", "EnableMineHitSound", true, "Toggle sounds for mine explosions."),
        pref_toggle("Pitch on Rates", "EnablePitchRates", true, "Toggle pitch changes for songs when using rates."),
        theme_toggle("Play Title Music", "PlayTitleMusic", "Toggle the music on the main menu.", ("On", "Off"), false),
        theme_toggle("Play Song Select BGM", "PlaySongSelectBGM", "Toggle the music that plays when no song is selected in Select Music.", ("On", "Off"), false),
        open_button("Calibrate Audio Sync", "Calibrate the audio sync for the entire game.", "calibrate"),
    ];
    let input = vec![
        pref_toggle_ex("Back Delayed", "DelayedBack", true, "Modify the behavior of the back button in gameplay.", ("Hold", "Instant"), false),
        pref_toggle("Hold Start to Give Up", "AllowStartToGiveUp", true, "In Gameplay, allow holding Start to fail after holding it for a few seconds."),
        pref_toggle(
            "Force No Double-Setup",
            "ForceNoDoubleSetup",
            false,
            "In Gameplay, multiple bindings might be set for the keys. This locks you into the first setup per key you press.",
        ),
        pref_num("Input Debounce Time", "InputDebounceTime", "Set the amount of time required between each repeated input.", 0.0, 0.0, 0.2, 0.001, 0.01, false),
        pref_num("Scroll Debounce Time", "ScrollDebounceTime", "Set the amount of time required between each consecutive mouse wheel scroll.", 0.0, 0.0, 0.2, 0.001, 0.01, false),
        open_button("Test Input", "Enter a screen to test all input devices.", "testinput"),
    ];
    let profiles = vec![
        open_button("Switch Profile", "Play with another of comp's profiles.", "profiles"),
        open_button(
            "Import Etterna Profiles",
            "Copy your Etterna profiles into comp: scores, name, playfield layout and avatar. Your dan is then estimated from all your Etterna plays. Etterna's files are only read.",
            "import-etterna",
        ),
        button("Create Profile", "Create a new profile.", "profile", |_| {
            Some("The port reads profiles from comp's Save and doesn't create them; make one in comp.".into())
        }),
        prompt(
            "Rename Profile",
            "Rename an existing profile.",
            "profile",
            64,
            |c| Ok(format!("Rename profile {} to:", c.profile.display_name)),
            |_, a| if a.trim().is_empty() { Err("Do not leave this space blank.".into()) } else { Ok(()) },
            |c, a| {
                let key = format!("ProfileName.{}", c.profile.id);
                c.set_comp(&key, a.trim());
                Some(format!("Profile renamed to {} (in the port only)", a.trim()))
            },
        ),
    ];

    // comp's own
    let comp_playfield = vec![
        pc_toggle("Chart Dan", "CompChartDan", "Show the chart's dan (badge and skill tile) during gameplay. 4K only. Move it in Customize Playfield."),
        pc_toggle("Player Stats", "CompPlayerStats", "Show your dan and rating and the chart's MSD at this rate during gameplay. Move it in Customize Playfield."),
        pc_toggle(
            "Live MSD",
            "CompLiveMSD",
            "Show what the play is worth right now: the MSD (overall SSR) your current wife% would give. Move it in Customize Playfield.",
        ),
    ];
    let comp_online = vec![
        pref_toggle(
            "Etterna Online",
            "CompOnlineEnabled",
            false,
            "On: log in to EtternaOnline and upload every score you set (with its replay), like Etterna. Your online rank and the chart leaderboards come back. Off: comp stays fully offline. Pack downloads work either way.",
        ),
        opt_msg(
            "Account",
            "Log in with your EtternaOnline email and password (Ctrl+L also works). The login is saved for this profile only. Select again to log out.",
            "account",
            Box::new(|c| {
                if !pref_bool(c, "CompOnlineEnabled", false) {
                    "(online off)".into()
                } else {
                    c.profile.online_user.clone().unwrap_or_else(|| "Log in".into())
                }
            }),
            |c, _, _| {
                Some(if !pref_bool(c, "CompOnlineEnabled", false) {
                    "Turn Etterna Online on first.".into()
                } else {
                    "The port uses the login comp saved for this profile; log in or out in comp.".into()
                })
            },
        ),
        pref_toggle(
            "Upload Scores Automatically",
            "automaticScoreSync",
            true,
            "On: every score you set goes up to EtternaOnline with its replay while you're logged in, like Etterna. Off: scores stay on this PC until you send them with Upload Scores.",
        ),
        open_button("Upload Scores", "Send every personal best set in the port that EtternaOnline doesn't have yet.", "upload"),
    ];
    let comp_pages = vec![
        open_button("Dans", "Your dan ratings and the charts behind them.", "dans"),
        open_button("Stats", "Your plays, ratings and accuracy over time.", "stats"),
        open_button("Profile", "Your profile page: banner, ratings, dans and best plays.", "profile-page"),
        open_button("Discord Rich Presence", "Choose what Discord shows while you play: map, rate, MSD, dans, your own text. With a live preview.", "discord"),
        open_button("Look Up a Player", "Type an EtternaOnline username to see that player's dan estimate, worked out from their online scores.", "lookup"),
        open_button("Import Maps", "Find mania maps from osu!lazer, osu! and Quaver on this PC and add them as packs named after each game.", "import-maps"),
        button("Reset Port Settings", "Forget every change made here and go back to what comp's Save says. Presets you saved stay.", "reset", |c| {
            c.reset_overrides();
            None
        }),
    ];

    let cat = |title: &'static str, opts: Vec<Opt>| Category { title, opts };
    vec![
        Page {
            title: "Player",
            cats: vec![
                cat("Essential Options", essential),
                cat("Appearance Options", appearance),
                cat("Invalidating Options", invalidating),
                cat("Playfield Presets", preset_options()),
                cat("Playfield Layout", layout),
            ],
        },
        Page { title: "Gameplay", cats: vec![cat("Gameplay Elements 1", elements1), cat("Gameplay Elements 2", elements2), cat("Dan and MSD Elements", comp_playfield)] },
        Page {
            title: "Graphics",
            cats: vec![
                cat("Global Options 1", global1),
                cat("Global Options 2", global2),
                cat("Theme Options 1", theme1),
                cat("Theme Options 2", theme2),
                cat("Colours, Font and Skin", comp_appearance()),
            ],
        },
        Page { title: "Sound", cats: vec![cat("Sound Options", sound)] },
        Page { title: "Input", cats: vec![cat("Input Options", input)] },
        Page { title: "Profiles", cats: vec![cat("Profile Options", profiles), cat("EtternaOnline", comp_online)] },
        // what only comp has and fits nowhere else
        Page { title: "comp", cats: vec![cat("comp Pages and Tools", comp_pages), cat(PLUGINS, plugin_options(&[]))] },
    ]
}

/// One line of the visible list: a category header or one of its options.
#[derive(Clone, Copy, PartialEq)]
enum Line {
    Cat(usize),
    Opt(usize, usize),
}

// panel geometry, 1080p units (settings.lua)
/// The panel's left edge: 'Til Death's wheel is on the right.
fn left(ui: &Ui) -> f32 {
    if ui.look.kind == crate::look::Kind::TilDeath {
        22.0
    } else {
        ui.w() - PW
    }
}
const PY: f32 = 109.0;
const PW: f32 = 782.0;
/// The panel's height and how many rows it shows: 'Til Death's footer is
/// under it.
fn size(ui: &Ui) -> (f32, usize) {
    if ui.look.kind == crate::look::Kind::TilDeath {
        (851.0, 15)
    } else {
        (971.0, 18)
    }
}
const ROWS_Y: f32 = 218.0;
const PITCH: f32 = 672.0 / 18.0;
/// The values, from the panel's left edge.
const VALUE: f32 = 12.0 + 303.25;
/// maxChoicesVisibleMultiChoice
const MULTI_VISIBLE: usize = 4;
const MSG_SECONDS: f64 = 4.0;
const NOTESKIN: &str = "Noteskin";

/// Where each visible choice of a MultiChoice row sits: (index, x, width).
fn multi_layout(ui: &Ui, names: &[&str], sub: usize) -> Vec<(usize, f32, f32)> {
    let s = ui.s;
    let start = (sub / MULTI_VISIBLE) * MULTI_VISIBLE;
    let mut x = left(ui) + VALUE;
    let mut out = Vec::new();
    for (i, n) in names.iter().enumerate().skip(start).take(MULTI_VISIBLE) {
        let w = (ui.measure_px(n, 36.0 * 0.7 * s) / s).min(150.0);
        out.push((i, x, w));
        x += w + 18.0;
    }
    out
}

impl Default for Settings {
    fn default() -> Self {
        Self::new()
    }
}

impl Settings {
    pub fn new() -> Settings {
        let pages = pages();
        let n = pages.len();
        let mut s = Settings { pages, page: 0, open: vec![0; n], cursor: 1, scroll: 0, sub: 0, typing: None, preview: Default::default(), msg: None };
        // ETTERNA_RS_ROW=<title> starts on that row (for checks)
        if let Ok(row) = std::env::var("ETTERNA_RS_ROW") {
            let at = s.pages.iter().enumerate().find_map(|(p, page)| page.cats.iter().enumerate().find_map(|(c, cat)| Some((p, c, cat.opts.iter().position(|o| o.title == row)?))));
            if let Some((p, c, o)) = at {
                (s.page, s.open[p]) = (p, c);
                s.cursor = s.lines().iter().position(|l| *l == Line::Opt(c, o)).unwrap_or(1);
            }
        }
        s
    }

    /// Show these plugins in their category.
    pub fn set_plugins(&mut self, list: &[Plugin]) {
        if let Some(c) = self.pages.iter_mut().flat_map(|p| &mut p.cats).find(|c| c.title == PLUGINS) {
            c.opts = plugin_options(list);
        }
    }

    fn lines(&self) -> Vec<Line> {
        let p = &self.pages[self.page];
        let open = self.open[self.page];
        let mut v = Vec::new();
        for (ci, c) in p.cats.iter().enumerate() {
            v.push(Line::Cat(ci));
            if ci == open {
                v.extend((0..c.opts.len()).map(|oi| Line::Opt(ci, oi)));
            }
        }
        v
    }

    fn set_page(&mut self, p: usize) {
        if p < self.pages.len() {
            self.page = p;
            self.cursor = 1;
            self.scroll = 0;
            self.sub = 0;
            self.open[p] = 0;
        }
    }

    fn say(&mut self, m: Option<String>) {
        if let Some(m) = m {
            self.msg = Some((m, get_time()));
        }
    }

    /// The text prompt: typing, Enter to accept, Escape to cancel.
    fn type_input(&mut self, cfg: &mut GameConfig, out: &mut Out) {
        let Some(t) = self.typing.as_mut() else { return };
        let (pg, ci, oi) = t.at;
        let Kind::Prompt(p) = &self.pages[pg].cats[ci].opts[oi].kind else {
            self.typing = None;
            return;
        };
        while let Some(ch) = get_char_pressed() {
            if !ch.is_control() && t.text.chars().count() < p.max {
                t.text.push(ch);
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            t.text.pop();
        }
        if is_key_pressed(KeyCode::Escape) {
            self.typing = None;
            return;
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            match (p.check)(cfg, &t.text) {
                Ok(()) => {
                    let m = (p.done)(cfg, &t.text);
                    out.changed.push(self.pages[pg].cats[ci].opts[oi].key);
                    self.typing = None;
                    self.say(m);
                }
                Err(e) => t.error = e,
            }
        }
    }

    /// Input and drawing for one frame. `keys` are menu key lists.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &Ui, cfg: &mut GameConfig, up: bool, down: bool, left: bool, right: bool, ok: bool, back: bool) -> Out {
        let mut out = Out::default();
        if self.typing.is_some() {
            self.type_input(cfg, &mut out);
        } else {
            self.input(ui, cfg, up, down, left, right, ok, back, &mut out);
        }
        self.draw(ui, cfg);
        self.draw_noteskin(ui, cfg);
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn input(&mut self, ui: &Ui, cfg: &mut GameConfig, up: bool, down: bool, left: bool, right: bool, ok: bool, back: bool, out: &mut Out) {
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let s = ui.s;
        let (px, slots) = (self::left(ui), size(ui).1);
        let mut lines = self.lines();
        let n = lines.len();
        self.cursor = self.cursor.min(n - 1);
        let before = self.cursor;

        // page keys 1..7 (Ctrl+number is the nav bar)
        if !ctrl {
            const KEYS: [KeyCode; 9] = [KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4, KeyCode::Key5, KeyCode::Key6, KeyCode::Key7, KeyCode::Key8, KeyCode::Key9];
            for (i, k) in KEYS.iter().enumerate().take(self.pages.len()) {
                if is_key_pressed(*k) {
                    self.set_page(i);
                    lines = self.lines();
                }
            }
        }
        let n = lines.len();
        if up {
            self.cursor = (self.cursor + n - 1) % n;
        }
        if down {
            self.cursor = (self.cursor + 1) % n;
        }

        // mouse: tabs, rows (left click forward, right click back, wheel changes)
        let tab_w = PW / self.pages.len() as f32;
        for i in 0..self.pages.len() {
            if ui.clicked(px + i as f32 * tab_w, PY + 44.0, tab_w, 44.0) {
                self.set_page(i);
                lines = self.lines();
            }
        }
        let n = lines.len();
        let mut dir = 0;
        let mut activate = ok;
        let mut clicked_choice = None;
        let (mx, my) = mouse_position();
        let (mx, my) = (mx / s, my / s);
        if mx >= px && mx < px + PW && my >= ROWS_Y && my < ROWS_Y + PITCH * slots as f32 {
            let slot = ((my - ROWS_Y) / PITCH) as usize + self.scroll;
            if slot < n {
                if mouse_delta_position().length() > 0.0 {
                    self.cursor = slot;
                }
                let wheel = mouse_wheel().1;
                let multi = match lines[slot] {
                    Line::Opt(ci, oi) => match &self.pages[self.page].cats[ci].opts[oi].kind {
                        Kind::Multi(ch) => Some(ch.iter().map(|c| c.name).collect::<Vec<_>>()),
                        _ => None,
                    },
                    _ => None,
                };
                if is_mouse_button_pressed(MouseButton::Left) {
                    if slot != self.cursor {
                        self.sub = 0;
                    }
                    self.cursor = slot;
                    if let Some(names) = &multi {
                        let sub = if slot == before { self.sub } else { 0 };
                        clicked_choice = multi_layout(ui, names, sub).into_iter().find(|(_, x, w)| mx >= *x - 6.0 && mx < x + w + 6.0).map(|c| c.0);
                        if clicked_choice.is_none() && mx > px + 282.0 {
                            dir = 1;
                        }
                    } else if mx > px + 282.0 {
                        dir = 1;
                    } else {
                        activate = true;
                    }
                } else if is_mouse_button_pressed(MouseButton::Right) {
                    self.cursor = slot;
                    dir = -1;
                } else if wheel != 0.0 && matches!(lines[slot], Line::Opt(..)) {
                    self.cursor = slot;
                    dir = if wheel > 0.0 { 1 } else { -1 };
                }
            }
        }
        if left {
            dir = -1;
        }
        if right {
            dir = 1;
        }
        if self.cursor != before {
            self.sub = 0;
        }
        // keep the cursor in the 18 visible slots
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        }
        if self.cursor >= self.scroll + slots {
            self.scroll = self.cursor + 1 - slots;
        }
        self.scroll = self.scroll.min(n.saturating_sub(slots));

        let cur = lines[self.cursor.min(n - 1)];
        match cur {
            Line::Cat(ci) if activate => {
                self.open[self.page] = ci;
                let l = self.lines();
                self.cursor = l.iter().position(|x| *x == Line::Opt(ci, 0)).unwrap_or(0);
                self.sub = 0;
            }
            Line::Opt(ci, oi) => {
                let o = &self.pages[self.page].cats[ci].opts[oi];
                let key = o.key;
                let mut msg = None;
                let mut changed = false;
                match &o.kind {
                    Kind::Value(_, change) => {
                        let d = if dir != 0 { dir } else if activate { 1 } else { 0 };
                        if d != 0 {
                            msg = change(cfg, d, ctrl);
                            changed = true;
                        }
                    }
                    Kind::Button(run) if activate => {
                        msg = run(cfg);
                        changed = true;
                    }
                    Kind::Open(target) if activate => out.open = Some(target),
                    Kind::Page(i) if activate => out.page = Some(*i),
                    Kind::Multi(choices) => {
                        if let Some(i) = clicked_choice {
                            self.sub = i;
                            (choices[i].toggle)(cfg);
                            changed = true;
                        } else if dir != 0 {
                            self.sub = step_choice(choices.len(), self.sub, dir);
                        } else if activate {
                            (choices[self.sub.min(choices.len() - 1)].toggle)(cfg);
                            changed = true;
                        }
                    }
                    Kind::Prompt(p) if activate => match (p.ask)(cfg) {
                        Ok(q) => {
                            while get_char_pressed().is_some() {}
                            self.typing = Some(Typing { at: (self.page, ci, oi), question: q, text: String::new(), error: String::new() });
                        }
                        Err(e) => msg = Some(e),
                    },
                    _ => {}
                }
                if changed {
                    out.changed.push(key);
                }
                self.say(msg);
            }
            _ => {}
        }
        if back && self.typing.is_none() {
            out.close = true;
        }
    }

    /// The noteskin between the panel and the wheel, while its row is selected.
    fn draw_noteskin(&mut self, ui: &Ui, cfg: &GameConfig) {
        use crate::skin_preview::{H, W};
        let on = matches!(self.lines().get(self.cursor), Some(Line::Opt(c, o)) if self.pages[self.page].cats[*c].opts[*o].title == NOTESKIN);
        if !on {
            return self.preview.hide();
        }
        let x = if ui.look.kind == crate::look::Kind::TilDeath { left(ui) + PW + 16.0 } else { left(ui) - 16.0 - W };
        let row = ROWS_Y + PITCH * (self.cursor.saturating_sub(self.scroll) as f32 + 0.5);
        let y = (row - H / 2.0).clamp(PY + 8.0, PY + size(ui).0 - H - 8.0);
        let name = cfg.modifiers.noteskin.clone().unwrap_or_else(|| "default".into());
        self.preview.draw(ui, cfg, &name, x, y);
    }

    fn draw(&self, ui: &Ui, cfg: &GameConfig) {
        let (px, (ph, slots)) = (left(ui), size(ui));
        let s = ui.s;
        let lines = self.lines();
        let tab_w = PW / self.pages.len() as f32;
        let primary = hex(0xe6e6e8);
        let secondary = ui.color(hex(0x9a9aa2));
        let t = |txt: &str, x: f32, y: f32, z: f32, c: Color, ha: f32, max: Option<f32>| ui.text_px(txt, x * s, y * s, 36.0 * z * s, c, ha, 0.5, max.map(|m| m * s), false) / s;
        ui.rect(px, PY, PW, ph, alpha(hex(0x0b0b0c), 0.6));
        ui.rect(px, PY, PW, 88.0, alpha(hex(0x141416), 0.6));
        ui.rect(px, PY + ph - 99.0, PW, 99.0, alpha(hex(0x141416), 0.6));
        t("Options", px + 12.0, PY + 22.0, 0.8, primary, 0.0, None);
        // one size for every tab, small enough that the widest title fits
        let widest = self.pages.iter().map(|p| ui.measure_px(p.title, 36.0 * 0.8 * s) / s).fold(1.0, f32::max);
        let tab_z = 0.8 * ((tab_w - 16.0) / widest).min(1.0);
        for (i, p) in self.pages.iter().enumerate() {
            let cx = px + (i as f32 + 0.5) * tab_w;
            let hot = ui.hover(px + i as f32 * tab_w, PY + 44.0, tab_w, 44.0);
            let c = if i == self.page { ui.accent } else { alpha(primary, if hot { 0.6 } else { 1.0 }) };
            t(p.title, cx, PY + 66.0, tab_z, c, 0.5, Some(tab_w - 8.0));
            if i == self.page {
                ui.rect(cx - tab_w * 0.3, PY + 85.0, tab_w * 0.6, 3.0, ui.accent);
            }
        }
        let page = &self.pages[self.page];
        let x0 = px + 12.0;
        let arrow = |cx: f32, y: f32, left: bool| {
            let (ax, ay, r) = (cx * s, y * s, 6.5 * s);
            if left {
                draw_triangle(vec2(ax + r * 0.6, ay - r), vec2(ax + r * 0.6, ay + r), vec2(ax - r * 0.7, ay), secondary);
            } else {
                draw_triangle(vec2(ax - r * 0.6, ay - r), vec2(ax - r * 0.6, ay + r), vec2(ax + r * 0.7, ay), secondary);
            }
        };
        for (slot, line) in lines.iter().enumerate().skip(self.scroll).take(slots) {
            let y = ROWS_Y + PITCH * (slot - self.scroll) as f32 + PITCH / 2.0;
            let selected = slot == self.cursor;
            match *line {
                Line::Cat(ci) => {
                    let open = ci == self.open[self.page];
                    // the category triangle: right when closed, down when open
                    let (ax, ay) = ((x0 + 10.0) * s, y * s);
                    let r = 7.0 * s;
                    if open {
                        draw_triangle(vec2(ax - r, ay - r * 0.6), vec2(ax + r, ay - r * 0.6), vec2(ax, ay + r * 0.7), secondary);
                    } else {
                        draw_triangle(vec2(ax - r * 0.6, ay - r), vec2(ax - r * 0.6, ay + r), vec2(ax + r * 0.7, ay), secondary);
                    }
                    let w = ui.measure_px(page.cats[ci].title, 36.0 * 0.7 * s) / s;
                    if selected {
                        ui.rect(x0 + 23.5, y - 13.5, w.min(251.5), 27.0, alpha(ui.accent, 0.22));
                    }
                    t(page.cats[ci].title, x0 + 23.5, y, 0.7, primary, 0.0, Some(251.5));
                }
                Line::Opt(ci, oi) => {
                    let o = &page.cats[ci].opts[oi];
                    let tw = (ui.measure_px(&o.title, 36.0 * 0.7 * s) / s).min(275.0);
                    match &o.kind {
                        Kind::Value(get, _) => {
                            t(&o.title, x0, y, 0.7, primary, 0.0, Some(275.0));
                            let v = get(cfg);
                            let vw = (ui.measure_px(&v, 36.0 * 0.7 * s) / s).min(440.0);
                            if selected {
                                ui.rect(px + VALUE, y - 13.5, vw, 27.0, alpha(ui.accent, 0.22));
                            }
                            arrow(x0 + 291.5, y, true);
                            t(&v, px + VALUE, y, 0.7, secondary, 0.0, Some(440.0));
                            arrow((px + VALUE) + vw + 11.75, y, false);
                        }
                        Kind::Multi(choices) => {
                            t(&o.title, x0, y, 0.7, primary, 0.0, Some(275.0));
                            let names: Vec<&str> = choices.iter().map(|c| c.name).collect();
                            let sub = if selected { self.sub } else { 0 };
                            let lay = multi_layout(ui, &names, sub);
                            if lay.first().is_some_and(|c| c.0 > 0) {
                                arrow(x0 + 291.5, y, true);
                            }
                            for &(i, x, w) in &lay {
                                if selected && i == self.sub {
                                    ui.rect(x, y - 13.5, w, 27.0, alpha(ui.accent, 0.22));
                                }
                                let on = (choices[i].on)(cfg);
                                t(choices[i].name, x, y, 0.7, if on { ui.accent } else { secondary }, 0.0, Some(150.0));
                            }
                            if let Some(&(i, x, w)) = lay.last() {
                                if i + 1 < choices.len() {
                                    arrow(x + w + 11.75, y, false);
                                }
                            }
                        }
                        _ => {
                            if selected {
                                ui.rect(x0, y - 13.5, tw, 27.0, alpha(ui.accent, 0.22));
                            }
                            t(&o.title, x0, y, 0.7, primary, 0.0, Some(275.0));
                        }
                    }
                }
            }
        }
        if lines.len() > slots {
            let frac = self.scroll as f32 / (lines.len() - slots) as f32;
            let track = PITCH * slots as f32;
            ui.rect(px + PW - 6.0, ROWS_Y + frac * (track - 60.0), 3.0, 60.0, alpha(secondary, 0.5));
        }

        // explanation (2 lines max)
        let wrap = |text: &str, size: f32| -> Vec<String> {
            let mut line = String::new();
            let mut rows = Vec::new();
            for w in text.split_whitespace() {
                let tryl = if line.is_empty() { w.to_string() } else { format!("{line} {w}") };
                if ui.measure_px(&tryl, 36.0 * size * s) / s > PW - 24.0 && !line.is_empty() {
                    rows.push(std::mem::take(&mut line));
                    line = w.to_string();
                } else {
                    line = tryl;
                }
            }
            if !line.is_empty() {
                rows.push(line);
            }
            rows
        };
        let explain = match lines.get(self.cursor) {
            Some(Line::Opt(ci, oi)) => &page.cats[*ci].opts[*oi].explain,
            Some(Line::Cat(_)) => "Enter to open this category.",
            None => "",
        };
        for (i, r) in wrap(explain, 0.6).iter().take(2).enumerate() {
            t(r, x0, PY + ph - 66.0 + i as f32 * 28.0, 0.6, primary, 0.0, Some(PW - 24.0));
        }
        match &self.msg {
            Some((m, at)) if get_time() - at < MSG_SECONDS => {
                t(m, x0, PY + ph - 109.0, 0.5, ui.accent, 0.0, Some(PW - 24.0));
            }
            _ => {
                t("Saved in the port's own settings; comp's Save is untouched.", x0, PY + ph - 109.0, 0.45, secondary, 0.0, Some(PW - 24.0));
            }
        }

        // the text prompt, over the bottom of the list
        if let Some(tp) = &self.typing {
            let (bx, by, bw, bh) = (px + 30.0, PY + ph - 331.0, PW - 60.0, 190.0);
            ui.rect(bx, by, bw, bh, alpha(hex(0x141416), 0.97));
            ui.rect(bx, by, bw, 3.0, ui.accent);
            for (i, r) in wrap(&tp.question, 0.6).iter().take(2).enumerate() {
                t(r, bx + 16.0, by + 30.0 + i as f32 * 28.0, 0.6, primary, 0.0, Some(bw - 32.0));
            }
            ui.rect(bx + 16.0, by + 92.0, bw - 32.0, 40.0, alpha(hex(0x0b0b0c), 0.9));
            let caret = if (get_time() * 2.0) as i64 % 2 == 0 { "|" } else { "" };
            t(&format!("{}{caret}", tp.text), bx + 26.0, by + 112.0, 0.65, primary, 0.0, Some(bw - 52.0));
            let foot = if tp.error.is_empty() { "Enter to accept, Escape to cancel." } else { tp.error.as_str() };
            t(foot, bx + 16.0, by + 160.0, 0.5, if tp.error.is_empty() { secondary } else { hex(0xf49a9a) }, 0.0, Some(bw - 32.0));
        }
    }
}
