//! Fog of war on the public mirror: a player sees the valley as their people know it, a visitor
//! without a code only what everyone knows. Built from the world when it is pushed (never in play);
//! characters' prompts keep their own knowledge (view.rs).

use crate::events::Event;
use crate::state::World;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Lines everyone sees, a visitor too: the valley's clock and what the whole valley hears of.
const PUBLIC: &[&str] = &["night", "dawn", "world_event", "logos", "logos_wake", "world_rest", "caravan", "arrival", "leave", "death", "region", "proposal", "idea_built", "wed", "siege", "dug"];
/// Lines only the doers' peoples see, though others stand there: what goes on in a mind, a council,
/// a whisper, a stash or a shadow.
const PRIVATE: &[&str] = &[
    "whisper", "stash", "steal", "pry", "track", "investigate", "spell", "invent", "failed", "council", "command", "minion_idle", "upkeep", "armoury", "poison",
    "meeting", "deal", "oath", "band", "secret", "belief", "flaw", "virtue", "letter", "disguise", "say", "theft", "debt_paid", "debt_coin", "debt_broken", "manage", "discovered",
];
/// Lines at another people's home its folk keep to those they trust: their store's comings and goings
/// to one KNOWN, their orders and minions' work to one TRUSTED (the user, Nov 17 2026: a spy standing
/// in a home saw its whole store at once). A stranger there sees the rest: who comes, works, talks.
const KNOWN_LINES: &[&str] = &["withdraw", "deposit", "store_buy", "supply", "wagon", "vats", "bank", "keep", "keep_goods"];
const TRUSTED_LINES: &[&str] = &["order", "minion_work", "minion_move", "company"];
/// A character's whispers: only the people whose players send them read them.
pub(super) const WHISPERS: &[&str] = &["whisper", "queued", "whispers", "path", "paths", "asked", "asking", "called", "voice_seen", "tips"];
/// What anyone may know of a stranger out of sight, and more when one of the people stands by them.
const STRANGER: &[&str] = &["id", "name", "faction", "species", "alive", "died", "died_of", "player", "leader", "persona", "professions", "spirit", "offered", "relics", "wear"];
const IN_SIGHT: &[&str] = &["place", "activity", "asleep", "health", "gaoled"];
/// What anyone knows of another people.
const PEOPLE: &[&str] = &["name", "home", "governance", "hostile", "allies", "truces", "creed", "sigil", "renown", "renown_from", "path_ranks", "broken", "exiled", "shelter", "guarantees"];

/// What a people knows: its members, where its eyes stand now (living members not on the road,
/// its minions) and the places it knows of.
pub struct Eyes {
    people: Option<String>,
    members: BTreeSet<String>,
    here: BTreeSet<String>,
    known: BTreeSet<String>,
    /// Others at their own people's hideout, unseen as in play: the mirror showed them and their
    /// doings to any people standing there (Oct 29 2026).
    veiled: BTreeSet<String>,
    /// Others' homes where the people's eyes stand: the host people, its folk and the best trust of those there.
    guests: BTreeMap<String, (String, BTreeSet<String>, f32)>,
}

