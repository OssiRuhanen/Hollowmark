//! World health: what happened in a session, in numbers. Read after the
//! session, never during play.

use crate::content::Content;
use crate::events::Event;
use crate::state::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write;
use std::path::Path;

pub fn mark_session(dir: &Path, session: u64, start_tick: u64) -> anyhow::Result<()> {
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("sessions.jsonl"))?;
    writeln!(f, "{}", json!({"session": session, "start_tick": start_tick}))?;
    Ok(())
}

fn read_jsonl(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// What has fallen out of play: verbs and events seen in any earlier session but at most 5
/// times in the last 20, and buildings that stand nowhere. A list to fix why, not to cut
/// (the user, Oct 29 2026: they work to bring these to life, and the finds matter).
fn uptake(dir: &Path, world: &World, content: &Content, session: u64, verbs: &BTreeMap<String, u32>, kinds: &BTreeMap<String, u32>) -> String {
    let (mut ever_v, mut ever_k) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    let (mut recent_v, mut recent_k) = (verbs.clone(), kinds.clone());
    for n in 1..session {
        let Ok(text) = std::fs::read_to_string(dir.join(format!("reports/session-{n}.json"))) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
        for (field, ever, recent) in [("by_verb", &mut ever_v, &mut recent_v), ("events", &mut ever_k, &mut recent_k)] {
            for (k, c) in v[field].as_object().into_iter().flatten() {
                ever.insert(k.clone());
                if n + 20 > session {
                    *recent.entry(k.clone()).or_default() += c.as_u64().unwrap_or(0) as u32;
                }
            }
        }
    }
    // A verb the engine no longer knows (hunt became attack, rob and fly went) is not fallen out of play:
    // "hunt 0" sent a look for why no one hunts while folk killed hares and whales every session (Nov 15 2026).
    ever_v.retain(|v| !serde_json::from_value::<crate::actions::Action>(serde_json::json!({ "verb": v })).is_err_and(|e| e.to_string().contains("unknown variant")));
    let rare = |ever: &std::collections::BTreeSet<String>, recent: &BTreeMap<String, u32>| {
        let mut r: Vec<(u32, &String)> = ever.iter().filter(|k| *k != "steady").map(|k| (recent.get(k).copied().unwrap_or(0), k)).filter(|(c, _)| *c <= 5).collect();
        r.sort();
        r.iter().map(|(c, k)| format!("{k} {c}")).collect::<Vec<_>>().join(", ")
    };
    let standing: std::collections::BTreeSet<&str> = world.places.values().flat_map(|p| p.buildings.iter().map(|b| b.kind.as_str())).collect();
    let mut none: Vec<&str> = content.buildings.keys().map(|k| k.as_str()).filter(|k| !standing.contains(k)).collect();
    none.sort();
    format!(
        "\n## Fallen out of play (last 20 sessions; fix why before cutting)\n\n- Day verbs chosen 5 times or fewer: {}\n- Events 5 times or fewer: {}\n- Buildings standing nowhere: {}\n",
        rare(&ever_v, &recent_v), rare(&ever_k, &recent_k), none.join(", ")
    )
}

/// What came into the world in the last 150 sessions, and whether anyone took it up: of 15
/// grand-master recipes Logos added Oct 31-Nov 5, 11 were never once chosen, and only a review
/// by hand found it (Nov 5 2026). The session each id was first seen in is kept in
/// reports/content-seen.json; ids there at its making count as old (0).
fn new_things(dir: &Path, world: &World, content: &Content, session: u64, write: bool, chart_reads: &BTreeMap<String, u64>, fleet_sold: &BTreeMap<String, u64>, proclaimed: &BTreeMap<String, u64>) -> String {
    let path = dir.join("reports/content-seen.json");
    let ids = content.recipes.keys().map(|k| format!("recipe:{k}")).chain(content.buildings.keys().map(|k| format!("building:{k}"))).chain(content.items.keys().map(|k| format!("item:{k}")));
    let mut seen: BTreeMap<String, u64> = match std::fs::read(&path) {
        Ok(b) => serde_json::from_slice(&b).unwrap_or_default(),
        Err(_) => ids.clone().map(|k| (k, 0)).collect(),
    };
    for k in ids {
        seen.entry(k).or_insert(session);
    }
    if write {
        let _ = std::fs::write(&path, serde_json::to_vec_pretty(&seen).unwrap_or_default());
    }
    let mut held = crate::content::Bag::new();
    for f in world.factions.keys() {
        for (k, n) in world.holdings(f) {
            // A masterwork is held as "guest_tun@N": Ted's guest-tun read unused (session 2219).
            bag_add(&mut held, k.split('@').next().unwrap_or(&k), n);
        }
    }
    // An opening past every people's rank on its path is out of reach, not unused: 20 of the 26
    // "unused" at session 2219 were, and uptake wakes chased them.
    let reach = |path: Option<&str>, rank: u32| path.is_none_or(|p| world.factions.keys().any(|f| world.path_rank(content, f, p) >= rank));
    let (mut unused, mut used, mut young, mut far) = (vec![], vec![], vec![], vec![]);
    for (key, at) in seen.iter().filter(|(_, at)| **at > 0 && **at + 150 > session) {
        let (kind, id) = key.split_once(':').unwrap_or(("", key));
        let open = match kind {
            "recipe" => content.recipes.get(id).is_none_or(|r| reach(content.path_of(&r.skill), r.path_rank)),
            "building" => content.buildings.get(id).is_none_or(|d| reach(d.path.as_deref(), d.path_rank)),
            _ => true,
        };
        let use_ = match kind {
            _ if !open => {
                far.push(format!("{kind} {id}"));
                continue;
            }
            "recipe" if content.recipes.contains_key(id) => world.made.get(id).map(|t| format!("made {}h ago", world.tick.saturating_sub(*t))),
            "building" if content.buildings.contains_key(id) => Some(world.places.values().flat_map(|p| &p.buildings).filter(|b| b.kind == id).count()).filter(|n| *n > 0).map(|n| format!("{n} standing")),
            // A broken piece is made by wear, not chosen (20 of the unused list, Nov 19 2026).
            "item" if id.starts_with("broken_") => continue,
            // A chart can be found, then read and consumed without ever being made.
            "item" if content.items.contains_key(id) => chart_reads.get(id).map(|t| format!("read {}h ago", world.tick.saturating_sub(*t)))
                .or_else(|| held.get(id).filter(|n| **n > 0).map(|n| format!("{n} held")))
                .or_else(|| fleet_sold.get(id).map(|t| format!("sold to a fleet {}h ago", world.tick.saturating_sub(*t))))
                .or_else(|| proclaimed.get(id).map(|t| format!("read out {}h ago", world.tick.saturating_sub(*t))))
                .or_else(|| content.recipes.iter().filter(|(_, r)| r.outputs.contains_key(id)).find_map(|(k, _)| world.made.get(k)).map(|t| format!("made {}h ago", world.tick.saturating_sub(*t)))),
            _ => continue, // folded away or removed since
        };
        let line = |u: &str| format!("{kind} {id} (session {at}{u})");
        match use_ {
            Some(u) => used.push(line(&format!(", {u}"))),
            None if at + 10 <= session => unused.push(line("")),
            None => young.push(line("")),
        }
    }
    format!(
        "\n## New in the world (last 150 sessions; unused ones are fixed or folded before adding more)\n\n- Unused after 10+ sessions: {}\n- Taken up: {}\n- Too new to tell: {}\n- Past every people's rank on its path: {}\n",
        unused.join(", "), used.join(", "), young.join(", "), far.join(", ")
    )
}

/// Deeds that change the world, and deeds with or against others: what prompt arms and genes are weighed by.
pub const DEED_VERBS: [&str; 23] = ["bury", "dig", "gather", "craft", "build", "upgrade", "pickup", "work", "supply", "give", "deposit", "withdraw", "raid", "attack", "command", "steal", "poison", "sell", "buy", "stall", "tend", "pray", "douse"];
pub const WITH_OTHERS: [&str; 29] = ["talk", "offer", "propose", "give", "sell", "buy", "hawk", "stall", "order", "deliver", "perform", "preach", "rumor", "proclaim", "pry", "track", "spy", "bribe", "steal", "attack", "raid", "waylay", "lend", "persuade", "meet", "command", "backstab", "poison", "call_out"];

/// Each prompt arm's day decisions this session, by the day's variant or the night's that made the
/// plan (`key`; "plain" for the plain prompt): how many, failed, idle (move, sleep, rest), successful
/// deeds that change the world, deeds with or against others, and the prompt's characters.
fn arms(decisions: &[Value], physical: &[&str], key: &str) -> BTreeMap<String, BTreeMap<String, u64>> {
    let others = WITH_OTHERS;
    let mut arms: BTreeMap<String, BTreeMap<String, u64>> = BTreeMap::new();
    // Asked ones only: a "then" or patrol carried on is no prompt's.
    for d in decisions.iter().filter(|d| d["prompt_chars"].is_u64()) {
        let verb = d["verb"].as_str().unwrap_or("?");
        let ok = d["failed"].is_null();
        let a = arms.entry(d[key].as_str().unwrap_or("plain").to_string()).or_default();
        for (k, on) in [("n", true), ("failed", !ok), ("idle", ["move", "sleep", "rest"].contains(&verb)), ("deeds", ok && physical.contains(&verb)), ("others", ok && others.contains(&verb))] {
            *a.entry(k.into()).or_default() += on as u64;
        }
        *a.entry("chars".into()).or_default() += d["prompt_chars"].as_u64().unwrap_or(0);
    }
    arms
}

/// The night arms: the days their nights planned, and the nights themselves (how many, their prompts' characters).
fn night_arms(decisions: &[Value], nights: &[Value], physical: &[&str]) -> BTreeMap<String, BTreeMap<String, u64>> {
    let mut arms = arms(decisions, physical, "night_variant");
    for n in nights.iter().filter_map(|n| Some((n["variant"].as_str().unwrap_or("plain"), n["prompt"].as_str()?.len() as u64))) {
        let a = arms.entry(n.0.to_string()).or_default();
        *a.entry("nights".into()).or_default() += 1;
        *a.entry("night_chars".into()).or_default() += n.1;
    }
    arms
}

/// Two day models in one world (brain::Llm::b): the folk whose plain hours the second model takes
/// beside the folk on the day model alone, and which model answered the first group's asks. "In
/// need" is hunger or thirst pressing or health low when asked (sim::care): folk kept worse show more.
fn models(decisions: &[Value], physical: &[&str]) -> String {
    let asked: Vec<&Value> = decisions.iter().filter(|d| d["prompt_chars"].is_u64() && d["model"].is_string()).collect();
    let mut by_who: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for d in &asked {
        by_who.entry(d["who"].as_str().unwrap_or("")).or_default().insert(d["model"].as_str().unwrap_or(""));
    }
    let all: BTreeSet<&str> = by_who.values().flatten().copied().collect();
    let mut s = String::new();
    if all.len() < 2 {
        return s;
    }
    let _ = writeln!(s, "\n## Day models\n");
    let line = |name: String, ds: Vec<&&Value>| {
        let n = ds.len().max(1) as f32;
        let pct = |f: &dyn Fn(&Value) -> bool| 100.0 * ds.iter().filter(|d| f(d)).count() as f32 / n;
        let verb = |d: &Value| d["verb"].as_str().unwrap_or("?").to_string();
        format!("- {name}: {} asked, failed {:.1}%, idle {:.1}%, deeds {:.1}%, in need {:.1}%\n", ds.len(), pct(&|d| !d["failed"].is_null()), pct(&|d| ["move", "sleep", "rest", "wait"].contains(&verb(d).as_str())),
            pct(&|d| d["failed"].is_null() && physical.contains(&verb(d).as_str())), pct(&|d| d["care"] == "need"))
    };
    // The day model is the one asked in need; the other's folk are those it ever answered for.
    let day = all.iter().max_by_key(|m| asked.iter().filter(|d| d["model"] == **m && !d["care"].is_null()).count()).copied().unwrap_or("");
    let two = |d: &&&Value| by_who[d["who"].as_str().unwrap_or("")].iter().any(|m| *m != day);
    s += &line("folk on two models".into(), asked.iter().filter(two).collect());
    for m in &all {
        s += &line(format!("  of those, {m}"), asked.iter().filter(two).filter(|d| d["model"] == *m).collect());
    }
    s += &line(format!("folk on {day} alone"), asked.iter().filter(|d| !two(d)).collect());
    s
}

/// Sessions an arm is summed over. At 20, with half the folk lineages, an arm stood at some 1,800 of
/// the 3,000 decisions its verdict needs, and no trial ended from session 2148 to 2452.
const TRIAL_SESSIONS: u64 = 40;

/// Each trial has its own plain baseline: sessions before it began often played quite differently.
fn variants(dir: &Path, content: &Content, session: u64, now: &Value) -> String {
    let mut reports: Vec<(u64, Value)> = (session.saturating_sub(TRIAL_SESSIONS - 1)..session).filter_map(|n| {
        let bytes = std::fs::read(dir.join(format!("reports/session-{n}.json"))).ok()?;
        Some((n, serde_json::from_slice(&bytes).ok()?))
    }).collect();
    reports.push((session, now.clone()));
    let mut s = String::new();
    for (night, field) in [(false, "variants"), (true, "night_variants")] {
        let mut on = content.variants.iter().filter(|v| v.ended.is_empty() && v.night == night).peekable();
        if on.peek().is_none() {
            continue;
        }
        let _ = writeln!(s, "\n## {} prompt variants (last {TRIAL_SESSIONS} sessions, each against plain in the same sessions{})\n", if night { "Night" } else { "Day" }, if night { "; judged by the day decisions their nights planned" } else { "" });
        let lineage = reports.iter().any(|(_, r)| r[field]["lineage"].is_object()).then_some(("lineage", 0, "folk who keep their genes for good (see Lineages)"));
        for (arm, born, note) in on.map(|v| (v.id.as_str(), v.born, v.note.as_str())).chain(lineage) {
            let paired: Vec<_> = reports.iter().filter(|(n, _)| *n >= born).map(|(_, r)| &r[field])
                .filter(|r| r[arm].is_object() && r["plain"].is_object()).collect();
            if paired.is_empty() {
                let _ = writeln!(s, "- {arm}: no sessions with plain yet. {note}");
                continue;
            }
            let sum = |id: &str, key: &str| paired.iter().filter_map(|r| r[id][key].as_u64()).sum::<u64>();
            let size = |id: &str| if night { sum(id, "night_chars") / sum(id, "nights").max(1) } else { sum(id, "chars") / sum(id, "n").max(1) };
            let plain = size("plain");
            for id in [arm, "plain"] {
                let n = sum(id, "n");
                let pct = |k: &str| 100.0 * sum(id, k) as f32 / n.max(1) as f32;
                let nights = if night { format!("{} nights, ", sum(id, "nights")) } else { String::new() };
                let vs = if id == "plain" || plain == 0 { String::new() } else { format!(" ({:+.0}% vs plain)", 100.0 * (size(id) as f32 / plain as f32 - 1.0)) };
                let (indent, note) = if id == "plain" { ("  ", "") } else { ("", note) };
                let _ = writeln!(s, "{indent}- {id}: {nights}{n} decisions, failed {:.1}%, idle {:.1}%, deeds {:.1}%, with others {:.1}%, {} prompt {} chars{vs}. {note}", pct("failed"), pct("idle"), pct("deeds"), pct("others"), if night { "night" } else { "day" }, size(id));
            }
        }
    }
    s
}

/// The lineage folk's genes (genes.rs): how many hold each now, against five choosings ago, and
/// the latest takers-up. A gene most of them hold for long is one the plain prompt may take.
fn lineages(world: &World, content: &Content) -> String {
    let folk: Vec<&crate::state::Character> = world.characters.values().filter(|c| c.alive && crate::genes::lineage(&c.id)).collect();
    let Some((at, now)) = world.gene_counts.last() else { return String::new() };
    let (then_at, then) = world.gene_counts.iter().rev().nth(5).or(world.gene_counts.first()).map(|(s, c)| (*s, c.clone())).unwrap_or_default();
    let mut s = format!("\n## Lineages ({} folk keep their prompt genes for good; choosing every {} sessions, last at {at})\n\n", folk.len(), crate::genes::GENE_ROUND);
    let mut genes: Vec<(&String, &u32)> = now.iter().collect();
    genes.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
    for (g, n) in genes.iter().take(15) {
        let v = content.variants.iter().find(|v| v.id == **g);
        let kind = v.map_or("", |v| if v.night { "night" } else { "day" });
        let note: String = v.map_or("", |v| v.note.as_str()).chars().take(140).collect();
        let _ = writeln!(s, "- {g} ({kind}): {n} of {} (at {then_at}: {}). {note}", folk.len(), then.get(*g).copied().unwrap_or(0));
    }
    let mut new: Vec<&&crate::state::Character> = folk.iter().filter(|c| c.genome.since == *at && !c.genome.from.is_empty()).collect();
    new.sort_by_key(|c| &c.name);
    if !new.is_empty() {
        let _ = writeln!(s, "- took up another's genes at {at}: {}", new.iter().map(|c| format!("{} from {} [{}]", c.name, c.genome.from, c.genome.genes.join(", "))).collect::<Vec<_>>().join("; "));
    }
    s
}

/// What each people's course and its members' paths ask, beside the deeds of that kind its members
/// did this session: the Pact's course asked raids for 20 sessions and saw none, the Brotherhood's
/// to take everything of value and saw 20 thefts to 784 performances (sessions 1207-1228).
/// Words match at a word's start; one ending in a space is a whole word. "Treasure" matched the
/// League's "our treasure is running low" and read as a relic course (Nov 20 2026): a people's
/// treasure is its purse, relics are "treasures". Event kinds count deeds the engine does for
/// one (wounded borne, a fleet robbed).
const DEEDS: &[(&str, &[&str], &[&str], &[&str])] = &[
    ("raid", &["raid", "heist", "plunder", "sack ", "waylay", "wagon"], &["raid", "band", "waylay"], &["fleet_robbed"]),
    ("steal", &["steal", "theft", "thiev", "rob ", "take everything"], &["steal", "backstab"], &[]),
    ("burn", &["burn", "raze", "arson", "sabotage"], &["raze", "arson"], &[]),
    ("spy", &["spy", "scout", "secret", "intel", "bribe"], &["spy", "pry", "bribe"], &[]),
    ("fight", &["attack", "kill", "fight", "slay", "war ", "fighter", "soldier"], &["attack", "backstab", "assail", "call_out"], &[]),
    ("seal", &["seal", "lair", "wyrm", "riddle", "chart"], &["rite", "read_seal", "assail"], &[]),
    ("build", &["build", "fortif"], &["build", "work", "supply", "upgrade"], &[]),
    ("mend", &["mend", "repair", "dilap", "delap"], &["repair"], &[]),
    ("train", &["train", "drill", "combat", "readiness"], &[], &[]),
    ("rescue", &["casualt", "wounded", "rescue"], &["tend"], &["rescue"]),
    ("trade", &["trade", "wealth", "sell", "market", "profit", "treasury", "treasure ", "coffer"], &["sell", "buy", "market", "stall", "hawk", "offer", "lend"], &[]),
    ("relic", &["relic", "renown", "treasures", "artifact", "artefact"], &[], &[]),
    ("faith", &["faith", "preach", "convert", "church"], &["preach"], &[]),
    ("poison", &["poison", "venom"], &["poison", "coat"], &[]),
    ("lie", &["lie", "lying", "liar", "deceiv", "rumour", "mask", "forge"], &["rumor", "disguise"], &[]),
];

/// A path set before the course, or this many sessions ago, no longer speaks for its people: the
/// Pact's "fight 0 / relic 0" came of two paths set 1,550 days before (Nov 20 2026). A hundred
/// sessions is some three real days; twenty would set aside paths set with the course itself.
const STALE_PATH: u64 = 100;

fn asks_in(text: &str) -> Vec<&'static str> {
    let words = format!(" {} ", text.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    DEEDS.iter().filter(|(_, ws, _, _)| ws.iter().any(|w| words.contains(&format!(" {w}")))).map(|(d, ..)| *d).collect()
}

/// The deeds one successful day choice did: relics are gained by explore while the tales hold
/// some untold, then by buying, offering for or stealing what carries renown (all 22 were found
/// and the Library's 3 explorers still counted); a pry or bribe spies only among another people
/// (30 of the Library's 46 pries were on its own folk); a drill (`drill_` recipe) trains.
fn deeds_of(world: &World, content: &Content, c: &Character, d: &Value) -> Vec<&'static str> {
    let kept = d["verb"] == "then";
    let verb = if kept { d["kept"]["verb"].as_str() } else { d["verb"].as_str() }.unwrap_or("");
    let parsed = if kept { None } else { d["reply"].as_str().and_then(|r| crate::brain::parse_decision(r, usize::MAX).ok()) };
    let args = if kept { d["kept"].clone() } else { parsed.as_ref().map(|p| p.args.clone()).unwrap_or_default() };
    let mut out: Vec<&str> = DEEDS.iter().filter(|(_, _, verbs, _)| verbs.contains(&verb)).map(|(d, ..)| *d).collect();
    let other = |k: &str| world.characters.get(&crate::actions::find_char(world, args[k].as_str().unwrap_or(""))).is_some_and(|o| o.faction != c.faction);
    if (verb == "pry" && !other("whom")) || (verb == "bribe" && !other("to")) {
        out.retain(|d| *d != "spy");
    }
    let gained = match verb {
        "buy" | "steal" => &args["items"],
        "market" => &args["buy"],
        "offer" => &args["want"],
        _ => &Value::Null,
    };
    let bags = gained.as_array().cloned().unwrap_or_else(|| vec![gained.clone()]);
    let renowned = bags.iter().flat_map(|b| b.as_object().cloned().unwrap_or_default()).any(|(k, _)| content.items.get(&crate::actions::find_item(content, &k)).is_some_and(|i| i.renown > 0 || i.treasure));
    let untold = content.explore.relics.iter().any(|r| !world.relics_found.contains(&r.item));
    if (verb == "explore" && untold) || renowned {
        out.push("relic");
    }
    if verb == "craft" {
        // A recipe the option named is in the prompt's line for the choice, not in the args.
        let recipe = args["recipe"].as_str().map(str::to_string).or_else(|| {
            let line = format!("{}. craft ", parsed.as_ref()?.choice + 1);
            d["prompt"].as_str()?.lines().find_map(|l| l.strip_prefix(line.as_str())?.split(':').next().map(str::to_string))
        });
        if recipe.is_some_and(|r| r.starts_with("drill_")) {
            out.push("train");
        }
    }
    out
}

