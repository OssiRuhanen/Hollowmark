//! Controllers: whoever decides for a character. The engine gives a view and
//! a list of choices and gets back a choice. Real play calls models (Luna by
//! day on the Codex API or through Hermes; by night Sol, or a Claude model
//! through the Claude CLI; a local:* model on an OpenAI-compatible server on
//! this machine); a scripted brain makes fast offline runs.

use crate::actions::Choice;
use crate::state::{Character, World};
use anyhow::Context;
use rand::Rng;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone)]
pub struct Decision {
    pub choice: usize,
    pub args: Value,
    pub why: String,
    /// The rest of today's plan, when what was done or learned changes it.
    pub plan: Option<String>,
    /// The deed to do next, from the same list, when this one is done (choice, args).
    pub then: Option<(usize, Value)>,
    /// A question to the voice, when the day may ask one.
    pub ask_voice: Option<String>,
}

/// Keep the answering model even when its reply fails to parse. Offline brains have none.
pub type DayReply<'a> = (Option<&'a str>, anyhow::Result<(Decision, String)>);

pub trait Brain: Sync {
    /// Check model availability before a session; offline brains need no check.
    fn check_ready(&self) -> anyhow::Result<()> {
        Ok(())
    }
    /// Day decision. Returns the decision and the raw model reply. `care`: the moment wants the
    /// better model (sim::care), where the brain has two.
    fn decide(&self, world: &World, c: &Character, choices: &[Choice], system: &str, prompt: &str, care: bool) -> DayReply<'_>;
    /// Night reflection: free JSON (see view::night_prompt).
    fn reflect(&self, c: &Character, system: &str, prompt: &str) -> anyhow::Result<Value>;
    /// One line of conversation: {"say": "...", "end": bool}.
    fn say(&self, c: &Character, system: &str, prompt: &str) -> anyhow::Result<Value>;
    /// Tokens used so far, per model.
    fn usage(&self) -> Value {
        Value::Null
    }
    /// Characters' own adapters on the local server (character id -> model), from <world>/adapters.json.
    fn set_own(&mut self, _own: HashMap<String, String>) {}
}

/// The model service failed (network, HTTP, a broken stream), as opposed to
/// a reply the engine could not use. Never the character's fault.
#[derive(Debug)]
pub struct ServiceDown(pub String);

