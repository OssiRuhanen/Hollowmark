//! Direct calls to the Codex backend on a ChatGPT subscription.
//!
//! Tokens come from hollowmark's own store (~/.config/hollowmark/codex-auth.json,
//! made by `hollowmark login`), refreshed under a file lock because refresh
//! tokens are single use. Without it, a still-valid access token from
//! ~/.codex/auth.json is borrowed read-only and never refreshed: that store
//! belongs to the Codex CLI.

use base64::Engine;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ISSUER: &str = "https://auth.openai.com";
const CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
const RESPONSES: &str = "https://chatgpt.com/backend-api/codex/responses";
/// Refresh this many seconds before the access token expires.
const MARGIN: u64 = 300;

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}

pub fn store_path() -> PathBuf {
    home().join(".config/hollowmark/codex-auth.json")
}

fn claims(token: &str) -> Value {
    token
        .split('.')
        .nth(1)
        .and_then(|p| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(p.trim_end_matches('=')).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}

fn expires(token: &str) -> u64 {
    claims(token)["exp"].as_u64().unwrap_or(0)
}

fn agent() -> ureq::Agent {
    // A stalled stream is cut and retried rather than waited out.
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(60)).timeout(Duration::from_secs(150)).build()
}

fn write_store(v: &Value) -> anyhow::Result<()> {
    let path = store_path();
    std::fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Access token from our own store, refreshing it if it is about to expire.
/// The lock file makes concurrent runs take turns, so a rotated refresh
/// token is never sent twice.
fn own_token(agent: &ureq::Agent) -> anyhow::Result<String> {
    let path = store_path();
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path.with_extension("lock"))?;
    lock.lock()?;
    let mut store: Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    let access = store["access_token"].as_str().unwrap_or("").to_string();
    if expires(&access) > now() + MARGIN {
        return Ok(access);
    }
    let refresh = store["refresh_token"].as_str().ok_or_else(|| anyhow::anyhow!("store has no refresh_token; run `hollowmark login`"))?.to_string();
    let resp = agent
        .post(&format!("{ISSUER}/oauth/token"))
        .send_form(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", CLIENT_ID)]);
    let body: Value = match resp {
        Ok(r) => r.into_json()?,
        Err(ureq::Error::Status(code, r)) => anyhow::bail!("token refresh {code}: {}; run `hollowmark login`", r.into_string().unwrap_or_default().chars().take(300).collect::<String>()),
        Err(e) => anyhow::bail!("token refresh: {e}"),
    };
    let access = body["access_token"].as_str().ok_or_else(|| anyhow::anyhow!("refresh gave no access_token"))?.to_string();
    store["access_token"] = json!(access);
    if let Some(r) = body["refresh_token"].as_str() {
        store["refresh_token"] = json!(r);
    }
    if let Some(i) = body["id_token"].as_str() {
        store["id_token"] = json!(i);
    }
    store["last_refresh"] = json!(now());
    write_store(&store)?;
    Ok(access)
}

/// Borrow the Codex CLI's access token while it is valid. Never refreshed here.
fn cli_token() -> anyhow::Result<String> {
    let v: Value = serde_json::from_slice(&std::fs::read(home().join(".codex/auth.json"))?)?;
    let access = v["tokens"]["access_token"].as_str().unwrap_or("").to_string();
    if expires(&access) <= now() + 60 {
        anyhow::bail!("no valid token; run `hollowmark login`");
    }
    Ok(access)
}

/// One-time device-code login that gives hollowmark its own token family.
pub fn login() -> anyhow::Result<()> {
    let agent = agent();
    let dev: Value = agent.post(&format!("{ISSUER}/api/accounts/deviceauth/usercode")).send_json(json!({"client_id": CLIENT_ID}))?.into_json()?;
    let (id, code) = (dev["device_auth_id"].as_str().unwrap_or(""), dev["user_code"].as_str().unwrap_or(""));
    if id.is_empty() || code.is_empty() {
        anyhow::bail!("device code response missing fields: {dev}");
    }
    let interval = dev["interval"].as_u64().or_else(|| dev["interval"].as_str().and_then(|s| s.parse().ok())).unwrap_or(5).max(3);
    println!("Open {ISSUER}/codex/device and enter the code:\n\n    {code}\n\nWaiting for sign-in...");
    let start = now();
    let grant: Value = loop {
        if now() - start > 15 * 60 {
            anyhow::bail!("sign-in timed out");
        }
        std::thread::sleep(Duration::from_secs(interval));
        match agent.post(&format!("{ISSUER}/api/accounts/deviceauth/token")).send_json(json!({"device_auth_id": id, "user_code": code})) {
            Ok(r) => break r.into_json()?,
            Err(ureq::Error::Status(403 | 404, _)) => continue,
            Err(ureq::Error::Status(c, r)) => anyhow::bail!("device auth poll {c}: {}", r.into_string().unwrap_or_default()),
            Err(e) => eprintln!("network blip while waiting: {e}"),
        }
    };
    let tokens: Value = agent
        .post(&format!("{ISSUER}/oauth/token"))
        .send_form(&[
            ("grant_type", "authorization_code"),
            ("code", grant["authorization_code"].as_str().unwrap_or("")),
            ("redirect_uri", &format!("{ISSUER}/deviceauth/callback")),
            ("client_id", CLIENT_ID),
            ("code_verifier", grant["code_verifier"].as_str().unwrap_or("")),
        ])?
        .into_json()?;
    if tokens["access_token"].as_str().is_none() || tokens["refresh_token"].as_str().is_none() {
        anyhow::bail!("token exchange returned no tokens");
    }
    write_store(&json!({
        "access_token": tokens["access_token"], "refresh_token": tokens["refresh_token"],
        "id_token": tokens["id_token"], "last_refresh": now(),
    }))?;
    println!("Logged in. Token stored at {}.", store_path().display());
    Ok(())
}

pub struct Codex {
    agent: ureq::Agent,
    token: Mutex<Option<String>>,
    /// Optional service tier ("priority" is Codex's Fast mode).
    pub tier: Option<String>,
    /// Per model: input, cached input, output and reasoning tokens.
    usage: Mutex<BTreeMap<String, [u64; 4]>>,
    /// The weekly limit's last used percent and each model's tokens since it last rose.
    step: Mutex<(u64, BTreeMap<String, [u64; 4]>)>,
}

/// Where each rise of the weekly limit is written with the tokens spent since the last
/// (set by `run`): which of day and night eats the user's week is told nowhere else (Oct 27 2026).
pub static LIMITS: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// The weekly limit as last told: used percent, when it resets (unix seconds) and its window in seconds.
pub static WEEK: Mutex<Option<(f64, u64, u64)>> = Mutex::new(None);

/// Last account reading before a request. Some plans have a shorter primary window.
pub fn weekly_usage() -> Option<Value> {
    let (used, reset_at, window) = (*WEEK.lock().unwrap())?;
    (window == 7 * 86400).then(|| json!({"used_percent": used, "reset_at": reset_at}))
}

/// Whether a limit is spent faster than its window passes: more used than the share of the window gone.
pub fn ahead(used: f64, reset_at: u64, window: u64, now: u64) -> bool {
    window > 0 && used > 100.0 * (1.0 - reset_at.saturating_sub(now) as f64 / window as f64)
}

/// The Codex week runs ahead of its pace (the user, Oct 31 2026: keep what is left for the nights).
pub fn week_ahead() -> bool {
    WEEK.lock().unwrap().is_some_and(|(u, r, w)| ahead(u, r, w, now()))
}

impl Codex {
    pub fn new(tier: Option<String>) -> Self {
        Codex { agent: agent(), token: Mutex::new(None), tier, usage: Mutex::default(), step: Mutex::default() }
    }

    /// A response tells the weekly limit as used before it: a rise closes a step.
    fn limit(&self, used: Option<&str>) {
        let (Some(path), Some(pct)) = (LIMITS.get(), used.and_then(|u| u.trim().parse::<u64>().ok())) else { return };
        let mut step = self.step.lock().unwrap();
        if pct > step.0 && step.0 > 0 {
            let tokens: BTreeMap<_, _> = step.1.iter().map(|(m, t)| (m, json!({"input": t[0], "cached": t[1], "output": t[2], "reasoning": t[3]}))).collect();
            let line = json!({"t": now(), "from": step.0, "to": pct, "tokens": tokens});
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{line}");
            }
        }
        if pct != step.0 {
            *step = (pct, BTreeMap::new());
        }
    }

    fn access_token(&self) -> anyhow::Result<String> {
        let mut cached = self.token.lock().unwrap();
        if let Some(t) = cached.as_ref().filter(|t| expires(t) > now() + MARGIN) {
            return Ok(t.clone());
        }
        let t = if store_path().exists() { own_token(&self.agent)? } else { cli_token()? };
        *cached = Some(t.clone());
        Ok(t)
    }

    fn post(&self, body: &Value, timeout: Duration) -> Result<String, (bool, String)> {
        let token = self.access_token().map_err(|e| (false, e.to_string()))?;
        let auth = &claims(&token)["https://api.openai.com/auth"];
        let mut req = self
            .agent
            .post(RESPONSES)
            .timeout(timeout)
            .set("Authorization", &format!("Bearer {token}"))
            .set("Accept", "text/event-stream")
            .set("originator", "hollowmark")
            .set("User-Agent", concat!("hollowmark/", env!("CARGO_PKG_VERSION")));
        // The Codex service routes its prompt cache by session as well as by key.
        if let Some(k) = body["prompt_cache_key"].as_str() {
            req = req.set("session_id", k);
        }
        if let Some(a) = auth["chatgpt_account_id"].as_str() {
            req = req.set("ChatGPT-Account-ID", a);
        }
        if let Some(r) = auth["chatgpt_data_residency"].as_str().or(auth["chatgpt_compute_residency"].as_str()) {
            req = req.set("x-openai-internal-codex-residency", r);
        }
        let resp = match req.send_json(body) {
            Ok(r) => {
                self.limit(r.header("x-codex-primary-used-percent"));
                let h = |k: &str| r.header(k).and_then(|v| v.trim().parse::<f64>().ok());
                if let (Some(u), Some(at), Some(min)) = (h("x-codex-primary-used-percent"), h("x-codex-primary-reset-at"), h("x-codex-primary-window-minutes")) {
                    *WEEK.lock().unwrap() = Some((u, at as u64, min as u64 * 60));
                }
                r
            }
            Err(ureq::Error::Status(code, r)) => {
                if code == 401 {
                    *self.token.lock().unwrap() = None;
                }
                let retry = code == 401 || code == 429 || code >= 500;
                return Err((retry, format!("HTTP {code}: {}", r.into_string().unwrap_or_default().chars().take(300).collect::<String>())));
            }
            Err(e) => return Err((true, e.to_string())),
        };
        let mut out = String::new();
        for line in std::io::BufReader::new(resp.into_reader()).lines() {
            let line = line.map_err(|e| (true, format!("stream: {e}")))?;
            let Some(data) = line.strip_prefix("data: ") else { continue };
            let Ok(ev) = serde_json::from_str::<Value>(data) else { continue };
            match ev["type"].as_str().unwrap_or("") {
                "response.output_text.delta" => out.push_str(ev["delta"].as_str().unwrap_or("")),
                "response.failed" | "error" => {
                    let text: String = ev.to_string().chars().take(300).collect();
                    // A prompt the usage filter flags fails the same way every
                    // time: one character's turn lost, not the service down.
                    if [&ev["error"]["code"], &ev["response"]["error"]["code"]].iter().any(|c| c.as_str() == Some("invalid_prompt")) {
                        return Err((false, format!("refused: {text}")));
                    }
                    return Err((true, format!("stream error: {text}")));
                }
                // Cut off (a token limit): a partial reply went on as whole and ran with empty args.
                "response.incomplete" => return Err((false, format!("incomplete: {}", ev["response"]["incomplete_details"]))),
                "response.completed" => {
                    let u = &ev["response"]["usage"];
                    let n = |v: &Value| v.as_u64().unwrap_or(0);
                    let mut usage = self.usage.lock().unwrap();
                    let t = usage.entry(body["model"].as_str().unwrap_or("").to_string()).or_default();
                    let got = [&u["input_tokens"], &u["input_tokens_details"]["cached_tokens"], &u["output_tokens"], &u["output_tokens_details"]["reasoning_tokens"]].map(n);
                    for (t, v) in t.iter_mut().zip(got) {
                        *t += v;
                    }
                    let mut step = self.step.lock().unwrap();
                    for (t, v) in step.1.entry(body["model"].as_str().unwrap_or("").to_string()).or_default().iter_mut().zip(got) {
                        *t += v;
                    }
                    return Ok(out);
                }
                _ => {}
            }
        }
        Err((true, "stream ended before the reply was complete".into()))
    }
}

