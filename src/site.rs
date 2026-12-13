//! The public mirror (worker/): push a world's state, events and reports
//! there, and take in the groups friends submit with invite codes. The
//! engine stays the only authority: the worker holds copies and a queue.
//!
//! Config: ~/.config/hollowmark/site.json {"url": "https://...", "key": "<ADMIN_KEY>"}.

use crate::events::Log;
use crate::fog::{self, Eyes};
use crate::state::{GroupDef, RegionRequest, Law, World};
use rand::Rng;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Push at most this often during a run; the end of a session always pushes.
const PUSH_EVERY: Duration = Duration::from_secs(15);
/// The keeper's whole-valley views (2.5 and 1.1 MB of a push's 8 MB on Oct 29 2026) go up this seldom,
/// each alone: in the one batch the worker ran out of its 10 ms and failed one push in eleven with a 503.
const ALL_EVERY: Duration = Duration::from_secs(60);
const EVENT_BATCH: usize = 1000;

pub fn config_path() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".config/hollowmark/site.json")
}

pub struct Site {
    url: String,
    key: String,
    agent: ureq::Agent,
    /// Event lines the mirror already holds and where they end in
    /// events.jsonl (None until asked), so a push reads only what is new.
    pushed: Option<(usize, u64)>,
    last_push: Option<Instant>,
    /// When the keeper's whole-valley views last went up.
    last_all: Option<Instant>,
    /// The day's copy a visitor was last sent (visitor_view), so the same is not sent again every push.
    visitor_sent: Option<u64>,
}

impl Site {
    pub fn load() -> anyhow::Result<Site> {
        let path = config_path();
        let v: Value = serde_json::from_slice(&std::fs::read(&path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?)?;
        Ok(Site {
            url: v["url"].as_str().unwrap_or("").trim_end_matches('/').to_string(),
            key: v["key"].as_str().unwrap_or("").to_string(),
            agent: ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).build(),
            pushed: None,
            last_push: None,
            last_all: None,
            visitor_sent: None,
        })
    }

    /// The oldest word a player said to one of their own that waits on an answer (what passed between
    /// them before with it), or None.
    pub fn voice_next(&self) -> anyhow::Result<Option<Value>> {
        let v: Value = self.req("GET", "/admin/voice").call()?.into_json()?;
        Ok(Some(v).filter(|v| v["id"].is_u64()))
    }

    /// Their answer, or that none came.
    pub fn voice_reply(&self, id: u64, reply: Option<&str>) -> anyhow::Result<()> {
        self.req("POST", "/admin/voice").send_json(json!({"id": id, "reply": reply}))?;
        Ok(())
    }

    fn req(&self, method: &str, path: &str) -> ureq::Request {
        self.agent.request(method, &format!("{}{path}", self.url)).set("Authorization", &format!("Bearer {}", self.key))
    }

    /// Bring the mirror up to date with the world directory. Throttled
    /// unless `force`; reports go up only when forced (end of session).
    pub fn push(&mut self, dir: &Path, content: &crate::content::Content, force: bool) -> anyhow::Result<()> {
        if !force && self.last_push.is_some_and(|t| t.elapsed() < PUSH_EVERY) {
            return Ok(());
        }
        self.last_push = Some(Instant::now());
        let (mut from, offset) = match self.pushed {
            Some(p) => p,
            None => {
                let n = self.req("GET", "/admin/events/count").call()?.into_json::<Value>()?["n"].as_u64().unwrap_or(0) as usize;
                let text = std::fs::read_to_string(dir.join("events.jsonl")).unwrap_or_default();
                // The mirror holds more than this world has: it shows another world.
                if n > text.lines().count() {
                    self.req("POST", "/admin/reset").call()?;
                    (0, 0)
                } else {
                    (n, text.split_inclusive('\n').take(n).map(|l| l.len() as u64).sum())
                }
            }
        };
        let mut f = std::fs::File::open(dir.join("events.jsonl"))?;
        std::io::Seek::seek(&mut f, std::io::SeekFrom::Start(offset))?;
        let mut text = String::new();
        std::io::Read::read_to_string(&mut f, &mut text)?;
        // A line still being written waits for the next push.
        let whole = text.rfind('\n').map_or(0, |i| i + 1);
        let mut world = World::load(dir)?;
        world.read_hiding(content);
        let eyes: BTreeMap<String, Eyes> = world.factions.keys().map(|f| (f.clone(), Eyes::of(&world, Some(f)))).collect();
        let lines: Vec<String> = text[..whole].lines().map(|l| mirror_line(&eyes, l)).collect();
        for chunk in lines.chunks(EVENT_BATCH) {
            self.req("POST", "/admin/events").send_json(json!({"from": from, "lines": chunk}))?;
            from += chunk.len();
        }
        self.pushed = Some((from, offset + whole as u64));
        // Each people's view, whole and lean, a visitor's, and the whole valley under "all" for the
        // keeper's codes (the worker's GOD_CODES).
        let state = public_value(dir, content)?;
        let members: Map<String, Value> = world.characters.iter().map(|(id, c)| (id.clone(), json!({"faction": c.faction, "alive": c.alive, "voice": (!c.voice_of.is_empty()).then_some(&c.voice_of)}))).collect();
        let mut views = vec![];
        let (day, upto) = match visitor_view(dir, &state, from) {
            Some((day, v)) => {
                if self.visitor_sent != Some(day) {
                    views.push(("fog".to_string(), serde_json::to_vec(&v)?));
                }
                (Some(day), v["log_upto"].as_u64())
            }
            None => {
                views.push(("fog".to_string(), serde_json::to_vec(&fog::view(&world, &state, &Eyes::of(&world, None)))?));
                (None, None)
            }
        };
        views.push(("members".to_string(), serde_json::to_vec(&json!({"session": world.session, "of": members, "visitor_upto": upto}))?));
        for (f, e) in &eyes {
            let v = fog::view(&world, &state, e);
            views.push((format!("fogl:{f}"), lean_state(&v)?));
            views.push((format!("fog:{f}"), serde_json::to_vec(&v)?));
        }
        self.put_all(views)?;
        self.visitor_sent = day;
        // After the peoples' views, so a busy worker failing these keeps none of those back.
        if force || self.last_all.is_none_or(|t| t.elapsed() >= ALL_EVERY) {
            self.last_all = Some(Instant::now());
            self.put_all(vec![("fogl:all".to_string(), lean_state(&state)?)])?;
            self.put_all(vec![("fog:all".to_string(), serde_json::to_vec(&state)?)])?;
        }
        if force {
            self.push_reports(dir)?;
        }
        Ok(())
    }

    /// The views go up in one request: one each, a push was 15 of the worker's requests every 30 s,
    /// some 43,000 a day of the plan's 100,000 (Oct 29 2026). The body is a JSON line of [key, bytes]
    /// pairs, then the views one after another.
    fn put_all(&self, views: Vec<(String, Vec<u8>)>) -> anyhow::Result<()> {
        let head: Vec<Value> = views.iter().map(|(k, v)| json!([k, v.len()])).collect();
        let mut body = serde_json::to_vec(&head)?;
        body.push(b'\n');
        for (_, v) in &views {
            body.extend_from_slice(v);
        }
        // A worker from before the batch answers 404; one over its CPU time, 503: each then goes alone.
        match self.req("POST", "/admin/fogs").send_bytes(&body) {
            Err(ureq::Error::Status(..)) => {
                for (key, v) in views {
                    self.req("PUT", &format!("/admin/fog/{key}")).set("Content-Type", "application/json").send_bytes(&v)?;
                }
                Ok(())
            }
            r => r.map(|_| ()).map_err(Into::into),
        }
    }