impl std::fmt::Display for ServiceDown {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ServiceDown {}

pub fn service_down(e: &anyhow::Error) -> bool {
    e.downcast_ref::<ServiceDown>().is_some()
}

/// Pull the last whole JSON object out of a model reply: a model that corrects
/// itself ("Correction: here is my actual choice.") means the later one.
pub fn extract_json(text: &str) -> anyhow::Result<Value> {
    let (mut pos, mut last) = (0, None);
    while let Some(i) = text[pos..].find('{').map(|i| pos + i) {
        let mut it = serde_json::Deserializer::from_str(&text[i..]).into_iter::<Value>();
        match it.next() {
            Some(Ok(v @ Value::Object(_))) => (last, pos) = (Some(v), i + it.byte_offset()),
            // A reply cut off inside an object: the objects within it are not replies.
            Some(Err(e)) if e.is_eof() => break,
            // Prose may contain braces.
            _ => pos = i + 1,
        }
    }
    last.ok_or_else(|| anyhow::anyhow!("no JSON object in reply"))
}

/// A reply cut off inside "why" still carries a usable choice and args.
fn salvage(raw: &str) -> Option<Value> {
    let after = |key: &str| raw.find(key).map(|i| raw[i + key.len()..].trim_start().trim_start_matches(':').trim_start());
    let choice: u64 = after("\"choice\"")?.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok()?;
    let args = after("\"args\"").and_then(|rest| serde_json::Deserializer::from_str(rest).into_iter::<Value>().next()?.ok()).unwrap_or(json!({}));
    Some(json!({"choice": choice, "args": args, "why": ""}))
}

pub fn parse_decision(raw: &str, n: usize) -> anyhow::Result<Decision> {
    let v = match extract_json(raw) {
        // Corvin and Rufus wrote {"choice": 31, ..., "then": {"choice": talk_placeholder}}: the whole
        // reply was no JSON, the last object found was its args, and a sound choice was lost (session 924).
        Ok(v) if v.get("choice").is_none() => salvage(raw).unwrap_or(v),
        Ok(v) => v,
        Err(e) => salvage(raw).ok_or(e)?,
    };
    let choice = v.get("choice").and_then(|c| c.as_u64().or_else(|| c.as_str().and_then(|s| s.trim().parse().ok()))).ok_or_else(|| anyhow::anyhow!("reply has no numeric \"choice\""))? as usize;
    if choice == 0 || choice > n {
        anyhow::bail!("choice {choice} is not between 1 and {n}");
    }
    Ok(Decision {
        choice: choice - 1,
        args: v.get("args").cloned().unwrap_or(json!({})),
        why: v.get("why").and_then(|w| w.as_str()).unwrap_or("").chars().take(400).collect(),
        plan: v.get("plan").and_then(|p| p.as_str()).map(str::trim).filter(|p| !p.is_empty()).map(|p| p.chars().take(800).collect()),
        then: v.get("then").and_then(|t| Some((t.get("choice")?.as_u64()? as usize, t.get("args").cloned().unwrap_or(json!({}))))).filter(|(c, _)| (1..=n).contains(c)).map(|(c, a)| (c - 1, a)),
        ask_voice: v.get("ask_voice").and_then(|q| q.as_str()).map(str::trim).filter(|q| !q.is_empty()).map(str::to_string),
    })
}

/// One model call: system prompt plus user prompt in, reply text out.
pub trait Call: Sync {
    /// `key` keeps one character's calls on one prompt cache.
    fn call(&self, model: &str, reasoning: &str, key: &str, system: &str, prompt: &str) -> anyhow::Result<String>;
    /// Tokens used so far, per model.
    fn usage(&self) -> Value {
        Value::Null
    }
}

/// A model-backed brain: a day model for decisions and talk, a night model
/// for reflection, each over its own transport.
pub struct Llm {
    pub transport: Box<dyn Call>,
    /// A second day model for some characters: (transport, model, share of characters). It takes
    /// their plain hours; one in need or just refused is asked of the day model (sim::care), as r19
    /// starved three of its folk beside food in sessions 1310-1330 while failing no more than Luna
    /// at crafting, gathering and storing. Its service failing falls back to the day model.
    pub b: Option<(Box<dyn Call>, String, f32)>,
    /// None: the night calls go through the day's transport. Two Codex transports each logged their
    /// part of one rise in the weekly limit, so tokens per % read wrong (Oct 29 2026).
    pub night: Option<Box<dyn Call>>,
    pub day_model: String,
    pub night_model: String,
    pub reasoning_day: String,
    pub reasoning_night: String,
    /// The day or night service went down this session (the OpenAI quota spent, the user, Oct 31
    /// 2026): the B model takes every day call of the session from then on, with no retries first.
    pub fallen: AtomicBool,
    /// The day model while the Codex week runs ahead of its pace or is spent (local and free), and
    /// whether it is out of reach this session.
    pub pace: Option<(Box<dyn Call>, String)>,
    pub pace_down: AtomicBool,
    /// The B day model failed this session: its folk go to the day model with no more waits. vLLM
    /// froze in session 1323 (Nov 9 2026, connections taken, no reply) and each of its folk's calls
    /// waited out its retries, some 4 hours in one tick.
    pub b_down: AtomicBool,
    /// A second night model for a share of the characters (the Claude plan's spare room), falling back to the night model.
    pub night_b: Option<(Box<dyn Call>, String, f32)>,
    /// Characters' own talk adapters, served beside the B model (scripts/ft/persona_night.sh); one
    /// that fails falls back to the usual day call (Ossi, Dec 8 2026: personality learnt by night).
    pub own: HashMap<String, String>,
}

impl Llm {
    fn night(&self) -> &dyn Call {
        self.night.as_deref().unwrap_or(self.transport.as_ref())
    }
    /// A day call: on the B model for its characters, on the pace model while the week runs ahead,
    /// each falling back to the day model when its service fails.
    fn day(&self, c: &Character, care: bool, system: &str, prompt: &str) -> (&str, anyhow::Result<String>) {
        if let Some((t, model, _)) = self.b.as_ref().filter(|b| on_b(&c.id, b.2) && (!care || self.fallen.load(Ordering::Relaxed)) && !self.b_down.load(Ordering::Relaxed)) {
            let mut r = t.call(model, &self.reasoning_day, &c.id, system, prompt);
            // A down B model is waited for while the watchdog restarts it (vLLM froze 4 times on Dec 7
            // 2026, each back within minutes), not handed to the day model for the rest of the session:
            // Luna took 3-6M tokens in one session in five, most of the Codex week's drain.
            let since = std::time::Instant::now();
            while matches!(&r, Err(e) if service_down(e)) && since.elapsed() < B_WAIT && !self.b_down.load(Ordering::Relaxed) {
                eprintln!("{model} for {}: down; waiting for it", c.id);
                std::thread::sleep(std::time::Duration::from_secs(30));
                r = t.call(model, &self.reasoning_day, &c.id, system, prompt);
            }
            match r {
                Err(e) if service_down(&e) && !self.fallen.load(Ordering::Relaxed) => {
                    if !self.b_down.swap(true, Ordering::Relaxed) {
                        eprintln!("{model} for {}: {e:#}; {} takes its folk's calls this session", c.id, self.day_model);
                    }
                }
                r => return (model, r),
            }
        }
        // The week ahead of its pace: the pace model, or with it down (training) the B model, keeps the rest for the nights.
        if self.pace.is_some() && (self.fallen.load(Ordering::Relaxed) || crate::codex::week_ahead()) {
            if let Some((t, model)) = self.pace.as_ref().filter(|_| !self.pace_down.load(Ordering::Relaxed)) {
                match t.call(model, "medium", &c.id, system, prompt) {
                    Err(e) if service_down(&e) => {
                        if !self.pace_down.swap(true, Ordering::Relaxed) {
                            eprintln!("{model}: {e:#}; out of the session");
                        }
                    }
                    r => return (model, r),
                }
            }
            if let Some((t, model, _)) = self.b.as_ref() {
                match t.call(model, &self.reasoning_day, &c.id, system, prompt) {
                    Err(e) if service_down(&e) => {}
                    r => return (model, r),
                }
            }
        }
        let primary = || self.transport.call(&self.day_model, &self.reasoning_day, &c.id, system, prompt);
        // Never hand the session to a B model that is itself down (Nov 10 2026).
        let Some((b, model, _)) = self.b.as_ref().filter(|_| !self.b_down.load(Ordering::Relaxed)) else { return (&self.day_model, primary()) };
        if !self.fallen.load(Ordering::Relaxed) {
            match primary() {
                Err(e) if service_down(&e) => {
                    if !self.fallen.swap(true, Ordering::Relaxed) {
                        eprintln!("{}: {e:#}; {model} takes every call this session", self.day_model);
                    }
                }
                r => return (&self.day_model, r),
            }
        }
        (model, b.call(model, &self.reasoning_day, &c.id, system, prompt))
    }
}

/// How long a down B model is waited for before its folk go to the day model for the session.
const B_WAIT: std::time::Duration = std::time::Duration::from_secs(if cfg!(test) { 0 } else { 30 * 60 });

/// Whether a character plays on the B model: a fixed share by its id, the same every session.
pub fn on_b(id: &str, share: f32) -> bool {
    let h = id.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    ((h % 1000) as f32) < share * 1000.0
}

impl Brain for Llm {
    fn check_ready(&self) -> anyhow::Result<()> {
        let ask = |transport: &dyn Call, model: &str, reasoning: &str| -> anyhow::Result<()> {
            let raw = transport.call(model, reasoning, "readiness", "Reply briefly.", "Reply OK.")
                .with_context(|| format!("model {model} is unavailable"))?;
            if raw.trim().is_empty() {
                return Err(ServiceDown(format!("model {model} returned an empty readiness reply")).into());
            }
            Ok(())
        };
        // A down day or night service is no stop while the B model answers: it plays the session.
        let check = |transport: &dyn Call, model: &str, reasoning: &str| match (ask(transport, model, reasoning), &self.b) {
            (Err(e), Some((b, b_model, _))) if service_down(&e) => {
                let why = format!("{e:#}");
                ask(b.as_ref(), b_model, reasoning).map_err(|b_err| e.context(format!("and {b_model}: {b_err:#}")))?;
                eprintln!("{why}; {b_model} takes every call this session");
                self.fallen.store(true, Ordering::Relaxed);
                Ok(())
            }
            (r, _) => r,
        };
        check(self.transport.as_ref(), &self.day_model, &self.reasoning_day)?;
        // A pace model off (its server down for training): the session plays without it, no waits.
        if let Some((t, model)) = &self.pace {
            let up = !model.starts_with("local:") || std::net::TcpStream::connect_timeout(&"127.0.0.1:8001".parse().unwrap(), std::time::Duration::from_secs(2)).is_ok();
            if let Err(e) = if up { ask(t.as_ref(), model, "medium") } else { Err(ServiceDown("its server is down".into()).into()) } {
                eprintln!("{model}: {e:#}; out of the session");
                self.pace_down.store(true, Ordering::Relaxed);
            }
        }
        // The B model never takes the nights, so a down night service waits for the next session.
        if self.night_model != self.day_model {
            ask(self.night(), &self.night_model, &self.reasoning_night)?;
        }
        Ok(())
    }
    fn decide(&self, _w: &World, c: &Character, choices: &[Choice], system: &str, prompt: &str, care: bool) -> DayReply<'_> {
        let (model, reply) = self.day(c, care, system, prompt);
        (Some(model), reply.and_then(|raw| {
            let d = parse_decision(&raw, choices.len()).map_err(|e| anyhow::anyhow!("{e}; reply was ({} chars): {}", raw.chars().count(), raw.chars().take(2000).collect::<String>()))?;
            Ok((d, raw))
        }))
    }
    fn reflect(&self, c: &Character, system: &str, prompt: &str) -> anyhow::Result<Value> {
        // One people's nights share their head (view::HEAD_END), so they share a cache.
        let key = if c.faction.is_empty() { &c.id } else { &c.faction };
        if let Some((t, model, _)) = self.night_b.as_ref().filter(|b| on_b(&c.id, b.2)) {
            match t.call(model, &self.reasoning_night, key, system, prompt) {
                Err(e) if service_down(&e) => eprintln!("{model} for {}: {e:#}; {} takes the night", c.id, self.night_model),
                r => return extract_json(&r?),
            }
        }
        // Never the B model: it is for days. One day call timed out in session 1783 and the local
        // model took every night after it; all 42 failed (the user, Nov 22 2026).
        extract_json(&self.night().call(&self.night_model, &self.reasoning_night, key, system, prompt)?)
    }
    fn say(&self, c: &Character, system: &str, prompt: &str) -> anyhow::Result<Value> {
        if let Some((model, (t, _, _))) = self.own.get(&c.id).zip(self.b.as_ref()).filter(|_| !self.b_down.load(Ordering::Relaxed)) {
            match t.call(model, &self.reasoning_day, &c.id, system, prompt).and_then(|r| extract_json(&r)) {
                Ok(v) => return Ok(v),
                Err(e) => eprintln!("{model} for {}: {e:#}; the day model speaks", c.id),
            }
        }
        extract_json(&self.day(c, false, system, prompt).1?)
    }
    fn set_own(&mut self, own: HashMap<String, String>) {
        self.own = own;
    }
    fn usage(&self) -> Value {
        let mut u = self.transport.usage();
        let others = [self.night.as_ref().map(|n| n.usage()), self.b.as_ref().map(|b| b.0.usage()), self.pace.as_ref().map(|p| p.0.usage()), self.night_b.as_ref().map(|b| b.0.usage())];
        for other in others.into_iter().flatten() {
            if let (Some(day), Value::Object(o)) = (u.as_object_mut(), other) {
                day.extend(o);
            }
        }
        u
    }
}

