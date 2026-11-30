//! A people's spies in another people's home (grand strategy; the user, Nov 8 2026: spying at both
//! levels). Folk pry by themselves (actions::pry); this is the people's own web, paid from its
//! treasury a day at a time and grown slowly. At EYES it sees the other's store, treasury and wagons;
//! at CLAIM it can forge a claim to one of their places (a cause for war, and the place it takes at
//! the war's end); at UNREST it can stir their labourers to half pace for a week. Each day a web may
//! be found out, the likelier the stronger: it is torn up and held against its makers.

use crate::content::Content;
use crate::events::Log;
use crate::state::World;

pub const COST: u32 = 15;
pub const GROW: u32 = 3;
pub const EYES: u32 = 30;
pub const CLAIM: u32 = 60;
pub const UNREST: u32 = 80;
pub const UNREST_DAYS: u64 = 7;
/// A web that slanders a people under forged seals (a forgers' chancery), and one that lures one of its
/// folk to come over (a shadow council).
pub const SLANDER: u32 = 50;
pub const POACH: u32 = 70;
/// Days a lure stands.
pub const LURE_DAYS: u64 = 14;
/// The treasury from which a people keeps spies among its enemies by itself.
pub const KEEPS: u32 = 2000;

fn key(by: &str, on: &str) -> String {
    format!("{by}>{on}")
}

pub fn strength(world: &World, by: &str, on: &str) -> u32 {
    world.spies.get(&key(by, on)).map_or(0, |s| s.0)
}

/// Whether a people's labourers are stirred to half pace.
pub fn slowed(world: &World, fid: &str) -> bool {
    world.unrest.get(fid).is_some_and(|until| *until > world.tick)
}