    /// Send the reports and lives.
    pub fn push_reports(&self, dir: &Path) -> anyhow::Result<()> {
        // Logos's reports only: a session's health report tells of every people.
        let reports: Vec<Value> = crate::server::reports(dir).into_iter().filter(|r| !r["name"].as_str().is_some_and(|n| n.starts_with("session-"))).collect();
        self.req("PUT", "/admin/reports").set("Content-Type", "application/json").send_bytes(&serde_json::to_vec(&reports)?)?;
        // The visitors' showcase alone, so a view too big for the mirror (lives:all past D1's row, Dec 2026) holds it not back.
        let world = World::load(dir)?;
        self.put_all(vec![("show".to_string(), serde_json::to_vec(&crate::show::build(dir, &world))?)])?;
        // Lives as each people knows them, and a visitor.
        let all = mirror_lives(serde_json::from_slice(&crate::server::lives(dir))?);
        if !all.is_null() {
            let mut views = vec![("lives:all".to_string(), serde_json::to_vec(&all)?), ("lives".to_string(), serde_json::to_vec(&fog::lives(&all, &Eyes::of(&world, None)))?)];
            for f in world.factions.keys() {
                views.push((format!("lives:{f}"), serde_json::to_vec(&fog::lives(&all, &Eyes::of(&world, Some(f))))?));
            }
            self.put_all(views)?;
        }
        Ok(())
    }

    /// Mirror a world from scratch (after switching which world is public).
    pub fn sync(&mut self, dir: &Path, content: &crate::content::Content) -> anyhow::Result<()> {
        self.req("POST", "/admin/reset").call()?;
        self.pushed = Some((0, 0));
        self.push(dir, content, true)
    }

    /// Take submitted groups into the world. Only between sessions of that
    /// world. The verdicts wait in the world until `send_verdicts`, after the
    /// world is saved. Returns one line per group for the log.
    pub fn intake(&self, world: &mut World, wdef: &crate::content::WorldDef, log: &mut Log) -> anyhow::Result<Vec<String>> {
        let pending: Vec<Value> = self.req("GET", "/admin/groups").call()?.into_json()?;
        let mut out = vec![];
        // Those their players sent away go first, so their places are free for newcomers.
        for id in std::mem::take(&mut world.leaving) {
            if world.characters.contains_key(&id) {
                let (name, place) = world.depart(&id);
                log.push(world.tick, "leave", Some(&place), &[&id], format!("{name} sets off on a long journey beyond the valley and does not return."));
                out.push(format!("{name} left the valley, sent away by their player"));
            }
        }
        // A region Logos has not shaped in a week is turned away, so its player may send the group
        // again: a group left "building" could never be changed or sent anew.
        let (stale, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut world.region_requests).into_iter().partition(|r| world.tick >= r.tick + REGION_WAIT);
        world.region_requests = keep;
        for r in stale {
            world.verdicts.insert(r.code, verdict(&Err(anyhow::anyhow!("your region could not be shaped from its description; send the group again, with another description or a home in the valley"))));
            out.push(format!("{}'s region was not shaped in time and is turned away", r.group["name"].as_str().unwrap_or("?")));
        }
        for p in pending {
            let code = p["code"].as_str().unwrap_or("").to_string();
            if world.verdicts.contains_key(&code) {
                continue;
            }
            let g = &p["group"];
            // A region of their own: Logos shapes it from the description first.
            if g["home"] == "new" {
                let text = g["region"].as_str().unwrap_or("").trim().to_string();
                world.region_requests.retain(|r| r.code != code);
                world.region_requests.push(RegionRequest { code: code.clone(), group: g.clone(), text, tick: world.tick });
                world.verdicts.insert(code.clone(), json!({"status": "building"}));
                out.push(format!("{} asks for a region of their own", g["name"].as_str().unwrap_or("?")));
                continue;
            }
            let result = admit(world, g, log);
            world.verdicts.insert(code.clone(), verdict(&result));
            out.push(match result {
                Ok(ids) => format!("{} joined at {} ({})", g["name"].as_str().unwrap_or("?"), g["home"].as_str().unwrap_or("?"), ids.join(", ")),
                Err(e) => format!("rejected {}: {e}", g["name"].as_str().unwrap_or("?")),
            });
        }
        // A character added to a group already here joins its faction at home, or the
        // faction the player picked. A mirror
        // without additions yet (an older worker) is no reason to stop taking groups in.
        let adds: Vec<Value> = self.req("GET", "/admin/additions").call().ok().and_then(|r| r.into_json().ok()).unwrap_or_default();
        for a in adds {
            let key = format!("add:{}", a["id"]);
            if world.verdicts.contains_key(&key) {
                continue;
            }
            // The group's first still in the world: the first may have been sent away.
            let owner = a["owners"].as_array().into_iter().flatten().find_map(|o| o.as_str().and_then(|o| world.characters.get(o)));
            let faction = a["character"]["join"].as_str().map(String::from).or_else(|| owner.map(|c| c.faction.clone()));
            // A player's second people: the character founds it, as a group of one.
            let found = &a["character"]["found"];
            let result = if found.is_object() {
                let mut g = found.clone();
                g["characters"] = json!([a["character"]]);
                admit(world, &g, log)
            } else {
                match faction {
                    // A people gone from the valley rises again at its home with the one who joins it, and
                    // takes back what stands there unowned (Nagash came to the Necropolis after House of Vel left).
                    Some(f) if !world.factions.contains_key(&f) && wdef.factions.contains_key(&f) => revive(world, wdef, &f, &a["character"], log),
                    Some(f) => admit(world, &json!({"join": f, "characters": [a["character"]]}), log),
                    None => Err(anyhow::anyhow!("the group's people are gone from the valley")),
                }
            };
            world.verdicts.insert(key, verdict(&result));
            let name = a["character"]["name"].as_str().unwrap_or("?");
            out.push(match result {
                Ok(ids) => format!("{name} joined their group ({}; code {})", ids.join(", "), a["code"].as_str().unwrap_or("?")),
                Err(e) => format!("rejected {name} (code {}): {e}", a["code"].as_str().unwrap_or("?")),
            });
        }
        Ok(out)
    }

    /// Tell the mailbox how the groups fared. Call after saving the world, and
    /// save again after: a verdict leaves the world only once it is delivered.
    pub fn send_verdicts(&self, world: &mut World) {
        for (code, v) in world.verdicts.clone() {
            let path = match code.strip_prefix("add:") {
                Some(id) => format!("/admin/additions/{id}"),
                None => format!("/admin/groups/{code}"),
            };
            match self.req("POST", &path).send_json(v) {
                Ok(_) => {
                    world.verdicts.remove(&code);
                }
                // The log is read by the chat Logos: the invite code stays out of it.
                Err(e) => eprintln!("a verdict not delivered: {}", e.to_string().replace(&code, "<code>")),
            }
        }
    }