impl Eyes {
    /// None: a visitor, who knows the open places and nothing more.
    pub fn of(world: &World, people: Option<&str>) -> Eyes {
        // A turncoat their players still whisper is the old people's eye: what they see and know, not the new people whole.
        let members: BTreeSet<String> = world.characters.values().filter(|c| Some(c.faction.as_str()) == people || (!c.voice_of.is_empty() && Some(c.voice_of.as_str()) == people)).map(|c| c.id.clone()).collect();
        let mut here: BTreeSet<String> = world.characters.values().filter(|c| members.contains(&c.id) && c.alive && !crate::actions::travelling(c)).map(|c| c.place.clone()).collect();
        here.extend(world.creatures.iter().filter(|m| m.faction.is_some() && m.faction.as_deref() == people).map(|m| m.place.clone()));
        here.extend(people.map(|f| world.watched(f)).unwrap_or_default());
        let known = world
            .places
            .iter()
            .filter(|(pid, p)| {
                !p.hidden
                    || here.contains(*pid)
                    || people.is_some_and(|f| p.owner.as_deref() == Some(f) || world.knows_way(f, pid))
                    || members.iter().any(|m| world.knows_way(m, pid) || world.characters[m].seen.contains_key(*pid))
            })
            .map(|(pid, _)| pid.clone())
            .collect();
        let veiled = world.characters.values().filter(|c| Some(c.faction.as_str()) != people && world.hideout(&c.faction, &c.place)).map(|c| c.id.clone()).collect();
        let guests = world.factions.iter().filter(|(f, h)| Some(f.as_str()) != people && here.contains(&h.home)).map(|(f, h)| {
            let trust = members.iter().filter(|m| { let c = &world.characters[*m]; c.alive && c.place == h.home && !crate::actions::travelling(c) }).map(|m| world.trust(m, f)).fold(0.0, f32::max);
            (h.home.clone(), (f.clone(), world.characters.values().filter(|c| &c.faction == f).map(|c| c.id.clone()).collect(), trust))
        }).collect();
        Eyes { people: people.map(String::from), members, here, known, veiled, guests }
    }

    fn ours(&self, id: &str) -> bool {
        self.members.contains(id)
    }

    /// Does this people see the line: its own did it, it was written for them, or it happened where they stand.
    /// A people's store, wagon and treasury lines name no doer but carry `news_for`: no player of
    /// theirs saw a theft from their stockpile or their aim set down, and a stranger at their home
    /// saw their store's work whatever the trust (the bug hunt, Nov 20 2026).
    pub fn sees(&self, e: &Event) -> bool {
        let news_for = e.data["news_for"].as_str();
        if news_for.is_some() && news_for == self.people.as_deref() {
            return true;
        }
        let unseen = !e.actors.is_empty() && e.actors.iter().all(|a| self.veiled.contains(a))
            || e.place.as_ref().and_then(|p| self.guests.get(p)).is_some_and(|(host, hosts, t)| {
                (e.actors.iter().any(|a| hosts.contains(a)) || news_for == Some(host.as_str())) && (KNOWN_LINES.contains(&e.kind.as_str()) && *t < crate::state::KNOWN || TRUSTED_LINES.contains(&e.kind.as_str()) && *t < crate::state::TRUSTED)
            });
        e.actors.iter().any(|a| self.ours(a)) || (!PRIVATE.contains(&e.kind.as_str()) && !unseen && e.place.as_ref().is_some_and(|p| self.here.contains(p)))
    }
}

impl Eyes {
    /// Does the line show to this people's players (a visitor's: the public lines).
    pub fn shows(&self, e: &Event) -> bool {
        PUBLIC.contains(&e.kind.as_str()) || self.sees(e)
    }
}

/// Who sees an event line on the mirror: "*" everyone, else the peoples that do, space-separated.
pub fn tag(eyes: &BTreeMap<String, Eyes>, e: &Event) -> String {
    if PUBLIC.contains(&e.kind.as_str()) {
        return "*".into();
    }
    eyes.iter().filter(|(_, x)| x.sees(e)).map(|(f, _)| f.as_str()).collect::<Vec<_>>().join(" ")
}

fn keep(v: &Value, keys: &[&str]) -> Value {
    if !v.is_object() {
        return Value::Null;
    }
    Value::Object(keys.iter().filter_map(|k| v.get(*k).map(|x| (k.to_string(), x.clone()))).collect())
}

fn among(v: &Value, eyes: &Eyes) -> bool {
    v.as_str().is_some_and(|s| eyes.ours(s))
}