/// The Claude CLI as a transport, on the user's Claude plan: no tools, no
/// settings or project files, the engine's own system prompt (~3 s a call).
#[derive(Default)]
pub struct Claude {
    usage: Mutex<BTreeMap<String, [u64; 4]>>,
}

impl Call for Claude {
    fn call(&self, model: &str, reasoning: &str, _key: &str, system: &str, prompt: &str) -> anyhow::Result<String> {
        let tmp = std::env::temp_dir().join(format!("hollowmark-{}-{}", std::process::id(), rand::thread_rng().r#gen::<u64>()));
        std::fs::create_dir_all(&tmp)?;
        let child = Command::new("timeout")
            .args(["300", "claude", "-p", "--model", model, "--effort", reasoning, "--system-prompt", system])
            .args(["--tools", "", "--setting-sources", "", "--strict-mcp-config", "--no-session-persistence", "--output-format", "json"])
            .current_dir(&tmp)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let out = child.and_then(|mut ch| {
            ch.stdin.take().unwrap().write_all(prompt.as_bytes())?;
            ch.wait_with_output()
        });
        let _ = std::fs::remove_dir_all(&tmp);
        let out = out?;
        let v: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
        if !out.status.success() || v["is_error"].as_bool() != Some(false) {
            let why = v["result"].as_str().map(str::to_string).unwrap_or_else(|| String::from_utf8_lossy(&out.stderr).into_owned());
            return Err(ServiceDown(format!("claude failed ({}): {}", out.status, why.chars().take(300).collect::<String>())).into());
        }
        let u = &v["usage"];
        let n = |k: &str| u[k].as_u64().unwrap_or(0);
        let t = &mut *self.usage.lock().unwrap();
        let t = t.entry(model.to_string()).or_default();
        t[0] += n("input_tokens") + n("cache_read_input_tokens") + n("cache_creation_input_tokens");
        t[1] += n("cache_read_input_tokens");
        t[2] += n("output_tokens");
        t[3] += u["output_tokens_details"]["thinking_tokens"].as_u64().unwrap_or(0);
        Ok(v["result"].as_str().unwrap_or("").to_string())
    }
    fn usage(&self) -> Value {
        let usage = self.usage.lock().unwrap();
        usage.iter().map(|(m, t)| (m.clone(), json!({"input": t[0], "cached": t[1], "output": t[2], "reasoning": t[3]}))).collect()
    }
}

/// The Hermes CLI as a transport (adds its own agent framing, ~4 s a call).
pub struct Hermes {
    pub timeout_secs: u64,
}

impl Call for Hermes {
    fn call(&self, model: &str, reasoning: &str, _key: &str, system: &str, prompt: &str) -> anyhow::Result<String> {
        let tmp = std::env::temp_dir().join(format!("hollowmark-{}-{}", std::process::id(), rand::thread_rng().r#gen::<u64>()));
        std::fs::create_dir_all(&tmp)?;
        let full = format!("{system}\n\n{prompt}");
        let out = Command::new("timeout")
            .arg(self.timeout_secs.to_string())
            .arg("hermes")
            .args(["-z", &full, "--model", model, "--provider", "openai-codex", "--reasoning", reasoning])
            .args(["--toolsets", "", "--safe-mode", "--ignore-rules", "--ignore-user-config"])
            .current_dir(&tmp)
            .output();
        let _ = std::fs::remove_dir_all(&tmp);
        let out = out?;
        if !out.status.success() {
            return Err(ServiceDown(format!("hermes failed ({}): {}", out.status, String::from_utf8_lossy(&out.stderr).chars().take(300).collect::<String>())).into());
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }
}

/// A model on the OpenAI chat API: served on this machine (vLLM on the GX10) as
/// local:<name>, at HOLLOWMARK_LOCAL_URL (default http://127.0.0.1:8001/v1), or on
/// OpenRouter as or:<vendor/model>, with the key in OPENROUTER_API_KEY or
/// ~/.config/hollowmark/openrouter-key. Low effort answers without thinking; any
/// higher effort thinks first.
pub struct Local {
    url: String,
    key: Option<String>,
    agent: ureq::Agent,
    usage: Mutex<BTreeMap<String, [u64; 4]>>,
}

impl Default for Local {
    fn default() -> Self {
        let url = std::env::var("HOLLOWMARK_LOCAL_URL").unwrap_or_else(|_| "http://127.0.0.1:8001/v1".into());
        Local { url, key: None, agent: ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(5)).timeout(std::time::Duration::from_secs(600)).build(), usage: Mutex::default() }
    }
}

impl Local {
    fn openrouter() -> anyhow::Result<Self> {
        let file = std::path::Path::new(&std::env::var("HOME")?).join(".config/hollowmark/openrouter-key");
        let key = std::env::var("OPENROUTER_API_KEY").or_else(|_| std::fs::read_to_string(&file)).map_err(|_| anyhow::anyhow!("no OpenRouter key: set OPENROUTER_API_KEY or write {}", file.display()))?;
        Ok(Local { url: "https://openrouter.ai/api/v1".into(), key: Some(key.trim().into()), ..Local::default() })
    }
}

impl Call for Local {
    fn call(&self, model: &str, reasoning: &str, key: &str, system: &str, prompt: &str) -> anyhow::Result<String> {
        let think = reasoning != "low";
        let mut body = json!({
            "model": model.trim_start_matches("local:").trim_start_matches("or:"),
            "messages": [{"role": "system", "content": system}, {"role": "user", "content": prompt}],
            "max_tokens": if think { 12000 } else { 1500 },
        });
        if self.key.is_some() {
            body["reasoning"] = if think { json!({"effort": reasoning}) } else { json!({"enabled": false}) };
        } else {
            body["chat_template_kwargs"] = json!({"enable_thinking": think});
        }
        // Sampling to try in labs, e.g. HOLLOWMARK_LOCAL_PARAMS='{"temperature": 0.7}'.
        if let Ok(Value::Object(extra)) = std::env::var("HOLLOWMARK_LOCAL_PARAMS").map(|p| serde_json::from_str(&p).unwrap_or(Value::Null)) {
            body.as_object_mut().unwrap().extend(extra);
        }
        // A night's 20.8k-token prompt and 12,000 asked fell one token past vLLM's 32,768: when the
        // day service went down in session 1783 the local model took every night, and all 42 failed.
        // Asked again with no cap, vLLM answers in what room is left.
        let reply = match self.post(model, &body) {
            Err(e) if self.key.is_none() && format!("{e:#}").contains("maximum context length") => {
                body.as_object_mut().unwrap().remove("max_tokens");
                self.post(model, &body)?
            }
            r => r?,
        };
        // The local model at times answered in prose alone, its intent sound but no JSON ("I'll
        // gather 2 hours of wood from the coppice."): 5% of its day decisions and 5 talks in
        // session 1294, half its failures. Its own words go back with a bid for the JSON.
        if reply.contains('{') || key == "readiness" {
            return Ok(reply);
        }
        body["messages"].as_array_mut().unwrap().extend([json!({"role": "assistant", "content": reply}), json!({"role": "user", "content": "Now give that as the JSON object asked for, nothing else."})]);
        self.post(model, &body)
    }
    fn usage(&self) -> Value {
        let usage = self.usage.lock().unwrap();
        usage.iter().map(|(m, t)| (m.clone(), json!({"input": t[0], "cached": t[1], "output": t[2], "reasoning": t[3]}))).collect()
    }
}

impl Local {
    fn post(&self, model: &str, body: &Value) -> anyhow::Result<String> {
        // The server restarts itself in about three minutes after a crash (an illegal memory
        // access in vLLM, Oct 24): it is waited for, not taken for the service gone.
        // A frozen vLLM takes the call and never answers (Nov 5, 9 and 10 2026; watch.sh restarts
        // it): an unthinking reply takes seconds, so two minutes' silence is the server stuck, and
        // it is not asked again. Each call waited 600 s seven times over before.
        let quick = self.key.is_none() && body["chat_template_kwargs"]["enable_thinking"] == false;
        let mut wait = 5;
        let v: Value = loop {
            let mut req = self.agent.post(&format!("{}/chat/completions", self.url));
            if quick {
                req = req.timeout(std::time::Duration::from_secs(120));
            }
            if let Some(k) = &self.key {
                req = req.set("Authorization", &format!("Bearer {k}"));
            }
            match req.send_json(body) {
                Ok(r) => break r.into_json()?,
                Err(ureq::Error::Status(code, r)) if code < 500 && code != 429 => anyhow::bail!("local model {code}: {}", r.into_string().unwrap_or_default().chars().take(300).collect::<String>()),
                Err(e) if wait > 160 || quick && e.to_string().contains("timed out") => return Err(ServiceDown(format!("local model failed: {e}")).into()),
                Err(_) => std::thread::sleep(std::time::Duration::from_secs(wait)),
            }
            wait *= 2;
        };
        let u = &v["usage"];
        let n = |v: &Value| v.as_u64().unwrap_or(0);
        let t = &mut *self.usage.lock().unwrap();
        let t = t.entry(model.to_string()).or_default();
        t[0] += n(&u["prompt_tokens"]);
        t[1] += n(&u["prompt_tokens_details"]["cached_tokens"]);
        t[2] += n(&u["completion_tokens"]);
        t[3] += n(&u["completion_tokens_details"]["reasoning_tokens"]);
        Ok(v["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string())
    }
}

/// Claude on the Anthropic API as api:<model>, paid from the user's monthly API credits (the user,
/// Oct 30 2026), not the Claude plan that Logos and the CLI share. The key is read from
/// ~/.config/hollowmark/anthropic-key only: ANTHROPIC_API_KEY in the loop's environment would bill
/// Logos and every `claude -p` to the credits too. Spend this calendar month is kept in
/// ~/.config/hollowmark/api-spend.json; past HOLLOWMARK_API_BUDGET dollars (95) the service is down.
pub struct Api {
    key: String,
    agent: ureq::Agent,
    usage: Mutex<BTreeMap<String, [u64; 4]>>,
    spend: Mutex<(String, f64)>,
    spend_file: std::path::PathBuf,
    budget: f64,
}

/// Dollars per million tokens: input and output; a cache read is a tenth of input, a write 1.25 times.
fn api_price(model: &str) -> (f64, f64) {
    match model {
        m if m.contains("haiku") => (0.10, 0.50),
        m if m.contains("sonnet") => (2.0, 10.0),
        _ => (4.0, 20.0),
    }
}

impl Api {
    fn new() -> anyhow::Result<Self> {
        let dir = std::path::Path::new(&std::env::var("HOME")?).join(".config/hollowmark");
        let file = dir.join("anthropic-key");
        let key = std::fs::read_to_string(&file).map_err(|_| anyhow::anyhow!("no Anthropic API key: write it to {}", file.display()))?;
        let spend_file = dir.join("api-spend.json");
        let v: Value = std::fs::read(&spend_file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        let spend = (v["month"].as_str().unwrap_or("").to_string(), v["usd"].as_f64().unwrap_or(0.0));
        let budget = std::env::var("HOLLOWMARK_API_BUDGET").ok().and_then(|b| b.parse().ok()).unwrap_or(95.0);
        let agent = ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(10)).timeout(std::time::Duration::from_secs(300)).build();
        Ok(Api { key: key.trim().into(), agent, usage: Mutex::default(), spend: Mutex::new(spend), spend_file, budget })
    }
}

/// "2026-10": the calendar month now, in UTC.
fn this_month() -> String {
    month_of(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86400) as i64)
}

/// The month of a day counted from 1970-01-01 (Howard Hinnant's civil-from-days).
fn month_of(days: i64) -> String {
    let z = days + 719468;
    let (era, doe) = (z.div_euclid(146097), z.rem_euclid(146097));
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{}-{m:02}", yoe + era * 400 + i64::from(m <= 2))
}

impl Call for Api {
    fn call(&self, model: &str, reasoning: &str, _key: &str, system: &str, prompt: &str) -> anyhow::Result<String> {
        let model = model.trim_start_matches("api:");
        let month = this_month();
        {
            let s = self.spend.lock().unwrap();
            if s.0 == month && s.1 >= self.budget {
                return Err(ServiceDown(format!("API budget spent: ${:.2} of ${:.0} this month", s.1, self.budget)).into());
            }
        }
        // The system prompt (the rules, the people's head) is the shared, cached part.
        let body = json!({
            "model": model,
            "max_tokens": 8000,
            "system": [{"type": "text", "text": system, "cache_control": {"type": "ephemeral"}}],
            "messages": [{"role": "user", "content": prompt}],
            "output_config": {"effort": reasoning},
        });
        let mut wait = 5;
        let v: Value = loop {
            let req = self.agent.post("https://api.anthropic.com/v1/messages")
                .set("x-api-key", &self.key)
                .set("anthropic-version", "2026-10-21");
            match req.send_json(&body) {
                Ok(r) => break r.into_json()?,
                // A bad request is the engine's; no credit or a refused key is the service gone.
                Err(ureq::Error::Status(400, r)) => {
                    let why = r.into_string().unwrap_or_default();
                    if why.contains("credit") { return Err(ServiceDown(format!("Anthropic API: {}", why.chars().take(300).collect::<String>())).into()) }
                    anyhow::bail!("Anthropic API 400: {}", why.chars().take(300).collect::<String>())
                }
                Err(ureq::Error::Status(code, r)) if code < 500 && code != 429 => return Err(ServiceDown(format!("Anthropic API {code}: {}", r.into_string().unwrap_or_default().chars().take(300).collect::<String>())).into()),
                Err(e) if wait > 80 => return Err(ServiceDown(format!("Anthropic API failed: {e}")).into()),
                Err(_) => std::thread::sleep(std::time::Duration::from_secs(wait)),
            }
            wait *= 2;
        };
        let u = &v["usage"];
        let n = |k: &str| u[k].as_u64().unwrap_or(0);
        let (fresh, read, write, out) = (n("input_tokens"), n("cache_read_input_tokens"), n("cache_creation_input_tokens"), n("output_tokens"));
        let (pin, pout) = api_price(model);
        let usd = (fresh as f64 * pin + read as f64 * pin * 0.1 + write as f64 * pin * 1.25 + out as f64 * pout) / 1e6;
        {
            let t = &mut *self.usage.lock().unwrap();
            let t = t.entry(format!("api:{model}")).or_default();
            t[0] += fresh + read + write;
            t[1] += read;
            t[2] += out;
        }
        {
            let mut s = self.spend.lock().unwrap();
            if s.0 != month {
                *s = (month.clone(), 0.0);
            }
            s.1 += usd;
            let _ = std::fs::write(&self.spend_file, json!({"month": s.0, "usd": s.1}).to_string());
        }
        if v["stop_reason"] == "refusal" {
            anyhow::bail!("the model declined to answer");
        }
        Ok(v["content"].as_array().map(|b| b.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<String>()).unwrap_or_default())
    }
    fn usage(&self) -> Value {
        let usage = self.usage.lock().unwrap();
        let usd = self.spend.lock().unwrap().1;
        usage.iter().map(|(m, t)| (m.clone(), json!({"input": t[0], "cached": t[1], "output": t[2], "usd_this_month": (usd * 100.0).round() / 100.0}))).collect()
    }
}

/// A model on OpenAI's platform API as oai:<model>, paid from the user's prepaid API credits (the
/// user, Nov 8 2026: spend them before the Codex plan). The key is read from
/// ~/.config/hollowmark/openai-key. When the credits run out (429 insufficient_quota) the service is
/// down for the rest of the session and the plan's model takes the calls. Spend so far, by list
/// price, is kept in ~/.config/hollowmark/openai-spend.json.
pub struct OpenAi {
    key: String,
    agent: ureq::Agent,
    usage: Mutex<BTreeMap<String, [u64; 4]>>,
    spent: Mutex<f64>,
    spend_file: std::path::PathBuf,
    out: AtomicBool,
}

/// Dollars per million tokens: input, cached input, output (gpt-6.1-sol's list price, Nov 2026).
fn oai_price(_model: &str) -> (f64, f64, f64) {
    (2.0, 0.10, 10.0)
}

impl OpenAi {
    fn new() -> anyhow::Result<Self> {
        let dir = std::path::Path::new(&std::env::var("HOME")?).join(".config/hollowmark");
        let file = dir.join("openai-key");
        let key = std::fs::read_to_string(&file).map_err(|_| anyhow::anyhow!("no OpenAI API key: write it to {}", file.display()))?;
        let spend_file = dir.join("openai-spend.json");
        let v: Value = std::fs::read(&spend_file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        let agent = ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(10)).timeout(std::time::Duration::from_secs(300)).build();
        Ok(OpenAi { key: key.trim().into(), agent, usage: Mutex::default(), spent: Mutex::new(v["usd"].as_f64().unwrap_or(0.0)), spend_file, out: AtomicBool::new(false) })
    }
}

impl Call for OpenAi {
    fn call(&self, model: &str, reasoning: &str, key: &str, system: &str, prompt: &str) -> anyhow::Result<String> {
        if self.out.load(Ordering::Relaxed) {
            return Err(ServiceDown("OpenAI API credits spent".into()).into());
        }
        let model = model.trim_start_matches("oai:");
        let body = json!({
            "model": model, "instructions": system, "store": false,
            "prompt_cache_key": format!("hollowmark-{key}"),
            "input": prompt, "reasoning": {"effort": reasoning}, "max_output_tokens": 16000,
        });
        let mut wait = 5;
        let v: Value = loop {
            match self.agent.post("https://api.openai.com/v1/responses").set("Authorization", &format!("Bearer {}", self.key)).send_json(&body) {
                Ok(r) => break r.into_json()?,
                Err(ureq::Error::Status(code, r)) => {
                    let why: String = r.into_string().unwrap_or_default().chars().take(300).collect();
                    if why.contains("insufficient_quota") || code == 401 || code == 403 {
                        self.out.store(true, Ordering::Relaxed);
                        return Err(ServiceDown(format!("OpenAI API {code}: {why}")).into());
                    }
                    if code < 500 && code != 429 {
                        anyhow::bail!("OpenAI API {code}: {why}");
                    }
                    if wait > 80 {
                        return Err(ServiceDown(format!("OpenAI API {code}: {why}")).into());
                    }
                }
                Err(e) if wait > 80 => return Err(ServiceDown(format!("OpenAI API failed: {e}")).into()),
                Err(_) => {}
            }
            std::thread::sleep(std::time::Duration::from_secs(wait));
            wait *= 2;
        };
        let u = &v["usage"];
        let n = |v: &Value| v.as_u64().unwrap_or(0);
        let got = [&u["input_tokens"], &u["input_tokens_details"]["cached_tokens"], &u["output_tokens"], &u["output_tokens_details"]["reasoning_tokens"]].map(n);
        let (pin, pcached, pout) = oai_price(model);
        let usd = ((got[0] - got[1]) as f64 * pin + got[1] as f64 * pcached + got[2] as f64 * pout) / 1e6;
        for (t, g) in self.usage.lock().unwrap().entry(format!("oai:{model}")).or_default().iter_mut().zip(got) {
            *t += g;
        }
        {
            let mut s = self.spent.lock().unwrap();
            *s += usd;
            let _ = std::fs::write(&self.spend_file, json!({"usd": *s}).to_string());
        }
        if v["status"] == "incomplete" {
            anyhow::bail!("OpenAI API incomplete: {}", v["incomplete_details"]);
        }
        let text: String = v["output"].as_array().into_iter().flatten().filter(|o| o["type"] == "message")
            .flat_map(|o| o["content"].as_array().into_iter().flatten()).filter(|c| c["type"] == "output_text")
            .filter_map(|c| c["text"].as_str()).collect();
        Ok(text)
    }
    fn usage(&self) -> Value {
        let usage = self.usage.lock().unwrap();
        let usd = *self.spent.lock().unwrap();
        usage.iter().map(|(m, t)| (m.clone(), json!({"input": t[0], "cached": t[1], "output": t[2], "reasoning": t[3], "usd_so_far": (usd * 100.0).round() / 100.0}))).collect()
    }
}

/// The Claude plan's use now, as Claude Code's /usage reads it (Logos and the Claude CLI share it):
/// {"five_hour": %, "seven_day": %, "ahead": the week spent faster than it passes}. None when unknown.
pub fn claude_plan() -> Option<Value> {
    let creds: Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(&std::env::var("HOME").ok()?).join(".claude/.credentials.json")).ok()?).ok()?;
    let v: Value = ureq::get("https://api.anthropic.com/api/oauth/usage")
        .timeout(std::time::Duration::from_secs(10))
        .set("Authorization", &format!("Bearer {}", creds["claudeAiOauth"]["accessToken"].as_str()?))
        .set("anthropic-beta", "oauth-2025-04-20")
        .call().ok()?.into_json().ok()?;
    let (five, week) = (v["five_hour"]["utilization"].as_f64()?, v["seven_day"]["utilization"].as_f64()?);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let ahead = unix_of(v["seven_day"]["resets_at"].as_str()?).is_none_or(|at| crate::codex::ahead(week, at, 7 * 86400, now));
    Some(json!({"five_hour": five, "seven_day": week, "ahead": ahead}))
}

/// Unix seconds of "2026-11-05T23:59:59.9+00:00" (UTC; Howard Hinnant's days-from-civil).
fn unix_of(t: &str) -> Option<u64> {
    let n = |r: std::ops::Range<usize>| t.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)? - i64::from(n(5..7)? <= 2), n(5..7)?, n(8..10)?);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    u64::try_from(days * 86400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?).ok()
}

/// Build the named brain: codex (direct API), hermes, or scripted. A claude-*
/// night model goes through the Claude CLI and a local:* model, day or night,
/// to the local server, an or:* one to OpenRouter, an oai:* one to OpenAI's API, whatever the brain.
pub fn make(name: &str, day_model: &str, night_model: &str, reasoning_day: &str, reasoning_night: &str, tier: Option<String>, b: Option<(&str, f32)>, pace: &str, night_b: Option<(&str, f32)>) -> anyhow::Result<Box<dyn Brain>> {
    let transport = |name: &str| -> anyhow::Result<Box<dyn Call>> {
        Ok(match name {
            "codex" => Box::new(crate::codex::Codex::new(tier.clone())),
            "hermes" => Box::new(Hermes { timeout_secs: 180 }),
            other => anyhow::bail!("unknown brain '{other}'"),
        })
    };
    if name == "scripted" {
        return Ok(Box::new(Scripted));
    }
    let own = |model: &str| ["claude-", "local:", "or:", "api:", "oai:"].iter().any(|p| model.starts_with(p));
    let pick = |model: &str| -> anyhow::Result<Box<dyn Call>> {
        if model.starts_with("api:") {
            Ok(Box::new(Api::new()?))
        } else if model.starts_with("oai:") {
            Ok(Box::new(OpenAi::new()?))
        } else if model.starts_with("claude-") {
            Ok(Box::new(Claude::default()))
        } else if model.starts_with("local:") {
            Ok(Box::new(Local::default()))
        } else if model.starts_with("or:") {
            Ok(Box::new(Local::openrouter()?))
        } else {
            transport(name)
        }
    };
    let night = if own(day_model) || own(night_model) { Some(pick(night_model)?) } else { None };
    let b = match b.filter(|b| !b.0.is_empty() && b.1 > 0.0) {
        Some((model, share)) => Some((pick(model)?, model.to_string(), share)),
        None => None,
    };
    let pace = if pace.is_empty() { None } else { Some((pick(pace)?, pace.to_string())) };
    let night_b = match night_b.filter(|b| !b.0.is_empty() && b.1 > 0.0) {
        Some((model, share)) => Some((pick(model)?, model.to_string(), share)),
        None => None,
    };
    Ok(Box::new(Llm {
        transport: pick(day_model)?, b, night, day_model: day_model.into(), night_model: night_model.into(), reasoning_day: reasoning_day.into(),
        reasoning_night: reasoning_night.into(), fallen: AtomicBool::new(false), pace, pace_down: AtomicBool::new(false), b_down: AtomicBool::new(false), night_b,
        own: HashMap::new(),
    }))
}

/// Offline brain: prefers productive options, never calls a model.
pub struct Scripted;

impl Brain for Scripted {
    fn decide(&self, w: &World, c: &Character, choices: &[Choice], _s: &str, _p: &str, _care: bool) -> DayReply<'_> {
        let mut rng = rand::thread_rng();
        let pick = |verb: &str| choices.iter().position(|c| c.template["verb"] == verb);
        let order = ["work", "build", "craft", "gather"];
        // Now and then someone keeps a stall or buys at one, so runs exercise them.
        let stall = pick("stall").filter(|_| rng.gen_bool(0.05));
        let buy = choices.iter().position(|c| c.template["verb"] == "buy" && c.template["from"].is_string()).filter(|_| rng.gen_bool(0.2));
        let sleep = pick("sleep").filter(|_| c.tired >= 16.0);
        let choice = sleep.into_iter().chain(stall).chain(buy).chain(order.iter().filter_map(|v| pick(v)))
            .next()
            .filter(|_| rng.gen_bool(0.8))
            .unwrap_or_else(|| {
                let moves: Vec<usize> = choices.iter().enumerate().filter(|(_, c)| c.template["verb"] == "move").map(|(i, _)| i).collect();
                if moves.is_empty() { 0 } else { moves[rng.gen_range(0..moves.len())] }
            });
        let args = match choices[choice].template["verb"].as_str() {
            Some("craft") => json!({"times": 1}),
            Some("gather") => json!({"hours": 3}),
            Some("stall") => c.inventory.keys().next().map_or(json!({}), |k| json!({"put": {k: 1}, "prices": {k: 2}})),
            Some("buy") => w.stalls.iter().find(|(o, st)| **o != c.id && st.place == c.place && !st.goods.is_empty())
                .map_or(json!({}), |(o, st)| json!({"from": o, "items": {st.goods.keys().next().unwrap(): 1}})),
            Some("move") => {
                let to: Vec<&String> = w.places.keys().filter(|p| **p != c.place && w.route(&c.place, p, &c.id).is_some()).collect();
                json!({"to": to.get(rng.gen_range(0..to.len().max(1))).map(|s| s.as_str()).unwrap_or_default()})
            }
            _ => json!({}),
        };
        (None, Ok((Decision { choice, args, why: "scripted".into(), plan: None, then: None, ask_voice: None }, String::new())))
    }
    fn reflect(&self, c: &Character, _s: &str, _p: &str) -> anyhow::Result<Value> {
        Ok(json!({"memories": [format!("{} slept.", c.name)], "plan": "keep working"}))
    }
    fn say(&self, _c: &Character, _s: &str, _p: &str) -> anyhow::Result<Value> {
        Ok(json!({"say": "Good day.", "end": true}))
    }
}