    /// Take the whispers and proposals players sent since the last one taken:
    /// a whisper reaches its character, a proposal waits in the log for Logos.
    /// The last id is saved with the world, so a crash neither loses nor repeats one.
    /// Each taken is kept in mail-log.jsonl with its tick, for a shadow of the session to hear the same.
    pub fn messages(&self, dir: &Path, world: &mut World, content: &crate::content::Content, log: &mut Log) -> anyhow::Result<()> {
        let msgs: Vec<Value> = self.req("GET", &format!("/admin/messages?after={}", world.mailbox_seen)).call()?.into_json()?;
        if !msgs.is_empty() {
            use std::io::Write;
            let lines: String = msgs.iter().map(|m| format!("{}\n", json!({"tick": world.tick, "kind": m["kind"], "to": m["to"], "text": m["text"], "group": m["group"]}))).collect();
            let _ = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("mail-log.jsonl")).and_then(|mut f| f.write_all(lines.as_bytes()));
        }
        for m in msgs {
            world.mailbox_seen = world.mailbox_seen.max(m["id"].as_u64().unwrap_or(0));
            let to = m["to"].as_str().unwrap_or("");
            apply_message(world, content, log, m["kind"].as_str().unwrap_or(""), to, mail_text(&m), m["group"].as_str().unwrap_or("A player"));
        }
        Ok(())
    }

    pub fn new_codes(&self, n: usize, note: Option<&str>) -> anyhow::Result<Vec<String>> {
        const WORDS: [&str; 16] = ["ash", "bone", "crow", "dusk", "ember", "fen", "grave", "hollow", "iron", "lantern", "mire", "oak", "raven", "salt", "thorn", "wren"];
        let mut rng = rand::thread_rng();
        // Two words and six digits: one word and four (160,000 codes) could be swept in an hour.
        let mut word = || WORDS[rng.gen_range(0..WORDS.len())];
        let codes: Vec<String> = (0..n).map(|_| format!("{}-{}-{:06}", word(), word(), rand::thread_rng().gen_range(0..1_000_000))).collect();
        self.req("POST", "/admin/codes").send_json(json!({"codes": codes.iter().map(|c| json!({"code": c, "note": note})).collect::<Vec<_>>()}))?;
        Ok(codes)
    }

    pub fn codes(&self) -> anyhow::Result<Vec<Value>> {
        Ok(self.req("GET", "/admin/codes").call()?.into_json()?)
    }

    pub fn set_account(&self, who: &str, state: &str) -> anyhow::Result<Vec<Value>> {
        Ok(self.req("POST", "/admin/accounts").send_json(json!({"who": who, "state": state}))?.into_json()?)
    }

    /// Seats for new accounts: set with Some(n), read with None.
    pub fn seats(&self, n: Option<u64>) -> anyhow::Result<u64> {
        let r: Value = self.req("POST", "/admin/seats").send_json(json!({"n": n}))?.into_json()?;
        Ok(r["seats"].as_u64().unwrap_or(0))
    }

    pub fn feedback(&self, after: u64) -> anyhow::Result<Vec<Value>> {
        Ok(self.req("GET", &format!("/admin/feedback?after={after}")).call()?.into_json()?)
    }

    pub fn tools(&self) -> anyhow::Result<Vec<Value>> {
        Ok(self.req("GET", "/admin/tools").call()?.into_json()?)
    }
}

/// How long a region request waits for Logos to shape it: two wakes and more.
const REGION_WAIT: u64 = 7 * 24;

pub fn verdict(result: &anyhow::Result<Vec<String>>) -> Value {
    match result {
        Ok(ids) => json!({"status": "accepted", "ids": ids}),
        Err(e) => json!({"status": "rejected", "reason": e.to_string()}),
    }
}

/// The world as the public sees it: everything but the invite codes (waiting
/// regions and undelivered verdicts are keyed by them), with each place's
/// plots in use and in all, which the viewer cannot work out without the content.
pub fn public_state(dir: &Path, content: &crate::content::Content) -> anyhow::Result<Vec<u8>> {
    Ok(serde_json::to_vec(&public_value(dir, content)?)?)
}

/// The world as a people knows it (a visitor's with None), as the mirror serves it.
pub fn fog_state(dir: &Path, content: &crate::content::Content, people: Option<&str>) -> anyhow::Result<Vec<u8>> {
    let mut world = World::load(dir)?;
    world.read_hiding(content);
    Ok(serde_json::to_vec(&fog::view(&world, &public_value(dir, content)?, &Eyes::of(&world, people)))?)
}

/// The lives as the mirror holds them: within D1's row of about 2 MB (lives:all, 9.9 MB, failed every
/// session from Dec 5 2026). The valley's own marks go (7 MB, mostly world events, read by no page;
/// Logos reads the whole file), a life keeps its newest 100 marks and a people its newest 400.
fn mirror_lives(mut all: Value) -> Value {
    if let Some(o) = all.as_object_mut() {
        o.remove("valley");
    }
    let newest = |v: &mut Value, n: usize| {
        if let Some(a) = v.as_array_mut() {
            let cut = a.len().saturating_sub(n);
            a.drain(..cut);
        }
    };
    for l in all["people"].as_object_mut().into_iter().flat_map(|m| m.values_mut()) {
        newest(&mut l["marks"], 100);
    }
    for m in all["peoples"].as_object_mut().into_iter().flat_map(|m| m.values_mut()) {
        newest(m, 400);
    }
    all
}

/// How far behind a visitor sees the valley, and how often a copy of it is kept for them.
const VISITOR_BEHIND: u64 = 10 * 86_400;
const VISITOR_EVERY: u64 = 86_400;

/// A visitor (no code) sees the whole valley as it stood ten days ago, not only what everyone knows
/// (Ossi, Dec 8 2026: the site is shown on a CV, and a visitor's fog showed a near-empty map; ten days
/// tells a player nothing of a rival's now). A lean copy is kept in <world>/visitor/ once a day, without
/// what players wrote (whispers, questions, secrets, paths, tips, courses, proposals) and what only a
/// people's own pages read; `log` is how many log lines there were, where a visitor's log ends. None until a copy is old
/// enough: the visitor then sees the valley through fog, as before. Returns the copy's day and state.
fn visitor_view(dir: &Path, state: &Value, log: usize) -> Option<(u64, Value)> {
    let keep = dir.join("visitor");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let mut days: Vec<u64> = std::fs::read_dir(&keep).into_iter().flatten().flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json")?.parse().ok()).collect();
    days.sort();
    if days.last().is_none_or(|d| now.saturating_sub(*d) >= VISITOR_EVERY) {
        let mut v = state.clone();
        strip_player_details(&mut v);
        v["shown_at"] = json!(now);
        v["log_upto"] = json!(log);
        let bytes = lean_state(&v).ok()?;
        if std::fs::create_dir_all(&keep).is_ok() && std::fs::write(keep.join(format!("{now}.json")), bytes).is_ok() {
            days.push(now);
        }
    }
    let day = *days.iter().rev().find(|d| now.saturating_sub(**d) >= VISITOR_BEHIND)?;
    for d in days.iter().filter(|d| **d < day) {
        let _ = std::fs::remove_file(keep.join(format!("{d}.json")));
    }
    let bytes = std::fs::read(keep.join(format!("{day}.json"))).ok()?;
    // Older daily copies still hold the active and queued whispers.
    let mut v = serde_json::from_slice(&bytes).ok()?;
    strip_player_details(&mut v);
    Some((day, v))
}

fn strip_player_details(v: &mut Value) {
    for c in v["characters"].as_object_mut().into_iter().flat_map(|m| m.values_mut()).filter_map(Value::as_object_mut) {
        for &k in fog::WHISPERS.iter().chain(&["secret", "sighted", "seen", "intel", "trail"]) {
            c.remove(k);
        }
    }
    for f in v["factions"].as_object_mut().into_iter().flat_map(|m| m.values_mut()).filter_map(Value::as_object_mut) {
        for k in ["course", "course_deeds", "proposals", "wish", "asked", "build_view", "work_view", "trade_view"] {
            f.remove(k);
        }
    }
}

