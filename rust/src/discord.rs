//! comp's Discord Rich Presence: the player's own templates (Themes/comp/
//! Scripts/32 comp_discord.lua) filled with the facts the engine hands over
//! (GameState::updateDiscordPresence / updateDiscordPresenceMenu), sent to
//! the Discord client over its local IPC pipe on a background thread.
//!
//! Templates use {tokens}. A token with nothing to show (or switched off)
//! disappears, and so does the " · " next to it. Settings live in compConfig's
//! `Discord` table; the port's changes go to its overrides (`Discord.*`).
//! EnableDiscord=0 in Preferences.ini turns it off; DiscordApplicationId
//! overrides comp's application.

use std::io::{Read, Write};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::config::GameConfig;

/// comp's Discord application and its Rich Presence picture
const COMP_APP_ID: &str = "1581297563666092185";
const LARGE_IMAGE: &str = "comp_c";

pub const SEP: &str = " \u{b7} ";

/// (id, name) of the situations the templates cover
pub const CONTEXTS: [(&str, &str); 4] = [("gameplay", "Playing"), ("results", "Results"), ("select", "Song select"), ("menu", "Menus")];

/// compConfig.default.Discord's templates: (context, details, state)
const DEFAULTS: [(&str, &str, &str); 4] = [
    ("gameplay", "{title} - {artist}", "{rate} · {msd} MSD · {chartdan} · {skill}"),
    ("results", "Results: {title}", "{wife} · {rate} · {msd} MSD · {chartdan}"),
    ("select", "Choosing a song", "{dan} · {rating}"),
    ("menu", "In the menus", "{custom}"),
];
const DEFAULT_LARGE: &str = "{name} · {rating} · {dan}";

/// (key, name, tokens it hides when off)
pub const SWITCHES: [(&str, &str, &[&str]); 8] = [
    ("ShowMap", "Map name", &["title", "artist", "song", "pack", "diff"]),
    ("ShowRate", "Rate", &["rate"]),
    ("ShowMSD", "MSD", &["msd", "skill"]),
    ("ShowChartDan", "Chart dan", &["chartdan"]),
    ("ShowDan", "Your dan", &["dan"]),
    ("ShowRating", "Rating", &["rating"]),
    ("ShowScore", "Score", &["wife"]),
    ("Timer", "Elapsed / remaining time", &[]),
];

pub const TOKENS: [(&str, &str); 16] = [
    ("title", "song title"),
    ("artist", "artist"),
    ("song", "title - artist"),
    ("pack", "pack"),
    ("diff", "difficulty"),
    ("rate", "rate (1.1x)"),
    ("msd", "MSD at the rate"),
    ("skill", "top skillset"),
    ("keys", "keymode (4K)"),
    ("chartdan", "the chart's dan"),
    ("dan", "your dan"),
    ("rating", "your rating"),
    ("wife", "Wife3 score"),
    ("name", "profile name"),
    ("custom", "your custom text"),
    ("random", "a random line from your lines file"),
];

/// A preset: name, then (gameplay, results, select, menu) as (details, state), then the hover text.
type Preset = (&'static str, Option<([(&'static str, &'static str); 4], &'static str)>);
pub const PRESETS: [Preset; 12] = [
    ("Default", None),
    (
        "Full stats",
        Some((
            [
                ("{song}", "{rate} · {msd} MSD · {chartdan} · {skill}"),
                ("{wife} on {title}", "{rate} · {msd} MSD · {chartdan}"),
                ("Picking: {song}", "{msd} MSD · {chartdan}"),
                ("In the menus", "{dan} · {rating}"),
            ],
            "{name} · {rating} · {dan}",
        )),
    ),
    (
        "Minimal",
        Some(([("{title}", "{rate}"), ("{title}", "{wife}"), ("Choosing a song", ""), ("In the menus", "")], "comp")),
    ),
    (
        "Dan grinder",
        Some((
            [
                ("{chartdan} chart · {rate}", "Me: {dan} · {rating}"),
                ("{wife} on a {chartdan} chart", "Me: {dan}"),
                ("Hunting {chartdan} charts", "Me: {dan}"),
                ("Dan {dan}", "{rating} rating"),
            ],
            "{name} · {dan}",
        )),
    ),
    (
        "Private",
        Some((
            [("Playing a {keys} chart", "{rate}"), ("Looking at results", ""), ("Choosing a song", ""), ("In the menus", "")],
            "comp",
        )),
    ),
    (
        "Score chaser",
        Some((
            [
                ("{title} · {rate}", "Chasing a PB on {msd} MSD · {skill}"),
                ("{wife} on {title}", "{rate} · {msd} MSD · {chartdan}"),
                ("Looking for a PB to beat", "{rating} rating"),
                ("Warming up", "{rating} rating · {dan}"),
            ],
            "{name} · {rating}",
        )),
    ),
    (
        "Skillset training",
        Some((
            [
                ("{skill} practice", "{msd} MSD · {rate} · {keys}"),
                ("{skill}: {wife}", "{msd} MSD · {rate}"),
                ("Picking a {skill} chart", "{msd} MSD"),
                ("Between drills", "{dan}"),
            ],
            "{name} · {dan}",
        )),
    ),
    (
        "Pack tour",
        Some((
            [("{pack}", "{title} · {rate}"), ("{wife} in {pack}", "{title}"), ("Exploring {pack}", "{song}"), ("Between packs", "{custom}")],
            "{name} · {rating}",
        )),
    ),
    (
        "Until failure",
        Some((
            [
                ("Until failure: {title}", "{rate} · {msd} MSD · {chartdan}"),
                ("Survived with {wife}", "{title} · {rate}"),
                ("Picking the next fight", "Me: {dan} · {rating}"),
                ("Catching my breath", "{custom}"),
            ],
            "{name} · until failure",
        )),
    ),
    (
        "Chill",
        Some((
            [("Vibing to {song}", "{rate}"), ("Just finished {title}", ""), ("Browsing {pack}", ""), ("Taking it easy", "{custom}")],
            "comp",
        )),
    ),
    (
        "Random thoughts",
        Some((
            [("{song}", "{rate} · {msd} MSD"), ("{wife} on {title}", "{random}"), ("{random}", "{dan} · {rating}"), ("{random}", "{rating} rating")],
            "{name} · {rating}",
        )),
    ),
    (
        "Streamer",
        Some((
            [
                ("{song}", "{diff} · {rate} · {pack}"),
                ("{wife} on {song}", "{rate} · {diff}"),
                ("Taking requests", "{custom}"),
                ("Live: {custom}", "{rating} rating"),
            ],
            "{name} · {rating} · {dan}",
        )),
    ),
];