/// The voice's word on spying: "vel=on", "vel=off", "vel=unrest", "vel=claim the old delving".
pub fn lever(world: &mut World, content: &Content, fid: &str, text: &str, log: &mut Log) -> Result<(), String> {
    let (other, what) = text.split_once('=').ok_or("say whom and what: vel=on")?;
    let (on, what) = (crate::actions::find_faction(world, other), what.trim().to_lowercase());
    if on == fid || !world.factions.contains_key(&on) || !world.markets.contains_key(&world.factions[&on].home) {
        return Err(format!("no people '{other}' to spy on"));
    }
    let (tick, name, k) = (world.tick, world.people_name(&on), key(fid, &on));
    let web = world.spies.get(&k).map_or(0, |s| s.0);
    let told = |log: &mut Log, text: String| log.push_data(tick, "council", None, &[], text, serde_json::json!({"news_for": fid}));
    match what.split_once(' ').unwrap_or((what.as_str(), "")) {
        ("on", _) | ("off", _) => {
            world.spies.entry(k).or_default().1 = what == "on";
            told(log, format!("A voice from beyond would have {} {} spies among {name}.", world.people_name(fid), if what == "on" { format!("keep ({COST} coins a day)") } else { "pay no more".into() }));
        }
        ("unrest", _) if web >= UNREST => {
            world.spies.get_mut(&k).unwrap().0 -= 60;
            world.unrest.insert(on.clone(), tick + UNREST_DAYS * 24);
            told(log, format!("{}'s spies stir {name}'s labourers: they work at half pace for {UNREST_DAYS} days.", world.people_name(fid)));
        }
        ("claim", place) if web >= CLAIM => {
            let pid = world.places.iter().find(|(pid, p)| p.owner.as_deref() == Some(on.as_str()) && **pid != world.factions[&on].home && (pid.as_str() == place.replace(' ', "_") || p.name.to_lowercase() == place)).map(|(pid, _)| pid.clone()).ok_or(format!("{name} hold no land '{place}' but their home"))?;
            world.spies.get_mut(&k).unwrap().0 -= 40;
            told(log, format!("{}'s spies forge a claim to {}: a cause for war with {name}, and theirs at its end if they lead it.", world.people_name(fid), world.places[&pid].name));
            world.claims.insert(pid, fid.to_string());
        }
        // Letters under their seal breaking their word go round the valley (shadow 40).
        ("slander", _) if web >= SLANDER && world.holds_power(fid, "forges") => {
            world.spies.get_mut(&k).unwrap().0 -= 40;
            world.factions.get_mut(&on).unwrap().broken += 1;
            for o in world.factions.keys().filter(|o| **o != on && *o != fid).cloned().collect::<Vec<_>>() {
                world.relate(&on, &o, -5);
            }
            log.push(tick, "council", None, &[], format!("Letters under {name}'s seal go round the valley, breaking their word to their friends: every people thinks the worse of them."));
        }
        // Its agents offer one of them a place among its own (shadow 50); a congress hall's loyalty turns some away.
        ("poach", who) if web >= POACH && world.holds_power(fid, "poach") => {
            let cid = crate::actions::find_char(world, who);
            let Some(t) = world.characters.get(&cid).filter(|t| t.alive && t.faction == on) else { return Err(format!("no one of {name} called '{who}'")) };
            let tname = t.name.clone();
            world.spies.get_mut(&k).unwrap().0 -= 50;
            let loyal = crate::state::power(world, content, &on, "loyalty").min(80);
            if rand::random::<f32>() * 100.0 < loyal as f32 {
                told(log, format!("{}'s agents approach {tname} of {name} in secret, and are turned away: their people keep their folk close.", world.people_name(fid)));
            } else {
                world.characters.get_mut(&cid).unwrap().lured = Some((fid.to_string(), tick + LURE_DAYS * 24));
                told(log, format!("{}'s agents offer {tname} of {name} a place among them in secret: theirs to take at their home within {LURE_DAYS} days, with no one vouching.", world.people_name(fid)));
                log.push(tick, "secret", None, &[&cid], format!("Agents of {} offer {tname} a place among them, in secret: they may come over at their home within {LURE_DAYS} days, with no one vouching.", world.people_name(fid)));
            }
        }
        ("unrest", _) | ("claim", _) | ("slander", _) | ("poach", _) => return Err(format!("the web among {name} is {web}: unrest needs {UNREST}, a claim {CLAIM}, slander {SLANDER} and a forgers' chancery, a lure {POACH} and a shadow council")),
        _ => return Err("on, off, unrest, claim <place>, slander, or poach <one of them>".into()),
    }
    Ok(())
}

