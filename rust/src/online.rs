//! EtternaOnline client: the same API the C++ DownloadManager talks to
//! (`<BaseOnlineAPIUrl>/api/client/...`), with comp's rules:
//! nothing account-related happens unless `CompOnlineEnabled=1`, and the
//! login is the token comp's theme saved in the profile's playerConfig.lua.
//!
//! Read-only so far: server check, profile (rating, ranks) and chart
//! leaderboards. Score upload needs saved scores with replays and the
//! validation key first.

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Etterna version comp is built on (CMakeLists `project(Etterna VERSION)`);
/// EO checks the client version in the user agent.
pub const CLIENT_VERSION: &str = "0.75.1";
const API_ROOT: &str = "/api/client";

/// A login token. Debug output never shows it.
#[derive(Clone, Default)]
pub struct Secret(String);

impl Secret {
    pub fn new(s: impl Into<String>) -> Self {
        Secret(s.into())
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_empty() { "<empty>" } else { "<token>" })
    }
}

#[derive(Debug, Clone)]
pub struct OnlineConfig {
    /// Preference CompOnlineEnabled (comp is offline by default).
    pub enabled: bool,
    /// Preference BaseOnlineAPIUrl.
    pub base_url: String,
    /// Saved login from playerConfig.lua (UserName, PasswordToken).
    pub user: Option<String>,
    pub token: Option<Secret>,
}

impl OnlineConfig {
    pub fn from_cfg(cfg: &crate::config::GameConfig) -> Self {
        let raw = &cfg.prefs.raw;
        let enabled = raw.get("CompOnlineEnabled").map(|v| v.trim() == "1").unwrap_or(false);
        let mut base_url = raw
            .get("BaseOnlineAPIUrl")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "https://api.etternaonline.com".into());
        if !(base_url.starts_with("https://") || base_url.starts_with("http://")) {
            base_url = format!("https://{base_url}");
        }
        while base_url.ends_with('/') {
            base_url.pop();
        }
        OnlineConfig {
            enabled,
            base_url,
            user: cfg.profile.online_user.clone(),
            token: cfg.profile.online_token.clone(),
        }
    }
}

/// What the JWT says about itself (no signature check: the server does that).
#[derive(Debug, Clone)]
pub struct TokenInfo {
    pub username: String,
    /// Unix seconds; None when the token has no `exp`.
    pub expires: Option<i64>,
}

pub fn decode_token(token: &str) -> Result<TokenInfo> {
    let payload = token.split('.').nth(1).ok_or_else(|| anyhow!("not a JWT"))?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .context("JWT payload is not base64url")?;
    let v: Value = serde_json::from_slice(&bytes).context("JWT payload is not JSON")?;
    let username = v.get("username").and_then(|u| u.as_str()).unwrap_or("error").to_string();
    let expires = v.get("exp").and_then(|e| e.as_i64());
    Ok(TokenInfo { username, expires })
}

pub const SKILLSETS: [&str; 8] = ["overall", "stream", "jumpstream", "handstream", "stamina", "jacks", "chordjacks", "technical"];

#[derive(Debug, Clone, Default)]
pub struct UserInfo {
    pub username: String,
    pub country: String,
    pub avatar: String,
    /// Same order as SKILLSETS.
    pub ratings: [f32; 8],
    pub ranks: [i64; 8],
}

/// What EtternaOnline said to an uploaded score.
#[derive(Debug, Clone, PartialEq)]
pub enum UploadOutcome {
    /// taken; the player's ratings after it (SKILLSETS order)
    Uploaded { ratings: [f32; 8] },
    /// the chart isn't ranked (404, or 422 "not ranked")
    Unranked,
    /// 422 with the server's reasons
    Rejected(String),
}

#[derive(Debug, Clone, Default)]
pub struct OnlineScore {
    pub username: String,
    pub country: String,
    pub player_rating: f32,
    /// 0..1, like Etterna's wife percent.
    pub wife: f32,
    pub rate: f32,
    pub overall: f32,
    pub modifiers: String,
    pub datetime: String,
    pub tns: [i64; 6],
    pub max_combo: i64,
}

pub struct Client {
    pub cfg: OnlineConfig,
    agent: ureq::Agent,
    user_agent: String,
}

