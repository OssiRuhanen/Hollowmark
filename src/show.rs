//! The showcase on the public mirror (viewer/about.html, for visitors): a handful of the valley's
//! moments and one character's mind, a day's prompt and reply and the night's plan. Both come from
//! 20 sessions back, the delay at which the mirror opens other peoples' chapters, so no player reads a
//! rival's secret here sooner. Built once a session, after play, from the archive.
use crate::events::Event;
use crate::state::World;
use serde_json::{json, Value};
use std::io::{BufRead, Read, Seek, SeekFrom};
use std::path::Path;

const BACK: u64 = 20;
const SPAN: u64 = 20;
/// The moments worth a stranger's look, and how much.
const WEIGHT: &[(&str, u32)] = &[
    ("death", 10), ("wed", 9), ("siege", 9), ("raid", 9), ("spell", 8), ("recognise", 8), ("wergild", 8), ("scandal", 7),
    ("fleet_robbed", 6), ("wagon_robbed", 6), ("arrest", 6), ("bounty", 6), ("feast", 6), ("fetter", 5), ("rumor", 5),
    ("invent", 5), ("amends", 5), ("steal", 5), ("debt_broken", 4), ("treasure", 4), ("rescue", 4), ("discovered", 3),
];
/// Day deeds that show a mind at work, best first.
const DEEDS: &[&str] = &["steal", "offer", "persuade", "bribe", "preach", "band", "attack", "talk", "teach", "trade", "order", "give", "craft"];

pub fn build(dir: &Path, world: &World) -> Value {
    let starts: Vec<(u64, u64)> = std::fs::read_to_string(dir.join("sessions.jsonl")).unwrap_or_default().lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| Some((v["session"].as_u64()?, v["start_tick"].as_u64()?))).collect();
    let start = |s: u64| starts.iter().find(|(n, _)| *n == s).map(|(_, t)| *t);
    let then = world.session.saturating_sub(BACK);
    let moments = match (start(then.saturating_sub(SPAN)), start(then)) {
        (Some(a), Some(b)) => moments(dir, world, a, b),
        _ => vec![],
    };
    let peoples: Vec<Value> = world.factions.iter().map(|(id, f)| json!({"name": f.name, "folk": world.characters.values().filter(|c| c.alive && &c.faction == id).count()})).collect();
    json!({
        "session": world.session,
        "when": crate::state::clock(world.tick),
        "folk": world.characters.values().filter(|c| c.alive).count(),
        "peoples": peoples,
        "last": last_session(dir, world.session),
        "moments": moments,
        "mind": mind(dir, world, then),
    })
}

/// The events of ticks [from, to): the archive read from its end back, as far as it must go.
fn events(dir: &Path, from: u64, to: u64) -> Vec<Event> {
    let Ok(mut f) = std::fs::File::open(dir.join("events.jsonl")) else { return vec![] };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut back = 32u64 << 20;
    let at = loop {
        let at = size.saturating_sub(back);
        if at == 0 { break 0 }
        let mut r = std::io::BufReader::new(&f);
        if r.seek(SeekFrom::Start(at)).is_err() { return vec![] }
        let (mut skip, mut line) = (String::new(), String::new());
        let _ = r.read_line(&mut skip);
        let _ = r.read_line(&mut line);
        if serde_json::from_str::<Event>(&line).is_ok_and(|e| e.tick < from) { break at }
        back *= 2;
    };
    let mut text = String::new();
    if f.seek(SeekFrom::Start(at)).is_err() || f.read_to_string(&mut text).is_err() { return vec![] }
    text.lines().skip(usize::from(at > 0)).filter_map(|l| serde_json::from_str::<Event>(l).ok())
        .skip_while(|e| e.tick < from).take_while(|e| e.tick < to).collect()
}