/// Plays a session's recorded replies back (decisions-N.jsonl: days by hour and character, talk
/// turns and nights in order), the scripted brain where the world went another way. The day
/// model's evaluation lets a backup play on like this to freeze it at other hours than dawn.
pub struct Replay {
    day: Mutex<BTreeMap<(u64, String), std::collections::VecDeque<String>>>,
    talk: Mutex<BTreeMap<String, std::collections::VecDeque<Value>>>,
    night: Mutex<BTreeMap<String, std::collections::VecDeque<Value>>>,
}

impl Replay {
    pub fn new(trace: &std::path::Path) -> anyhow::Result<Self> {
        let (mut day, mut talk, mut night) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
        for line in std::fs::read_to_string(trace)?.lines() {
            let r: Value = serde_json::from_str(line)?;
            if let Some(who) = r["night"].as_str() {
                night.entry(who.to_string()).or_insert_with(std::collections::VecDeque::new).push_back(r["reply"].clone());
            } else if let Some(turns) = r["turns"].as_array() {
                for t in turns {
                    talk.entry(t["who"].as_str().unwrap_or_default().to_string()).or_insert_with(std::collections::VecDeque::new).push_back(t["reply"].clone());
                }
            } else if let (Some(who), Some(reply)) = (r["who"].as_str(), r["reply"].as_str()) {
                day.entry((r["tick"].as_u64().unwrap_or(0), who.to_string())).or_insert_with(std::collections::VecDeque::new).push_back(reply.to_string());
            }
        }
        Ok(Replay { day: Mutex::new(day), talk: Mutex::new(talk), night: Mutex::new(night) })
    }
}