const SKILLSETS: [&str; 8] = ["Overall", "Stream", "Jumpstream", "Handstream", "Stamina", "JackSpeed", "Chordjack", "Technical"];

// ---------------------------------------------------------------- settings

fn default_line(context: &str, line: &str) -> &'static str {
    let d = DEFAULTS.iter().find(|d| d.0 == context).unwrap_or(&DEFAULTS[3]);
    if line == "details" {
        d.1
    } else {
        d.2
    }
}

/// DC.template: a context's "details" or "state" template.
pub fn template(cfg: &GameConfig, context: &str, line: &str) -> String {
    cfg.comp_str(&format!("Discord.{context}.{line}")).unwrap_or_else(|| default_line(context, line).to_string())
}

pub fn large_template(cfg: &GameConfig) -> String {
    cfg.comp_str("Discord.largeText").unwrap_or_else(|| DEFAULT_LARGE.to_string())
}

pub fn switch(cfg: &GameConfig, key: &str) -> bool {
    cfg.comp_on(&format!("Discord.{key}"), true)
}

pub fn custom_text(cfg: &GameConfig) -> String {
    cfg.comp_str("Discord.CustomText").unwrap_or_default()
}

pub fn preset_name(cfg: &GameConfig) -> String {
    cfg.comp_str("Discord.Preset").unwrap_or_else(|| "Default".into())
}

/// DC.setTemplate; context "largeText" sets the hover text.
pub fn set_template(cfg: &mut GameConfig, context: &str, line: &str, text: &str) {
    cfg.set_comp("Discord.Preset", "");
    if context == "largeText" {
        cfg.set_comp("Discord.largeText", text);
    } else {
        cfg.set_comp(&format!("Discord.{context}.{line}"), text);
    }
}

pub fn set_switch(cfg: &mut GameConfig, key: &str, on: bool) {
    cfg.set_comp("Discord.Preset", "");
    cfg.set_comp(&format!("Discord.{key}"), if on { "true" } else { "false" });
}

pub fn set_custom_text(cfg: &mut GameConfig, text: &str) {
    cfg.set_comp("Discord.Preset", "");
    cfg.set_comp("Discord.CustomText", text);
}

/// Every template and switch back to compConfig's defaults, custom text kept
/// unless `clear_custom` (DC.reset clears it; presets keep it).
fn write_defaults(cfg: &mut GameConfig, clear_custom: bool) {
    for (c, d, s) in DEFAULTS {
        cfg.set_comp(&format!("Discord.{c}.details"), d);
        cfg.set_comp(&format!("Discord.{c}.state"), s);
    }
    cfg.set_comp("Discord.largeText", DEFAULT_LARGE);
    for (k, _, _) in SWITCHES {
        cfg.set_comp(&format!("Discord.{k}"), "true");
    }
    if clear_custom {
        cfg.set_comp("Discord.CustomText", "");
    }
}

/// Every Discord setting a user preset holds, as `Discord.` override keys.
fn setting_keys() -> Vec<String> {
    let mut k: Vec<String> = vec![];
    for (c, _, _) in DEFAULTS {
        k.push(format!("{c}.details"));
        k.push(format!("{c}.state"));
    }
    k.push("largeText".into());
    k.push("CustomText".into());
    for (s, _, _) in SWITCHES {
        k.push(s.to_string());
    }
    k
}

