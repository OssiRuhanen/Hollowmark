//! Lives: what each character, each people and the valley did over all their
//! days, counted from the event archive after a session (never during play)
//! into reports/lives.json for the viewer's cards.

use crate::content::Content;
use crate::events::Event;
use crate::state::World;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::BufRead;
use std::path::Path;

#[derive(Serialize)]
struct Mark {
    tick: u64,
    kind: String,
    text: String,
    /// What Logos made of an idea, by content id (an item, recipe, building or creature).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    made: Vec<String>,
}

#[derive(Default, Serialize)]
struct Life {
    first: u64,
    last: u64,
    title: String,
    deeds: BTreeMap<&'static str, u32>,
    made: Vec<(String, u32)>,
    gathered: Vec<(String, u32)>,
    marks: Vec<Mark>,
    /// Their ideas Logos built into the world ("idea_built"), all of them.
    ideas: Vec<Mark>,
    #[serde(skip)]
    made_all: BTreeMap<String, u32>,
    #[serde(skip)]
    gathered_all: BTreeMap<String, u32>,
    /// Deeds already marked once ("perform", "built:mill").
    #[serde(skip)]
    firsts: BTreeSet<String>,
}

#[derive(Default, Serialize)]
struct Lives {
    tick: u64,
    people: BTreeMap<String, Life>,
    peoples: BTreeMap<String, Vec<Mark>>,
    valley: Vec<Mark>,
    /// Trips along each road ("a|b") in the last month, for the map to draw worn roads bold.
    roads: BTreeMap<String, u32>,
    /// Every player's proposal and the session after which Logos read it (none yet: waiting).
    proposals: Vec<Proposal>,
}

#[derive(Serialize)]
struct Proposal {
    tick: u64,
    text: String,
    session: Option<u64>,
    /// The id Logos answers it by (P<id>); proposals before Dec 2 2026 have none.
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<u64>,
}


/// "makes 1 beeswax, 2 honey." -> [(1, "beeswax"), (2, "honey")]
fn amounts<'a>(text: &'a str, verb: &str) -> Vec<(u32, &'a str)> {
    let Some(at) = text.find(verb) else { return vec![] };
    let rest = text[at + verb.len()..].trim_end_matches('.');
    rest.split(", ").filter_map(|x| x.split_once(' ')).filter_map(|(n, item)| Some((n.parse().ok()?, item))).collect()
}