fn moments(dir: &Path, world: &World, from: u64, to: u64) -> Vec<Value> {
    let weight = |k: &str| WEIGHT.iter().find(|(w, _)| *w == k).map_or(0, |(_, n)| *n);
    // A raid driven off, a thief caught in the act or a fight lost before it begins tell less.
    let mut all: Vec<Event> = events(dir, from, to).into_iter()
        .filter(|e| weight(&e.kind) > 0 && e.data.get("masked").is_none() && !e.text.contains("driven off"))
        .filter(|e| e.kind != "steal" || e.text.contains("unseen"))
        .collect();
    all.sort_by_key(|e| std::cmp::Reverse(weight(&e.kind)));
    let mut picked: Vec<Event> = vec![];
    for e in all {
        if picked.len() >= 12 { break }
        if picked.iter().filter(|p| p.kind == e.kind).count() < 2 { picked.push(e) }
    }
    picked.sort_by_key(|e| e.tick);
    picked.iter().map(|e| {
        let text = if e.text.chars().count() > 320 { format!("{}…", e.text.chars().take(320).collect::<String>().trim_end()) } else { e.text.clone() };
        json!({"when": crate::state::clock(e.tick), "kind": e.kind, "place": e.place.as_deref().map(|p| world.place_name(p)), "text": text})
    }).collect()
}

fn decisions(dir: &Path, session: u64) -> Vec<Value> {
    let Ok(f) = std::fs::File::open(dir.join(format!("decisions-{session}.jsonl"))) else { return vec![] };
    std::io::BufReader::new(f).lines().map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok()).collect()
}

/// The session just played: day decisions, how many the engine refused, and which models made them.
fn last_session(dir: &Path, session: u64) -> Value {
    let days: Vec<Value> = decisions(dir, session).into_iter().filter(|d| d.get("prompt").is_some() && d.get("night").is_none()).collect();
    let mut models = std::collections::BTreeMap::<String, u64>::new();
    for d in &days {
        *models.entry(d["model"].as_str().unwrap_or("").to_string()).or_default() += 1;
    }
    let refused = days.iter().filter(|d| !d["failed"].is_null()).count();
    json!({"decisions": days.len(), "refused": refused, "models": models, "nights": decisions(dir, session).iter().filter(|d| d.get("night").is_some()).count()})
}

/// One character's day deed from a session back, with the night that planned it: on no whisper of
/// their player's, a deed the engine took.
fn mind(dir: &Path, world: &World, session: u64) -> Value {
    let all = decisions(dir, session);
    let night = |who: &str| all.iter().find(|d| d["night"].as_str() == Some(who));
    let Some(day) = DEEDS.iter().find_map(|deed| all.iter().find(|d| {
        d["verb"].as_str() == Some(deed) && d["failed"].is_null() && d["prompt"].as_str().is_some_and(|p| !p.contains("whisper from beyond"))
            && d["who"].as_str().is_some_and(|w| night(w).is_some())
    })) else { return Value::Null };
    let who = day["who"].as_str().unwrap_or_default();
    let n = night(who).unwrap();
    let reply = |v: &Value| v.as_str().and_then(|s| serde_json::from_str::<Value>(s).ok()).unwrap_or_else(|| v.clone());
    let mut plan = reply(&n["reply"]);
    // A night's aside is the model's own, never shown (model welfare, Oct 2026).
    if let Some(o) = plan.as_object_mut() {
        o.remove("aside");
    }
    let night_prompt = n["prompt"].as_str().unwrap_or_default();
    let tick = day["tick"].as_u64().unwrap_or(0);
    let talk = all.iter().find(|d| d["talk"].as_array().is_some_and(|a| a.iter().any(|w| w == who)) && d["tick"].as_u64().is_some_and(|t| t >= tick));
    json!({
        "who": world.true_name(who),
        "session": session,
        "when": crate::state::clock(tick),
        "model": day["model"],
        "prompt": day["prompt"],
        "reply": reply(&day["reply"]),
        "verb": day["verb"],
        "night": {
            "chars": night_prompt.len(),
            "sections": night_prompt.lines().filter(|l| l.starts_with("== ") && l.ends_with(" ==")).map(|l| l.trim_matches(|c| c == '=' || c == ' ')).collect::<Vec<_>>(),
            "reply": plan,
        },
        "talk": talk.map(|t| json!({"when": crate::state::clock(t["tick"].as_u64().unwrap_or(0)), "about": t["about"], "transcript": t["transcript"]})),
    })
}