/// One of the player's own presets: its name and settings (keys of `setting_keys`).
#[derive(Clone, Debug, PartialEq)]
pub struct UserPreset {
    pub name: String,
    pub t: Vec<(String, String)>,
}

/// The player's presets. comp keeps them in Save/comp_settings/
/// compDiscordPresets.lua; the port reads that file (never writes it) and
/// keeps its own list in %LOCALAPPDATA%\etterna-rs\discord_presets.json,
/// which wins once it exists.
fn user_file() -> std::path::PathBuf {
    crate::config::overrides::data_dir().join("discord_presets.json")
}

pub fn user_presets(cfg: &GameConfig) -> Vec<UserPreset> {
    if let Ok(text) = std::fs::read_to_string(user_file()) {
        return parse_user_json(&text);
    }
    let path = cfg.save_dir.join("comp_settings").join("compDiscordPresets.lua");
    std::fs::read_to_string(path).ok().map(|t| parse_user_lua(&t)).unwrap_or_default()
}

fn parse_user_json(text: &str) -> Vec<UserPreset> {
    let Ok(serde_json::Value::Array(list)) = serde_json::from_str::<serde_json::Value>(text) else { return vec![] };
    list.iter()
        .filter_map(|p| {
            let name = p.get("name")?.as_str()?.to_string();
            let t = p.get("t")?.as_object()?.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
            Some(UserPreset { name, t })
        })
        .collect()
}

/// compDiscordPresets.lua: `return {List = {{name = .., t = {gameplay = {details = ..}, ShowMap = true, ..}}, ..}}`
fn parse_user_lua(text: &str) -> Vec<UserPreset> {
    use crate::lua::LuaValue;
    let Some(LuaValue::Table(root)) = crate::lua::parse_return(text) else { return vec![] };
    let Some(LuaValue::Table(list)) = root.get("List") else { return vec![] };
    let mut items: Vec<(f64, &LuaValue)> = list.iter().map(|(k, v)| (k.parse().unwrap_or(f64::MAX), v)).collect();
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    let keys = setting_keys();
    items
        .into_iter()
        .filter_map(|(_, p)| {
            let LuaValue::Table(p) = p else { return None };
            let name = p.get("name")?.as_str()?.to_string();
            let LuaValue::Table(t) = p.get("t")? else { return None };
            let mut out = vec![];
            for k in &keys {
                let v = match k.split_once('.') {
                    Some((c, l)) => match t.get(c) {
                        Some(LuaValue::Table(ct)) => ct.get(l),
                        _ => None,
                    },
                    None => t.get(k.as_str()),
                };
                match v {
                    Some(LuaValue::Str(s)) => out.push((k.clone(), s.clone())),
                    Some(LuaValue::Bool(b)) => out.push((k.clone(), b.to_string())),
                    _ => {}
                }
            }
            Some(UserPreset { name, t: out })
        })
        .collect()
}

fn save_user_presets(list: &[UserPreset]) {
    let json: Vec<serde_json::Value> = list
        .iter()
        .map(|p| {
            let t: serde_json::Map<String, serde_json::Value> = p.t.iter().map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone()))).collect();
            serde_json::json!({ "name": p.name, "t": t })
        })
        .collect();
    let path = user_file();
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(path, serde_json::to_string_pretty(&json).unwrap_or_default());
}

/// DC.allPresets: the built-in names, then the player's own.
pub fn all_preset_names(cfg: &GameConfig) -> Vec<String> {
    PRESETS.iter().map(|p| p.0.to_string()).chain(user_presets(cfg).into_iter().map(|p| p.name)).collect()
}

/// DC.applyPreset: a built-in one replaces the templates and switches and
/// keeps the custom text; one of the player's replaces everything it saved.
pub fn apply_preset(cfg: &mut GameConfig, index: usize) {
    if let Some((name, t)) = PRESETS.get(index) {
        write_defaults(cfg, false);
        if let Some((lines, large)) = t {
            for (i, (d, s)) in lines.iter().enumerate() {
                let c = CONTEXTS[i].0;
                cfg.set_comp(&format!("Discord.{c}.details"), *d);
                cfg.set_comp(&format!("Discord.{c}.state"), *s);
            }
            cfg.set_comp("Discord.largeText", *large);
        }
        cfg.set_comp("Discord.Preset", *name);
        return;
    }
    let Some(p) = user_presets(cfg).into_iter().nth(index - PRESETS.len()) else { return };
    write_defaults(cfg, true);
    for (k, v) in &p.t {
        cfg.set_comp(&format!("Discord.{k}"), v.as_str());
    }
    cfg.set_comp("Discord.Preset", p.name.as_str());
}

/// DC.cyclePreset: step through all presets; `dir` is 1 or -1.
pub fn cycle_preset(cfg: &mut GameConfig, dir: i32) {
    let names = all_preset_names(cfg);
    let n = names.len() as i32;
    let cur = preset_name(cfg);
    let next = match names.iter().position(|p| *p == cur) {
        Some(i) => (i as i32 + dir).rem_euclid(n),
        None => if dir > 0 { 0 } else { n - 1 },
    };
    apply_preset(cfg, next as usize);
}