impl Brain for Replay {
    fn decide(&self, w: &World, c: &Character, choices: &[Choice], s: &str, p: &str, care: bool) -> DayReply<'_> {
        let raw = self.day.lock().unwrap().get_mut(&(w.tick, c.id.clone())).and_then(|q| q.pop_front());
        match raw.and_then(|raw| parse_decision(&raw, choices.len()).ok().map(|d| (d, raw))) {
            Some(r) => (None, Ok(r)),
            None => Scripted.decide(w, c, choices, s, p, care),
        }
    }
    fn reflect(&self, c: &Character, s: &str, p: &str) -> anyhow::Result<Value> {
        match self.night.lock().unwrap().get_mut(&c.id).and_then(|q| q.pop_front()) {
            Some(v) => Ok(v),
            None => Scripted.reflect(c, s, p),
        }
    }
    fn say(&self, c: &Character, s: &str, p: &str) -> anyhow::Result<Value> {
        match self.talk.lock().unwrap().get_mut(&c.id).and_then(|q| q.pop_front()) {
            Some(v) => Ok(v),
            None => Scripted.say(c, s, p),
        }
    }
}

#[cfg(test)]
mod tests {
    // Rule: the Claude week's reset is read right, or nights never move to the plan's spare room.
    #[test]
    fn plan_reset_times_read_as_unix_seconds() {
        assert_eq!(unix_of("2026-11-05T23:59:59.932416+00:00"), Some(1793923199));
        assert_eq!(unix_of("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(month_of(unix_of("2028-02-29T12:00:00Z").unwrap() as i64 / 86400), "2028-02");
    }

    // Bug: the API budget's month came out "2027--243" on Oct 30 2026, so the spend would never reset.
    #[test]
    fn the_api_budget_month_is_the_calendar_month() {
        assert_eq!(month_of(20756), "2026-10");
        assert_eq!(month_of(20758), "2026-11");
        assert_eq!(month_of(21243), "2028-02");
        assert_eq!(month_of(20819), "2027-01");
    }

    use super::*;
    use std::sync::Arc;

    struct ProbeCall {
        calls: Arc<Mutex<Vec<(String, String, String)>>>,
        transport: &'static str,
        reply: Option<&'static str>,
    }

    impl Call for ProbeCall {
        fn call(&self, model: &str, reasoning: &str, _key: &str, _system: &str, _prompt: &str) -> anyhow::Result<String> {
            self.calls.lock().unwrap().push((self.transport.into(), model.into(), reasoning.into()));
            self.reply.map(str::to_string).ok_or_else(|| ServiceDown("usage limit reached".into()).into())
        }
    }

    fn probe_brain(day: &str, night: &str, reply: Option<&'static str>) -> (Llm, Arc<Mutex<Vec<(String, String, String)>>>) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let brain = Llm {
            b: None,
            transport: Box::new(ProbeCall { calls: calls.clone(), transport: "day", reply: Some("Ready, no JSON needed.") }),
            night: Some(Box::new(ProbeCall { calls: calls.clone(), transport: "night", reply })),
            day_model: day.into(), night_model: night.into(), reasoning_day: "low".into(), reasoning_night: "high".into(),
            fallen: AtomicBool::new(false), pace: None, pace_down: AtomicBool::new(false), b_down: AtomicBool::new(false), night_b: None, own: HashMap::new(),
        };
        (brain, calls)
    }

    // Rule: the B model takes its folk's plain hours only; one in need or just refused is asked of
    // the day model (r19 starved three beside food, sessions 1310-1330). Bug: with the day service
    // down every call went to a B model that was down itself, and w1 stood still (Nov 10 2026).
    #[test]
    fn the_b_model_takes_plain_hours_and_never_calls_once_down() {
        let (mut brain, calls) = probe_brain("luna", "sol", Some("x"));
        brain.b = Some((Box::new(ProbeCall { calls: calls.clone(), transport: "b", reply: Some("{}") }), "local".into(), 1.0));
        let c = Character::new("edda", "Edda", "", "human", "", "", "");
        brain.day(&c, false, "", "").1.unwrap();
        brain.day(&c, true, "", "").1.unwrap();
        assert_eq!(calls.lock().unwrap().iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["b", "day"]);
        brain.b_down.store(true, Ordering::Relaxed);
        brain.transport = Box::new(ProbeCall { calls: calls.clone(), transport: "day", reply: None });
        assert!(service_down(&brain.day(&c, false, "", "").1.unwrap_err()));
        assert_eq!(calls.lock().unwrap().last().unwrap().0, "day");
    }

    // Rule: readiness asks each configured model once, takes plain text, and a down or empty
    // service fails with the model's name and the service's words.
    #[test]
    fn readiness_checks_each_model_once_and_keeps_the_error() {
        let (brain, calls) = probe_brain("luna", "sol", Some("Available"));
        brain.check_ready().unwrap();
        assert_eq!(*calls.lock().unwrap(), vec![("day".into(), "luna".into(), "low".into()), ("night".into(), "sol".into(), "high".into())]);
        let (brain, calls) = probe_brain("sol", "sol", None);
        brain.check_ready().unwrap();
        assert_eq!(calls.lock().unwrap().len(), 1);
        let error = probe_brain("luna", "sol", None).0.check_ready().unwrap_err();
        assert!(service_down(&error) && format!("{error:#}").contains("sol") && format!("{error:#}").contains("usage limit reached"));
        assert!(service_down(&probe_brain("luna", "sol", Some(" \n")).0.check_ready().unwrap_err()));
    }

    // Rule: when the day service is down, the B model plays the session's days instead of the loop
    // stalling (Oct 31 2026), but never its nights: the local model took all 42 nights of session
    // 1783 after one day call timed out, and failed each (the user, Nov 22 2026).
    #[test]
    fn a_down_day_service_hands_the_days_to_the_b_model_not_the_nights() {
        let (mut brain, calls) = probe_brain("luna", "sol", None);
        brain.b = Some((Box::new(ProbeCall { calls: calls.clone(), transport: "b", reply: Some("{}") }), "haiku".into(), 0.0));
        brain.transport = Box::new(ProbeCall { calls: calls.clone(), transport: "day", reply: None });
        brain.night = Some(Box::new(ProbeCall { calls: calls.clone(), transport: "night", reply: Some("{}") }));
        brain.check_ready().unwrap();
        let c = Character::new("a", "A", "", "human", "here", "", "");
        let (model, reply) = brain.day(&c, false, "", "");
        reply.unwrap();
        assert_eq!(model, "haiku");
        brain.reflect(&c, "", "").unwrap();
        let used: Vec<String> = calls.lock().unwrap().iter().map(|c| c.0.clone()).collect();
        assert_eq!(used, ["day", "b", "night", "b", "night"]);
    }

    #[test]
    fn pace_replies_were_counted_as_the_primary_day_model_even_when_malformed() {
        let (mut brain, calls) = probe_brain("luna", "sol", None);
        brain.pace = Some((Box::new(ProbeCall { calls, transport: "pace", reply: Some("no JSON") }), "local".into()));
        brain.fallen.store(true, Ordering::Relaxed);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let world = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let (model, reply) = brain.decide(&world, &world.characters["edda"], &[], "", "", false);
        assert!(reply.is_err());
        assert_eq!(model, Some("local"));
    }

    #[test]
    fn scripted_readiness_needs_no_model_service() {
        make("scripted", "unavailable", "unavailable", "low", "low", None, None, "", None).unwrap().check_ready().unwrap();
    }

    #[test]
    fn truncated_reply_keeps_choice_and_args() {
        let d = parse_decision(r#"{"choice":5,"args":{"hours":1},"why":"I'll gather wheat here while there is still time, bringing"#, 10).unwrap();
        assert_eq!(d.choice, 4);
        assert_eq!(d.args["hours"], 1);
    }

    // Bug: a bare placeholder in "then" made the reply no JSON, and Corvin's sound choice 31 was lost (session 924).
    #[test]
    fn a_broken_then_keeps_the_choice() {
        let d = parse_decision(r#"{"choice": 31, "args": {"to": "rufus_", "about": "a fair price"}, "why": "Trust.", "then": {"choice": spread_rumour_placeholder, "args": {}}}"#, 40).unwrap();
        assert_eq!(d.choice, 30);
        assert_eq!(d.args["to"], "rufus_");
    }

    // Rule: prose after the JSON may contain braces; a reflection must not be lost to them.
    #[test]
    fn text_after_json_is_ignored() {
        let v = extract_json(r#"Here: {"plan": "fish"} (that's my {plan})"#).unwrap();
        assert_eq!(v["plan"], "fish");
    }

    // Bug: Adanneon's reply chose 22 (forswear the Brotherhood), said "no, I shouldn't",
    // then "Correction: here is my actual choice." with choice 1; the first was played
    // and they defected (session 889).
    #[test]
    fn a_corrected_reply_plays_the_correction() {
        let d = parse_decision(r#"{"choice": 22, "args": {}, "why": "Hm, no."}

Correction: here is my actual choice.

{"choice": 1, "args": {"hours": 2}, "why": "Water.", "then": {"choice": 21, "args": {"to": "The Crossroads"}}}"#, 30).unwrap();
        assert_eq!(d.choice, 0);
        assert_eq!(d.args["hours"], 2);
    }
}