fn f32_of(v: &Value, k: &str) -> f32 {
    match v.get(k) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) as f32,
        Some(Value::String(s)) => s.parse().unwrap_or(0.0),
        _ => 0.0,
    }
}
fn i64_of(v: &Value, k: &str) -> i64 {
    match v.get(k) {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}
fn str_of(v: &Value, k: &str) -> String {
    v.get(k).and_then(|s| s.as_str()).unwrap_or("").to_string()
}

impl Client {
    pub fn new(cfg: OnlineConfig) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build();
        Client { cfg, agent, user_agent: format!("Etterna/{CLIENT_VERSION} (etterna-rs)") }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{API_ROOT}{path}", self.cfg.base_url)
    }

    /// GET `path`; Ok(None) on 404. Sends the token when `auth`.
    fn get(&self, path: &str, query: &[(&str, &str)], auth: bool) -> Result<Option<Value>> {
        let mut req = self
            .agent
            .get(&self.url(path))
            .set("User-Agent", &self.user_agent)
            .set("Accept", "application/json");
        for (k, v) in query {
            req = req.query(k, v);
        }
        if auth {
            let token = self.token()?;
            req = req.set("Authorization", &format!("Bearer {}", token.expose()));
        }
        match req.call() {
            Ok(resp) => Ok(Some(resp.into_json().context("response is not JSON")?)),
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(ureq::Error::Status(401, _)) => bail!("login expired or rejected (401): log in again in comp"),
            Err(ureq::Error::Status(403, _)) => bail!("forbidden (403): banned, or the API is refusing traffic"),
            Err(ureq::Error::Status(429, _)) => bail!("rate limited (429)"),
            Err(ureq::Error::Status(code, _)) => bail!("HTTP {code} from {path}"),
            Err(e) => Err(anyhow!(e).context(format!("requesting {}", self.cfg.base_url))),
        }
    }

    /// DownloadManager::UploadScore: POST /scores with `body` already
    /// zlib-compressed and base64'd (Content-Encoding: deflate).
    pub fn post_score(&self, body: &str) -> Result<UploadOutcome> {
        let token = self.token()?;
        let req = self
            .agent
            .post(&self.url("/scores"))
            .set("User-Agent", &self.user_agent)
            .set("Authorization", &format!("Bearer {}", token.expose()))
            .set("Accept", "application/json")
            .set("Content-Type", "application/json")
            .set("Content-Encoding", "deflate")
            .timeout(Duration::from_secs(120));
        let json = |r: ureq::Response| -> Value { r.into_string().ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null) };
        match req.send_string(body) {
            Ok(resp) => {
                let v = json(resp);
                let d = &v["data"];
                let get = |k: &str| d[k].as_f64().unwrap_or(0.0) as f32;
                // same order as SKILLSETS
                let ratings = ["overall", "stream", "jumpstream", "handstream", "stamina", "jacks", "chordjacks", "technical"].map(get);
                Ok(UploadOutcome::Uploaded { ratings })
            }
            Err(ureq::Error::Status(422, resp)) => {
                let v = json(resp);
                let reasons = match &v["data"]["errors"] {
                    Value::Null => v.to_string(),
                    e => e.to_string(),
                };
                if reasons.contains("not ranked") {
                    Ok(UploadOutcome::Unranked)
                } else {
                    Ok(UploadOutcome::Rejected(reasons))
                }
            }
            Err(ureq::Error::Status(404, _)) => Ok(UploadOutcome::Unranked),
            Err(ureq::Error::Status(401, _)) => bail!("login expired or rejected (401): log in again in comp"),
            Err(ureq::Error::Status(429, _)) => bail!("rate limited (429)"),
            Err(ureq::Error::Status(code, _)) => bail!("HTTP {code} from /scores"),
            Err(e) => Err(anyhow!(e).context(format!("requesting {}", self.cfg.base_url))),
        }
    }

    fn token(&self) -> Result<&Secret> {
        if !self.cfg.enabled {
            bail!("Etterna Online is off (CompOnlineEnabled=0)");
        }
        self.cfg
            .token
            .as_ref()
            .filter(|t| !t.expose().is_empty())
            .ok_or_else(|| anyhow!("no saved login: log in once in comp (Ctrl+L)"))
    }

    /// The account the saved token belongs to.
    pub fn session(&self) -> Result<TokenInfo> {
        decode_token(self.token()?.expose())
    }

    /// GET /settings/version (no account): is the server up, and which
    /// game version does it want.
    pub fn server_version(&self) -> Result<String> {
        let v = self.get("/settings/version", &[], false)?.ok_or_else(|| anyhow!("version endpoint 404"))?;
        Ok(v.get("game_version").and_then(|g| g.as_str()).unwrap_or("?").to_string())
    }

    /// GET /users/{name} (RefreshUserData).
    pub fn user(&self, name: &str) -> Result<Option<UserInfo>> {
        let Some(v) = self.get(&format!("/users/{name}"), &[], true)? else { return Ok(None) };
        let d = v.get("data").ok_or_else(|| anyhow!("user response has no data"))?;
        let mut u = UserInfo {
            username: str_of(d, "username"),
            country: str_of(d, "country"),
            avatar: str_of(d, "avatar"),
            ..Default::default()
        };
        if u.username.is_empty() {
            u.username = name.to_string();
        }
        for (i, ss) in SKILLSETS.iter().enumerate() {
            u.ratings[i] = f32_of(d, ss);
        }
        u.ranks[0] = i64_of(d, "rank");
        if let Some(r) = d.get("skillset_ranks") {
            for (i, ss) in SKILLSETS.iter().enumerate().skip(1) {
                u.ranks[i] = i64_of(r, ss);
            }
        }
        Ok(Some(u))
    }

    /// GET /charts/{key}/scores. Ok(None) = chart is unranked.
    pub fn chart_leaderboard(&self, chartkey: &str) -> Result<Option<Vec<OnlineScore>>> {
        let Some(v) = self.get(&format!("/charts/{chartkey}/scores"), &[("limit", "999999")], true)? else {
            return Ok(None);
        };
        let data = v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
        let mut out: Vec<OnlineScore> = data
            .iter()
            .map(|s| {
                let user = s.get("user").cloned().unwrap_or(Value::Null);
                OnlineScore {
                    username: str_of(&user, "username"),
                    country: str_of(&user, "country"),
                    player_rating: f32_of(&user, "overall"),
                    wife: f32_of(s, "wife") / 100.0,
                    rate: f32_of(s, "rate"),
                    overall: f32_of(s, "overall"),
                    modifiers: str_of(s, "modifiers"),
                    datetime: str_of(s, "datetime"),
                    tns: ["marvelous", "perfect", "great", "good", "bad", "miss"].map(|k| i64_of(s, k)),
                    max_combo: i64_of(s, "combo"),
                }
            })
            .collect();
        out.sort_by(|a, b| b.overall.partial_cmp(&a.overall).unwrap_or(std::cmp::Ordering::Equal));
        Ok(Some(out))
    }
}