/// DC.checkPresetName: why a name can't be used (None: it can).
pub fn check_preset_name(name: &str) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Some("Give the preset a name.");
    }
    if name.eq_ignore_ascii_case("custom") || PRESETS.iter().any(|p| p.0.eq_ignore_ascii_case(name)) {
        return Some("That name belongs to a built-in preset.");
    }
    None
}

pub fn is_user_preset(cfg: &GameConfig, name: &str) -> bool {
    !name.is_empty() && user_presets(cfg).iter().any(|p| p.name == name)
}

/// DC.savePreset: the current setup under `name` (same name: replaced).
pub fn save_preset(cfg: &mut GameConfig, name: &str) -> bool {
    let name = name.trim();
    if check_preset_name(name).is_some() {
        return false;
    }
    let t: Vec<(String, String)> = setting_keys()
        .into_iter()
        .map(|k| {
            let v = match k.split_once('.') {
                Some((c, l)) => template(cfg, c, l),
                None if k == "largeText" => large_template(cfg),
                None if k == "CustomText" => custom_text(cfg),
                None => switch(cfg, &k).to_string(),
            };
            (k, v)
        })
        .collect();
    let mut list = user_presets(cfg);
    match list.iter_mut().find(|p| p.name == name) {
        Some(p) => p.t = t,
        None => list.push(UserPreset { name: name.to_string(), t }),
    }
    save_user_presets(&list);
    cfg.set_comp("Discord.Preset", name);
    true
}

/// DC.deletePreset: the current setup stays as it is.
pub fn delete_preset(cfg: &mut GameConfig, name: &str) -> bool {
    let mut list = user_presets(cfg);
    let before = list.len();
    list.retain(|p| p.name != name);
    if list.len() == before {
        return false;
    }
    save_user_presets(&list);
    if preset_name(cfg) == name {
        cfg.set_comp("Discord.Preset", "");
    }
    true
}

// ---------------------------------------------------------------- {random}

const LINES_START: &str = "# comp: random lines for Discord Rich Presence.
# Put {random} in a Discord template (or pick the \"Random thoughts\" preset)
# and comp shows one of these lines, a new one each time you go somewhere
# else (menus, song select, playing, results).
# One line per line. Empty lines and lines starting with # are skipped.
# Discord shows at most 128 characters.

Thinking about going Extraterrestrial
Becoming a better player
Becoming a worse player
Considering unemployment
Who the hell is dan?
Blaming the keyboard
Blaming the chart
Blaming the offset
Fixing my offset for the 40th time
Rate skipping responsibly
Rate skipping irresponsibly
One more song, then sleep
It's 4am and I'm still here
Pretending jacks are fun
Losing to a 0.95x chart
Grinding stamina instead of homework
Hydrating (not really)
Arguing with the judge window
Wondering if an AA is enough
Chasing a 93% like it owes me money
Stretching my wrists between packs
Building character, one miss at a time
Downloading a pack I'll never play
Pressing keys professionally
Reading MSD like a horoscope
Coping with a 1 miss
Looking for the perfect noteskin (again)
Going for AAAA #5 today (I have 0)
Touching grass later
Until failure
";

/// The port's lines file (comp's is Save/comp_discord_lines.txt; the port
/// starts from a copy of it when there is one, else from comp's starter lines).
pub fn lines_file() -> std::path::PathBuf {
    crate::config::overrides::data_dir().join("comp_discord_lines.txt")
}

fn ensure_lines_file(cfg: &GameConfig) {
    let path = lines_file();
    if path.exists() {
        return;
    }
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let comp = cfg.save_dir.join("comp_discord_lines.txt");
    let text = std::fs::read_to_string(comp).unwrap_or_else(|_| LINES_START.to_string());
    let _ = std::fs::write(path, text);
}

/// DC.readLines
pub fn read_lines(cfg: &GameConfig) -> Vec<String> {
    ensure_lines_file(cfg);
    std::fs::read_to_string(lines_file()).map(|t| parse_lines(&t)).unwrap_or_default()
}

fn parse_lines(text: &str) -> Vec<String> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            // Discord's limit; never cut a character in half
            let mut end = l.len().min(128);
            while !l.is_char_boundary(end) {
                end -= 1;
            }
            l[..end].to_string()
        })
        .collect()
}

/// DC.openLinesFile: opens it with whatever opens .txt files.
pub fn open_lines_file(cfg: &GameConfig) -> bool {
    ensure_lines_file(cfg);
    std::process::Command::new("explorer").arg(lines_file()).spawn().is_ok()
}