/// Count and mark every life in the archive; a pass over w1's 280,000 events takes 0.2s.
pub fn write(dir: &Path, content: &Content) -> anyhow::Result<()> {
    let world = World::load(dir)?;
    let mut out = Lives { tick: world.tick, ..Default::default() };
    let mut firsts: BTreeSet<String> = BTreeSet::new();
    let since = world.tick.saturating_sub(30 * 24);
    let mut setting_off: BTreeMap<String, String> = BTreeMap::new();
    let file = std::fs::File::open(dir.join("events.jsonl"))?;
    for line in std::io::BufReader::new(file).lines() {
        let Ok(e) = serde_json::from_str::<Event>(&line?) else { continue };
        let mark = || Mark {
            tick: e.tick,
            kind: e.kind.clone(),
            text: e.text.clone(),
            made: e.data["made"].as_array().map_or(vec![], |a| a.iter().filter_map(|x| Some(x.as_str()?.to_string())).collect()),
        };
        // A trip is a setting off and the next arrival, along the road one would take now.
        match (e.kind.as_str(), e.actors.first(), &e.place) {
            ("depart", Some(a), Some(p)) if e.tick >= since => _ = setting_off.insert(a.clone(), p.clone()),
            ("arrive", Some(a), Some(to)) => if let Some((from, (_, path))) = setting_off.remove(a).and_then(|f| Some((f.clone(), world.route(&f, to, a)?))) {
                let mut at = from;
                for p in path {
                    let key = if at < p { format!("{at}|{p}") } else { format!("{p}|{at}") };
                    *out.roads.entry(key).or_default() += 1;
                    at = p;
                }
            },
            _ => {}
        }
        let a = e.actors.first().filter(|a| world.characters.contains_key(*a)).cloned();
        let fid = |id: &str| world.characters.get(id).map(|c| c.faction.clone());
        let news = e.data.get("news_for").and_then(|v| v.as_str()).map(str::to_string);
        for id in e.actors.iter().filter(|id| world.characters.contains_key(*id)) {
            let l = out.people.entry(id.clone()).or_default();
            if l.first == 0 {
                l.first = e.tick.max(1);
            }
            l.last = e.tick;
        }
        // What a life, its people and the valley keep: `always` marks every time, else the first time only.
        let big = |out: &mut Lives, id: &str, key: String, always: bool, people: bool, valley: bool| {
            let l = out.people.get_mut(id).unwrap();
            if always || l.firsts.insert(key) {
                l.marks.push(mark());
                if let Some(f) = people.then(|| fid(id)).flatten() {
                    out.peoples.entry(f).or_default().push(mark());
                }
                if valley {
                    out.valley.push(mark());
                }
            }
        };
        let add = |out: &mut Lives, id: &str, deed: &'static str, n: u32| {
            if let Some(l) = out.people.get_mut(id) {
                *l.deeds.entry(deed).or_default() += n;
            }
        };
        match (e.kind.as_str(), a.as_deref()) {
            ("crafted", Some(a)) => {
                for (n, item) in amounts(&e.text, " makes ") {
                    add(&mut out, a, "made", n);
                    *out.people.get_mut(a).unwrap().made_all.entry(item.to_string()).or_default() += n;
                }
            }
            ("gathered", Some(a)) => {
                for (n, item) in amounts(&e.text, " gathers ") {
                    add(&mut out, a, "gathered", n);
                    *out.people.get_mut(a).unwrap().gathered_all.entry(item.to_string()).or_default() += n;
                }
            }
            ("built", Some(a)) => {
                add(&mut out, a, "built", 1);
                // Older events name the building only in the text: "The well at Ashford is finished!"
                let b = e.text.strip_prefix("The ").and_then(|t| t.split_once(" at ")).map_or("", |x| x.0).to_string();
                if e.text.contains(" finished") {
                    let ever = firsts.insert(format!("built:{b}"));
                    let theirs = fid(a).is_some_and(|f| firsts.insert(format!("built:{f}:{b}")));
                    big(&mut out, a, format!("built:{b}"), false, theirs, ever);
                }
            }
            ("trade", _) | ("market", _) => {
                for id in &e.actors {
                    add(&mut out, id, "trades", 1);
                }
            }
            ("deliver", Some(a)) => add(&mut out, a, "delivered", 1),
            ("give", Some(a)) if e.actors.len() > 1 => add(&mut out, a, "gifts", 1),
            ("steal", Some(a)) if e.text.contains(" catches ") => {
                // The catcher comes first in the text, the thief first in the actors.
                add(&mut out, a, "caught", 1);
                big(&mut out, a, "caught".into(), false, false, false);
            }
            ("steal", Some(a)) => {
                add(&mut out, a, "stole", 1);
                big(&mut out, a, "stole".into(), false, false, false);
            }
            ("raid", Some(a)) => {
                add(&mut out, a, "raids", 1);
                // A people robbed is the valley's tale each time; the caravan and a raid driven off only the first time.
                let won = e.data.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
                let town = won && !e.text.contains("caravan");
                big(&mut out, a, if won { "raid:won".into() } else { "raid".into() }, town, town, town);
            }
            ("raze", Some(a)) => {
                add(&mut out, a, "razed", 1);
                big(&mut out, a, String::new(), true, true, true);
                if let Some(f) = news {
                    out.peoples.entry(f).or_default().push(mark());
                }
            }
            ("combat", _) => {
                let Some(fighters) = e.data.get("fighters").and_then(|v| v.as_array()) else { continue };
                let side = |f: &serde_json::Value| f["side"].as_u64();
                for f in fighters {
                    let id = f["id"].as_str().unwrap_or("");
                    if !world.characters.contains_key(id) {
                        continue;
                    }
                    add(&mut out, id, "fights", 1);
                    // One's own: a foe down whose last wounding blow was theirs. Each of a side once got every
                    // foe its side felled, one who fled too (Dec 2 2026). Fights logged before blows: the side's.
                    let me = fighters.iter().position(|g| std::ptr::eq(g, f)).unwrap_or(usize::MAX) as u64;
                    let blows = e.data.get("blows").and_then(|v| v.as_array());
                    let felled_by_me = |t: usize| blows.is_none_or(|bs| bs.iter().rev().find(|b| b[2].as_u64() == Some(t as u64) && b[4].as_f64().unwrap_or(0.0) > 0.0).is_some_and(|b| b[1].as_u64() == Some(me)));
                    let down: Vec<bool> = fighters.iter().enumerate().filter(|(t, g)| side(g) != side(f) && g["out"] == "Down" && felled_by_me(*t)).map(|(_, g)| g["id"].as_str().unwrap_or("").starts_with("creature:")).collect();
                    let people = down.iter().filter(|beast| !**beast).count() as u32;
                    add(&mut out, id, "slain", down.len() as u32 - people);
                    if people > 0 {
                        add(&mut out, id, "beaten", people);
                        big(&mut out, id, String::new(), true, false, false);
                    }
                }
            }
            // A hireling who walks off unpaid is not a life's turn.
            ("leave", _) if e.text.contains(" goes unpaid") => {}
            ("death", Some(a)) => {
                add(&mut out, a, "deaths", 1);
                big(&mut out, a, String::new(), true, true, true);
            }
            // A rising marks a life as its death did: the Pact's agent, reading Jaquki's death "spirit waits at
            // The Hollow Altar" with no rising after it, sent Jack to raise her and Archeon, both alive (Nov 2 2026).
            ("pray" | "recall", Some(_)) if e.text.contains(" rise") => {
                if let Some(who) = e.actors.last().filter(|id| world.characters.contains_key(*id)) {
                    big(&mut out, who, String::new(), true, true, true);
                }
            }
            ("arrival" | "leave" | "defect", Some(a)) => big(&mut out, a, String::new(), true, true, true),
            // Those who left the valley for good are no longer in the state, but the valley remembers them.
            ("death" | "arrival" | "leave" | "defect", None) => out.valley.push(mark()),
            // A virtue fading or lost, a flaw loosening, is not a turn in a life: a good word lost
            // and won back filled cards with the same lines (Aki's 20 of his last 40, Oct 29 2026).
            ("flaw" | "virtue", Some(_)) if [" fades for want", " is gone, for want", " has lost their ", " loosens its hold"].iter().any(|w| e.text.contains(w)) => {}
            // A flaw taken or mastered, a virtue won, is a turn in a life: each the first time.
            ("flaw" | "virtue", Some(a)) => {
                let line = e.text.strip_prefix(world.characters[a].name.as_str()).unwrap_or(&e.text);
                big(&mut out, a, format!("{}:{line}", e.kind), false, false, false);
            }
            ("feast", Some(a)) => {
                add(&mut out, a, "feasts", 1);
                big(&mut out, a, "feast".into(), false, true, false);
            }
            ("debt_broken", Some(a)) => {
                add(&mut out, a, "debts_broken", 1);
                big(&mut out, a, "debt_broken".into(), false, false, false);
            }
            ("discovered", Some(a)) => {
                add(&mut out, a, "found", 1);
                big(&mut out, a, String::new(), true, false, e.text.contains("no one knew"));
            }
            ("poison", Some(a)) if e.text.contains(" slips ") => {
                add(&mut out, a, "poisoned", 1);
                big(&mut out, a, "poison".into(), false, false, false);
            }
            ("investigate", Some(a)) if e.text.contains("works it out") => {
                add(&mut out, a, "solved", 1);
                big(&mut out, a, "solved".into(), false, false, false);
            }
            ("perform", Some(a)) => {
                add(&mut out, a, "performed", 1);
                big(&mut out, a, "perform".into(), false, false, false);
            }
            ("raised", Some(a)) => {
                add(&mut out, a, "raised", amounts(&e.text, " raises ").first().map_or(1, |x| x.0));
                big(&mut out, a, "raised".into(), false, false, false);
            }
            ("rite", Some(a)) => {
                add(&mut out, a, "rites", 1);
                big(&mut out, a, "rite".into(), false, false, false);
            }
            ("invent", Some(a)) => add(&mut out, a, "invented", 1),
            // The loop's line for an idea Logos took up in a change that went live.
            ("idea_built", Some(a)) => out.people.get_mut(a).unwrap().ideas.push(mark()),
            ("stall", Some(a)) if e.text.contains(" keeps ") => big(&mut out, a, "stall".into(), false, false, false),
            // A people's own vote goes to the valley; the word sent to the other side only to them.
            ("council", _) if e.text.contains("passes motion") && (e.text.contains("to declare war") || e.text.contains("to make peace")) || e.text.ends_with("declared war on you.") || e.text.ends_with("offer peace.") => {
                if e.text.contains("passes motion") {
                    out.valley.push(mark());
                }
                if let Some(f) = news {
                    out.peoples.entry(f).or_default().push(mark());
                }
            }
            ("world_event", _) => out.valley.push(mark()),
            ("proposal", _) if e.place.is_none() => out.proposals.push(Proposal { tick: e.tick, text: e.text.clone(), session: None, id: e.data["proposal"].as_u64() }),
            // "Logos wakes to look at session 238."
            ("logos_wake", _) => {
                let n = e.text.trim_end_matches('.').rsplit(' ').next().and_then(|n| n.parse().ok());
                for p in out.proposals.iter_mut().rev().take_while(|p| p.session.is_none()) {
                    p.session = n;
                }
            }
            _ => {}
        }
    }
    let top = |m: &BTreeMap<String, u32>| {
        let mut v: Vec<(String, u32)> = m.iter().map(|(k, n)| (k.clone(), *n)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.truncate(5);
        v
    };
    for (id, l) in out.people.iter_mut() {
        l.made = top(&l.made_all);
        l.gathered = top(&l.gathered_all);
        // Named for the skill they hold highest that has a name (content/titles.json).
        let c = &world.characters[id];
        l.title = c.skills.iter().filter(|(s, x)| content.titles.contains_key(*s) && **x >= 9.0).max_by(|a, b| a.1.total_cmp(b.1)).map(|(s, _)| content.titles[s].clone()).unwrap_or_default();
    }
    std::fs::create_dir_all(dir.join("reports"))?;
    std::fs::write(dir.join("reports/lives.json"), serde_json::to_vec(&out)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each of a three-strong side got the foe their side felled, the one who fled too (Dec 2 2026):
    // a card counts the felling blow's striker only.
    #[test]
    fn a_kill_is_the_felling_strikers_own() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&content_dir).unwrap();
        let def = crate::content::load_world_def(&content_dir, &content).unwrap();
        let world = World::from_def(&def, &content);
        let ids: Vec<String> = world.characters.keys().take(3).cloned().collect();
        let dir = std::env::temp_dir().join(format!("hollowmark-lives-{}-{}", std::process::id(), rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        world.save(&dir).unwrap();
        let f = |id: &str, side: u32, out: &str| serde_json::json!({"id": id, "side": side, "out": out});
        let data = serde_json::json!({"fighters": [f(&ids[0], 0, "Standing"), f(&ids[1], 0, "Standing"), f(&ids[2], 0, "Fled"), f("creature:7", 1, "Down")],
            "blows": [[1, 0, 3, 15, 4], [1, 1, 3, 18, 9], [2, 0, 3, 3, 0]]});
        let e = serde_json::json!({"tick": 5, "kind": "combat", "actors": ids, "text": "", "data": data});
        std::fs::write(dir.join("events.jsonl"), format!("{e}\n")).unwrap();
        write(&dir, &content).unwrap();
        let lives: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("reports/lives.json")).unwrap()).unwrap();
        let slain = |i: usize| lives["people"][&ids[i]]["deeds"]["slain"].as_u64().unwrap_or(0);
        assert_eq!((slain(0), slain(1), slain(2)), (0, 1, 0));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