impl crate::brain::Call for Codex {
    fn call(&self, model: &str, reasoning: &str, key: &str, system: &str, prompt: &str) -> anyhow::Result<String> {
        let mut body = json!({
            "model": model, "instructions": system, "store": false, "stream": true,
            "prompt_cache_key": format!("hollowmark-{key}"),
            "input": [{"role": "user", "content": [{"type": "input_text", "text": prompt}]}],
            "reasoning": {"effort": reasoning},
        });
        if let Some(t) = &self.tier {
            body["service_tier"] = json!(t);
        }
        let mut last = String::new();
        // Even at low effort a full night took 40s in the lab. Keep the short
        // timeout for day calls so a stalled stream doesn't hold up the tick.
        let quick = reasoning == "low" && !system.starts_with(crate::view::NIGHT_SYSTEM);
        let timeout = Duration::from_secs(if quick { 45 } else if reasoning == "high" { 900 } else { 150 });
        let budget = Duration::from_secs(if quick { 90 } else { 300 });
        let t0 = std::time::Instant::now();
        for attempt in 0..4u32 {
            if attempt > 0 && t0.elapsed() > budget {
                break;
            }
            if attempt > 0 {
                // A rate limit wants longer than a hiccup: session 476 ended on HTTP 429
                // after 2+4+8 s while labs shared the quota.
                let base = if last.starts_with("HTTP 429") { 15 } else { 1 };
                std::thread::sleep(Duration::from_secs(base * 2u64.pow(attempt)));
            }
            match self.post(&body, timeout) {
                Ok(text) => return Ok(text),
                Err((retry, e)) => {
                    // One character's turn lost, not the service down.
                    if e.starts_with("refused") || e.starts_with("incomplete") {
                        anyhow::bail!("codex {e}");
                    }
                    last = e;
                    if !retry {
                        break;
                    }
                }
            }
        }
        Err(crate::brain::ServiceDown(format!("codex failed: {last}")).into())
    }
    fn usage(&self) -> Value {
        let usage = self.usage.lock().unwrap();
        usage.iter().map(|(m, t)| (m.clone(), json!({"input": t[0], "cached": t[1], "output": t[2], "reasoning": t[3]}))).collect()
    }
}

#[cfg(test)]
mod tests {
    // Rule: the days leave Codex only while its week is spent faster than it passes.
    #[test]
    fn the_week_is_ahead_when_more_is_used_than_has_passed() {
        let week = 7 * 86400;
        assert!(super::ahead(86.0, 1000 + week * 61 / 100, week, 1000));
        assert!(!super::ahead(30.0, 1000 + week * 61 / 100, week, 1000));
    }
}