/// (context, line) picked last
static RANDOM_PICK: Mutex<(Option<&'static str>, Option<String>)> = Mutex::new((None, None));

/// DC.randomLine: a new line each time the situation changes.
fn random_line(cfg: &GameConfig, context: &'static str) -> Option<String> {
    let mut pick = RANDOM_PICK.lock().unwrap_or_else(|e| e.into_inner());
    if pick.0 != Some(context) {
        let lines = read_lines(cfg);
        let line = match lines.len() {
            0 => None,
            1 => Some(lines[0].clone()),
            n => loop {
                let l = &lines[macroquad::rand::gen_range(0, n)];
                if pick.1.as_deref() != Some(l.as_str()) {
                    break Some(l.clone());
                }
            },
        };
        *pick = (Some(context), line);
    }
    pick.1.clone()
}

/// DC.rerollRandom: the next presence picks a new line.
pub fn reroll_random() {
    RANDOM_PICK.lock().unwrap_or_else(|e| e.into_inner()).0 = None;
}

pub fn reset(cfg: &mut GameConfig) {
    write_defaults(cfg, true);
    cfg.set_comp("Discord.Preset", "Default");
}

/// EnableDiscord in Preferences.ini (on unless 0).
pub fn enabled(cfg: &GameConfig) -> bool {
    cfg.prefs.raw.get("EnableDiscord").map(|v| v.trim() != "0").unwrap_or(true)
}

// ---------------------------------------------------------------- facts

/// The chart side of the facts the engine passes to CompDiscordPresence.
#[derive(Clone, Default, PartialEq)]
pub struct ChartFacts {
    pub title: String,
    pub artist: String,
    pub pack: String,
    pub difficulty: String,
    pub chartkey: String,
    pub keys: u32,
    /// MSD at 0.7x..2.0x (library::msd_at); empty when unknown
    pub msd: Vec<[f32; 8]>,
}

impl ChartFacts {
    pub fn of(song: &crate::chart::Song, ci: usize, key: &str, msd: &[[f32; 8]]) -> Self {
        let c = &song.charts[ci];
        ChartFacts {
            title: song.display_title(),
            artist: song.artist.clone(),
            pack: song.dir.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            difficulty: c.difficulty.clone(),
            chartkey: key.to_string(),
            keys: c.columns() as u32,
            msd: msd.to_vec(),
        }
    }

    /// The preview's stand-in when no chart is selected.
    fn example() -> Self {
        let mut msd = vec![[0.0f32; 8]; 14];
        // 24.5 MSD at 1.1x, Stream on top
        msd[4] = [24.5, 24.5, 20.0, 18.0, 21.0, 15.0, 14.0, 19.0];
        ChartFacts {
            title: "Example Song".into(),
            artist: "Some Artist".into(),
            pack: "Example Pack".into(),
            difficulty: "Hard".into(),
            chartkey: String::new(),
            keys: 4,
            msd,
        }
    }
}

/// Everything CompDiscordPresence gets.
#[derive(Clone, Default)]
pub struct Info {
    pub context: &'static str,
    /// the engine's built-in first line, used when the template fills to nothing
    pub details: String,
    pub chart: Option<ChartFacts>,
    pub rate: f32,
    /// Wife3 0..1, results only
    pub wife: Option<f32>,
}

/// Who the player is: the online name and rating while logged in, else the profile's.
static IDENTITY: Mutex<(String, f32)> = Mutex::new((String::new(), 0.0));
/// The chart about to be played, set by song select before gameplay.
static CHART: Mutex<Option<ChartFacts>> = Mutex::new(None);

pub fn set_identity(name: &str, rating: f32) {
    let mut id = IDENTITY.lock().unwrap_or_else(|e| e.into_inner());
    if id.0 != name || id.1 != rating {
        *id = (name.to_string(), rating);
    }
}

pub fn set_chart(c: Option<ChartFacts>) {
    *CHART.lock().unwrap_or_else(|e| e.into_inner()) = c;
}

fn chart() -> Option<ChartFacts> {
    CHART.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// DC.values: token values for the facts.
fn values(cfg: &GameConfig, info: &Info) -> Vec<(&'static str, String)> {
    let mut v: Vec<(&'static str, String)> = vec![];
    if let Some(c) = &info.chart {
        v.push(("title", c.title.clone()));
        v.push(("artist", c.artist.clone()));
        v.push(("song", if c.artist.is_empty() { c.title.clone() } else { format!("{} - {}", c.title, c.artist) }));
        v.push(("pack", c.pack.clone()));
        v.push(("diff", c.difficulty.clone()));
        v.push(("rate", crate::ui::rate_text(info.rate)));
        let msd = crate::library::msd_at(&c.msd, info.rate, 0);
        if msd > 0.0 {
            v.push(("msd", format!("{msd:.2}")));
        }
        let (top, top_v) = (1..8).map(|i| (i, crate::library::msd_at(&c.msd, info.rate, i))).fold((0, -1.0f32), |a, b| if b.1 > a.1 { b } else { a });
        if top_v > 0.0 {
            v.push(("skill", SKILLSETS[top].to_string()));
        }
        if c.keys > 0 {
            v.push(("keys", format!("{}K", c.keys)));
        }
        if c.keys == 4 && !c.chartkey.is_empty() {
            if let Some(cd) = crate::dans::cached(&c.chartkey, info.rate) {
                v.push(("chartdan", format!("{} dan", crate::dans::name(&cd))));
            }
        }
    } else if info.rate > 0.0 {
        v.push(("rate", crate::ui::rate_text(info.rate)));
    }
    if let Some((d, ln)) = crate::dans::player_dan() {
        v.push(("dan", format!("{} dan", crate::dans::name_at(d, ln))));
    }
    let (name, rating) = IDENTITY.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if rating > 0.0 {
        v.push(("rating", format!("{rating:.2}")));
    }
    if let Some(w) = info.wife {
        v.push(("wife", format!("{:.2}%", (w * 10000.0).floor() / 100.0)));
    }
    if !name.is_empty() {
        v.push(("name", name));
    }
    let custom = custom_text(cfg);
    if !custom.is_empty() {
        v.push(("custom", custom));
    }
    if [&template(cfg, info.context, "details"), &template(cfg, info.context, "state"), &large_template(cfg)].iter().any(|t| t.contains("{random}")) {
        if let Some(l) = random_line(cfg, info.context) {
            v.push(("random", l));
        }
    }
    for (key, _, tokens) in SWITCHES {
        if !switch(cfg, key) {
            v.retain(|(t, _)| !tokens.contains(t));
        }
    }
    v.retain(|(_, s)| !s.is_empty());
    v
}

/// DC.fill: empty tokens disappear with their separators.
pub fn fill(template: &str, values: &[(&str, String)]) -> String {
    let trim = |c: char| c.is_whitespace() || matches!(c, '-' | ':' | '|' | '/');
    let mut parts: Vec<String> = vec![];
    for part in template.split(SEP) {
        let (mut tokens, mut missing) = (0, 0);
        let mut text = String::new();
        let mut rest = part;
        while let Some(i) = rest.find('{') {
            text.push_str(&rest[..i]);
            let after = &rest[i + 1..];
            let n = after.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(after.len());
            if n > 0 && after[n..].starts_with('}') {
                tokens += 1;
                match values.iter().find(|(k, _)| *k == &after[..n]) {
                    Some((_, v)) => text.push_str(v),
                    None => missing += 1,
                }
                rest = &after[n + 1..];
            } else {
                text.push('{');
                rest = after;
            }
        }
        text.push_str(rest);
        // a part whose tokens are all empty goes away with its words
        // ("{msd} MSD"); otherwise trim what an empty token left behind
        if !(tokens > 0 && missing == tokens) {
            let t = text.trim_matches(trim);
            if !t.is_empty() {
                parts.push(t.to_string());
            }
        }
    }
    parts.join(SEP)
}

pub struct Built {
    pub details: String,
    pub state: String,
    pub large_text: String,
    pub timer: bool,
}

/// DC.build
pub fn build(cfg: &GameConfig, info: &Info) -> Built {
    let context = if DEFAULTS.iter().any(|d| d.0 == info.context) { info.context } else { "menu" };
    let v = values(cfg, info);
    let mut details = fill(&template(cfg, context, "details"), &v);
    if details.is_empty() {
        details = if info.details.is_empty() { "comp".into() } else { info.details.clone() };
    }
    Built { details, state: fill(&template(cfg, context, "state"), &v), large_text: fill(&large_template(cfg), &v), timer: switch(cfg, "Timer") }
}

/// DC.previewInfo: the selected chart (or an example) in any situation.
pub fn preview_info(context: &'static str, selected: Option<ChartFacts>, rate: f32) -> Info {
    let (chart, rate) = match selected {
        Some(c) => (c, rate),
        None => (ChartFacts::example(), 1.1),
    };
    Info { context, details: String::new(), chart: Some(chart), rate, wife: (context == "results").then_some(0.9612) }
}

// ---------------------------------------------------------------- sending

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// discordFit: Discord wants 2 to 128 characters.
fn fit(s: &str, fallback: &str) -> String {
    let mut s = s.to_string();
    if s.len() > 128 {
        let mut cut = 125;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
        s.push_str("...");
    }
    if s.chars().count() < 2 {
        s = fallback.to_string();
    }
    s
}

#[derive(Clone, PartialEq, Debug)]
struct Activity {
    details: String,
    state: Option<String>,
    large_text: String,
    start: Option<u64>,
    end: Option<u64>,
}

impl Activity {
    fn json(&self) -> serde_json::Value {
        let mut a = serde_json::json!({
            "type": 0,
            "details": self.details,
            "assets": {"large_image": LARGE_IMAGE, "large_text": self.large_text},
        });
        if let Some(s) = &self.state {
            a["state"] = s.clone().into();
        }
        if self.start.is_some() || self.end.is_some() {
            let mut ts = serde_json::Map::new();
            if let Some(s) = self.start {
                ts.insert("start".into(), s.into());
            }
            if let Some(e) = self.end {
                ts.insert("end".into(), e.into());
            }
            a["timestamps"] = ts.into();
        }
        a
    }
}

struct Shared {
    /// what Discord should show; None clears it
    want: Option<Activity>,
    app_id: String,
    running: bool,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { want: None, app_id: String::new(), running: false });
static WAKE: Condvar = Condvar::new();

fn queue(cfg: &GameConfig, a: Option<Activity>) {
    if !enabled(cfg) {
        return;
    }
    let mut sh = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if sh.want == a && sh.running {
        return;
    }
    sh.want = a;
    if !sh.running {
        sh.running = true;
        sh.app_id = cfg.prefs.raw.get("DiscordApplicationId").map(|s| s.trim()).filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())).unwrap_or(COMP_APP_ID).to_string();
        std::thread::Builder::new().name("discord".into()).spawn(worker).ok();
    }
    WAKE.notify_all();
}

/// GameState::updateDiscordPresenceMenu: song select, menus, or the editor's preview.
pub fn menu(cfg: &GameConfig, info: &Info) {
    let b = build(cfg, info);
    // the menus count up from the session's start
    static SESSION: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let start = b.timer.then(|| *SESSION.get_or_init(now_ms));
    let state = (b.state.chars().count() >= 2).then(|| fit(&b.state, ""));
    queue(cfg, Some(Activity { details: fit(&b.details, "In the menus"), state, large_text: fit(&b.large_text, "comp"), start, end: None }));
}

/// ScreenGameplay::TriggerDiscordRPCUpdate: the chart set with `set_chart`,
/// `prefix` "Practicing: "/"Replaying: "/"". `elapsed` real seconds since
/// the play started, `length` its real length.
pub fn playing(cfg: &GameConfig, rate: f32, prefix: &str, elapsed: f32, length: f32) {
    let chart = chart();
    let details = song_line(prefix, chart.as_ref());
    let info = Info { context: "gameplay", details, chart, rate, wife: None };
    let b = build(cfg, &info);
    let start = now_ms().saturating_sub((elapsed.max(0.0) * 1000.0) as u64);
    let end = start + (length.max(0.0) * 1000.0) as u64;
    let (start, end) = if b.timer { (Some(start), Some(end)) } else { (None, None) };
    queue(cfg, Some(Activity { details: fit(&b.details, "Playing"), state: Some(fit(&b.state, "Unknown")), large_text: fit(&b.large_text, "comp"), start, end }));
}

/// ScreenEvaluation::TriggerDiscordRPC: `wife` 0..1 of the play, if scored.
pub fn results(cfg: &GameConfig, rate: f32, wife: Option<f32>) {
    let chart = chart();
    let details = song_line("Results: ", chart.as_ref());
    let info = Info { context: "results", details, chart, rate, wife };
    let b = build(cfg, &info);
    queue(cfg, Some(Activity { details: fit(&b.details, "Playing"), state: Some(fit(&b.state, "Unknown")), large_text: fit(&b.large_text, "comp"), start: None, end: None }));
}

/// GameState::DiscordSongLine
fn song_line(prefix: &str, c: Option<&ChartFacts>) -> String {
    match c {
        None => format!("{prefix}Unknown song"),
        Some(c) if c.artist.is_empty() => format!("{prefix}{}", c.title),
        Some(c) => format!("{prefix}{} - {}", c.title, c.artist),
    }
}

// ---------------------------------------------------------------- IPC

trait Pipe: Read + Write + Send {}
impl<T: Read + Write + Send> Pipe for T {}

fn connect() -> Option<Box<dyn Pipe>> {
    for i in 0..10 {
        #[cfg(windows)]
        {
            if let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")) {
                return Some(Box::new(f));
            }
        }
        #[cfg(unix)]
        {
            let dirs: Vec<String> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().filter_map(|k| std::env::var(k).ok()).chain(["/tmp".to_string()]).collect();
            for d in dirs {
                for sub in ["", "app/com.discordapp.Discord/", "snap.discord/"] {
                    if let Ok(s) = std::os::unix::net::UnixStream::connect(format!("{d}/{sub}discord-ipc-{i}")) {
                        return Some(Box::new(s));
                    }
                }
            }
        }
    }
    None
}