fn courses(world: &World, content: &Content, decisions: &[Value], events: &[Event], total: u32, stale_tick: u64) -> (String, Value) {
    let mut s = String::new();
    let mut out = serde_json::Map::new();
    // The seals lead to the wyrm's lair; with no wyrm living they are a course done, not one failed:
    // Ashford's course asked them of its folk for 82 sessions after Vharrun fell (Nov 20 2026).
    // A world that never had a wyrm keeps its seals unasked, not spent.
    let spent = (!world.characters.values().any(|c| c.alive && crate::wyrm::is(c)))
        .then(|| world.characters.values().find(|c| crate::wyrm::is(c)).map(|w| format!("spent ({} slain Day {})", w.name, day_of(w.died))))
        .flatten();
    for (fid, f) in &world.factions {
        let members: Vec<&Character> = world.characters.values().filter(|c| c.alive && c.faction == *fid).collect();
        let since = f.course.as_ref().map_or(0, |l| l.since);
        let (paths, old): (Vec<&Whisper>, Vec<&Whisper>) = members.iter().filter_map(|c| c.path.as_ref()).partition(|p| p.tick >= since && p.tick >= stale_tick);
        let Some(course) = f.course.as_ref().map(|l| l.text.as_str()).or(paths.first().map(|p| p.text.as_str())) else { continue };
        let mut did: BTreeMap<&str, u32> = BTreeMap::new();
        let mut all = 0;
        for d in decisions.iter().filter(|d| d["failed"].is_null()) {
            let Some(c) = members.iter().find(|c| d["who"] == c.id.as_str()) else { continue };
            all += 1;
            for deed in deeds_of(world, content, c, d) {
                *did.entry(deed).or_default() += 1;
            }
        }
        // The litter's lift and its bearing-in are one rescue: only the paid bearing-in counts.
        for e in events.iter().filter(|e| e.actors.first().is_some_and(|a| members.iter().any(|c| c.id == *a)) && !(e.kind == "rescue" && e.data["coins"].is_null())) {
            for (deed, ..) in DEEDS.iter().filter(|(.., kinds)| kinds.contains(&e.kind.as_str())) {
                *did.entry(deed).or_default() += 1;
            }
        }
        let asks = asks_in(&format!("{course} {}", paths.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" ")));
        let count = |d: &str| match (&spent, d) {
            (Some(w), "seal") => w.clone(),
            _ => did.get(d).copied().unwrap_or(0).to_string(),
        };
        let line = |ds: &[&str]| if ds.is_empty() { "-".to_string() } else { ds.iter().map(|d| format!("{d} {}", count(d))).collect::<Vec<_>>().join(", ") };
        let rest: Vec<&str> = DEEDS.iter().map(|(d, ..)| *d).filter(|d| !asks.contains(d) && did.get(d).copied().unwrap_or(0) > 0).collect();
        let short: String = course.chars().take(90).collect();
        let _ = writeln!(s, "- **{}** ({} paths, {all} of the session's {total} successful choices) \"{short}…\": asks {}; did otherwise {}", f.name, paths.len(), line(&asks), line(&rest));
        let stale: Vec<&str> = asks_in(&old.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" ")).into_iter().filter(|d| !asks.contains(d)).collect();
        if !stale.is_empty() {
            let _ = writeln!(s, "  - {} older paths (set before the course or {STALE_PATH} sessions ago), not counted as asks: {}", old.len(), line(&stale));
        }
        // A spent ask is the string "spent", so the site tells the voice its course is done.
        out.insert(fid.clone(), json!(asks.iter().map(|d| (d.to_string(), if *d == "seal" && spent.is_some() { json!("spent") } else { json!(did.get(d).copied().unwrap_or(0)) })).collect::<serde_json::Map<_, _>>()));
    }
    (s, Value::Object(out))
}

