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
use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct Decision {
    pub choice: usize,
    pub args: Value,
    pub why: String,
    /// The rest of today's plan, when what was done or learned changes it.
    pub plan: Option<String>,
    /// The deed to do next, from the same list, when this one is done (choice, args).
    pub then: Option<(usize, Value)>,
}

pub trait Brain: Sync {
    /// Check model availability before a session; offline brains need no check.
    fn check_ready(&self) -> anyhow::Result<()> {
        Ok(())
    }
    /// Day decision. Returns the decision and the raw model reply.
    fn decide(&self, world: &World, c: &Character, choices: &[Choice], system: &str, prompt: &str) -> anyhow::Result<(Decision, String)>;
    /// Night reflection: free JSON (see view::night_prompt).
    fn reflect(&self, c: &Character, system: &str, prompt: &str) -> anyhow::Result<Value>;
    /// One line of conversation: {"say": "...", "end": bool}.
    fn say(&self, c: &Character, system: &str, prompt: &str) -> anyhow::Result<Value>;
    /// Tokens used so far, per model.
    fn usage(&self) -> Value {
        Value::Null
    }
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

/// Pull the first JSON object out of a model reply.
pub fn extract_json(text: &str) -> anyhow::Result<Value> {
    let start = text.find('{').ok_or_else(|| anyhow::anyhow!("no JSON object in reply"))?;
    // Read one value and ignore what follows; prose after it may contain braces.
    Ok(serde_json::Deserializer::from_str(&text[start..]).into_iter::<Value>().next().ok_or_else(|| anyhow::anyhow!("no JSON object in reply"))??)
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
    /// None: the night calls go through the day's transport. Two Codex transports each logged their
    /// part of one rise in the weekly limit, so tokens per % read wrong (Oct 29 2026).
    pub night: Option<Box<dyn Call>>,
    pub day_model: String,
    pub night_model: String,
    pub reasoning_day: String,
    pub reasoning_night: String,
}

impl Llm {
    fn night(&self) -> &dyn Call {
        self.night.as_deref().unwrap_or(self.transport.as_ref())
    }
}

impl Brain for Llm {
    fn check_ready(&self) -> anyhow::Result<()> {
        let check = |transport: &dyn Call, model: &str, reasoning: &str| -> anyhow::Result<()> {
            let raw = transport.call(model, reasoning, "readiness", "Reply briefly.", "Reply OK.")
                .with_context(|| format!("model {model} is unavailable"))?;
            if raw.trim().is_empty() {
                return Err(ServiceDown(format!("model {model} returned an empty readiness reply")).into());
            }
            Ok(())
        };
        check(self.transport.as_ref(), &self.day_model, &self.reasoning_day)?;
        if self.night_model != self.day_model {
            check(self.night(), &self.night_model, &self.reasoning_night)?;
        }
        Ok(())
    }
    fn decide(&self, _w: &World, c: &Character, choices: &[Choice], system: &str, prompt: &str) -> anyhow::Result<(Decision, String)> {
        let raw = self.transport.call(&self.day_model, &self.reasoning_day, &c.id, system, prompt)?;
        let d = parse_decision(&raw, choices.len()).map_err(|e| anyhow::anyhow!("{e}; reply was ({} chars): {}", raw.chars().count(), raw.chars().take(2000).collect::<String>()))?;
        Ok((d, raw))
    }
    fn reflect(&self, c: &Character, system: &str, prompt: &str) -> anyhow::Result<Value> {
        // One people's nights share their head (view::HEAD_END), so they share a cache.
        let key = if c.faction.is_empty() { &c.id } else { &c.faction };
        extract_json(&self.night().call(&self.night_model, &self.reasoning_night, key, system, prompt)?)
    }
    fn say(&self, c: &Character, system: &str, prompt: &str) -> anyhow::Result<Value> {
        extract_json(&self.transport.call(&self.day_model, &self.reasoning_day, &c.id, system, prompt)?)
    }
    fn usage(&self) -> Value {
        let mut u = self.transport.usage();
        if let (Some(day), Some(Value::Object(night))) = (u.as_object_mut(), self.night.as_ref().map(|n| n.usage())) {
            day.extend(night);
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
    fn call(&self, model: &str, reasoning: &str, _key: &str, system: &str, prompt: &str) -> anyhow::Result<String> {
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
        // The server restarts itself in about three minutes after a crash (an illegal memory
        // access in vLLM, Oct 24): it is waited for, not taken for the service gone.
        let mut wait = 5;
        let v: Value = loop {
            let mut req = self.agent.post(&format!("{}/chat/completions", self.url));
            if let Some(k) = &self.key {
                req = req.set("Authorization", &format!("Bearer {k}"));
            }
            match req.send_json(&body) {
                Ok(r) => break r.into_json()?,
                Err(ureq::Error::Status(code, r)) if code < 500 && code != 429 => anyhow::bail!("local model {code}: {}", r.into_string().unwrap_or_default().chars().take(300).collect::<String>()),
                Err(e) if wait > 160 => return Err(ServiceDown(format!("local model failed: {e}")).into()),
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
    fn usage(&self) -> Value {
        let usage = self.usage.lock().unwrap();
        usage.iter().map(|(m, t)| (m.clone(), json!({"input": t[0], "cached": t[1], "output": t[2], "reasoning": t[3]}))).collect()
    }
}

/// Build the named brain: codex (direct API), hermes, or scripted. A claude-*
/// night model goes through the Claude CLI and a local:* model, day or night,
/// to the local server, an or:* one to OpenRouter, whatever the brain.
pub fn make(name: &str, day_model: &str, night_model: &str, reasoning_day: &str, reasoning_night: &str, tier: Option<String>) -> anyhow::Result<Box<dyn Brain>> {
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
    let own = |model: &str| ["claude-", "local:", "or:"].iter().any(|p| model.starts_with(p));
    let pick = |model: &str| -> anyhow::Result<Box<dyn Call>> {
        if model.starts_with("claude-") {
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
    Ok(Box::new(Llm { transport: pick(day_model)?, night, day_model: day_model.into(), night_model: night_model.into(), reasoning_day: reasoning_day.into(), reasoning_night: reasoning_night.into() }))
}

/// Offline brain: prefers productive options, never calls a model.
pub struct Scripted;

impl Brain for Scripted {
    fn decide(&self, w: &World, c: &Character, choices: &[Choice], _s: &str, _p: &str) -> anyhow::Result<(Decision, String)> {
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
        Ok((Decision { choice, args, why: "scripted".into(), plan: None, then: None }, String::new()))
    }
    fn reflect(&self, c: &Character, _s: &str, _p: &str) -> anyhow::Result<Value> {
        Ok(json!({"memories": [format!("{} slept.", c.name)], "plan": "keep working"}))
    }
    fn say(&self, _c: &Character, _s: &str, _p: &str) -> anyhow::Result<Value> {
        Ok(json!({"say": "Good day.", "end": true}))
    }
}

#[cfg(test)]
mod tests {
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
            transport: Box::new(ProbeCall { calls: calls.clone(), transport: "day", reply: Some("Ready, no JSON needed.") }),
            night: Some(Box::new(ProbeCall { calls: calls.clone(), transport: "night", reply })),
            day_model: day.into(), night_model: night.into(), reasoning_day: "low".into(), reasoning_night: "high".into(),
        };
        (brain, calls)
    }

    #[test]
    fn readiness_checks_both_configured_models_and_accepts_plain_text() {
        let (brain, calls) = probe_brain("luna", "sol", Some("Available"));
        brain.check_ready().unwrap();
        assert_eq!(*calls.lock().unwrap(), vec![("day".into(), "luna".into(), "low".into()), ("night".into(), "sol".into(), "high".into())]);
    }

    #[test]
    fn readiness_checks_shared_model_only_once() {
        let (brain, calls) = probe_brain("sol", "sol", None);
        brain.check_ready().unwrap();
        assert_eq!(calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn readiness_retains_service_error_and_model_context() {
        let (brain, _) = probe_brain("luna", "sol", None);
        let error = brain.check_ready().unwrap_err();
        assert!(service_down(&error));
        assert!(format!("{error:#}").contains("sol"));
        assert!(format!("{error:#}").contains("usage limit reached"));
    }

    #[test]
    fn readiness_rejects_empty_service_reply() {
        let (brain, _) = probe_brain("luna", "sol", Some(" \n"));
        assert!(service_down(&brain.check_ready().unwrap_err()));
    }

    #[test]
    fn scripted_readiness_needs_no_model_service() {
        make("scripted", "unavailable", "unavailable", "low", "low", None).unwrap().check_ready().unwrap();
    }

    #[test]
    fn truncated_reply_keeps_choice_and_args() {
        let d = parse_decision(r#"{"choice":5,"args":{"hours":1},"why":"I'll gather wheat here while there is still time, bringing"#, 10).unwrap();
        assert_eq!(d.choice, 4);
        assert_eq!(d.args["hours"], 1);
    }

    // Rule: prose after the JSON may contain braces; a reflection must not be lost to them.
    #[test]
    fn text_after_json_is_ignored() {
        let v = extract_json(r#"Here: {"plan": "fish"} (that's my {plan})"#).unwrap();
        assert_eq!(v["plan"], "fish");
    }
}