// ---------------------------------------------------------------------------
// Background use from the menus: requests run on threads, the UI polls.

#[derive(Debug, Clone, Default)]
pub enum Fetch<T> {
    #[default]
    Idle,
    Loading,
    Done(T),
    Failed(String),
}

#[derive(Debug, Default)]
pub struct OnlineState {
    pub server: Fetch<String>,
    pub session: Option<TokenInfo>,
    pub user: Fetch<Option<UserInfo>>,
    /// chartkey -> leaderboard (None inside = unranked)
    pub boards: std::collections::HashMap<String, Fetch<Option<Vec<OnlineScore>>>>,
}

#[derive(Clone)]
pub struct Online {
    client: Arc<Client>,
    pub state: Arc<Mutex<OnlineState>>,
}

impl Online {
    pub fn new(cfg: OnlineConfig) -> Self {
        Online { client: Arc::new(Client::new(cfg)), state: Arc::new(Mutex::new(OnlineState::default())) }
    }

    pub fn cfg(&self) -> &OnlineConfig {
        &self.client.cfg
    }

    /// Check the server; with Etterna Online on and a saved login, load
    /// the profile too (what comp does on login).
    pub fn start(&self) {
        {
            let mut st = self.state.lock().unwrap();
            st.server = Fetch::Loading;
            st.session = self.client.session().ok();
            if st.session.is_some() {
                st.user = Fetch::Loading;
            }
        }
        let (c, s) = (self.client.clone(), self.state.clone());
        std::thread::spawn(move || {
            let r = c.server_version();
            s.lock().unwrap().server = match r {
                Ok(v) => Fetch::Done(v),
                Err(e) => Fetch::Failed(format!("{e:#}")),
            };
            let Ok(sess) = c.session() else { return };
            let r = c.user(&sess.username);
            s.lock().unwrap().user = match r {
                Ok(u) => Fetch::Done(u),
                Err(e) => Fetch::Failed(format!("{e:#}")),
            };
        });
    }

    pub fn logged_in(&self) -> bool {
        self.state.lock().unwrap().session.is_some()
    }