fn send(p: &mut dyn Pipe, op: u32, body: &serde_json::Value) -> std::io::Result<()> {
    let data = body.to_string().into_bytes();
    let mut frame = Vec::with_capacity(8 + data.len());
    frame.extend_from_slice(&op.to_le_bytes());
    frame.extend_from_slice(&(data.len() as u32).to_le_bytes());
    frame.extend_from_slice(&data);
    p.write_all(&frame)?;
    p.flush()
}

/// One frame back: (opcode, JSON).
fn recv(p: &mut dyn Pipe) -> std::io::Result<(u32, serde_json::Value)> {
    let mut head = [0u8; 8];
    p.read_exact(&mut head)?;
    let op = u32::from_le_bytes(head[..4].try_into().unwrap());
    let len = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
    if len > 1 << 20 {
        return Err(std::io::Error::other("frame too large"));
    }
    let mut body = vec![0u8; len];
    p.read_exact(&mut body)?;
    Ok((op, serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null)))
}

fn handshake(app_id: &str) -> Option<Box<dyn Pipe>> {
    let mut p = connect()?;
    send(p.as_mut(), 0, &serde_json::json!({"v": 1, "client_id": app_id})).ok()?;
    let (op, v) = recv(p.as_mut()).ok()?;
    // 1 = FRAME with the READY dispatch; 2 = CLOSE (bad app id and such)
    (op == 1 && v["evt"] == "READY").then_some(p)
}