// What makes the valley worth watching (a read of w1's history, Nov 6 2026): betrayal of one's own
// (Rufus poisoning his guild's leader, Corvin's false oath to the Pact), schemes of several steps
// (pry or mask, then strike), deceit, deals and bands across peoples, politics, and what has not
// happened lately. Counted from events alone, so a lab and the live world compare alike.
const PREP: &[&str] = &["pry", "disguise", "poison", "rumor", "spell", "investigate", "persuade", "letter", "meeting", "secret"];
const STRIKE: &[&str] = &["steal", "raid", "raze", "fetter", "capture", "arrest", "band", "combat"];
const DECEIT: &[&str] = &["rumor", "disguise", "spell", "pry"];
const POLITICS: &[&str] = &["council", "oath", "defect", "wed", "blood", "avenge", "avenged", "forgive", "wergild", "feud", "distraint", "band", "proposal", "debt_broken"];
const COOP: &[&str] = &["trade", "market", "offer", "deal", "meeting", "company", "oath", "persuade", "letter", "teach", "wed"];
// Too common to be news: a pair of peoples trading or meeting is no surprise.
const ROUTINE: &[&str] = &["say", "crafted", "gathered", "arrive", "depart", "failed", "talk", "deposit", "store_buy", "perform", "market", "withdraw", "stall", "give", "upkeep", "stash", "order", "work", "supply", "whisper", "notice", "decline", "repair", "caravan", "minion_move", "night", "dawn", "mend", "virtue", "armoury", "pour", "minion_idle", "drink", "tend", "logos_wake", "logos", "herd", "collapse", "fever", "broke", "command", "deliver", "preach", "teach", "rite", "offer", "trade"];

fn interest(dir: &Path, world: &World, session: u64, events: &[Event], before: &[Event]) -> (String, Value) {
    let people = |id: &str| world.characters.get(id).map(|c| c.faction.as_str());
    let peoples = |e: &Event| -> Vec<&str> { e.actors.iter().filter_map(|a| people(a)).collect() };
    let across = |e: &Event| { let f = peoples(e); f.len() >= 2 && f.iter().any(|x| *x != f[0]) };
    let count = |kinds: &[&str]| events.iter().filter(|e| kinds.contains(&e.kind.as_str())).count();
    let coop_across = events.iter().filter(|e| COOP.contains(&e.kind.as_str()) && across(e)).count();
    // Kin against kin: one people's folk on both sides of a fight, or a theft among one people.
    let mut betrayals = vec![];
    for e in events {
        let sides: Vec<(u64, &str)> = e.data["fighters"].as_array().into_iter().flatten()
            .filter_map(|f| Some((f["side"].as_u64()?, people(f["id"].as_str()?)?))).collect();
        let kin_fight = sides.iter().any(|(s, f)| sides.iter().any(|(t, g)| s != t && f == g));
        let kin_theft = e.kind == "steal" && e.actors.len() >= 2 && !across(e);
        // Selling one's people for another's coin, and letting their thieves at its store, betray it too.
        if (e.kind == "combat" && kin_fight) || kin_theft || e.kind == "defect" || e.kind == "bribe" || e.kind == "inside" {
            betrayals.push(format!("{} {}", clock(e.tick), e.text.chars().take(160).collect::<String>()));
        }
    }
    // A scheme: one who pried, masked, poisoned, spread word, wrote or met, and struck within two days.
    let mut schemes = vec![];
    for e in events.iter().filter(|e| STRIKE.contains(&e.kind.as_str())) {
        let Some(who) = e.actors.first() else { continue };
        if e.kind == "combat" && !e.data["fighters"].as_array().into_iter().flatten().any(|f| f["side"] == 1 && people(f["id"].as_str().unwrap_or("")).is_some()) {
            continue; // a beast or a guard, not a person
        }
        // Prepared in the session before counts too: a pry at its last hour and a theft at the next's
        // first went uncounted (Dec 2 2026). The strike's session counts it, once.
        let prep: Vec<&str> = before.iter().chain(events).filter(|p| p.tick < e.tick && p.tick + 48 >= e.tick && p.actors.first() == Some(who) && PREP.contains(&p.kind.as_str())).map(|p| p.kind.as_str()).collect();
        if !prep.is_empty() {
            let mut prep = prep;
            prep.sort();
            prep.dedup();
            schemes.push(format!("{}: {} -> {}", world.char_name(who), prep.join(", "), e.kind));
        }
    }
    schemes.sort();
    schemes.dedup();
    // What happened between which peoples, against the last 20 sessions' reports. Between two at least:
    // one people's own new building read as new between peoples (Dec 2 2026).
    let sig = |e: &Event| { let mut f = peoples(e); f.sort(); f.dedup(); format!("{} {}", e.kind, f.join("+")) };
    let now: std::collections::BTreeSet<String> = events.iter().filter(|e| !ROUTINE.contains(&e.kind.as_str()) && across(e)).map(sig).collect();
    let mut seen = std::collections::BTreeSet::new();
    let mut back = 0;
    for k in 1..=20 {
        let Some(n) = session.checked_sub(k) else { break };
        let Ok(b) = std::fs::read(dir.join(format!("reports/session-{n}.json"))) else { continue };
        back += 1;
        let v: Value = serde_json::from_slice(&b).unwrap_or_default();
        seen.extend(v["interest"]["signatures"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)));
    }
    let new: Vec<&String> = if back == 0 { vec![] } else { now.iter().filter(|x| !seen.contains(*x)).collect() };
    let v = json!({
        "betrayals": betrayals.len(), "schemes": schemes.len(), "deceit": count(DECEIT), "politics": count(POLITICS),
        "coop_across": coop_across, "new": new.len(), "signatures": now,
        "recognised": count(&["recognise"]),
    });
    let mut s = String::new();
    let _ = writeln!(s, "- Betrayals of one's own {}, schemes (prepare, then strike within 2 days) {}, deceit {}, politics {}, deals and meetings across peoples {}, new between peoples (not in the {back} sessions before) {}.",
        betrayals.len(), schemes.len(), count(DECEIT), count(POLITICS), coop_across, new.len());
    // Stolen named works and relics their owners knew on sight (actions::recognise).
    let known = |key: &str| events.iter().filter(|e| e.kind == "recognise" && e.data[key] == true).count();
    if count(&["recognise"]) > 0 {
        let _ = writeln!(s, "- Loot recognised {} (on the thief {}, in their people's store {}, on another's back {}).", count(&["recognise"]), known("thief") - known("store"), known("store"), count(&["recognise"]) - known("thief"));
    }
    for b in betrayals.iter().take(5) {
        let _ = writeln!(s, "- Betrayal: {b}");
    }
    if !schemes.is_empty() {
        let _ = writeln!(s, "- Schemes: {}", schemes.iter().take(8).cloned().collect::<Vec<_>>().join("; "));
    }
    if !new.is_empty() {
        let _ = writeln!(s, "- New: {}", new.iter().take(12).map(|x| x.as_str()).collect::<Vec<_>>().join(", "));
    }
    (s, v)
}