    /// Take up the saved login without asking the server (online off: false).
    pub fn resume_session(&self) -> bool {
        let s = if self.client.cfg.enabled { self.client.session().ok() } else { None };
        let ok = s.is_some();
        self.state.lock().unwrap().session = s;
        ok
    }

    /// A chart's leaderboard once it has arrived (None: not yet, or unranked).
    pub fn board(&self, chartkey: &str) -> Option<Vec<OnlineScore>> {
        match self.state.lock().unwrap().boards.get(chartkey) {
            Some(Fetch::Done(b)) => b.clone(),
            _ => None,
        }
    }

    /// The board was asked for and won't come.
    pub fn board_failed(&self, chartkey: &str) -> bool {
        matches!(self.state.lock().unwrap().boards.get(chartkey), Some(Fetch::Failed(_) | Fetch::Done(None)))
    }

    /// Ask for a chart's leaderboard unless it is cached or on its way.
    pub fn request_board(&self, chartkey: &str) {
        if !self.logged_in() {
            return;
        }
        {
            let mut st = self.state.lock().unwrap();
            if matches!(st.boards.get(chartkey), Some(Fetch::Loading | Fetch::Done(_))) {
                return;
            }
            st.boards.insert(chartkey.to_string(), Fetch::Loading);
        }
        let (c, s, ck) = (self.client.clone(), self.state.clone(), chartkey.to_string());
        std::thread::spawn(move || {
            let r = c.chart_leaderboard(&ck);
            s.lock().unwrap().boards.insert(
                ck,
                match r {
                    Ok(b) => Fetch::Done(b),
                    Err(e) => Fetch::Failed(format!("{e:#}")),
                },
            );
        });
    }

    /// One status line for the menus.
    pub fn status_line(&self) -> String {
        let st = self.state.lock().unwrap();
        let server = match &st.server {
            Fetch::Idle => "not checked".to_string(),
            Fetch::Loading => "checking…".to_string(),
            Fetch::Done(v) => format!("up (game {v})"),
            Fetch::Failed(e) => format!("unreachable: {e}"),
        };
        let host = self.client.cfg.base_url.trim_start_matches("https://").trim_start_matches("http://");
        if !self.client.cfg.enabled {
            return format!("Etterna Online off  ·  {host} {server}");
        }
        let acct = match (&st.session, &st.user) {
            (None, _) => "not logged in".to_string(),
            (Some(s), Fetch::Done(Some(u))) if u.ranks[0] > 0 => format!("{}  #{}  {:.2}", s.username, u.ranks[0], u.ratings[0]),
            (Some(s), Fetch::Failed(e)) => format!("{}  ({e})", s.username),
            (Some(s), _) => s.username.clone(),
        };
        format!("online · {acct}  ·  {host} {server}")
    }
}

// ---------------------------------------------------------------------------
// Player lookup (comp's CompOnline.cpp: CompEOLookup / CompEOStatus): a
// player's valid scores from EtternaOnline's public API, best first. No
// account involved, so it works with Etterna Online off, as in comp.

/// One score from the public list.
#[derive(Debug, Clone, Default)]
pub struct EoScore {
    pub chartkey: String,
    pub song: String,
    pub artist: String,
    pub difficulty: String,
    pub date: String,
    pub judge: String,
    pub rate: f32,
    /// 0..1
    pub wife: f32,
    /// the chart's overall MSD at 1.0x
    pub msd: f32,
    pub keys: i32,
    pub valid: bool,
    pub cc: bool,
    /// SKILLSETS order
    pub ssr: [f32; 8],
}

#[derive(Debug, Clone, Default)]
pub struct LookupStatus {
    /// bumps with every lookup started
    pub generation: u64,
    pub running: bool,
    pub done: bool,
    pub error: String,
    pub pages: u32,
    pub last_page: u32,
    pub username: String,
    pub rating: f32,
    pub country: String,
    pub avatar: String,
    pub scores: Vec<EoScore>,
}

#[derive(Clone, Default)]
pub struct PlayerLookup {
    pub state: Arc<Mutex<LookupStatus>>,
}