/// The world as one people (or a visitor) knows it, from the mirror's whole public state.
pub fn view(world: &World, whole: &Value, eyes: &Eyes) -> Value {
    let mut v = whole.clone();
    let o = v.as_object_mut().expect("the world is an object");
    let ours = |id: &str| eyes.ours(id);

    let mut places = Map::new();
    for (pid, p) in whole["places"].as_object().into_iter().flatten().filter(|(pid, _)| eyes.known.contains(*pid)) {
        let mut p = p.clone();
        if !eyes.here.contains(pid) {
            // Away from it, a place is what stands there and what one of the people last saw lie and grow there.
            let seen = eyes.members.iter().filter_map(|m| world.characters[m].seen.get(pid)).max_by_key(|s| s.tick);
            let q = p.as_object_mut().unwrap();
            for k in ["notices", "rumors", "known", "finds", "ground"] {
                q.remove(k);
            }
            let res: Vec<Value> = match seen {
                Some(s) => q["resources"].as_array().into_iter().flatten().map(|r| {
                    let mut r = r.clone();
                    let item = r["item"].as_str().unwrap_or("");
                    r["stock"] = json!(s.stock.as_ref().and_then(|b| b.get(item)).copied().unwrap_or(0));
                    r
                }).collect(),
                None => vec![],
            };
            q.insert("resources".into(), Value::Array(res));
            // "seen": when they last saw it (null: never); a place where the people stand has none.
            q.insert("seen".into(), json!(seen.map(|s| s.tick)));
            if let Some(s) = seen {
                q.insert("ground".into(), json!(s.ground));
            }
        }
        // A home's stash is its owner's.
        for b in p["buildings"].as_array_mut().into_iter().flatten() {
            if !b["owner"].as_str().is_some_and(ours) {
                b.as_object_mut().unwrap().remove("stash");
            }
        }
        places.insert(pid.clone(), p);
    }
    o.insert("places".into(), Value::Object(places));
    let routes: Vec<Value> = whole["routes"].as_array().into_iter().flatten().filter(|r| (0..2).all(|i| r[i].as_str().is_some_and(|p| eyes.known.contains(p)))).cloned().collect();
    o.insert("routes".into(), Value::Array(routes));
    // A sea lane to an island no one of theirs has found names it, as a road would.
    let lanes: Vec<Value> = whole["lanes"].as_array().into_iter().flatten().filter(|r| (0..2).all(|i| r[i].as_str().is_some_and(|p| eyes.known.contains(p)))).cloned().collect();
    o.insert("lanes".into(), Value::Array(lanes));

    let mut chars = Map::new();
    for (id, c) in whole["characters"].as_object().into_iter().flatten() {
        let ch = &world.characters[id];
        if ours(id) {
            let mut c = c.clone();
            if !ch.voice_of.is_empty() && eyes.people.as_deref() != Some(ch.voice_of.as_str()) {
                for k in WHISPERS {
                    c.as_object_mut().map(|o| o.remove(*k));
                }
            }
            chars.insert(id.clone(), c);
            continue;
        }
        // The wyrm awake and abroad is seen by the whole valley (the user, Nov 4 2026).
        let abroad = crate::wyrm::awake(world, ch) && world.places.get(&ch.place).is_some_and(|p| !p.hidden);
        let seen = ch.alive && (abroad || eyes.here.contains(&ch.place) && !eyes.veiled.contains(id));
        let mut s = keep(c, STRANGER);
        if world.knows_wed(eyes.people.as_deref(), id) {
            s["spouse"] = c["spouse"].clone();
            s["wed_secret"] = c["wed_secret"].clone();
        }
        // A mask hides who wears it: in sight the guise stands there, the wearer is nowhere.
        if let Some(g) = world.guise(ch) {
            if seen {
                let mut m = keep(c, IN_SIGHT);
                m["activity"] = keep(&c["activity"], &["label", "action", "started", "ends"]);
                m["id"] = json!(g.alias);
                // A mask in the name of one of their own does not fool the people (state::masked).
                let kin = eyes.people.as_deref().is_some_and(|p| world.kin_of(p, &g.name, id));
                m["name"] = json!(if kin { crate::state::STRANGER } else { g.name.as_str() });
                m["faction"] = json!(if kin { "" } else { g.faction.as_str() });
                m["alive"] = json!(true);
                m["species"] = c["species"].clone();
                chars.insert(g.alias.clone(), m);
            }
        } else if seen {
            for k in IN_SIGHT {
                if let Some(x) = c.get(*k) {
                    s[*k] = x.clone();
                }
            }
            // What they are at shows, not why.
            s["activity"] = keep(&c["activity"], &["label", "action", "started", "ends"]);
            s["fighting"] = json!({"gear": c["fighting"]["gear"]});
        }
        chars.insert(id.clone(), s);
    }
    o.insert("characters".into(), Value::Object(chars));

    let mut factions = Map::new();
    for (fid, f) in whole["factions"].as_object().into_iter().flatten() {
        if eyes.people.as_deref() == Some(fid) {
            // What its members found out or were told, gathered for its players: newest first, once each.
            let mut intel: Vec<(&String, &crate::state::Intel)> = eyes.members.iter().filter(|m| world.characters[*m].alive).flat_map(|m| world.characters[m].intel.iter().map(move |i| (m, i))).collect();
            intel.sort_by_key(|(_, i)| std::cmp::Reverse(i.tick));
            let mut seen = BTreeSet::new();
            intel.retain(|(_, i)| seen.insert(i.text.clone()));
            let mut f = f.clone();
            f["intel"] = intel.iter().map(|(m, i)| json!({"tick": i.tick, "held_by": m, "about": i.about, "text": i.text, "told_by": i.from})).collect();
            // Rumours told where its folk stand now, as they hear them (path-ladders §0.9: a player knows what
            // their characters came to know, in short lines; a rumour names no teller).
            let mut heard: Vec<Value> = vec![];
            for pid in eyes.members.iter().filter_map(|m| world.characters.get(m)).filter(|c| c.alive && !crate::actions::travelling(c)).map(|c| &c.place).collect::<BTreeSet<_>>() {
                for r in world.places[pid].rumors.iter().filter(|r| world.tick < r.tick + 48 && !eyes.ours(&r.by)) {
                    heard.push(json!({"tick": r.tick, "place": pid, "text": r.text}));
                }
            }
            f["rumours"] = Value::Array(heard);
            factions.insert(fid.clone(), f);
            continue;
        }
        let mut f = keep(f, PEOPLE);
        // A web of spies strong enough sees their store, treasury, wagons and what they would trade and make.
        if eyes.people.as_deref().is_some_and(|p| crate::spy::strength(world, p, fid) >= crate::spy::EYES) {
            for k in ["treasury", "stockpile", "wagons", "trade", "produce"] {
                f[k] = whole["factions"][fid][k].clone();
            }
        }
        // The wyrm's hoard is the valley's talk, its stockpile and coins seen by all (the user, Nov 3 2026).
        if crate::wyrm::of_people(world, fid).is_some() {
            for k in ["treasury", "stockpile"] {
                f[k] = whole["factions"][fid][k].clone();
            }
        }
        // One with an eye on every council (a Black Library) sees its motions and ballots.
        if eyes.people.as_deref().is_some_and(|p| world.watches(p)) {
            f["proposals"] = whole["factions"][fid]["proposals"].clone();
        }
        // A secret alliance shows only to those who know of it.
        if let Some(a) = f.get_mut("allies").and_then(Value::as_array_mut) {
            a.retain(|b| b.as_str().is_some_and(|b| world.knows_pact(eyes.people.as_deref(), fid, b)));
        }
        factions.insert(fid.clone(), f);
    }
    o.insert("factions".into(), Value::Object(factions));
    // Webs of spies and forged claims are their makers' own secret; unrest is known to those it falls on.
    let mine = |k: &str| eyes.people.as_deref().is_some_and(|p| k == p);
    // How two other peoples stand with each other, and the thefts proven between them, are theirs to know
    // (path-ladders §0.9): every people's page carried the whole valley's standings.
    // An embassy hears how all stand (court 20).
    let embassy = eyes.people.as_deref().is_some_and(|p| world.holds_power(p, "standings"));
    for name in ["relations", "warmed"] {
        if let Some(m) = o.get_mut(name).and_then(Value::as_object_mut) {
            m.retain(|k, _| (embassy && name == "relations") || k.split('|').any(mine));
        }
    }
    if let Some(m) = o.get_mut("embargoes").and_then(Value::as_object_mut) {
        m.retain(|k, _| k.split('>').any(mine));
    }
    if let Some(a) = o.get_mut("wrongs").and_then(Value::as_array_mut) {
        a.retain(|x| ["from", "against"].iter().any(|k| x[*k].as_str().is_some_and(mine)));
    }
    for (name, own) in [("spies", 0), ("claims", 1), ("unrest", 2)] {
        if let Some(m) = o.get_mut(name).and_then(Value::as_object_mut) {
            m.retain(|k, v| match own { 0 => mine(k.split('>').next().unwrap_or("")), 1 => v.as_str().is_some_and(mine), _ => mine(k) });
        }
    }

    let here = |x: &Value| x["place"].as_str().is_some_and(|p| eyes.here.contains(p));
    let mine = |x: &Value, keys: &[&str]| keys.iter().any(|k| among(&x[*k], eyes) || x[*k].as_array().is_some_and(|a| a.iter().any(|m| among(m, eyes))));
    let filter = |o: &mut Map<String, Value>, key: &str, f: &dyn Fn(&Value) -> bool| {
        if let Some(a) = o.get_mut(key).and_then(Value::as_array_mut) {
            a.retain(|x| f(x));
        }
    };
    let people = eyes.people.clone().unwrap_or_default();
    filter(o, "creatures", &|m| m["faction"].as_str() == Some(people.as_str()) || mine(m, &["owner"]) || here(m));
    filter(o, "offers", &|x| mine(x, &["from", "to"]));
    // A tally sold to a counting house is owed to the people itself, not to one of its folk.
    filter(o, "contracts", &|x| mine(x, &["debtor", "creditor"]) || x["creditor"].as_str() == Some(people.as_str()));
    filter(o, "orders", &|x| mine(x, &["by", "maker"]) || here(x));
    filter(o, "ambushes", &|x| x["faction"].as_str() == Some(people.as_str()));
    filter(o, "clues", &|x| mine(x, &["victim", "solved_by"]));
    filter(o, "oaths", &|x| mine(x, &["members"]));
    filter(o, "meetings", &|x| mine(x, &["members"]));
    filter(o, "treasures", &|x| x["faction"].as_str() == Some(people.as_str()));
    filter(o, "hoards", &|x| mine(x, &["by"]));
    filter(o, "bands",&|x| mine(x, &["leader", "members"]));
    if let Some(s) = o.get_mut("stalls").and_then(Value::as_object_mut) {
        s.retain(|owner, st| ours(owner) || here(st) && !eyes.veiled.contains(owner));
    }
    v
}