fn set_activity(p: &mut dyn Pipe, a: Option<&Activity>, nonce: u64) -> std::io::Result<()> {
    let activity = a.map(|a| a.json()).unwrap_or(serde_json::Value::Null);
    let msg = serde_json::json!({"cmd": "SET_ACTIVITY", "args": {"pid": std::process::id(), "activity": activity}, "nonce": nonce.to_string()});
    send(p, 1, &msg)?;
    // the reply (or an error event); a CLOSE frame means the client went away
    let (op, _) = recv(p)?;
    if op == 2 {
        return Err(std::io::Error::other("closed"));
    }
    Ok(())
}

/// Keeps Discord showing `SHARED.want`: connects (retrying every 15 s while
/// Discord isn't running), sends changes at most once a second.
fn worker() {
    let mut pipe: Option<Box<dyn Pipe>> = None;
    let mut sent: Option<Option<Activity>> = None;
    let mut last_try: Option<Instant> = None;
    let mut last_send = Instant::now() - Duration::from_secs(5);
    let mut nonce = 0u64;
    loop {
        let (want, app_id) = {
            let sh = SHARED.lock().unwrap_or_else(|e| e.into_inner());
            let sh = WAKE.wait_timeout(sh, Duration::from_secs(2)).unwrap_or_else(|e| e.into_inner()).0;
            (sh.want.clone(), sh.app_id.clone())
        };
        if pipe.is_none() && last_try.is_none_or(|t| t.elapsed() >= Duration::from_secs(15)) {
            last_try = Some(Instant::now());
            pipe = handshake(&app_id);
            sent = None;
        }
        let Some(p) = pipe.as_mut() else { continue };
        if sent.as_ref() == Some(&want) {
            continue;
        }
        // Discord drops updates that come too fast
        let since = last_send.elapsed();
        if since < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_secs(1) - since);
        }
        let want = SHARED.lock().unwrap_or_else(|e| e.into_inner()).want.clone();
        nonce += 1;
        last_send = Instant::now();
        match set_activity(p.as_mut(), want.as_ref(), nonce) {
            Ok(()) => sent = Some(want),
            Err(_) => {
                pipe = None;
                last_try = Some(Instant::now());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vals(v: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
        v.iter().map(|(k, s)| (*k, s.to_string())).collect()
    }

    #[test]
    fn fill_drops_empty_tokens() {
        let v = vals(&[("rate", "1.1x"), ("skill", "Stream")]);
        assert_eq!(fill("{rate} · {msd} MSD · {chartdan} · {skill}", &v), "1.1x · Stream");
        assert_eq!(fill("Me: {dan}", &v), "");
        assert_eq!(fill("Choosing a song", &v), "Choosing a song");
        assert_eq!(fill("{title} - {artist}", &vals(&[("title", "Song")])), "Song");
        assert_eq!(fill("{nope", &v), "{nope");
        assert_eq!(fill("", &v), "");
    }

    #[test]
    fn fit_limits() {
        assert_eq!(fit("a", "comp"), "comp");
        let long = "é".repeat(100);
        let f = fit(&long, "x");
        assert!(f.len() <= 128 && f.ends_with("..."));
    }

    #[test]
    fn activity_json() {
        let a = Activity { details: "d".into(), state: None, large_text: "comp".into(), start: Some(5), end: None };
        let j = a.json();
        assert_eq!(j["timestamps"]["start"], 5);
        assert!(j.get("state").is_none());
        assert_eq!(j["assets"]["large_image"], LARGE_IMAGE);
    }

    #[test]
    fn lines_skip_comments_and_cut_at_128() {
        let long = "é".repeat(100);
        let l = parse_lines(&format!("\u{feff}# note\r\n\n  one  \r\n#two\n{long}\n"));
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], "one");
        assert!(l[1].len() <= 128 && l[1].chars().all(|c| c == 'é'));
    }

    #[test]
    fn preset_names() {
        assert!(check_preset_name("  ").is_some());
        assert!(check_preset_name("custom").is_some());
        assert!(check_preset_name("random THOUGHTS").is_some());
        assert!(check_preset_name("Mine").is_none());
        assert_eq!(PRESETS.len(), 12);
    }

    #[test]
    fn comp_user_presets() {
        let lua = r#"return {
            List = {
                [1] = {name = "Mine", t = {gameplay = {details = "{title}", state = "x"}, ShowMap = false, CustomText = "hi"}},
                [2] = {name = "Two", t = {largeText = "L"}},
            },
        }"#;
        let p = parse_user_lua(lua);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].name, "Mine");
        assert!(p[0].t.contains(&("gameplay.details".into(), "{title}".into())));
        assert!(p[0].t.contains(&("ShowMap".into(), "false".into())));
        assert!(p[0].t.contains(&("CustomText".into(), "hi".into())));
        assert_eq!(p[1].t, vec![("largeText".to_string(), "L".to_string())]);
    }
}