/// Each dawn a paid web grows and an unpaid one frays; any may be found out.
pub fn dawn(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    world.unrest.retain(|_, until| *until > tick);
    let owners: Vec<(String, Option<String>)> = world.claims.keys().map(|pid| (pid.clone(), world.places.get(pid).and_then(|p| p.owner.clone()))).collect();
    world.claims.retain(|pid, by| owners.iter().any(|(p, o)| p == pid && o.as_ref().is_some_and(|o| o != by)));
    // A people with coin to spare keeps spies among those it is at war with or holds as enemies, until
    // its voice says otherwise: with no player to set it, no people would ever spy.
    let wanted: Vec<String> = world.factions.iter().filter(|(_, f)| f.treasury >= KEEPS)
        .flat_map(|(by, f)| f.hostile.iter().chain(f.stance.iter().filter(|(_, s)| *s == "enemy").map(|(o, _)| o)).map(move |on| key(by, on)))
        .filter(|k| !world.spies.contains_key(k) && k.split_once('>').is_some_and(|(_, on)| world.factions.get(on).is_some_and(|o| world.markets.contains_key(&o.home))))
        .collect();
    for k in wanted {
        world.spies.insert(k, (0, true));
    }
    for k in world.spies.keys().cloned().collect::<Vec<_>>() {
        let Some((by, on)) = k.split_once('>').map(|(a, b)| (a.to_string(), b.to_string())) else { continue };
        let (web, paid) = world.spies[&k];
        let pays = paid && world.factions.get(&on).is_some() && world.factions.get(&by).is_some_and(|f| f.treasury >= COST);
        if pays {
            world.factions.get_mut(&by).unwrap().treasury -= COST;
            world.factions.get_mut(&by).unwrap().flow("spies", -(COST as i64));
        }
        let web = if pays { (web + GROW).min(100) } else { web.saturating_sub(1) };
        if web > 0 && rand::random::<f32>() < web as f32 / 2000.0 {
            world.spies.insert(k, (0, paid));
            world.relate(&by, &on, -15);
            log.push(tick, "council", None, &[], format!("Spies of {} are found out among {}: their web there is torn up, and it is held against them.", world.people_name(&by), world.people_name(&on)));
        } else {
            world.spies.insert(k.clone(), (web, paid));
            // Eyes show the way to the foe's posts afield: Archeon's path was to burn the Brotherhood's
            // exposed watch posts, and he spent session 1385 scouting Rustwater and Lead Gill for one,
            // never told the hidden roads to the two that stood at the Starwatch and the Scarp (web 56).
            if web >= EYES {
                let folk: Vec<String> = world.characters.values().filter(|c| c.alive && c.faction == by).map(|c| c.id.clone()).collect();
                let home = world.factions.get(&on).map(|f| f.home.clone()).unwrap_or_default();
                for (_, p) in world.places.iter_mut().filter(|(pid, p)| p.hidden && **pid != home && p.buildings.iter().any(|b| b.condition > 0.0 && b.faction.as_deref() == Some(on.as_str()))) {
                    for c in &folk {
                        if !p.known.contains(c) {
                            p.known.push(c.clone());
                        }
                    }
                }
            }
            // A sleeper in their court hands the web's people their secret pacts (shadow 30).
            if web >= EYES && world.holds_power(&by, "sleepers") {
                let lead = world.characters.values().filter(|c| c.alive && c.faction == by).max_by_key(|c| c.leader).map(|c| c.id.clone());
                let pacts: Vec<String> = world.factions.get(&on).map_or(vec![], |f| f.secret.clone());
                for (x, cid) in pacts.iter().filter_map(|x| lead.clone().map(|c| (x, c))) {
                    let text = format!("{} are secretly sworn allies of {} (a sleeper's word).", world.people_name(&on), world.people_name(x));
                    world.note(&cid, crate::state::Intel { tick, about: on.clone(), text, pacts: vec![crate::state::pact_key(&on, x)], from: None, guard: None }, false, content);
                }
            }
            // At war with no claim to the foe's land, a web strong enough forges one by itself, to the land
            // nearest home: a war wins land only by a claim, and in 20 days of a copy of w1 no council
            // set the lever (0 lever motions; the Brotherhood's web among the Pact stood at 66 in a
            // war that could end only in coin).
            if web >= CLAIM && world.is_hostile(&by, &on) && !world.claims.iter().any(|(pid, c)| *c == by && world.places.get(pid).is_some_and(|p| p.owner.as_deref() == Some(on.as_str()))) {
                let far = world.distances(&world.factions[&by].home, &crate::economy::guide(world, &by));
                let land = world.places.iter().filter(|(pid, p)| p.owner.as_deref() == Some(on.as_str()) && **pid != world.factions[&on].home).min_by_key(|(pid, _)| far.get(*pid).copied().unwrap_or(u64::MAX)).map(|(pid, p)| (pid.clone(), p.name.clone()));
                if let Some((pid, name)) = land {
                    world.spies.get_mut(&k).unwrap().0 -= 40;
                    log.push_data(tick, "council", None, &[], format!("{}'s spies forge a claim to {name}: what its war with {} is for, and theirs at its end if they lead it.", world.people_name(&by), world.people_name(&on)), serde_json::json!({"news_for": by}));
                    world.claims.insert(pid, by.clone());
                }
            }
        }
    }
}