/// The nights' lessons are where characters keep stumbling: on Nov 8, 2026 a third of w1's said
/// "a promise is not payment" in some form, and seven had each found by failing that their own
/// people tip no show. Grouped by the first theme a lesson names, with one example each.
fn lessons(world: &World) -> String {
    const THEMES: [(&str, &[&str]); 8] = [
        ("peoples: council, peace", &["council", "motion", "treaty", "peace", "war", "notice", "vote", "authoriz"]),
        ("truth: rumour, proof", &["rumour", "rumor", "proof", "prove", "evidence", "accus", "lie", "invent", "witness", "testimony", "bluff", "hatred"]),
        ("danger and theft", &["guard", "attack", "raid", "theft", "steal", "thief", "enemy", "hostile", "skeleton", "beast", "wounded"]),
        ("deals: promise, pay, deliver", &["promis", "pay", "paid", "deliver", "offer", "agree", "bargain", "consent", "handover", "transfer", "commission", "settle", "refus"]),
        ("selling and buying", &["sell", "sale", "buy", "bought", "price", "stall", "profit", "customer", "tip", "applause", "purse", "earn"]),
        ("food, rest, wounds", &["food", "hunger", "starv", "eat", "water", "drink", "thirst", "sleep", "exhaust", "tired", "fever", "meal", "supper"]),
        ("making and building", &["recipe", "craft", "batch", "material", "construct", "build", "station", "forge", "smelt", "bake"]),
        ("goods: pack, store, carry", &["pack", "stock", "store", "withdraw", "deposit", "chest", "carry", "stash", "inventory", "unload"]),
    ];
    let mut groups: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    let all: Vec<&str> = world.characters.values().filter(|c| c.alive).flat_map(|c| c.mind.lessons.iter().map(String::as_str)).collect();
    for l in &all {
        let low = l.to_lowercase();
        let words: Vec<&str> = low.split(|ch: char| !ch.is_alphanumeric()).collect();
        let i = THEMES.iter().position(|(_, keys)| keys.iter().any(|k| words.iter().any(|w| w.starts_with(k)))).unwrap_or(THEMES.len());
        groups.entry(i).or_default().push(l);
    }
    let mut rows: Vec<(usize, Vec<&str>)> = groups.into_iter().collect();
    rows.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    rows.iter()
        .map(|(i, v)| format!("- {} {} ({}%): \"{}\"", THEMES.get(*i).map_or("other", |t| t.0), v.len(), 100 * v.len() / all.len().max(1), v[0]))
        .collect::<Vec<_>>()
        .join("\n")
}

fn count_lines(dir: &Path, exts: &[&str]) -> usize {
    let mut n = 0;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                n += count_lines(&p, exts);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| exts.contains(&x)) {
                n += std::fs::read_to_string(&p).map(|s| s.lines().count()).unwrap_or(0);
            }
        }
    }
    n
}