/// The public state without what only a person's page reads: four fifths of it were
/// characters' thoughts and minds, fetched by every viewer every 15 s for the map.
/// Kept: the last four thoughts, and of the mind the plan, goals, study, last memory and feelings.
fn lean_state(v: &Value) -> anyhow::Result<Vec<u8>> {
    let mut v = v.clone();
    for c in v["characters"].as_object_mut().into_iter().flat_map(|m| m.values_mut()) {
        if let Some(t) = c["thoughts"].as_array_mut() {
            let n = t.len().saturating_sub(4);
            t.drain(..n);
        }
        let m = &c["mind"];
        let relations: serde_json::Map<String, Value> = m["relations"].as_object().into_iter().flatten()
            .map(|(k, r)| (k.clone(), json!({"feeling": r["feeling"], "trust": r["trust"]}))).collect();
        let last = m["memories"].as_array().and_then(|a| a.last()).cloned();
        c["mind"] = json!({"plan": m["plan"], "goals": m["goals"], "study": m["study"], "relations": relations, "memories": last.into_iter().collect::<Vec<_>>()});
    }
    Ok(serde_json::to_vec(&v)?)
}

fn public_value(dir: &Path, content: &crate::content::Content) -> anyhow::Result<Value> {
    let world = World::load(dir)?;
    let mut v = serde_json::to_value(&world)?;
    if let Some(o) = v.as_object_mut() {
        o.remove("region_requests");
        o.remove("verdicts");
    }
    // The seals' answers and the rites tried on them are the quest: every people's and visitor's view
    // carried them (place, things, hour, skill) until Nov 4 2026.
    if let Some(w) = v["wyrm"].as_object_mut() {
        w.remove("seals");
        w.remove("rites");
        w.remove("bane");
    }
    // The faith tab: each faith's founding people, believers by people and gifts, and the beliefs one may pick.
    for (name, _) in &world.faiths {
        let mut by: BTreeMap<String, u32> = BTreeMap::new();
        for c in world.characters.values().filter(|c| c.alive && &c.faith == name) {
            *by.entry(c.faction.clone()).or_default() += 1;
        }
        v["faiths"][name]["people"] = json!(crate::state::faith_people(&world, name));
        v["faiths"][name]["believers"] = json!(by);
        v["faiths"][name]["gifts"] = json!(crate::state::faith_gifts(&world, content, name));
    }
    v["belief_defs"] = json!(content.beliefs);
    let mut opens: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for d in content.buildings.values().filter(|d| !d.belief.is_empty()) {
        opens.entry(d.belief.as_str()).or_default().push(d.name.as_str());
    }
    v["belief_slots"] = json!(opens);
    for (pid, p) in &world.places {
        let free = world.free_plots(pid, content);
        let walls: i32 = p.buildings.iter().map(|b| content.buildings.get(&b.kind).map_or(0, |d| d.plots) as i32 * b.level as i32).sum();
        let total = p.plots as i32 + walls;
        v["places"][pid]["plots_used"] = json!(total - free);
        v["places"][pid]["plots_total"] = json!(total);
    }
    // How each war stands, for the map's war view: the tally in its first people's favour and its day.
    for k in world.wars.keys() {
        if let Some((score, days)) = k.split_once('|').and_then(|(a, b)| crate::war::standing(&world, a, b)) {
            v["wars"][k]["standing"] = json!(score);
            v["wars"][k]["days"] = json!(days);
        }
    }
    // What each market pays and asks for what it holds (regions), for the map's trade view.
    for (pid, m) in &world.markets {
        let prices: BTreeMap<&String, (u32, u32)> = m.stock.keys().map(|i| (i, (crate::economy::pays(&world, content, pid, i), crate::economy::asks(&world, content, pid, i)))).collect();
        v["markets"][pid]["prices"] = json!(prices);
    }
    // What its course and paths ask beside what its members did, the last five sessions, for the
    // people's own voice only (fog keeps it from others): the Pact's agent whispered "no band until
    // a verified target" for 20 sessions of war and never saw that 0 bands came of its course (Nov 6 2026).
    // An ask health marks "spent" (the seals once the wyrm is slain) is done, not undone: Ashford's
    // voice read "seal 0" for 82 sessions after Vharrun fell (Nov 20 2026).
    let mut deeds: BTreeMap<String, BTreeMap<String, (u64, bool)>> = BTreeMap::new();
    for n in world.session.saturating_sub(4)..=world.session {
        let Ok(r) = std::fs::read(dir.join(format!("reports/session-{n}.json"))) else { continue };
        let r: Value = serde_json::from_slice(&r).unwrap_or_default();
        for (fid, asks) in r["course_deeds"].as_object().into_iter().flatten() {
            for (deed, k) in asks.as_object().into_iter().flatten() {
                let e = deeds.entry(fid.clone()).or_default().entry(deed.clone()).or_default();
                e.0 += k.as_u64().unwrap_or(0);
                e.1 |= k == "spent";
            }
        }
    }
    for (fid, d) in deeds {
        if world.factions.contains_key(&fid) {
            v["factions"][&fid]["course_deeds"] = json!(format!("what its course and paths ask, done by its members in the last 5 sessions: {}", d.iter().map(|(k, (n, spent))| if *spent { format!("{k} done, nothing left to do") } else { format!("{k} {n}") }).collect::<Vec<_>>().join(", ")));
        }
    }
    // Renown is the valley's to know, whoever looks: the worth of the treasures in each store.
    for fid in world.factions.keys() {
        v["factions"][fid]["renown"] = json!(world.renown(fid, content));
        v["factions"][fid]["faith_room"] = json!(world.faiths.keys().filter(|n| crate::state::faith_people(&world, n) == *fid).map(|n| (n.clone(), crate::state::belief_room(&world, content, n))).collect::<BTreeMap<_, _>>());
        // What it wants, what others want of it, what its wagons sell: its own voice's Trade panel (fog keeps it from others).
        v["factions"][fid]["trade_view"] = crate::economy::trade_view(&world, content, fid);
        v["factions"][fid]["work_view"] = crate::creatures::work_view(&world, content, fid);
        v["factions"][fid]["build_view"] = crate::actions::build_view(&world, content, fid);
        v["factions"][fid]["build_view"]["here"] = crate::actions::build_here(&world, content, fid);
        v["factions"][fid]["renown_from"] = json!(world.renown_parts(fid, content));
        // Where each people is heading, the valley's to know (Ossi, Dec 2 2026: players should see
        // which way the other peoples grow): its rank on each path it has started, highest first.
        let mut paths: Vec<(u32, String)> = content.paths.iter().map(|(id, p)| (world.path_rank(content, fid, id), format!("{} {}", p.icon, p.name))).filter(|r| r.0 > 0).collect();
        paths.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        v["factions"][fid]["path_ranks"] = json!(paths.into_iter().map(|(r, n)| (n, r)).collect::<Vec<_>>());
    }
    for (id, c) in world.characters.iter().filter(|(_, c)| c.alive) {
        let (gear, odds) = crate::combat::sheet(c, content);
        v["characters"][id]["fighting"] = json!({"gear": gear, "odds": odds});
        // Who carries a relic is the valley's to know, as the night tells everyone: the map makes them glow.
        let relics: Vec<&String> = c.inventory.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.renown > 0)).map(|(k, _)| k).collect();
        if !relics.is_empty() {
            v["characters"][id]["relics"] = json!(relics);
        }
        // What they are seen wearing and wielding, for the map's figures: armour by its look, a
        // weapon by its kind and colour, a shield.
        let worn = |kind: &str| gear.iter().find(|k| content.items[**k].kind == kind).map(|k| &content.items[*k]);
        let weapon = crate::actions::wielded(c, content).0.map(|k| &content.items[k]);
        v["characters"][id]["wear"] = json!({
            "armor": worn("armor").map_or("", |d| d.look.as_str()),
            "weapon": weapon.map_or("", |d| d.arm.as_str()),
            "weapon_look": weapon.map_or("", |d| d.look.as_str()),
            "shield": worn("shield").is_some(),
        });
        // Where they stand among other peoples (state::trust), for their own people's card: best first.
        let st = world.standing(id);
        v["characters"][id].as_object_mut().unwrap().remove("trust");
        if !st.is_empty() {
            v["characters"][id]["standing"] = json!(st.iter().map(|(f, t, via)| json!({"people": f, "trust": (f64::from(*t) * 10.0).round() / 10.0, "as": crate::state::trust_name(*t), "via": via})).collect::<Vec<_>>());
        }
        if let Some(vt) = crate::actions::virtue_of(content, c) {
            v["characters"][id]["virtue_now"] = json!(if c.fading { format!("{} (fading)", vt.name) } else { vt.name.clone() });
            v["characters"][id]["virtue_does"] = json!(vt.effect);
        }
        // A flaw and how it holds them now, for the card.
        if let Some(f) = crate::actions::flaw_of(content, c) {
            let mut now = vec![if c.eased { format!("{} (weakened)", f.name) } else { f.name.clone() }];
            if c.drunk > 0 {
                now.push(format!("drunk {}h", c.drunk));
            }
            if c.craving >= crate::actions::crave_after(c) {
                now.push("hands shaking".into());
            }
            if c.vowed {
                now.push(format!("vow kept {}/7 days", c.kept / 24));
            }
            v["characters"][id]["flaw_now"] = json!(now.join(" · "));
            v["characters"][id]["flaw_does"] = json!(f.effect);
        }
    }
    Ok(v)
}