/// Percent-encode a path segment.
fn encode_segment(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

impl PlayerLookup {
    /// Start looking `name` up on a thread; false when the name is empty.
    pub fn start(&self, name: &str) -> bool {
        let user = name.trim().to_string();
        if user.is_empty() {
            return false;
        }
        let gen = {
            let mut st = self.state.lock().unwrap();
            *st = LookupStatus { generation: st.generation + 1, running: true, username: user.clone(), ..Default::default() };
            st.generation
        };
        let state = self.state.clone();
        std::thread::spawn(move || lookup_fetch(state, user, gen));
        true
    }
}

fn lookup_fetch(state: Arc<Mutex<LookupStatus>>, username: String, gen: u64) {
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout(Duration::from_secs(30)).build();
    let user = encode_segment(&username);
    let mut scores = Vec::new();
    let (mut error, mut country, mut avatar, mut rating) = (String::new(), String::new(), String::new(), 0.0f32);
    // valid scores, best first; 40 pages of 100 is plenty for a dan
    let mut last_page = 1u32;
    let mut page = 1u32;
    while page <= last_page && page <= 40 {
        {
            let mut st = state.lock().unwrap();
            if st.generation != gen {
                return; // a newer lookup started
            }
            st.pages = page - 1;
            st.last_page = last_page.min(40);
        }
        let url = format!("https://api.etternaonline.com/api/users/{user}/scores?page={page}&limit=100&sort=-overall&filter%5Bvalid%5D=1");
        let resp = agent.get(&url).set("Accept", "application/json").set("User-Agent", "comp (Etterna-based game)").call();
        let body: Value = match resp {
            Ok(r) => match r.into_json() {
                Ok(v) => v,
                Err(_) => {
                    error = "EtternaOnline sent something unexpected".into();
                    break;
                }
            },
            Err(ureq::Error::Status(404, _)) => {
                error = format!("No player called {username} on EtternaOnline");
                break;
            }
            Err(ureq::Error::Status(code, _)) => {
                error = format!("EtternaOnline answered {code}");
                break;
            }
            Err(e) => {
                error = format!("Couldn't reach EtternaOnline: {e}");
                break;
            }
        };
        let Some(data) = body.get("data").and_then(|d| d.as_array()) else {
            error = "EtternaOnline sent something unexpected".into();
            break;
        };
        if let Some(meta) = body.get("meta") {
            last_page = i64_of(meta, "last_page").max(0) as u32;
        }
        for s in data {
            let mut e = EoScore {
                rate: f32_of(s, "rate"),
                wife: f32_of(s, "wife") / 100.0,
                valid: s.get("valid").and_then(|v| v.as_bool()).unwrap_or(false),
                cc: s.get("chord_cohesion").and_then(|v| v.as_bool()).unwrap_or(false),
                judge: str_of(s, "judge"),
                date: str_of(s, "datetime"),
                ..Default::default()
            };
            for (i, k) in SKILLSETS.iter().enumerate() {
                e.ssr[i] = f32_of(s, k);
            }
            if let Some(c) = s.get("chart").filter(|c| c.is_object()) {
                e.chartkey = str_of(c, "key");
                e.keys = i64_of(c, "keys") as i32;
                e.msd = f32_of(c, "overall");
                e.difficulty = str_of(c, "difficulty");
            }
            if let Some(sg) = s.get("song").filter(|c| c.is_object()) {
                e.song = str_of(sg, "name");
                e.artist = str_of(sg, "artist");
            }
            if let Some(u) = s.get("user").filter(|c| c.is_object()) {
                if rating == 0.0 {
                    rating = f32_of(u, "overall");
                    country = str_of(u, "country");
                    avatar = str_of(u, "avatar_thumb");
                }
            }
            if !e.chartkey.is_empty() {
                scores.push(e);
            }
        }
        page += 1;
    }
    let mut st = state.lock().unwrap();
    if st.generation != gen {
        return;
    }
    st.running = false;
    st.done = true;
    st.error = error;
    st.scores = scores;
    st.rating = rating;
    st.country = country;
    st.avatar = avatar;
    st.pages = st.last_page;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_path_segment() {
        assert_eq!(encode_segment("a b/ç"), "a%20b%2F%C3%A7");
    }

    #[test]
    fn decodes_jwt_payload() {
        // header.payload.signature with payload {"username":"frog","exp":2000000000}
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"username":"frog","exp":2000000000}"#);
        let t = decode_token(&format!("eyJhbGciOiJIUzI1NiJ9.{payload}.sig")).unwrap();
        assert_eq!(t.username, "frog");
        assert_eq!(t.expires, Some(2_000_000_000));
        assert!(decode_token("garbage").is_err());
    }

    #[test]
    fn secret_debug_is_redacted() {
        assert_eq!(format!("{:?}", Secret::new("abc.def.ghi")), "<token>");
    }
}