/// The report of a session; the last one is kept in reports/ (after play). An older session asked
/// for later is read only: it once rewrote session-N.md/json from today's state.json, and the
/// daily review, which picks reports by mtime, took the old session up as today's (Dec 2 2026).
/// Its world is the snapshot taken before the next session (cycle.sh's backups/state-N+1.json).
pub fn report(dir: &Path, content: &Content, session: Option<u64>) -> anyhow::Result<String> {
    let mut world = World::load(dir)?;
    let sessions = read_jsonl(&dir.join("sessions.jsonl"));
    let session = session.unwrap_or(world.session);
    let mut then = String::new();
    let write = session == world.session;
    if !write {
        let snap = dir.join(format!("backups/state-{}.json", session + 1));
        match World::load_file(&snap) {
            Ok(w) => world = w,
            Err(_) => then = format!("**No end state of session {session} is kept: characters, peoples, buildings, holdings and stores below are the world of session {} (tick {}), not then; read them as missing.**\n\n", world.session, world.tick),
        }
    }
    let Some(start) = sessions.iter().find(|s| s["session"] == session).and_then(|s| s["start_tick"].as_u64()) else {
        anyhow::bail!("session {session} is not in sessions.jsonl");
    };
    let end = sessions.iter().find(|s| s["session"] == session + 1).and_then(|s| s["start_tick"].as_u64()).unwrap_or(u64::MAX);
    let in_range = |t: u64| t > start && t <= end;

    let legacy_charts: Vec<_> = content.items.iter().filter(|(_, d)| d.chart.is_some())
        .map(|(id, d)| (id.as_str(), format!("A {} in ", d.name))).collect();
    let mut chart_reads = BTreeMap::<String, u64>::new();
    // A treasure sold to a fleet was taken up, not unused: the Forge-Thane's chisel, won by Nick's
    // band and sold to the fence for 800, read unused at session 2307. Older sales name it in text.
    let mut fleet_sold = BTreeMap::<String, u64>::new();
    let treasures: Vec<_> = content.items.iter().filter(|(_, d)| d.renown > 0).map(|(id, d)| (id.as_str(), format!(" 1 {} for ", d.name))).collect();
    // A proof read out is spent, not unused: 28 game master proofs read "unused" at session 2624,
    // Roadman's Mirelake stopper among them, read out twice. The event names it only in its text.
    let mut proclaimed = BTreeMap::<String, u64>::new();
    let proofs: Vec<_> = content.items.iter().filter(|(_, d)| d.proof.is_some()).map(|(id, d)| (id.as_str(), format!(" {}: ", d.name))).collect();
    let report_tick = world.tick.min(end);
    // Keep chart use from earlier sessions too, without a second pass over the event log.
    // The two days before the session are also retained for schemes prepared then and struck now.
    let (events, before): (Vec<Event>, Vec<Event>) = read_jsonl(&dir.join("events.jsonl")).into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .inspect(|e: &Event| {
            if e.kind == "fleet" && e.tick <= report_tick {
                let sold = e.data["sold"].as_object().map(|b| b.keys().cloned().collect::<Vec<_>>())
                    .unwrap_or_else(|| treasures.iter().filter(|(_, n)| e.text.contains(n.as_str())).map(|(id, _)| id.to_string()).collect());
                for id in sold {
                    fleet_sold.insert(id.split('@').next().unwrap_or(&id).to_owned(), e.tick);
                }
            }
            if e.kind == "proclaim" && !e.actors.is_empty() && e.tick <= report_tick {
                for (id, _) in proofs.iter().filter(|(_, n)| e.text.contains(n.as_str())) {
                    proclaimed.insert(id.to_string(), e.tick);
                }
            }
            if e.kind != "treasure" || e.tick > report_tick {
                return;
            }
            let item = e.data["chart_item"].as_str().or_else(|| {
                // Older saves logged successful chart reads only in the event text.
                let (reader, _) = e.text.split_once(" is read at dawn: it shows ")?;
                legacy_charts.iter().find(|(_, prefix)| reader.starts_with(prefix.as_str())).map(|(id, _)| *id)
            });
            if let Some(id) = item.filter(|id| content.items.get(*id).is_some_and(|d| d.chart.is_some())) {
                let latest = chart_reads.entry(id.to_owned()).or_default();
                *latest = (*latest).max(e.tick);
            }
        })
        .filter(|e| in_range(e.tick) || e.tick + 48 > start && e.tick <= start)
        .partition(|e| in_range(e.tick));
    // One file a session; worlds older than that keep everything in decisions.jsonl.
    let own = dir.join(format!("decisions-{session}.jsonl"));
    let (decisions, nights): (Vec<Value>, Vec<Value>) = read_jsonl(&if own.exists() { own } else { dir.join("decisions.jsonl") })
        .into_iter()
        // Fight answers are no day decisions. Steady work carried on is counted as kept, as "then" is: left
        // out, its gathers fell out of the verb counts and of kept (Dec 2 2026); it asks no model, so it
        // stays out of failures and the prompt median.
        .filter(|d| (d["verb"].is_string() || d["night"].is_string()) && in_range(d["tick"].as_u64().unwrap_or(0)))
        .partition(|d| d.get("who").is_some());

    let mut by_kind: BTreeMap<String, u32> = BTreeMap::new();
    for e in &events {
        *by_kind.entry(e.kind.clone()).or_default() += 1;
    }
    let mut by_verb: BTreeMap<String, u32> = BTreeMap::new();
    let mut failures: BTreeMap<String, u32> = BTreeMap::new();
    let mut prompt_sizes = vec![];
    // A deed carried on (then, patrol, hunt) is counted by what was done, but it asked no model and
    // cannot fail: counted beside the asked, its third of the rows read failure 5.7% where the asked
    // failed 8.4%, and its moves and sleeps as productive (session 1721; the bug hunt, Nov 20 2026).
    let kept = |d: &&Value| !d["kept"].is_null();
    for d in &decisions {
        let verb = if kept(&d) { d["kept"]["verb"].as_str() } else { d["verb"].as_str() }.unwrap_or("?").to_string();
        *by_verb.entry(verb).or_default() += 1;
        if let Some(f) = d["failed"].as_str() {
            let key: String = f.split(['(', ':']).next().unwrap_or(f).chars().take(50).collect();
            *failures.entry(key).or_default() += 1;
        }
        // Only decisions a model was asked: a kept deed (`then`, steady work) has no prompt, and counted as 0
        // it pulled the median down (session 1375 of the w2 copy read 13,531 where the asked ones' was 15,404).
        prompt_sizes.extend(d["prompt_chars"].as_u64().filter(|n| *n > 0));
    }
    let asked: Vec<&Value> = decisions.iter().filter(|d| !kept(d)).collect();
    let (total, carried_on) = (asked.len() as u32, (decisions.len() - asked.len()) as u32);
    let failed: u32 = asked.iter().filter(|d| d["failed"].is_string()).count() as u32;
    let unproductive = ["move", "rest", "sleep", "?"];
    let productive: u32 = asked
        .iter()
        .filter(|d| d["failed"].is_null() && !unproductive.contains(&d["verb"].as_str().unwrap_or("?")))
        .count() as u32;

    let physical = DEED_VERBS;
    let world_changing: u32 = asked.iter().filter(|d| d["failed"].is_null() && physical.contains(&d["verb"].as_str().unwrap_or("?"))).count() as u32;
    // A -> B -> A travel bounces per character.
    let mut arrivals: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for e in events.iter().filter(|e| e.kind == "arrive") {
        if let (Some(who), Some(p)) = (e.actors.first(), &e.place) {
            arrivals.entry(who.clone()).or_default().push(p.clone());
        }
    }
    let bounces: u32 = arrivals.values().map(|v| v.windows(3).filter(|w| w[0] == w[2]).count() as u32).sum();

    let pct = |a: u32| if total == 0 { 0.0 } else { 100.0 * a as f32 / total as f32 };
    let mut s = String::new();
    let _ = writeln!(s, "# {} - session {session} health\n", world.name);
    s.push_str(&then);
    let _ = writeln!(s, "Ticks {} .. {} (now {}).\n", start, world.tick.min(end), clock(world.tick));
    let _ = writeln!(s, "## Decisions\n");
    let _ = writeln!(s, "- {total} decisions asked, {failed} failed ({:.0}%), {productive} successful actions excluding move/rest/? ({:.0}%; not goal completion); {carried_on} deeds carried on unasked.", pct(failed), pct(productive));
    let _ = writeln!(s, "- {world_changing} successful physical-action decisions ({:.0}%: gather, craft, build, trade, raid...; completed results below).", pct(world_changing));
    if !prompt_sizes.is_empty() {
        prompt_sizes.sort();
        let _ = writeln!(s, "- Prompt size: median {} chars, max {}.", prompt_sizes[prompt_sizes.len() / 2], prompt_sizes.last().unwrap());
        let _ = writeln!(s, "{}", prompt_parts(&decisions));
    }
    // What actually came out of the work, not what was started.
    let done = |k: &str| by_kind.get(k).copied().unwrap_or(0);
    // Trade goes through stalls and packs: counting only offers taken read "0 trades" session
    // after session over some 3,000 buys between people (sessions 514-567), and again "0 deals"
    // in the Finished line over 62 buys a session (session 611).
    let buys: Vec<&crate::events::Event> = events.iter().filter(|e| e.kind == "market" && e.actors.len() == 2).collect();
    let across = buys.iter().filter(|e| world.characters.get(&e.actors[0]).map(|c| &c.faction) != world.characters.get(&e.actors[1]).map(|c| &c.faction)).count();
    let coins: u64 = buys.iter().filter_map(|e| e.data["coins"].as_u64()).sum();
    // One-actor market lines are mostly a people's own market ("at the market"): all 115 read "with
    // the caravan", 20 were (session 1721; the bug hunt, Nov 20 2026).
    let caravan = events.iter().filter(|e| e.kind == "market" && e.actors.len() == 1 && e.text.contains("the caravan for")).count();
    let home = events.iter().filter(|e| e.kind == "market" && e.actors.len() == 1 && e.text.contains(" at the market")).count();
    // Sales at one's own people's market (it pays its folk half) and at a foreign one (trial, Nov 28 2026).
    let sales = |own: bool| events.iter().filter(|e| e.kind == "market" && e.data["own"] == own && e.data["sold"].as_u64().is_some_and(|g| g > 0)).fold((0, 0), |(n, c), e| (n + 1, c + e.data["sold"].as_u64().unwrap_or(0)));
    let ((on, oc), (fn_, fc)) = (sales(true), sales(false));
    let _ = writeln!(s, "- Finished: {} gathers, {} crafts, {} buildings, {} trades between people ({} buys at stalls and packs, {} offers taken), {} debts repaid ({} in coin for goods), {} raids.", done("gathered"), done("crafted"), done("built"), buys.len() + done("trade") as usize, buys.len(), done("trade"), done("debt_paid") + done("debt_coin"), done("debt_coin"), done("raid"));
    let _ = writeln!(s, "- Market: {} buys from others' stalls and packs ({across} across peoples{}), {caravan} with the caravan, {home} at a home market (sales: {on} at one's own, {oc} coins; {fn_} at a foreign one, {fc} coins); {} offers made, {} declined; {} wagon deliveries of wanted goods to other peoples ({} coins, {} the last a site lacked); store sold to own folk: {} coins from {} takes.", buys.len(), if coins > 0 { format!(", {coins} coins") } else { String::new() }, done("offer"), done("decline"), done("delivery") / 2, events.iter().filter(|e| e.kind == "delivery").filter_map(|e| e.data["coins"].as_u64()).sum::<u64>() / 2, events.iter().filter(|e| e.kind == "delivery" && e.data["finished"] == true).count() / 2, events.iter().filter(|e| e.kind == "withdraw").filter_map(|e| e.data["paid"].as_u64()).sum::<u64>(), events.iter().filter(|e| e.kind == "withdraw" && e.data["paid"].as_u64() > Some(0)).count());
    let hauled: u64 = events.iter().filter(|e| e.kind == "supply" && e.data["haul"].is_u64()).filter_map(|e| e.data["pieces"].as_u64()).sum();
    let _ = writeln!(s, "- Hauls: {} wagon runs from a people's store to its own far sites, {hauled} pieces put in.", events.iter().filter(|e| e.kind == "wagon" && e.data["haul"].is_u64()).count());
    // Store orders (trial, Nov 21 2026): treasury coin spent on goods for a people's store, and how much reached other peoples.
    let posted: Vec<&Event> = events.iter().filter(|e| e.kind == "store_order" && e.data["coins"].is_u64()).collect();
    let filled: Vec<&Event> = events.iter().filter(|e| e.kind == "store_deliver" && e.data["coins"].is_u64()).collect();
    let across: u64 = filled.iter().filter(|e| e.data["from"] != e.data["store"]).filter_map(|e| e.data["coins"].as_u64()).sum();
    let purse: u64 = posted.iter().filter(|e| e.data["patron"] == true).filter_map(|e| e.data["coins"].as_u64()).sum();
    // Paid in kind (trial, Nov 25 2026): a store's spare goods past what its treasury or a purse pays.
    let kp: Vec<u64> = posted.iter().filter_map(|e| e.data["worth"].as_u64()).filter(|w| *w > 0).collect();
    let kf: u64 = filled.iter().filter(|e| e.data["from"] != e.data["store"]).filter_map(|e| e.data["worth"].as_u64()).sum();
    let _ = writeln!(s, "- Store orders: {} posted ({} coins held, {purse} of them from patrons' purses; {} paying in kind, worth {}), {} filled ({across} coins and {kf} worth in kind to other peoples), {} called off or lapsed.", posted.len(), posted.iter().filter_map(|e| e.data["coins"].as_u64()).sum::<u64>(), kp.len(), kp.iter().sum::<u64>(), filled.len(), events.iter().filter(|e| e.kind == "store_order" && e.data["back"].is_u64()).count());
    let fleet: u64 = events.iter().filter(|e| e.kind == "fleet").filter_map(|e| e.data["coins"].as_u64()).sum();
    let _ = writeln!(s, "- Loot: {} treasure maps read, {} caches dug up, {} still guarded; {} hoards lie buried by folk; {} sales to a merchant fleet ({fleet} coins).", done("treasure"), done("dug"), world.treasures.len(), world.hoards.len(), done("fleet"));
    // A building planned night after night and never finished (crafts recur by nature).
    let mut carried: BTreeMap<(String, String), u32> = BTreeMap::new();
    for n in &nights {
        let who = n["night"].as_str().unwrap_or("?");
        let mut seen = std::collections::BTreeSet::new();
        for t in n["reply"]["goals"].as_array().into_iter().flatten().flat_map(|g| g["targets"].as_array().into_iter().flatten()) {
            // Night traces retain raw replies; a site id is not an accepted building-kind target.
            if let Some(x) = t["build"].as_str().filter(|x| content.buildings.contains_key(*x)) {
                seen.insert(x.to_string());
            }
        }
        for t in seen {
            *carried.entry((who.to_string(), t)).or_default() += 1;
        }
    }
    // Work done on one counts: the Brotherhood raised watch post after watch post for land, each
    // a new goal, and was listed as never finishing (Nov 5 2026 review).
    let built_by = |who: &str, what: &str| events.iter().any(|e| e.actors.iter().any(|a| a == who) && match e.kind.as_str() {
        "built" => e.data["building"].as_str() == Some(what),
        "work" | "build_start" => e.text.contains(&format!(" {what} (")) || e.text.contains(&format!(" a {} ", content.buildings[what].name)),
        _ => false,
    });
    let stuck_goals: Vec<String> = carried.iter().filter(|((who, t), n)| **n >= 2 && !built_by(who, t)).map(|((who, t), n)| format!("{} {t} ({n} nights)", world.char_name(who))).collect();
    if !stuck_goals.is_empty() {
        let _ = writeln!(s, "- Buildings planned night after night, never finished: {}", stuck_goals.join("; "));
    }
    let _ = writeln!(s, "- By verb: {}", by_verb.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", "));
    let _ = writeln!(s, "- Travel bounces (A->B->A): {bounces}");
    if !failures.is_empty() {
        let mut f: Vec<_> = failures.iter().collect();
        f.sort_by_key(|(_, v)| std::cmp::Reverse(**v));
        let _ = writeln!(s, "- Top failure reasons: {}", f.iter().take(6).map(|(k, v)| format!("\"{k}\" x{v}")).collect::<Vec<_>>().join("; "));
    }
    let _ = writeln!(s, "\n## What happened\n");
    let _ = writeln!(s, "- Events: {}", by_kind.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", "));
    // Moods risen this session by kind, and the strongest held now: read their stories, not only the counts.
    let mut risen: BTreeMap<&str, u32> = BTreeMap::new();
    for e in events.iter().filter(|e| e.kind == "mood") {
        *risen.entry(e.data["kind"].as_str().unwrap_or("?")).or_default() += 1;
    }
    let mut held: Vec<&Character> = world.characters.values().filter(|c| c.alive && c.mood.as_ref().is_some_and(|m| m.strength >= crate::mood::FELT)).collect();
    held.sort_by(|a, b| b.mood.as_ref().unwrap().strength.total_cmp(&a.mood.as_ref().unwrap().strength));
    let _ = writeln!(s, "- Moods risen: {}; strongest now: {}", risen.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", "),
        held.iter().take(5).map(|c| { let m = c.mood.as_ref().unwrap(); format!("{} {} {:.0}{} ({})", c.id, m.kind, m.strength, if m.target.is_empty() { String::new() } else { format!(" at {}", m.target) }, m.cause) }).collect::<Vec<_>>().join("; "));
    // Grudges called out, and of the angers at someone risen this session, those called out within 2 days.
    let calls: Vec<&Event> = events.iter().filter(|e| e.kind == "callout").collect();
    let angers: Vec<&Event> = events.iter().filter(|e| e.kind == "mood" && e.data["kind"] == "anger" && e.data["target"].as_str().is_some_and(|t| world.characters.contains_key(t))).collect();
    let deeds = angers.iter().filter(|a| calls.iter().any(|k| k.tick >= a.tick && k.tick <= a.tick + 48 && k.actors.first() == a.actors.first() && k.data["target"] == a.data["target"])).count();
    let _ = writeln!(s, "- Grudges called out {} (anger at someone → called out within 2 days {deeds} of {})", calls.len(), angers.len());
    // A refused claim opens the thief's people's store to the robbed (trial of Nov 24 2026).
    let answers: Vec<String> = ["paid", "paid late", "amends", "given up", "refuse", "leave unanswered", "taken"].iter().map(|a| format!("{a} {}", events.iter().filter(|e| e.kind == "claim" && e.data["answer"] == *a).count())).collect();
    let distraint: Vec<&Event> = events.iter().filter(|e| e.kind == "distraint").collect();
    let _ = writeln!(s, "- Claims answered: {}; raids under a grievance {} ({} coins' worth)", answers.join(", "), distraint.len(), distraint.iter().map(|e| e.data["worth"].as_u64().unwrap_or(0)).sum::<u64>());
    // An ally's claim refused breaks the alliance (trial of Nov 28 2026).
    let ally_paid = events.iter().filter(|e| e.kind == "claim" && e.data["ally"] == true).count();
    let broken = events.iter().filter(|e| e.kind == "unally" && e.data["news_for"] == e.data["by"]).count();
    let _ = writeln!(s, "- Ally claims: paid or given up {ally_paid}, refused {broken} (each breaking an alliance)");
    // The held work off their time for their keepers (actions::labour, trial of Nov 25 2026).
    let held: Vec<&Event> = events.iter().filter(|e| e.kind == "gaol" && e.data["hours"].is_u64()).collect();
    let worked: Vec<&Event> = events.iter().filter(|e| e.kind == "labour").collect();
    let mut to_keepers = crate::content::Bag::new();
    for e in &worked {
        for (k, n) in e.data["goods"].as_object().into_iter().flatten() {
            *to_keepers.entry(k.clone()).or_default() += n.as_u64().unwrap_or(0) as u32;
        }
    }
    let freed = worked.iter().filter(|e| e.text.contains("walk free")).count();
    let _ = writeln!(s, "- Gaol: {} held ({}h sentenced), {}h worked off in {} jobs by {} ({} for another people, {freed} worked free), goods to captors: {}",
        held.len(), held.iter().map(|e| e.data["hours"].as_u64().unwrap_or(0)).sum::<u64>(), worked.iter().map(|e| e.data["hours"].as_u64().unwrap_or(0)).sum::<u64>(), worked.len(),
        worked.iter().filter_map(|e| e.actors.first()).collect::<std::collections::BTreeSet<_>>().len(), worked.iter().filter(|e| e.data["foreign"] == true).count(),
        if to_keepers.is_empty() { "none".to_string() } else { to_keepers.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", ") });
    // Thieves seized where no gaol stood are bound and led to one (trial of Nov 27 2026).
    let n = |kind: &str, key: &str| events.iter().filter(|e| e.kind == kind && e.data[key] == true).count();
    let _ = writeln!(s, "- Thieves bound where no gaol stood {}, handed over {}, freed by kin {}, fetters lapsed {}", n("arrest", "bound"), n("arrest", "handed"), n("fetter", "kin_freed"), n("fetter", "lapsed"));
    let _ = writeln!(s, "\n### Buildings by day\n");
    let mut by_day: BTreeMap<u64, BTreeMap<String, Vec<String>>> = BTreeMap::new();
    for e in events.iter().filter(|e| e.kind == "built" || e.kind == "demolished") {
        let kind = e.data["building"].as_str().unwrap_or("?");
        let what = if e.kind == "built" { kind.to_string() } else { format!("-{kind}") };
        by_day.entry(day_of(e.tick)).or_default().entry(world.place_name(e.place.as_deref().unwrap_or(""))).or_default().push(what);
    }
    for (day, places) in &by_day {
        let _ = writeln!(s, "- Day {day}: {}", places.iter().map(|(p, b)| format!("{p}: {}", b.join(", "))).collect::<Vec<_>>().join("; "));
    }
    let _ = writeln!(s);
    for e in events.iter().filter(|e| ["demolish_proposed", "trade", "raid", "death", "debt_paid", "debt_coin", "debt_broken", "raised", "invent", "combat", "steal", "poison", "defect", "blood", "avenge", "avenged", "forgive", "wergild", "feud", "distraint", "wyrm"].contains(&e.kind.as_str())) {
        let _ = writeln!(s, "- {} {}", clock(e.tick), e.text);
    }
    let (interest_text, interest) = interest(dir, &world, session, &events, &before);
    let _ = writeln!(s, "\n## Interest\n\n{interest_text}");
    let stale_tick = sessions.iter().find(|s| s["session"] == session.saturating_sub(STALE_PATH)).and_then(|s| s["start_tick"].as_u64()).unwrap_or(0);
    let (course_text, course_deeds) = courses(&world, content, &decisions, &events, total - failed + carried_on, stale_tick);
    if !course_text.is_empty() {
        let _ = writeln!(s, "\n## Courses and deeds (successful day choices by its living members)\n\n{course_text}");
    }
    let _ = writeln!(s, "\n## Questions to the voice (players' own characters ask them; more if answered and liked)\n\n{}", voice_questions(&world, &events));
    let _ = writeln!(s, "\n## Lessons the living hold, by theme (fix why they fail there)\n\n{}", lessons(&world));
    let _ = writeln!(s, "\n## Characters\n");
    // The long dead (16 of 46 in session 480) only hid the living.
    for c in world.characters.values().filter(|c| c.alive || c.died > start) {
        let skills: Vec<String> = c.skills.iter().filter(|(_, x)| level(**x) > 0).map(|(k, x)| format!("{k} {}", level(*x))).collect();
        let _ = writeln!(
            s,
            "- **{}** at {} {}: hunger {:.0}, thirst {:.0}, health {:.0}; carries {}; skills {}; goal: {}",
            c.name,
            world.place_name(&c.place),
            if c.alive { c.activity.as_ref().map_or("(idle)".into(), |a| format!("({})", a.label)) } else { "(DEAD)".into() },
            c.hunger,
            c.thirst,
            c.health,
            content.bag_text(&c.inventory),
            skills.join(", "),
            c.mind.goals.first().map_or("-", |g| g.text.as_str())
        );
    }
    let _ = writeln!(s, "\n## Economy\n");
    for (fid, f) in &world.factions {
        let purse = world.markets.get(&f.home).map_or(0, |m| m.purse);
        let unkept: u64 = events.iter().filter(|e| e.kind == "keep" && e.data["news_for"] == fid.as_str()).filter_map(|e| e.data["unkept"].as_u64()).sum();
        let _ = writeln!(s, "- {}: stockpile {}; treasury {}; market purse {purse}; buildings unkept at dawns {unkept}; minions {}", f.name, content.bag_text(&f.stockpile), f.treasury, world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid)).count());
    }
    for (pid, p) in &world.places {
        let mut gone: Vec<&str> = p.resources.iter().filter(|r| r.def.stock < 1.0).map(|r| r.def.item.as_str()).collect();
        gone.sort();
        gone.dedup();
        if !gone.is_empty() {
            let _ = writeln!(s, "- DEPLETED at {}: {}", p.name, gone.join(", "));
        }
        if !p.buildings.is_empty() {
            let mut kinds: BTreeMap<&str, u32> = BTreeMap::new();
            for b in &p.buildings {
                *kinds.entry(&b.kind).or_default() += 1;
            }
            let list: Vec<String> = kinds.iter().map(|(k, n)| if *n > 1 { format!("{k} x{n}") } else { k.to_string() }).collect();
            let _ = writeln!(s, "- {} ({} plots free): {}", p.name, world.free_plots(pid, content), list.join(", "));
        }
    }
    let stuck: Vec<String> = world.characters.values().filter(|c| c.alive && (c.hunger > 80.0 || c.thirst > 80.0)).map(|c| c.name.clone()).collect();
    if !stuck.is_empty() {
        let _ = writeln!(s, "- In need (hunger or thirst > 80): {}", stuck.join(", "));
    }
    // Who stands well among other peoples: what a spy may learn of them (fog, actions::spy).
    let _ = writeln!(s, "\n## Trust among other peoples (known 10, trusted 30, inner 60)\n");
    for fid in world.factions.keys() {
        let mut by: Vec<(f32, &str)> = world.characters.values().filter(|c| c.alive).filter_map(|c| c.trust.get(fid).filter(|t| **t >= 1.0).map(|t| (*t, c.name.as_str()))).collect();
        by.sort_by(|a, b| b.0.total_cmp(&a.0));
        let top: Vec<String> = by.iter().take(6).map(|(t, n)| format!("{n} {t:.0}")).collect();
        let known = by.iter().filter(|(t, _)| *t >= crate::state::KNOWN).count();
        let inner = by.iter().filter(|(t, _)| *t >= crate::state::INNER).count();
        // Bribes (actions::Bribe): who of them is in another's pay now.
        let paid: Vec<String> = world.characters.values().filter(|c| c.alive && c.faction == *fid).filter_map(|c| c.in_pay.as_ref().filter(|(_, u)| world.tick < *u).map(|(by, _)| format!("{} by {}", c.name, world.char_name(by)))).collect();
        let paid = if paid.is_empty() { String::new() } else { format!("; bought: {}", paid.join(", ")) };
        let _ = writeln!(s, "- among {}: {} known or better, {inner} inner; {}{paid}", world.factions[fid].name, known, if top.is_empty() { "none".into() } else { top.join(", ") });
    }
    // Standing fades each dawn without dealings (World::fade_standing): kept, it is being tended.
    let fade = |k: &str| events.iter().filter(|e| e.kind == "fade").filter_map(|e| e.data[k].as_u64()).sum::<u64>();
    let _ = writeln!(s, "- standing faded {} points; kept by dealings {} peoples·days", fade("faded"), fade("kept"));
    let bribe = |kind: &str| events.iter().filter(|e| e.kind == kind && (kind != "offer" && kind != "decline" || e.data["bribe"] == true)).count();
    let _ = writeln!(s, "- bribes offered {}, taken {}, refused {}; thefts through an inside hand {}", bribe("offer"), bribe("bribe"), bribe("decline"), bribe("inside"));
    let credit: Vec<_> = events.iter().filter(|e| e.kind == "credit").collect();
    let worth: u64 = credit.iter().filter_map(|e| e.data["worth"].as_u64()).sum();
    let by = |kind: &str| events.iter().filter(|e| e.kind == kind && e.data["credit"] == true).count();
    let _ = writeln!(s, "- store credit drawn {} ({worth} coins' worth), repaid {}, broken {}", credit.len(), by("debt_paid"), by("debt_broken"));
    // Faiths: whether belief moves (won by sermons, left in doubt) and whose words its canon holds.
    let _ = writeln!(s, "\n## Faiths (believers, mean conviction, in doubt; canon; legends)\n");
    let preach = |w: &str| events.iter().filter(|e| e.kind == "preach" && e.text.contains(w)).count();
    let _ = writeln!(s, "- sermons {}, souls won in churches {}, faiths taken up by choice {}, words entering a canon {}", events.iter().filter(|e| e.kind == "preach").count(), preach(" Moved, "), preach(" takes up the faith of "), preach("enter the faith's canon"));
    // Ossi, Nov 29 2026: schisms, scandals and churches' offering boxes.
    let offered: Vec<_> = events.iter().filter(|e| e.kind == "offering").collect();
    let boxes: Vec<String> = world.places.values().flat_map(|p| &p.buildings).filter(|b| !b.faith.is_empty()).map(|b| format!("{} {}", b.faith, b.offerings)).collect();
    let _ = writeln!(s, "- branches founded {}, scandals {}, offerings {} ({} coins), hungry fed from boxes by sermons {}; consecrated churches (box): {}", preach(" breaks from "), events.iter().filter(|e| e.kind == "scandal").count(), offered.len(), offered.iter().filter_map(|e| e.data["coins"].as_u64()).sum::<u64>(), preach("The offering box feeds"), if boxes.is_empty() { "none".into() } else { boxes.join(", ") });
    // Ossi, Nov 30 2026: one's own belief, a line at a time when something stirs it.
    let beliefs: Vec<_> = events.iter().filter(|e| e.kind == "belief").collect();
    let held = world.characters.values().filter(|c| c.alive && !c.mind.belief.is_empty()).count();
    let _ = writeln!(s, "- beliefs put into words {} (reworded {}, elders' entering a canon {}); living folk holding one {held}{}", beliefs.len(), beliefs.iter().filter(|e| e.data["reworded"] == true).count(), beliefs.iter().filter(|e| e.data["elder"] == true).count(), beliefs.last().map_or(String::new(), |e| format!("; last: {}", crate::view::clip(&e.text, 160))));
    for (name, f) in &world.faiths {
        let flock: Vec<&crate::state::Character> = world.characters.values().filter(|c| c.alive && c.faith == *name).collect();
        if flock.is_empty() {
            continue;
        }
        let mean = flock.iter().map(|c| c.conviction).sum::<f32>() / flock.len() as f32;
        let doubt = flock.iter().filter(|c| c.conviction < crate::state::DOUBT).count();
        let _ = writeln!(s, "- {name}: {} believers, conviction {mean:.0}, {doubt} in doubt; gifts {}; canon {}; legends {}", flock.len(), crate::state::faith_gifts(&world, content, name).join("/"), f.canon.len(), f.legends.len());
    }
    // What the craft wakes deepen: each people's paths, and whether what a rank opens is made.
    let _ = writeln!(s, "\n## Paths (rank; hall level; * what the folk are made for; open: last made)\n");
    for fid in world.factions.keys() {
        let v = crate::actions::build_view(&world, content, fid);
        let ps: Vec<String> = v["paths"].as_array().into_iter().flatten().filter(|p| p["rank"].as_u64() > Some(0) || p["suited"] == true).map(|p| {
            format!("{}{} {} (hall {})", if p["suited"] == true { "*" } else { "" }, p["name"].as_str().unwrap_or(""), p["rank"], p["hall_level"])
        }).collect();
        let _ = writeln!(s, "- {}: {}", world.factions[fid].name, ps.join(", "));
    }
    let gated: Vec<String> = content.recipes.iter().filter(|(_, r)| r.path_rank > 0).map(|(id, r)| {
        let when = world.made.get(id).map_or("never made".to_string(), |t| format!("{}h ago", world.tick.saturating_sub(*t)));
        format!("{id} ({} {}: {when})", content.path_of(&r.skill).unwrap_or("?"), r.path_rank)
    }).collect();
    let built: Vec<String> = content.buildings.iter().filter(|(_, d)| d.path_rank > 0 || d.max_level > 0).map(|(id, _)| {
        let standing: Vec<u32> = world.places.values().flat_map(|p| &p.buildings).filter(|b| &b.kind == id).map(|b| b.level).collect();
        let top = standing.iter().max().filter(|l| **l > 1).map_or(String::new(), |l| format!(" (top level {l})"));
        let laid = world.places.values().flat_map(|p| &p.sites).filter(|s| &s.kind == id).count();
        format!("{id} x{}{top}{}", standing.len(), if laid > 0 { format!(", {laid} under way") } else { String::new() })
    }).collect();
    let _ = writeln!(s, "- Opened by rank: {}\n- Halls and rank buildings standing: {}", gated.join(", "), built.join(", "));
    // What the craft wakes deepen or fold away: recipes nobody has carried out in 14 days.
    let mut idle: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (id, r) in content.recipes.iter().filter(|_| world.made_since + 14 * 24 < world.tick) {
        if world.made.get(id).is_none_or(|t| t + 14 * 24 < world.tick) {
            idle.entry(r.skill.as_str()).or_default().push(id);
        }
    }
    let _ = writeln!(s, "\n## Crafts not made in 14 days ({} of {} recipes; kept since tick {})\n", idle.values().map(Vec::len).sum::<usize>(), content.recipes.len(), world.made_since);
    for (skill, ids) in &idle {
        let _ = writeln!(s, "- {skill}: {}", ids.join(", "));
    }
    let src = count_lines(Path::new("src"), &["rs"]);
    let viewer = count_lines(Path::new("viewer"), &["js", "html", "css"]);
    let _ = writeln!(s, "\n## Codebase size\n\n- Rust {src} lines, viewer {viewer} lines.");
    let _ = write!(s, "{}", uptake(dir, &world, content, session, &by_verb, &by_kind));
    if write {
        std::fs::create_dir_all(dir.join("reports"))?;
    }
    let _ = write!(s, "{}", new_things(dir, &world, content, session, write, &chart_reads, &fleet_sold, &proclaimed));
    let arms = json!({"variants": arms(&decisions, &physical, "variant"), "night_variants": night_arms(&decisions, &nights, &physical)});
    let _ = write!(s, "{}{}", variants(dir, content, session, &arms), lineages(&world, content));
    let _ = write!(s, "{}", models(&decisions, &physical));

    // One theft is a row for the victim and one for the thief, and an empty break-in the same pair: summed,
    // the dashboard read one burglary as two thefts (Dec 2 2026). The victim's row says what was taken.
    let theft = |t: bool| events.iter().filter(|e| e.data["taken"] == t).count();
    let thefts = json!({"taken": theft(true), "empty": theft(false)});
    let summary = json!({
        "thefts": thefts, "session": session, "decisions": total, "kept": carried_on, "failed": failed, "productive": productive, "world_changing": world_changing,
        "by_verb": by_verb, "events": by_kind, "stuck_goals": stuck_goals.len(), "bounces": bounces, "course_deeds": course_deeds, "interest": interest, "variants": arms["variants"], "night_variants": arms["night_variants"], "rust_lines": src, "viewer_lines": viewer,
    });
    if write {
        std::fs::create_dir_all(dir.join("reports"))?;
        std::fs::write(dir.join(format!("reports/session-{session}.md")), &s)?;
        std::fs::write(dir.join(format!("reports/session-{session}.json")), serde_json::to_vec_pretty(&summary)?)?;
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_trials_compare_with_plain_only_in_sessions_they_shared() {
        let mut content = Content::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("content")).unwrap();
        content.variants = [("old", 1), ("new", 2)].map(|(id, born)| crate::content::VariantDef {
            id: id.into(), born, ..Default::default()
        }).into();
        let dir = std::env::temp_dir().join(format!("hollowmark-variants-{}", rand::random::<u64>()));
        std::fs::create_dir_all(dir.join("reports")).unwrap();
        let old = json!({"variants":{"plain":{"n":10,"failed":10,"chars":3000},"old":{"n":2,"chars":400}}});
        std::fs::write(dir.join("reports/session-1.json"), old.to_string()).unwrap();
        let now = json!({"variants":{"plain":{"n":10,"chars":1000},"old":{"n":2,"chars":400},"new":{"n":3,"chars":240}}});
        let report = variants(&dir, &content, 2, &now);
        std::fs::remove_dir_all(dir).unwrap();
        assert!(report.contains("plain: 20 decisions, failed 50.0%"));
        let new = report.split_once("- new: ").unwrap().1;
        assert!(new.contains("80 chars (-20% vs plain)") && new.contains("plain: 10 decisions, failed 0.0%"));
    }

    #[test]
    fn report_counts_consumed_charts_from_current_and_older_events() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&content_dir).unwrap();
        let def = crate::content::load_world_def(&content_dir, &content).unwrap();
        let mut world = World::from_def(&def, &content);
        world.session = 12;
        world.tick = 144;
        let dir = std::env::temp_dir().join(format!("hollowmark-chart-uptake-{}-{}", std::process::id(), rand::random::<u64>()));
        std::fs::create_dir_all(dir.join("reports")).unwrap();
        world.save(&dir).unwrap();
        mark_session(&dir, 12, 96).unwrap();
        std::fs::write(dir.join("reports/content-seen.json"), json!({
            "item:tide_letter": 1, "item:brigand_map": 1, "item:muster_roll": 1,
        }).to_string()).unwrap();

        let mut log = crate::events::Log::default();
        let old = format!("A {} in Ashford's store is read at dawn: it shows a cache.", content.item_name("tide_letter"));
        log.push(24, "treasure", None, &[], old);
        log.push_data(120, "treasure", None, &[], "A chart opens a cache.".into(), json!({"chart_item":"brigand_map"}));
        log.push(121, "say", None, &[], format!("A {} in Ashford's store is read at dawn: it shows a cache.", content.item_name("muster_roll")));
        log.push_data(145, "treasure", None, &[], "A future chart opens a cache.".into(), json!({"chart_item":"muster_roll"}));
        log.flush(&dir).unwrap();

        let output = report(&dir, &content, None).unwrap();
        let taken_up = output.lines().find(|line| line.starts_with("- Taken up:")).unwrap();
        let unused = output.lines().find(|line| line.starts_with("- Unused after")).unwrap();
        assert!(taken_up.contains("item tide_letter (session 1, read 120h ago)"));
        assert!(taken_up.contains("item brigand_map (session 1, read 24h ago)"));
        assert!(unused.contains("item muster_roll (session 1)"));
        assert!(!unused.contains("item tide_letter") && !unused.contains("item brigand_map"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    // An older session asked for later rewrote its report from today's state.json, and the daily
    // review took it up as today's by mtime (Dec 2 2026): read only, from the snapshot after it.
    #[test]
    fn an_older_session_is_read_from_its_snapshot_and_written_nowhere() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&content_dir).unwrap();
        let def = crate::content::load_world_def(&content_dir, &content).unwrap();
        let mut world = World::from_def(&def, &content);
        let dir = std::env::temp_dir().join(format!("hollowmark-health-old-{}-{}", std::process::id(), rand::random::<u64>()));
        std::fs::create_dir_all(dir.join("backups")).unwrap();
        world.session = 2;
        world.name = "Then".into();
        std::fs::write(dir.join("backups/state-2.json"), serde_json::to_vec(&world).unwrap()).unwrap();
        world.name = "Now".into();
        world.save(&dir).unwrap();
        mark_session(&dir, 1, 0).unwrap();
        mark_session(&dir, 2, 48).unwrap();
        let old = report(&dir, &content, Some(1)).unwrap();
        assert!(old.starts_with("# Then"));
        assert!(!dir.join("reports").exists());
        std::fs::remove_file(dir.join("backups/state-2.json")).unwrap();
        assert!(report(&dir, &content, Some(1)).unwrap().contains("No end state of session 1"));
        assert!(report(&dir, &content, Some(7)).is_err());
        assert!(!dir.join("reports").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    // One people's own building read as new between peoples, and a scheme prepared in the hour
    // before a session and struck in its first went uncounted (Dec 2 2026).
    #[test]
    fn new_needs_two_peoples_and_schemes_cross_the_session_line() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&content_dir).unwrap();
        let def = crate::content::load_world_def(&content_dir, &content).unwrap();
        let world = World::from_def(&def, &content);
        let a = world.characters.values().next().unwrap();
        let b = world.characters.values().find(|c| c.faction != a.faction).unwrap();
        let ev = |tick, kind: &str, actors: &[&str]| Event { tick, kind: kind.into(), place: None, actors: actors.iter().map(|s| s.to_string()).collect(), text: String::new(), data: Value::Null };
        let dir = std::env::temp_dir().join(format!("hollowmark-interest-{}-{}", std::process::id(), rand::random::<u64>()));
        std::fs::create_dir_all(dir.join("reports")).unwrap();
        std::fs::write(dir.join("reports/session-1.json"), json!({"interest": {"signatures": []}}).to_string()).unwrap();
        let before = [ev(96, "pry", &[&a.id])];
        let now = [ev(97, "steal", &[&a.id, &b.id]), ev(98, "built", &[&a.id])];
        let (_, v) = interest(&dir, &world, 2, &now, &before);
        assert_eq!((v["new"].as_u64(), v["schemes"].as_u64()), (Some(1), Some(1)));
        let (_, v) = interest(&dir, &world, 2, &[ev(97, "steal", &[&a.id, &b.id])], &[]);
        assert_eq!(v["schemes"], 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    // Raw night replies can contain site ids that never become accepted goals.
    // A completed building of the right kind must also clear its builder's warning.
    #[test]
    fn stuck_building_goals_ignore_site_ids_and_match_completed_kinds() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&content_dir).unwrap();
        let def = crate::content::load_world_def(&content_dir, &content).unwrap();
        let mut world = World::from_def(&def, &content);
        world.session = 1;
        world.tick = 48;
        let dir = std::env::temp_dir().join(format!("hollowmark-health-{}-{}", std::process::id(), rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        world.save(&dir).unwrap();
        mark_session(&dir, 1, 0).unwrap();
        let mut log = crate::events::Log::default();
        log.push_data(20, "built", Some("ashford"), &["edda"], "A well is finished.".into(), json!({"building": "well"}));
        log.push_data(21, "built", Some("ashford"), &["wren"], "Someone else's storehouse is finished.".into(), json!({"building": "storehouse"}));
        log.flush(&dir).unwrap();
        let mut trace = std::fs::File::create(dir.join("decisions-1.jsonl")).unwrap();
        for tick in [22, 46] {
            writeln!(trace, "{}", json!({"tick": tick, "night": "edda", "reply": {"goals": [{"targets": [
                {"build": "well"}, {"build": "storehouse"}, {"build": "12345"}, {"build": 12345}
            ]}]}})).unwrap();
        }
        for (verb, failed) in [("talk", Value::Null), ("gather", Value::Null), ("move", Value::Null), ("rest", Value::Null), ("?", Value::Null), ("craft", json!("missing inputs"))] {
            writeln!(trace, "{}", json!({"tick": 10, "who": "edda", "verb": verb, "failed": failed})).unwrap();
        }
        // A kept deed is no decision: its move counted as productive and its rows hid failures (Nov 20 2026).
        writeln!(trace, "{}", json!({"tick": 11, "who": "edda", "verb": "then", "kept": {"verb": "move", "to": "x"}})).unwrap();
        writeln!(trace, "{}", json!({"tick": 12, "who": "edda", "verb": "steady", "kept": {"verb": "gather", "item": "wood"}})).unwrap();
        let report = report(&dir, &content, Some(1)).unwrap();
        let summary: Value = serde_json::from_slice(&std::fs::read(dir.join("reports/session-1.json")).unwrap()).unwrap();
        assert_eq!(summary["stuck_goals"], 1);
        assert!(report.contains(&format!("{} storehouse (2 nights)", world.char_name("edda"))));
        assert!(!report.contains(&format!("{} well (2 nights)", world.char_name("edda"))));
        assert!(!report.contains("12345"));
        assert_eq!(summary["productive"], 2);
        assert_eq!((&summary["decisions"], &summary["kept"], &summary["world_changing"]), (&json!(6), &json!(2), &json!(1)));
        assert_eq!(summary["by_verb"]["gather"], 2);
        assert!(report.contains("not goal completion"));
        assert!(report.contains("Finished: 0 gathers, 0 crafts, 2 buildings"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    // The League's "treasury runs low" read as a relic course ("treasure" matched "treasury"), and
    // Ashford's course asked seals of its folk for 82 sessions after Vharrun fell (Nov 20 2026).
    #[test]
    fn treasury_is_no_relic_and_seals_are_spent_with_the_wyrm() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&content_dir).unwrap();
        let def = crate::content::load_world_def(&content_dir, &content).unwrap();
        let mut world = World::from_def(&def, &content);
        for c in world.characters.values_mut().filter(|c| crate::wyrm::is(c)) {
            c.alive = false;
        }
        world.factions.get_mut("ashford").unwrap().course = Some(Law { text: "Our treasury runs low; find the wyrm's lair.".into(), since: 0, ..Default::default() });
        let (_, deeds) = courses(&world, &content, &[], &[], 0, 0);
        assert_eq!(deeds["ashford"], json!({"trade": 0, "seal": "spent"}));
    }
}

/// Where the day prompt's characters go, so a section or option that grows is seen the session it
/// grows: a section by its heading, an option by its first three words, in mean characters a prompt.
fn prompt_parts(decisions: &[Value]) -> String {
    let (mut parts, mut options): (BTreeMap<String, usize>, BTreeMap<String, usize>) = (BTreeMap::new(), BTreeMap::new());
    let prompts: Vec<&str> = decisions.iter().filter_map(|d| d["prompt"].as_str()).collect();
    for p in &prompts {
        let mut head = String::from("(top)");
        for line in p.lines() {
            if let Some(h) = line.strip_prefix("== ").and_then(|h| h.strip_suffix(" ==")) {
                head = if h.starts_with("Day ") { "(clock)".into() } else { h.to_string() };
                continue;
            }
            *parts.entry(head.clone()).or_default() += line.len() + 1;
            if let Some((_, label)) = line.split_once(". ").filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) {
                *options.entry(label.split(' ').take(3).collect::<Vec<_>>().join(" ")).or_default() += line.len() + 1;
            }
        }
    }
    let n = prompts.len().max(1);
    let top = |m: BTreeMap<String, usize>, k: usize| {
        let mut v: Vec<(String, usize)> = m.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        v.into_iter().take(k).map(|(h, c)| format!("{h} {}", c / n)).collect::<Vec<_>>().join(", ")
    };
    format!("- Day prompt by section (mean chars): {}.\n- Longest options (mean chars a prompt): {}.", top(parts, 10), top(options, 8))
}

/// The characters' questions to their players (sim::ask_voice): asked this session by kind and by
/// night or day, answered and rated, and how the players set them to ask.
fn voice_questions(world: &World, events: &[Event]) -> String {
    // By kind: asked by night, by day, answered, 👍, 👎.
    let mut by: BTreeMap<String, [u32; 5]> = BTreeMap::new();
    let mut spoken: BTreeMap<&str, u32> = BTreeMap::new();
    let mut called = 0;
    // What they told it unasked (sim::tell_voice): told, by whom, 👍, 👎.
    let (mut told, mut tellers, mut tip) = (0, std::collections::BTreeSet::new(), [0u32; 2]);
    for e in events.iter().filter(|e| e.kind == "whisper") {
        let d = &e.data;
        called += u32::from(d["called"] == true);
        if d["told"] == true {
            told += 1;
            tellers.extend(e.actors.first());
            continue;
        }
        if let Some(r) = d["tip"].as_str() {
            tip[usize::from(r != "up")] += 1;
            continue;
        }
        if d["voice"] == true {
            *spoken.entry(e.actors.first().map_or("?", String::as_str)).or_default() += 1;
            continue;
        }
        let (kind, i) = match (d["asked"].as_str(), d["answered"].as_str(), d["rated"].as_str()) {
            (Some(k), _, _) => (k, if d["from"] == "day" { 1 } else { 0 }),
            (_, Some(k), _) => (k, 2),
            (_, _, Some(r)) => (d["kind"].as_str().unwrap_or("?"), if r == "up" { 3 } else { 4 }),
            _ => continue,
        };
        by.entry(kind.into()).or_default()[i] += 1;
    }
    let session: Vec<String> = by.iter().map(|(k, [n, d, a, u, down])| format!("{k}: asked {n} by night, {d} by day, answered {a}, 👍 {u} 👎 {down}")).collect();
    let players: Vec<&Character> = world.characters.values().filter(|c| c.alive && c.player).collect();
    let open = players.iter().filter(|c| c.asked.as_ref().is_some_and(|q| q.answered == 0)).count();
    // Asleep: unanswered, and their player not back on the site since (Character::may_ask).
    let asleep = players.iter().filter(|c| c.asked.as_ref().is_some_and(|q| q.answered == 0 && c.voice_seen <= q.tick)).count();
    let mut set: BTreeMap<&str, u32> = BTreeMap::new();
    for c in &players {
        *set.entry(if c.asking.is_empty() { "night (default)" } else { c.asking.as_str() }).or_default() += 1;
    }
    format!(
        "- This session: {} ({called} asked for with 🔔)\n- Told it unasked (tips): {told} by {} characters, 👍 {} 👎 {}\n- Spoken with (site speak, words answered): {}\n- Open now: {open} of {} players' characters, {asleep} of them asleep till their player is back\n- Asking set: {}",
        if session.is_empty() { "none".into() } else { session.join("; ") },
        tellers.len(),
        tip[0],
        tip[1],
        if spoken.is_empty() { "none".into() } else { spoken.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", ") },
        players.len(),
        set.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", ")
    )
}