/// Lives as one people knows them: its own in full, of others the title they are known by.
pub fn lives(all: &Value, eyes: &Eyes) -> Value {
    let mut v = all.clone();
    if let Some(people) = v["people"].as_object_mut() {
        for (id, l) in people.iter_mut() {
            if !eyes.ours(id) {
                *l = keep(l, &["first", "last", "title", "ideas"]);
            }
        }
    }
    if let Some(p) = v["peoples"].as_object_mut() {
        p.retain(|f, _| eyes.people.as_deref() == Some(f));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    // Rule: another people's stores, minds and doings out of sight stay hidden from a people's players.
    #[test]
    fn a_people_sees_only_what_it_knows() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        w.factions.get_mut("vel").unwrap().treasury = 900;
        w.characters.get_mut("grist").unwrap().place = "ashford".into();
        w.characters.get_mut("mordekai").unwrap().mind.plan = "raid Ashford at dawn".into();
        let eyes = Eyes::of(&w, Some("ashford"));
        let v = view(&w, &serde_json::to_value(&w).unwrap(), &eyes);
        assert!(v["factions"]["vel"].get("treasury").is_none() && v["factions"]["ashford"].get("treasury").is_some());
        assert!(v["characters"]["mordekai"].get("mind").is_none() && v["characters"]["mordekai"].get("place").is_none());
        assert_eq!(v["characters"]["grist"]["place"], "ashford");
        assert!(v["characters"]["edda"].get("mind").is_some());
        let at = |kind: &str| Event { tick: 1, kind: kind.into(), place: Some("ashford".into()), actors: vec!["grist".into()], text: String::new(), data: Value::Null };
        assert!(eyes.shows(&at("crafted")) && !eyes.shows(&at("steal")));
        assert!(!Eyes::of(&w, None).shows(&at("crafted")));
        // Rule (path-ladders §0.9): how two other peoples stand is not on a people's page; a rumour told where its folk stand is.
        w.relations.insert("ashford|vel".into(), -30);
        w.relations.insert("x|vel".into(), 50);
        w.places.get_mut("ashford").unwrap().rumors.push(crate::state::Rumor { by: "mordekai".into(), tick: w.tick, text: "the well is poisoned".into() });
        let v = view(&w, &serde_json::to_value(&w).unwrap(), &eyes);
        assert_eq!(v["relations"], json!({"ashford|vel": -30}));
        assert_eq!(v["factions"]["ashford"]["rumours"][0]["text"], "the well is poisoned");
    }

    // Rule (the user, Nov 17 2026: a spy in the Brotherhood's home saw all at once): at another people's
    // home their store's comings and goings show only to one they know; a mask in the name of one of a
    // people's own shows to that people as a masked stranger.
    #[test]
    fn a_guest_sees_a_hosts_store_only_by_its_trust() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let home = w.factions["ashford"].home.clone();
        w.characters.get_mut("grist").unwrap().place = home.clone();
        let at = |kind: &str| Event { tick: 1, kind: kind.into(), place: Some(home.clone()), actors: vec!["edda".into()], text: String::new(), data: Value::Null };
        assert!(Eyes::of(&w, Some("vel")).shows(&at("crafted")) && !Eyes::of(&w, Some("vel")).shows(&at("withdraw")));
        w.characters.get_mut("grist").unwrap().trust.insert("ashford".into(), crate::state::KNOWN);
        assert!(Eyes::of(&w, Some("vel")).shows(&at("withdraw")) && !Eyes::of(&w, Some("vel")).shows(&at("order")));
        // A line written for a people reaches it, though none of its folk did it or stand there; at its
        // home, a stranger sees it by trust as any store line (the bug hunt, Nov 20 2026: thefts from
        // a stockpile reached no player, a wagon at home every stranger there).
        let news = |kind: &str, place: Option<String>| Event { tick: 1, kind: kind.into(), place, actors: vec![], text: String::new(), data: serde_json::json!({"news_for": "ashford"}) };
        assert!(Eyes::of(&w, Some("ashford")).shows(&news("theft", None)) && !Eyes::of(&w, Some("vel")).shows(&news("theft", None)));
        // Where one stands is their own people's to see (the card's 🤝 line), not the hosts'.
        let whole = serde_json::to_value(&w).unwrap();
        assert!(view(&w, &whole, &Eyes::of(&w, Some("vel")))["characters"]["grist"].get("trust").is_some());
        assert!(view(&w, &whole, &Eyes::of(&w, Some("ashford")))["characters"]["grist"].get("trust").is_none());
        let edda = w.characters["edda"].name.clone();
        w.characters.get_mut("grist").unwrap().guise = Some(crate::state::Guise { name: edda.clone(), alias: "stranger1".into(), faction: "ashford".into(), until: u64::MAX });
        let seen = |by: &str| view(&w, &serde_json::to_value(&w).unwrap(), &Eyes::of(&w, Some(by)))["characters"]["stranger1"]["name"].clone();
        assert_eq!(seen("ashford"), crate::state::STRANGER);
        let v = Eyes::of(&w, Some("vel"));
        assert!(!v.shows(&at("withdraw")), "a masked guest is a stranger: its trust is not its face's");
        assert!(!v.shows(&news("wagon", Some(home.clone()))));
    }

    // Bug (Nov 4 2026): Bennet went over to the Brotherhood and its players read the Library's whispers on his card.
    #[test]
    fn a_turncoat_is_the_old_peoples_eye_and_their_whispers_stay_with_it() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let c = w.characters.get_mut("grist").unwrap();
        (c.faction, c.voice_of) = ("vel".into(), "ashford".into());
        c.whisper = Some(crate::state::Whisper::new(0, "rob them for us".into()));
        // What they tell the voice unasked is the voice's too (Dec 2 2026).
        c.tips.push(crate::state::Tip { tick: 0, text: "the Brotherhood's vault is left open at dusk".into(), rated: 0 });
        let card = |by: &str| view(&w, &serde_json::to_value(&w).unwrap(), &Eyes::of(&w, Some(by)))["characters"]["grist"].clone();
        assert!(card("vel").get("whisper").is_none() && card("vel").get("mind").is_some());
        assert_eq!(card("ashford")["whisper"]["text"], "rob them for us");
        assert!(card("vel").get("tips").is_none() && card("ashford")["tips"][0]["text"].is_string());
        // ...and the old people see through them, not the new people whole (the Library read the Brotherhood's store).
        let v = view(&w, &serde_json::to_value(&w).unwrap(), &Eyes::of(&w, Some("ashford")));
        assert!(v["factions"]["vel"].get("treasury").is_none());
    }

    // Bug (Dec 2 2026): a debt sold to a people's counting house names the people as creditor, and
    // its players never saw what was left; a third people and a visitor still do not.
    #[test]
    fn a_sold_tally_shows_to_both_sides_only() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let debtor = w.characters.values().find(|c| c.faction == "ashford").unwrap().id.clone();
        w.contracts.push(crate::state::Contract { id: 5, debtor, creditor: "vel".into(), owed: crate::content::Bag::from([("coins".into(), 70)]), due: 0, status: crate::state::Deal::Sold });
        let third = w.factions.keys().find(|f| *f != "ashford" && *f != "vel").unwrap().clone();
        let seen = |by: Option<&str>| view(&w, &serde_json::to_value(&w).unwrap(), &Eyes::of(&w, by))["contracts"].as_array().unwrap().len();
        assert_eq!((seen(Some("ashford")), seen(Some("vel")), seen(Some(&third)), seen(None)), (1, 1, 0, 0));
    }

    // Rule: a secret alliance stays off every other people's page until one of them finds it out.
    #[test]
    fn a_secret_alliance_shows_only_to_those_who_know() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let (a, b, x) = ("ashford", "vel", "spies");
        let spy = w.characters.values().find(|c| c.alive && c.faction == a).unwrap().id.clone();
        let mut f = w.factions[a].clone();
        f.name = "Spies".into();
        w.factions.insert(x.into(), f);
        w.characters.get_mut(&spy).unwrap().faction = x.into();
        w.ally(a, b, true, true);
        let allies = |w: &World, of: &str, by: &str| view(w, &serde_json::to_value(w).unwrap(), &Eyes::of(w, Some(by)))["factions"][of]["allies"].clone();
        assert_eq!(allies(&w, a, b), json!([b]));
        assert_eq!(allies(&w, a, x), json!([]));
        w.note(&spy, crate::state::Intel { tick: 1, about: a.into(), text: "sworn".into(), pacts: vec![crate::state::pact_key(a, b)], from: None, guard: None }, true, &content);
        assert_eq!(allies(&w, a, x), json!([b]));
        assert_eq!(view(&w, &serde_json::to_value(&w).unwrap(), &Eyes::of(&w, Some(x)))["factions"][x]["intel"][0]["text"], "sworn");
    }
}