/// The night's lines on spying: a people's webs and what their eyes see, and unrest among its own.
pub fn line(world: &World, content: &Content, fid: &str) -> Option<String> {
    let mut s = String::new();
    if let Some(until) = world.unrest.get(fid).filter(|u| **u > world.tick) {
        s += &format!("Unrest: your people's labourers work at half pace until Day {} (someone stirs them). ", until / 24 + 1);
    }
    let webs: Vec<(&str, u32, bool)> = world.spies.iter().filter_map(|(k, (web, paid))| k.strip_prefix(fid)?.strip_prefix('>').map(|on| (on, *web, *paid))).filter(|(on, ..)| world.factions.contains_key(*on)).collect();
    if !webs.is_empty() {
        let list: Vec<String> = webs.iter().map(|(on, web, paid)| format!("{} {web}{}", world.people_name(on), if *paid { "" } else { " (unpaid, fraying)" })).collect();
        s += &format!("Your people's spies among others (web 0 to 100, {COST} coins a day each from the treasury): {}. From {EYES} a web shows their store, wagons and the hidden ways to their posts afield, at {CLAIM} it can forge a claim to their land, at {UNREST} stir their labourers; found out, it is lost and held against you. ", list.join(", "));
        for (on, ..) in webs.iter().filter(|(_, web, _)| *web >= EYES) {
            let f = &world.factions[*on];
            let mut dear: Vec<(&String, &u32)> = f.stockpile.iter().filter(|(_, n)| **n > 0).collect();
            dear.sort_by_key(|(k, n)| std::cmp::Reverse(content.items.get(*k).map_or(0, |d| d.value) * **n));
            let store: Vec<String> = dear.iter().take(5).map(|(k, n)| format!("{n} {}", content.item_name(k))).collect();
            let wagons: Vec<String> = f.wagons.iter().map(|w| match &w.heading { Some(h) => format!("one on the road to {}", world.place_name(h)), None => format!("one at {}", world.place_name(&w.place)) }).collect();
            s += &format!("Your spies among {}: treasury {} coins; store {}{}. ", f.name, f.treasury, if store.is_empty() { "bare".into() } else { store.join(", ") }, if wagons.is_empty() { String::new() } else { format!("; wagons: {}", wagons.join(", ")) });
        }
    }
    // What a war would be for: the claims it holds, and those held to its own land that it knows of (lost land).
    let claims: Vec<String> = world.claims.iter().filter(|(_, by)| by.as_str() == fid).filter_map(|(pid, _)| { let p = world.places.get(pid)?; Some(format!("{} ({}'s land)", p.name, world.people_name(p.owner.as_deref()?))) }).collect();
    if !claims.is_empty() {
        s += &format!("Your people's claims: {}. A claim is a cause for war, and the land is yours at the end of a war you lead; land held without a claim goes back. ", claims.join(", "));
    }
    // An ally's claim is a cause for your war too, and goes back to it at a war's end you lead (path-ladders §6b).
    let theirs: Vec<String> = world.factions[fid].allies.iter().flat_map(|a| world.claims.iter().filter(move |(_, by)| *by == a)).filter_map(|(pid, by)| { let p = world.places.get(pid)?; Some(format!("{} ({}'s claim, {}'s land)", p.name, world.people_name(by), world.people_name(p.owner.as_deref()?))) }).collect();
    if !theirs.is_empty() {
        s += &format!("Your allies' claims, a cause for your war too and theirs again at the end of a war you lead: {}. ", theirs.join(", "));
    }
    // In exile: where its town rises anew.
    let f = &world.factions[fid];
    if f.exiled {
        let shelter = if f.shelter > world.tick { format!(", where none of another people may harm your folk, store or buildings till Day {}", crate::state::day_of(f.shelter)) } else { String::new() };
        s += &format!("Your people's home fell, and you live in exile at {}{shelter}: raise a roof of your people's there to found your town anew (or move your seat to any free place first). ", world.place_name(&f.home));
    }
    (!s.is_empty()).then(|| s.trim_end().to_string())
}