/// A people gone from the valley rises again at its home with the one who joins it, and takes back
/// what stands there unowned (Nagash came to the Necropolis after House of Vel had left).
fn revive(world: &mut World, wdef: &crate::content::WorldDef, f: &str, character: &Value, log: &mut Log) -> anyhow::Result<Vec<String>> {
    let d = &wdef.factions[f];
    let hostile: Vec<&String> = d.hostile.iter().filter(|h| world.factions.contains_key(*h)).collect();
    let g: GroupDef = serde_json::from_value(json!({
        "faction": f, "name": d.name, "home": d.home, "governance": d.governance, "hostile": hostile, "characters": [character], "player": true,
    }))?;
    let ids = arrive(world, &g, log)?;
    for b in world.places.get_mut(&d.home).into_iter().flat_map(|p| p.buildings.iter_mut()).filter(|b| b.faction.is_none() && b.owner.is_none()) {
        b.faction = Some(f.to_string());
    }
    Ok(ids)
}

/// A submitted group founds a new faction, or with `join` arrives at an
/// existing faction's home as its new members.
pub fn admit(world: &mut World, g: &Value, log: &mut Log) -> anyhow::Result<Vec<String>> {
    if let Some(join) = g["join"].as_str() {
        let Some(f) = world.factions.get(join) else { anyhow::bail!("no faction {join} in the valley") };
        let def: GroupDef = serde_json::from_value(json!({
            "faction": join, "name": f.name, "home": f.home, "characters": g["characters"], "player": true,
        }))?;
        return arrive(world, &def, log);
    }
    let name = g["name"].as_str().unwrap_or("").trim();
    let faction: String = crate::actions::norm(name).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>().trim_matches('_').to_string();
    if faction.is_empty() {
        anyhow::bail!("the group name needs some letters");
    }
    if world.factions.contains_key(&faction) || world.factions.values().any(|f| f.name.eq_ignore_ascii_case(name)) {
        anyhow::bail!("a faction called {name} already exists");
    }
    // A foe that left the valley while the group waited is no reason to turn the group away.
    let hostile: Vec<&str> = g["hostile"].as_array().map(|a| a.iter().filter_map(|h| h.as_str()).filter(|h| world.factions.contains_key(*h)).collect()).unwrap_or_default();
    // A players' people is ruled by its council: its members vote, so whoever sways them has a say,
    // and no voice beyond rules through one despot (the user, Oct 29 2026).
    let def: GroupDef = serde_json::from_value(json!({
        "faction": faction, "name": name, "home": g["home"], "governance": "council",
        "hostile": hostile, "characters": g["characters"], "player": true, "sigil": g["sigil"].as_str().unwrap_or(""),
    }))?;
    arrive(world, &def, log)
}

fn arrive(world: &mut World, def: &GroupDef, log: &mut Log) -> anyhow::Result<Vec<String>> {
    let (ids, left) = world.add_group(def)?;
    let tick = world.tick;
    for (id, who, place) in &left {
        log.push(tick, "leave", Some(place), &[id], format!("{who} sets off on a long journey beyond the valley and does not return."));
    }
    let names: Vec<String> = ids.iter().map(|id| world.char_name(id)).collect();
    log.push(tick, "arrival", Some(&def.home), &ids.iter().map(String::as_str).collect::<Vec<_>>(), format!("{} arrive at {} as {}.", names.join(", "), world.place_name(&def.home), def.name));
    Ok(ids)
}

/// An event line as it goes up: marked first with who sees it (fog.rs), so the mirror reads it
/// cheaply; a mask's wearer is seen by their own people, and shown to all under its alias.
fn mirror_line(eyes: &BTreeMap<String, Eyes>, l: &str) -> String {
    let Ok(mut e) = serde_json::from_str::<crate::events::Event>(l) else { return l.to_string() };
    let to = json!(fog::tag(eyes, &e));
    let Some(m) = e.data.as_object_mut().and_then(|d| d.remove("masked")) else { return format!("{{\"to\":{to},{}", &l[1..]) };
    for a in e.actors.iter_mut() {
        if let Some(al) = m[a.as_str()].as_str() {
            *a = al.to_string();
        }
    }
    // A fight's replay lists its fighters by id: a masked one's is the alias there too.
    for f in e.data.get_mut("fighters").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(al) = f["id"].as_str().and_then(|id| m[id].as_str()).map(str::to_string) {
            f["id"] = al.into();
        }
    }
    if e.data.as_object().is_some_and(|d| d.is_empty()) {
        e.data = Value::Null;
    }
    let l = serde_json::to_string(&e).unwrap();
    format!("{{\"to\":{to},{}", &l[1..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Character, MAX_CHARACTERS};

    fn full_valley(npcs: usize) -> World {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let def = crate::content::load_world_def(&dir, &content).unwrap();
        let mut world = World::from_def(&def, &content);
        world.characters.clear();
        for i in 0..MAX_CHARACTERS {
            let id = format!("resident_{i:02}");
            let mut c = Character::new(&id, &id, "ashford", "human", "ashford", "p", "g");
            c.player = i >= npcs;
            world.characters.insert(id, c);
        }
        world
    }

    fn joining_group() -> Value {
        json!({"join": "ashford", "characters": [
            {"name": "One", "persona": "p", "seed_goal": "g"},
            {"name": "Two", "persona": "p", "seed_goal": "g"},
            {"name": "Three", "persona": "p", "seed_goal": "g"}
        ]})
    }

    // Bug (Nov 4 2026): every people's and visitor's view carried the seals' answers (place, things, hour, skill).
    #[test]
    fn the_seals_answers_never_reach_the_site() {
        let content = crate::content::Content::load(Path::new("content")).unwrap();
        let mut world = World::from_def(&crate::content::load_world_def(Path::new("content"), &content).unwrap(), &content);
        world.wyrm.seals.push(crate::wyrm::Seal { n: 1, place: "mirelake".into(), ..Default::default() });
        world.wyrm.bane = Some("sword".into());
        let dir = std::env::temp_dir().join(format!("hollowmark-seals-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        world.save(&dir).unwrap();
        let v = public_value(&dir, &content).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert!(v["wyrm"].get("seals").is_none() && v["wyrm"].get("bane").is_none());
    }

    #[test]
    fn old_visitor_copies_hide_active_and_queued_whispers_and_course_deeds() {
        let dir = std::env::temp_dir().join(format!("hollowmark-visitor-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("visitor")).unwrap();
        let state = json!({
            "log_upto": 42,
            "characters": {"a": {"name": "A", "whisper": {"text": "now"}, "queued": [{"text": "next"}], "whispers": [], "called": true}},
            "factions": {"b": {"name": "B", "course": "plan", "course_deeds": "raid 1"}}
        });
        std::fs::write(dir.join("visitor/1.json"), state.to_string()).unwrap();
        let (_, v) = visitor_view(&dir, &state, 99).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(v, json!({"log_upto": 42, "characters": {"a": {"name": "A"}}, "factions": {"b": {"name": "B"}}}));
    }

    // What a people's course came to is its own voice's to read: the fog keeps it from other peoples.
    #[test]
    fn course_deeds_reach_only_their_own_people() {
        let content = crate::content::Content::load(Path::new("content")).unwrap();
        let world = World::from_def(&crate::content::load_world_def(Path::new("content"), &content).unwrap(), &content);
        let dir = std::env::temp_dir().join(format!("hollowmark-deeds-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("reports")).unwrap();
        world.save(&dir).unwrap();
        std::fs::write(dir.join(format!("reports/session-{}.json", world.session)), json!({"course_deeds": {"ashford": {"raid": 0, "build": 3}}}).to_string()).unwrap();
        let v = public_value(&dir, &content).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert!(v["factions"]["ashford"]["course_deeds"].as_str().unwrap().contains("build 3, raid 0"));
        let other = world.factions.keys().find(|f| *f != "ashford").unwrap();
        let theirs = fog::view(&world, &v, &Eyes::of(&world, Some(other)));
        assert!(theirs["factions"]["ashford"].get("course_deeds").is_none());
        let own = fog::view(&world, &v, &Eyes::of(&world, Some("ashford")));
        assert!(own["factions"]["ashford"].get("course_deeds").is_some());
    }

    // Bug: Nagash joined House of Vel after it had left the valley, and "no faction vel" would have turned him away.
    #[test]
    fn joining_a_people_gone_from_the_valley_raises_it_at_home() {
        let content = crate::content::Content::load(Path::new("content")).unwrap();
        let wdef = crate::content::load_world_def(Path::new("content"), &content).unwrap();
        let mut world = full_valley(1);
        world.factions.remove("vel");
        let home = wdef.factions["vel"].home.clone();
        for b in world.places.get_mut(&home).unwrap().buildings.iter_mut() {
            b.faction = None;
        }
        let mut log = Log::default();
        let ids = revive(&mut world, &wdef, "vel", &json!({"name": "Nagash", "persona": "a lich", "seed_goal": "rule", "species": "undead"}), &mut log).unwrap();
        assert_eq!(world.characters[&ids[0]].faction, "vel");
        assert!(world.characters[&ids[0]].leader);
        assert!(world.places[&home].buildings.iter().all(|b| b.faction.as_deref() == Some("vel")));
    }

    // Bug: a group that named a people as its foe was turned away ("unknown faction to be hostile to")
    // when that people left the valley before the group came in.
    #[test]
    fn a_founding_group_comes_in_though_a_named_foe_has_left() {
        let mut world = full_valley(1);
        world.factions.remove("vel");
        let home = world.factions["ashford"].home.clone();
        let g = json!({"name": "Newcomers", "home": home, "governance": "council", "hostile": ["vel", "ashford"], "characters": [{"name": "One", "persona": "p", "seed_goal": "g"}]});
        let mut log = Log::default();

        let ids = admit(&mut world, &g, &mut log).unwrap();

        assert_eq!(world.factions[&world.characters[&ids[0]].faction].hostile, ["ashford"]);
    }

    // Rule: players are never turned away from a full valley: the one NPC leaves, and the valley holds 26.
    #[test]
    fn a_player_group_comes_past_a_full_valley() {
        let mut world = full_valley(1);
        let mut log = Log::default();

        let ids = admit(&mut world, &joining_group(), &mut log).unwrap();

        assert_eq!(ids.len(), 3);
        assert_eq!(world.departed, ["resident_00"]);
        assert_eq!(world.characters.values().filter(|c| c.alive).count(), MAX_CHARACTERS + 2);
    }

    // Bug: a masked letter's sender stood in the line's actors under their real id, so the reader's
    // player found them by filtering the log by each suspect (Oct 29, 2026).
    #[test]
    fn a_masked_sender_goes_up_under_the_alias() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let mut world = full_valley(0);
        let ids: Vec<String> = world.characters.keys().take(2).cloned().collect();
        let (who, to) = (ids[0].clone(), ids[1].clone());
        let c = world.characters.get_mut(&who).unwrap();
        c.inventory.insert("pigeon".into(), 1);
        c.guise = Some(crate::state::Guise { name: "Grey Mantle".into(), alias: "stranger7".into(), faction: String::new(), until: world.tick + 8 });
        let mut log = Log::default();
        log.masks.insert(who.clone(), "stranger7".into());
        crate::actions::begin(&mut world, &content, &who, crate::actions::Action::Send { to: to.clone(), text: "beware".into(), under: String::new() }, "", &mut log).unwrap();
        let eyes: BTreeMap<String, Eyes> = world.factions.keys().map(|f| (f.clone(), Eyes::of(&world, Some(f)))).collect();

        let line = mirror_line(&eyes, &serde_json::to_string(&log.events[0]).unwrap());

        assert!(line.contains("stranger7") && !line.contains(&format!("\"{who}\"")) && !line.contains("masked"), "{line}");
        assert!(line.contains(&world.characters[&who].faction), "the wearer's people still see it: {line}");
    }
}

/// A mail's text, cut to 1000 characters; a talk with one's voice is JSON of up to 400 said and 800
/// answered, cut at 1000 it would not parse and the talk was lost unheard (the bug hunt, Nov 20 2026).
fn mail_text(m: &Value) -> String {
    let cap = if m["kind"] == "voice" { 2000 } else { 1000 };
    m["text"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(cap).collect()
}

/// What the viewer of a world played here (hollowmark serve) sent since the last hour: mail.jsonl, taken and emptied.
pub fn local_mail(dir: &Path, world: &mut World, content: &crate::content::Content, log: &mut Log) {
    let path = dir.join("mail.jsonl");
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let _ = std::fs::remove_file(&path);
    for m in text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        apply_message(world, content, log, m["kind"].as_str().unwrap_or(""), m["to"].as_str().unwrap_or(""), mail_text(&m), "A player");
    }
}

/// A shadow of a live session (scripts/shadow.sh) hears the players' mail the live world heard,
/// at the same hours: replay-mail.jsonl, lines of mail-log.jsonl.
pub fn replay_mail(dir: &Path, world: &mut World, content: &crate::content::Content, log: &mut Log) {
    let Ok(text) = std::fs::read_to_string(dir.join("replay-mail.jsonl")) else { return };
    let tick = world.tick;
    for m in text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|m| m["tick"].as_u64() == Some(tick)) {
        apply_message(world, content, log, m["kind"].as_str().unwrap_or(""), m["to"].as_str().unwrap_or(""), mail_text(&m), m["group"].as_str().unwrap_or("A player"));
    }
}

/// One mailbox message as it lands: a whisper, a share, a lever. The site's mailbox brings them in
/// play; `hollowmark mail` puts one into a world that is not published (a lab copy, regions, Nov 8 2026).
pub fn apply_message(world: &mut World, content: &crate::content::Content, log: &mut Log, kind: &str, to: &str, text: String, group: &str) {
    let tick = world.tick;
    // Their player is here: asking wakes in all of their people's own (Character::may_ask).
    if let Some(f) = world.characters.get(to).map(|c| c.faction.clone()) {
        for c in world.characters.values_mut().filter(|c| c.player && c.faction == f) {
            c.voice_seen = tick;
        }
    }
    match Some(kind) {
        Some("whisper") => {
            if let Some(c) = world.characters.get_mut(to) {
                let wait = if c.whisper.is_some() { ", to follow the one they carry" } else { "" };
                c.hear_whisper(tick, text.clone());
                log.push(tick, "whisper", Some(&c.place), &[to], format!("A whisper reaches {}{wait}: \"{text}\"", c.name));
                let lifted = c.lift_named_marks(&text);
                if !lifted.is_empty() {
                    log.push(tick, "whisper", Some(&c.place), &[to], format!("The voice names {}: {} may learn it again (▼ lifted).", lifted.join(" and "), c.name));
                }
            }
        }
        // The voice answers what one of its own asked it: the answer is a whisper, carried at once, that
        // knows the question; a 👍 or 👎 on the question; and how often, by night or day, one asks.
        Some("answer") => {
            if let Some(c) = world.characters.get_mut(to).filter(|c| c.asked.as_ref().is_some_and(|q| q.answered == 0)) {
                let q = c.asked.as_mut().unwrap();
                q.answered = tick;
                let (asked, kind) = (q.text.clone(), q.kind.clone());
                c.whisper_now(tick, text.clone());
                c.whisper.as_mut().unwrap().asked = asked;
                log.push_data(tick, "whisper", Some(&c.place), &[to], format!("The voice answers {}: \"{text}\"", c.name), serde_json::json!({"answered": kind}));
                let lifted = c.lift_named_marks(&text);
                if !lifted.is_empty() {
                    log.push(tick, "whisper", Some(&c.place), &[to], format!("The voice names {}: {} may learn it again (▼ lifted).", lifted.join(" and "), c.name));
                }
            }
        }
        // 👍/👎 on the newest thing they told the voice unasked.
        Some("rate") if text.trim().starts_with("tip ") => {
            if let Some(t) = world.characters.get_mut(to).and_then(|c| c.tips.last_mut()) {
                let r = text.trim().trim_start_matches("tip ");
                t.rated = match r { "up" => 1, "down" => -1, _ => 0 };
                log.push_data(tick, "whisper", None, &[], format!("A voice weighs what it was told: {r}"), serde_json::json!({"tip": r, "who": to}));
            }
        }
        Some("rate") => {
            if let Some(q) = world.characters.get_mut(to).and_then(|c| c.asked.as_mut()) {
                q.rated = match text.trim() { "up" => 1, "down" => -1, _ => 0 };
                let kind = q.kind.clone();
                // Told to no one: no actor or place, so no character reads it among the day's news.
                log.push_data(tick, "whisper", None, &[], format!("A voice weighs a question asked of it: {}", text.trim()), serde_json::json!({"rated": text.trim(), "kind": kind, "who": to}));
            }
        }
        Some("asking") => {
            if let Some(c) = world.characters.get_mut(to) {
                let t = text.trim();
                // 🔔: a question asked for, at their next prompt.
                if t == "now" {
                    c.called = true;
                    return;
                }
                let ok = t == "off" || t.split_once(':').is_some_and(|(f, d)| ["night", "day", "both"].contains(&f) && d.parse::<u64>().is_ok_and(|d| (1..=999).contains(&d)));
                c.asking = if ok && t != format!("night:{}", crate::state::ASK_EVERY) { t.into() } else { String::new() };
            }
        }
        // A player spoke with one of their own and was answered (site voice): they keep it in their
        // day as anything that befell them, for their night to make sense of.
        Some("voice") => {
            let v: Value = serde_json::from_str(&text).unwrap_or_default();
            let (said, reply) = (v["said"].as_str().unwrap_or(""), v["reply"].as_str().unwrap_or(""));
            if let Some(c) = world.characters.get(to).filter(|_| !said.is_empty() && !reply.is_empty()) {
                let line = format!("{} hears the voice that guides them: \"{said}\" They answer it: \"{reply}\"", c.name);
                log.push_data(tick, "whisper", None, &[to], line, serde_json::json!({"voice": true}));
            }
        }
        Some("drop") => {
            if let Some(c) = world.characters.get_mut(to) {
                c.drop_whisper(tick, &text);
            }
        }
        // Pushed out unfinished, whispers show so, to them and their player, not as if they had vanished.
        Some("hush") => {
            if let Some(c) = world.characters.get_mut(to).filter(|c| c.whisper.is_some()) {
                c.hush(tick);
                log.push(tick, "whisper", Some(&c.place), &[to], format!("The voice that guides {} falls silent: they set its whispers down.", c.name));
            }
        }
        // A skill marked as in Ultima Online ("performing=down", "=lock", "=up" clears it).
        Some("mark") => {
            let (skill, m) = text.split_once('=').unwrap_or(("", ""));
            let (skill, m) = (skill.trim().to_lowercase(), m.trim().to_lowercase());
            if let Some(c) = world.characters.get_mut(to).filter(|c| c.skills.contains_key(&skill)) {
                match m.as_str() {
                    "down" | "lock" => { c.marks.insert(skill, m.clone()); }
                    "up" => { c.marks.remove(&skill); }
                    _ => {}
                }
                // A question about a faded skill of their trade is answered by lifting its mark.
                if m == "up" {
                    if let Some(q) = c.asked.as_mut().filter(|q| q.kind == "mark" && q.answered == 0) {
                        q.answered = tick;
                    }
                }
            }
        }
        // Where what they bring home goes when it is unpacked: own, people or half.
        Some("share") => {
            if let Some(c) = world.characters.get_mut(to) {
                c.share = match text.trim() { "people" => "people".into(), "half" => "half".into(), _ => String::new() };
            }
        }
        // Gear the voice sets one of its own ("near=iron_sword", "armor=" lets the slot go): a piece
        // they carry, keep at home or their people's store holds (actions::kit_up takes it up at home).
        Some("kit") => {
            let (slot, item) = text.split_once('=').unwrap_or(("", ""));
            let (slot, item) = (slot.trim(), item.trim());
            let Some(c) = world.characters.get(to) else { return };
            if item.is_empty() {
                world.characters.get_mut(to).unwrap().kit.remove(slot);
                return;
            }
            let theirs = c.inventory.get(item).is_some_and(|n| *n > 0)
                || world.factions.get(&c.faction).is_some_and(|f| f.stockpile.get(item).is_some_and(|n| *n > 0))
                || crate::actions::home_of(world, content, to).is_some_and(|(_, h)| h.stash.get(item).is_some_and(|n| *n > 0));
            if let Some(s) = content.items.get(item).and_then(crate::actions::kit_slot).filter(|s| *s == slot && theirs) {
                world.characters.get_mut(to).unwrap().kit.insert(s.to_string(), item.to_string());
            }
        }
        // How one of one's own fights: "on" patrol (the engine has them fight and burn by themselves),
        // "hold" to defence (no blow off their people's land, no raid or band; they leave any band),
        // or "off", their own choice.
        Some("patrol") => {
            if let Some(c) = world.characters.get_mut(to) {
                (c.patrol, c.hold) = (text.trim() == "on", text.trim() == "hold");
                if c.hold && world.band_of(to).is_some() {
                    let _ = crate::actions::leave_band(world, to, log);
                }
            }
        }
        // How one takes a bidding: an id in natures.json, or the player's own words (the mailbox
        // lets a character's be changed once a week); empty lets their night pick again.
        Some("nature") => {
            if let Some(c) = world.characters.get_mut(to) {
                c.nature = text.trim().chars().take(300).collect();
            }
        }
        // A character's path: the voice's long way for one of its own (empty sets it down).
        Some("path") => {
            if let Some(c) = world.characters.get_mut(to) {
                c.set_path(tick, text.clone(), "replaced");
                if !text.is_empty() {
                    log.push(tick, "whisper", Some(&c.place.clone()), &[to], format!("A voice from beyond sets {} a path: \"{text}\"", c.name));
                    let lifted = c.lift_named_marks(&text);
                    if !lifted.is_empty() {
                        log.push(tick, "whisper", Some(&c.place), &[to], format!("The voice names {}: {} may learn it again (▼ lifted).", lifted.join(" and "), c.name));
                    }
                }
            }
        }
        // The mailbox lets only a people's own players set its course, through one of their characters there.
        Some("course") => {
            if let Some(f) = world.characters.get(to).and_then(|c| world.factions.get_mut(&c.faction)) {
                f.course = Some(Law { text: text.clone(), since: tick, ..Default::default() });
                log.push(tick, "whisper", Some(&f.home.clone()), &[to], format!("A voice from beyond sets {} a course: \"{text}\"", f.name));
            }
        }
        // The voice wishes how its people hold another ("vel=rival"); its leader weighs it at night.
        // Levers are directions, not commands: a stance or rate set at once overrode everyone
        // who swayed the people's own minds (the user, Oct 29 2026).
        Some("stance") => {
            let (other, st) = text.split_once('=').unwrap_or(("", ""));
            let st = st.trim().to_lowercase();
            if let Some(fid) = world.characters.get(to).map(|c| c.faction.clone()).filter(|_| crate::state::STANCES.contains(&st.as_str())) {
                let other = crate::actions::find_faction(world, other);
                if let Some(name) = world.factions.get(&other).map(|o| o.name.clone()).filter(|_| other != fid && crate::wyrm::of_people(world, &other).is_none()) {
                    let f = world.factions.get_mut(&fid).unwrap();
                    f.wish.insert(other, st.clone());
                    log.push_data(tick, "council", None, &[to], format!("A voice from beyond would have {} hold {name} as {st}.", f.name), serde_json::json!({"news_for": fid}));
                }
            }
        }
        // The faith its people founded, steered by their player (Ossi, Nov 30 2026: a Civ-like tree):
        // {"faith": name, "icon": "🔥"} sets its sign, {"faith": name, "belief": id} picks a belief for a free slot.
        Some("faith") => {
            let v: Value = serde_json::from_str(&text).unwrap_or_default();
            let name = v["faith"].as_str().unwrap_or("").to_string();
            let fid = world.characters.get(to).map(|c| c.faction.clone()).unwrap_or_default();
            if !world.faiths.contains_key(&name) || crate::state::faith_people(world, &name) != fid {
                return;
            }
            let said = if let Some(icon) = v["icon"].as_str().map(|s| s.trim().chars().take(4).collect::<String>()) {
                world.faiths.get_mut(&name).unwrap().icon = icon.clone();
                format!("The voice of {} gives {name} its sign: {icon}.", world.factions[&fid].name)
            } else if let Some(b) = v["belief"].as_str() {
                match crate::state::pick_belief(world, content, &name, b) {
                    Ok(belief) => format!("The voice of {} gives {name} a belief: {belief} ({}).", world.factions[&fid].name, content.beliefs[b].text),
                    Err(e) => format!("The voice of {} could not give {name} that belief: {e}.", world.factions[&fid].name),
                }
            } else {
                return;
            };
            let home = world.factions[&fid].home.clone();
            log.push_data(tick, "faith", Some(&home), &[], said, serde_json::json!({"news_for": fid}));
        }
        // How the voice would have its people deal with another ("vel=shun: they poisoned George"):
        // a word every member reads at night; open with no note takes it back.
        Some("toward") => {
            let (other, rest) = text.split_once('=').unwrap_or(("", ""));
            let (trade, note) = rest.split_once(':').unwrap_or((rest, ""));
            let (trade, note) = (trade.trim().to_lowercase(), note.trim().chars().take(150).collect::<String>());
            if let Some(fid) = world.characters.get(to).map(|c| c.faction.clone()).filter(|_| trade == "open" || crate::state::TRADE_WISHES.iter().any(|(t, _)| *t == trade)) {
                let other = crate::actions::find_faction(world, other);
                if let Some(name) = world.factions.get(&other).map(|o| o.name.clone()).filter(|_| other != fid && crate::wyrm::of_people(world, &other).is_none()) {
                    let f = world.factions.get_mut(&fid).unwrap();
                    let t = crate::state::Toward { trade: if trade == "open" { String::new() } else { trade.clone() }, note: note.clone() };
                    if t == Default::default() { f.toward.remove(&other); } else { f.toward.insert(other, t); }
                    let said = if note.is_empty() { String::new() } else { format!(": \"{note}\"") };
                    log.push_data(tick, "council", None, &[to], format!("A voice from beyond would have {} {trade} trade with {name}{said}.", f.name), serde_json::json!({"news_for": fid}));
                }
            }
        }
        // A realm's levers (economy::lever), set at once by the voice: "produce" (iron_ore=more), "trade"
        // (iron_ore=buy 40, wood=sell 100, wood=off), "route" (1=mirelake,smugglers), "wagon" (1=capacity),
        // "spy" (vel=on, =off, =unrest, =claim the old delving), "war_aim" (pact=land, =tribute, =any), "expand" (cairn_ridge=on, =off), "seat" (saltpan_key=on, =off).
        Some(k) if crate::economy::LEVERS.contains(&k) => {
            if let Some(fid) = world.characters.get(to).map(|c| c.faction.clone()) {
                match crate::economy::lever(world, content, &fid, k, &text, log) {
                    Ok(said) => log.push_data(tick, "council", None, &[to], format!("A voice from beyond would {said} ({}).", world.people_name(&fid)), serde_json::json!({"news_for": fid})),
                    // Said to the people, as its motions' failures are: the panel answered "Sent." and the
                    // refusal went to the host's log alone (the review of Nov 10 2026).
                    Err(e) => log.push_data(tick, "council", None, &[to], format!("A voice from beyond would set {k} \"{text}\" ({}), and it does not hold: {e}.", world.people_name(&fid)), serde_json::json!({"news_for": fid})),
                }
            }
        }
        // A rate ("toll=5") goes to the council as a motion in a member's name, as any other.
        Some("levy") => {
            let (what, n) = text.split_once('=').unwrap_or(("", ""));
            let n: u32 = n.trim().parse().unwrap_or(u32::MAX);
            crate::actions::voice_motion(world, content, to, &serde_json::json!({"motion": what, "coins": n, "why": format!("set the {what} to {n}")}), log);
        }
        Some("motion") => {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                crate::actions::voice_motion(world, content, to, &v, log);
            }
        }
        // The voice gathers its own characters: {"with": [ids], "place", "then", "for", "hours"}.
        Some("gather") => {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                let with: Vec<String> = v["with"].as_array().map_or(vec![], |a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect());
                let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
                crate::sim::gather(world, to, &with, &s("place"), &s("then"), &s("for"), v["hours"].as_u64().unwrap_or(crate::state::GATHER_HOURS), log);
            }
        }
        Some("leave") => {
            if world.characters.get(to).is_some_and(|c| c.player) && !world.leaving.iter().any(|l| l == to) {
                world.leaving.push(to.to_string());
            }
        }
        // Logos answers a proposal by its id (P<id>): answers matched by shared words gave a
        // proposal on coins the "taken" Logos wrote of one on turnips (Dec 2 2026).
        Some("proposal") => {
            let id = world.new_id();
            log.push_data(tick, "proposal", None, &[], format!("{} propose: {text}", group), serde_json::json!({"proposal": id}));
        }
        _ => {}
    }
}
