//! Rare finds and happenings: treasure maps foes drop open a guarded cache for a people to
//! dig up; raiders from outside (sea-wolves, risen cottars) fall on a home now and then; a
//! merchant fleet lies at a harbour for a few days paying wild prices. All of it in
//! content/loot.json (the user, Nov 17 2026: foes dropped nothing worth the fight, and the
//! valley wanted rare events that make stories worth reading after a night).

use crate::actions;
use crate::content::Content;
use crate::events::Log;
use crate::content::Bag;
use crate::state::{bag_add, bag_take, clock, Character, Creature, World, COINS};
use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Treasure {
    pub id: u64,
    /// The cache kind in loot.json.
    pub cache: String,
    pub place: String,
    /// The people who read the map: theirs to dig up.
    pub faction: String,
    pub loot: Bag,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fleet {
    pub place: String,
    pub until: u64,
    /// What it still buys, and how many.
    pub wants: Bag,
    /// Coins it pays for one of each.
    pub prices: Bag,
    /// When it puts in: sighted two days before, so inland folk can carry goods down to the quay.
    #[serde(default)]
    pub comes: u64,
    /// Its sailors ashore while it lies in, and what is left of their shore pay for shows, dice
    /// and drink: an outside crowd for the harbour's players and brewers (chat note 61.1: the
    /// Brotherhood's revels had none to earn from).
    #[serde(default)]
    pub crew: u32,
    #[serde(default)]
    pub ashore: u32,
}

/// Drink worth this much or more a crew ashore buys (ale, mead, kilju, spirit; not water or milk).
const GROG: u32 = 3;

/// Sails are sighted so long before a fleet puts in.
const SIGHTED: u64 = 48;

fn between(rng: &mut impl Rng, (a, b): (u32, u32)) -> u32 {
    rng.gen_range(a.min(b)..=b.max(a))
}

fn awake_here(c: &Character, place: &str) -> bool {
    c.alive && c.place == place && !c.asleep && !actions::travelling(c)
}

/// Homes on a sea lane.
fn coast(world: &World, home: &str) -> bool {
    world.lanes.iter().any(|(a, b)| a == home || b == home)
}

/// Peoples with folk at home, the Old Wyrm's left out: (people, home).
fn peopled_homes(world: &World) -> Vec<(String, String)> {
    world.factions.iter()
        .filter(|(fid, f)| crate::wyrm::of_people(world, fid).is_none() && world.characters.values().any(|c| c.alive && &c.faction == *fid && c.place == f.home && world.has_needs(c)))
        .map(|(fid, f)| (fid.clone(), f.home.clone()))
        .collect()
}

/// Where a people's map lays its cache: a place of the cache's kinds within two days of their home,
/// none of the homes and none holding another cache; else any such place.
fn cache_place(world: &World, fid: &str, kinds: &[String], rng: &mut impl Rng) -> Option<String> {
    let home = &world.factions.get(fid)?.home;
    let homes: Vec<&String> = world.factions.values().map(|f| &f.home).collect();
    let near: Vec<String> = world.distances(home, fid).into_iter()
        .filter(|(p, h)| *h <= 48 && !homes.contains(&p) && world.places.get(p).is_some_and(|x| !x.hidden) && !world.treasures.iter().any(|t| &t.place == p))
        .map(|(p, _)| p).collect();
    let fits: Vec<&String> = near.iter().filter(|p| kinds.contains(&world.places[*p].kind)).collect();
    fits.choose(rng).map(|p| (*p).clone()).or_else(|| near.choose(rng).cloned())
}

/// Dawn: maps are read, raiders who came go home, new raiders and fleets may come.
pub fn dawn(world: &mut World, content: &Content, log: &mut Log) {
    let mut rng = rand::thread_rng();
    read_maps(world, content, log, &mut rng);
    let tick = world.tick;
    // Raiders from outside go back with what they carry, told once a kind.
    let gone: Vec<Creature> = world.creatures.iter().filter(|m| m.leaves > 0 && m.leaves <= tick).cloned().collect();
    world.creatures.retain(|m| m.leaves == 0 || m.leaves > tick);
    for r in &content.loot.raids {
        let band: Vec<&Creature> = gone.iter().filter(|m| m.kind == r.kind).collect();
        let Some(first) = band.first() else { continue };
        let mut took = Bag::new();
        for m in &band {
            for (k, v) in &m.carrying {
                bag_add(&mut took, k, *v);
            }
        }
        let took = if took.is_empty() { String::new() } else { format!(", taking {} with them", actions::bag_text_coins(content, &took)) };
        let text = r.gone.replace("{name}", &content.wild[&r.kind].name).replace("{took}", &took);
        log.push(tick, "world_event", Some(&first.place), &[], text);
    }
    world.fleets.retain(|f| f.until > tick && !f.wants.is_empty());
    for r in &content.loot.raids {
        if !rng.gen_bool(r.chance.clamp(0.0, 1.0)) || world.creatures.iter().any(|m| m.kind == r.kind) {
            continue;
        }
        let mut homes: Vec<(String, String)> = peopled_homes(world).into_iter().filter(|(_, h)| !r.coast || coast(world, h)).collect();
        // A free company smells gold: it rides on the people with the fattest treasury, never a poor one.
        if r.richest {
            let top = homes.iter().map(|(f, _)| world.factions[f].treasury).max().unwrap_or(0);
            homes.retain(|(f, _)| world.factions[f].treasury == top && top >= r.richest_floor);
        }
        let Some((fid, home)) = homes.choose(&mut rng).cloned() else { continue };
        let n = between(&mut rng, r.count);
        // On the shore or in the fields below the home all day, falling on it at dusk.
        let dusk = 20 - crate::sim::DAWN_HOUR;
        for _ in 0..n {
            let id = world.new_id();
            world.creatures.push(Creature { busy_until: tick + dusk, heading: Some(home.clone()), leaves: tick + r.stays_days * 24, ..Creature::new(id, &r.kind, None, &home) });
        }
        let text = r.news.replace("{n}", &n.to_string()).replace("{name}", &content.wild[&r.kind].name).replace("{home}", &world.place_name(&home)).replace("{days}", &r.stays_days.to_string());
        log.push_data(tick, "world_event", Some(&home), &[], text, serde_json::json!({"news_for": fid}));
    }
    let harbours: Vec<String> = peopled_homes(world).into_iter().map(|(_, h)| h).filter(|h| coast(world, h)).collect();
    let gates: u32 = harbours.iter().map(|h| berths(world, content, h)).sum();
    let best = harbours.iter().map(|h| berths(world, content, h)).max().unwrap_or(0);
    let harbours: Vec<String> = harbours.into_iter().filter(|h| berths(world, content, h) == best).collect();
    for d in &content.loot.fleets {
        if !world.fleets.is_empty() || !rng.gen_bool((d.chance * (1 + gates) as f64).clamp(0.0, 1.0)) {
            continue;
        }
        let Some(place) = harbours.choose(&mut rng).cloned() else { continue };
        let mut pool: Vec<&String> = d.wants.iter().filter(|k| content.items.contains_key(*k)).collect();
        pool.shuffle(&mut rng);
        let (mut wants, mut prices) = (Bag::new(), Bag::new());
        for k in pool.into_iter().take(d.pick) {
            wants.insert(k.clone(), between(&mut rng, d.most));
            prices.insert(k.clone(), content.items[k].value.max(1) * between(&mut rng, d.times));
        }
        let comes = tick + SIGHTED;
        let until = comes + (d.stays_days + best as u64) * 24;
        let crew = between(&mut rng, d.crew);
        let ashore = crew * d.shore_pay;
        let mut text = d.news.replace("{place}", &world.place_name(&place)).replace("{comes}", &clock(comes)).replace("{until}", &clock(until)).replace("{wants}", &wants_text(content, &wants, &prices));
        if ashore > 0 {
            let _ = write!(text, " {crew} of its sailors will come ashore with {ashore} coins of shore pay for shows, dice and drink.");
        }
        log.push(tick, "world_event", Some(&place), &[], text);
        world.fleets.push(Fleet { place, until, wants, prices, comes, crew, ashore });
    }
}

/// Scour-gate berths standing at a harbour, a level each counting.
fn berths(world: &World, content: &Content, place: &str) -> u32 {
    world.places.get(place).map_or(0, |p| p.buildings.iter().map(|b| content.buildings.get(&b.kind).map_or(0, |d| d.berths) * b.level).sum())
}

/// The people whose scour-gate stands at a harbour, who take its dues.
fn gate_people(world: &World, content: &Content, place: &str) -> Option<String> {
    world.places.get(place)?.buildings.iter().find(|b| content.buildings.get(&b.kind).is_some_and(|d| d.berths > 0)).and_then(|b| b.faction.clone())
}

fn wants_text(content: &Content, wants: &Bag, prices: &Bag) -> String {
    wants.iter().map(|(k, n)| format!("{}c a {} (up to {n})", prices[k], content.item_name(k))).collect::<Vec<_>>().join(", ")
}

/// A map held at dawn, in a pack or a people's store, is read: its cache is laid down with its
/// guards about it, for that people to dig up.
fn read_maps(world: &mut World, content: &Content, log: &mut Log, rng: &mut impl Rng) {
    let charts: Vec<(&String, &String)> = content.items.iter().filter_map(|(k, d)| d.chart.as_ref().map(|c| (k, c))).collect();
    if charts.is_empty() {
        return;
    }
    // (people, reader if one, map item)
    let mut found: Vec<(String, Option<String>, String)> = vec![];
    for (k, _) in &charts {
        for c in world.characters.values().filter(|c| c.alive && c.inventory.get(*k).is_some_and(|n| *n > 0)) {
            for _ in 0..c.inventory[*k] {
                found.push((c.faction.clone(), Some(c.id.clone()), (*k).clone()));
            }
        }
        for (fid, f) in &world.factions {
            for _ in 0..f.stockpile.get(*k).copied().unwrap_or(0) {
                found.push((fid.clone(), None, (*k).clone()));
            }
        }
    }
    for (fid, reader, k) in found {
        let cache = content.items[&k].chart.clone().unwrap();
        let def = &content.loot.caches[&cache];
        match &reader {
            Some(cid) => bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1),
            None => bag_take(&mut world.factions.get_mut(&fid).unwrap().stockpile, &k, 1),
        };
        let Some(place) = cache_place(world, &fid, &def.kinds, rng) else { continue };
        let mut loot = Bag::new();
        bag_add(&mut loot, COINS, between(rng, def.coins));
        for (g, r) in &def.goods {
            bag_add(&mut loot, g, between(rng, *r));
        }
        for (g, p) in &def.rolls {
            if rng.gen_range(0..100) < *p {
                bag_add(&mut loot, g, 1);
            }
        }
        let id = world.new_id();
        let n = between(rng, def.count).max(1);
        let mut kinds = vec![];
        for _ in 0..n {
            let Some(kind) = def.guards.choose(rng).cloned() else { break };
            let mid = world.new_id();
            world.creatures.push(Creature { guards: id, ..Creature::new(mid, &kind, None, &place) });
            kinds.push(content.wild[&kind].name.clone());
        }
        let who = reader.as_ref().map_or_else(|| format!("{}'s store", world.factions[&fid].name), |c| world.char_name(c));
        let text = format!("A {} in {who} is read at dawn: it shows {} at {}, {} standing over it. Slain, the one of {} who stands there digs it up.", content.item_name(&k), def.name, world.place_name(&place), guards_text(&kinds), world.factions[&fid].name);
        let actors: Vec<&str> = reader.iter().map(|s| s.as_str()).collect();
        log.push_data(world.tick, "treasure", Some(&place), &actors, text, serde_json::json!({"news_for": fid}));
        world.treasures.push(Treasure { id, cache, place, faction: fid, loot });
    }
}

fn guards_text(kinds: &[String]) -> String {
    let mut seen: Vec<(String, usize)> = vec![];
    for k in kinds {
        match seen.iter_mut().find(|(x, _)| x == k) {
            Some(s) => s.1 += 1,
            None => seen.push((k.clone(), 1)),
        }
    }
    seen.into_iter().map(|(k, n)| if n == 1 { crate::combat::a(&k) } else { format!("{n} {k}s") }).collect::<Vec<_>>().join(" and ")
}

fn guards_of(world: &World, content: &Content, t: &Treasure) -> Vec<String> {
    world.creatures.iter().filter(|m| m.guards == t.id).map(|m| content.wild.get(&m.kind).map_or(m.kind.clone(), |d| d.name.clone())).collect()
}

/// Each hour: a cache whose guards are slain is dug up by one of its people standing there,
/// and a fleet buys what it wants from the packs of those at its harbour.
pub fn hour(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    let mut dug = vec![];
    for (i, t) in world.treasures.iter().enumerate() {
        if world.creatures.iter().any(|m| m.guards == t.id) {
            continue;
        }
        if let Some(c) = world.characters.values().find(|c| c.faction == t.faction && awake_here(c, &t.place)) {
            dug.push((i, c.id.clone()));
        }
    }
    for (i, cid) in dug.into_iter().rev() {
        let t = world.treasures.remove(i);
        let c = world.characters.get_mut(&cid).unwrap();
        for (k, v) in &t.loot {
            if k == COINS { c.coins += v } else { bag_add(&mut c.inventory, k, *v) }
        }
        let text = format!("{} digs up {} at {}, the map's guards slain: {}.", world.char_name(&cid), content.loot.caches.get(&t.cache).map_or("a cache", |d| d.name.as_str()), world.place_name(&t.place), actions::bag_text_coins(content, &t.loot));
        log.push_data(tick, "dug", Some(&t.place), &[&cid], text, serde_json::json!({"news_for": t.faction}));
    }
    for fi in 0..world.fleets.len() {
        if world.fleets[fi].comes > tick {
            continue;
        }
        let place = world.fleets[fi].place.clone();
        let gate = gate_people(world, content, &place);
        let sellers: Vec<String> = world.characters.values().filter(|c| awake_here(c, &place) && world.fleets[fi].wants.keys().any(|k| c.inventory.get(k).is_some_and(|n| *n > 0))).map(|c| c.id.clone()).collect();
        for cid in sellers {
            let f = &mut world.fleets[fi];
            let c = world.characters.get_mut(&cid).unwrap();
            let mut sold = Bag::new();
            let mut paid = 0;
            for (k, left) in f.wants.iter_mut() {
                let n = c.inventory.get(k).copied().unwrap_or(0).min(*left);
                if n == 0 {
                    continue;
                }
                bag_take(&mut c.inventory, k, n);
                *left -= n;
                paid += n * f.prices[k];
                bag_add(&mut sold, k, n);
            }
            f.wants.retain(|_, n| *n > 0);
            // Those who came for goods an earlier seller this hour already filled sell nothing.
            if sold.is_empty() {
                continue;
            }
            let due = match &gate { Some(g) if *g != c.faction => paid / 10, _ => 0 };
            c.coins += paid - due;
            let mut text = format!("{} sells the merchant fleet at {} {} for {paid} coins.", c.name, world.places[&place].name, content.bag_text(&sold));
            if let Some(g) = gate.as_ref().filter(|_| due > 0) {
                world.factions.get_mut(g).unwrap().treasury += due;
                text = format!("{text} {due} of it are the scour-gate's dues to {}.", world.factions[g].name);
            }
            log.push_data(tick, "fleet", Some(&place), &[&cid], text, serde_json::json!({"coins": paid}));
        }
        // Its sailors ashore drink a fifth of their number in cups an hour, at three times a cup's
        // worth, from the packs of those at the harbour, while their shore pay lasts.
        let mut cups = (world.fleets[fi].crew / 5).max(1);
        let sellers: Vec<String> = world.characters.values().filter(|c| awake_here(c, &place)).map(|c| c.id.clone()).collect();
        for cid in sellers {
            let c = world.characters.get_mut(&cid).unwrap();
            let f = &mut world.fleets[fi];
            let (mut sold, mut paid) = (Bag::new(), 0);
            for (k, d) in content.items.iter().filter(|(_, d)| d.kind == "drink" && d.value >= GROG) {
                let price = d.value * 3;
                let n = c.inventory.get(k).copied().unwrap_or(0).min(cups).min((f.ashore - paid) / price);
                if n > 0 {
                    bag_take(&mut c.inventory, k, n);
                    bag_add(&mut sold, k, n);
                    cups -= n;
                    paid += n * price;
                }
            }
            if sold.is_empty() {
                continue;
            }
            f.ashore -= paid;
            c.coins += paid;
            let text = format!("{} sells the fleet's sailors ashore at {} {} for {paid} coins.", c.name, world.places[&place].name, content.bag_text(&sold));
            log.push_data(tick, "fleet", Some(&place), &[&cid], text, serde_json::json!({"coins": paid}));
        }
    }
    world.fleets.retain(|f| !f.wants.is_empty());
}

/// The night's wide view: one's people's caches and where a fleet lies.
pub fn night_lines(world: &World, content: &Content, c: &Character) -> String {
    let mut s = String::new();
    for t in world.treasures.iter().filter(|t| t.faction == c.faction) {
        let name = content.loot.caches.get(&t.cache).map_or("a cache", |d| d.name.as_str());
        let far = world.route(&c.place, &t.place, &c.id).map_or(String::new(), |(h, _)| if h == 0 { " (here)".into() } else { format!(" ({h}h)") });
        let guards = guards_of(world, content, t);
        let guards = if guards.is_empty() { "its guards slain: the first of your people to stand there digs it up".to_string() } else { format!("guarded by {}: slay them there (a band goes surer) and the first of your people standing there digs it up", guards_text(&guards)) };
        let _ = writeln!(s, "Your people's treasure map: {name} at {}{far}, {guards}.", world.place_name(&t.place));
    }
    for f in &world.fleets {
        let far = world.route(&c.place, &f.place, &c.id).map_or(String::new(), |(h, _)| if h == 0 { " (here)".into() } else { format!(" ({h}h from you)") });
        let when = if f.comes > world.tick { format!("its sails are sighted: it puts in at {}{far} on {} and lies until {}", world.place_name(&f.place), clock(f.comes), clock(f.until)) } else { format!("it lies at {}{far} until {}", world.place_name(&f.place), clock(f.until)) };
        let tars = if f.ashore > 0 { format!(" Its {} sailors come ashore with {} coins of shore pay for shows, dice and drink.", f.crew, f.ashore) } else { String::new() };
        let _ = writeln!(s, "A merchant fleet: {when}, paying {}: it buys from the pack of whoever stands there with them, so carry them there in time.{tars}", wants_text(content, &f.wants, &f.prices));
    }
    s
}

/// The day's view: only what stands where one is.
pub fn day_line(world: &World, content: &Content, c: &Character) -> String {
    let mut s = String::new();
    for t in world.treasures.iter().filter(|t| t.faction == c.faction && t.place == c.place) {
        let guards = guards_of(world, content, t);
        if !guards.is_empty() {
            let _ = writeln!(s, "Your people's map shows its cache buried here, guarded by {}: slay them and it is yours.", guards_text(&guards));
        }
    }
    for f in world.fleets.iter().filter(|f| f.place == c.place && f.comes <= world.tick) {
        let tars = if f.ashore > 0 { format!(" {} of its sailors are ashore with {} coins left to spend on shows, dice and drink (ale, mead, kilju from your pack).", f.crew, f.ashore) } else { String::new() };
        let _ = writeln!(s, "A merchant fleet lies here until {}, paying {}: it buys them from your pack within the hour.{tars}", clock(f.until), wants_text(content, &f.wants, &f.prices));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    // Rule: a map read opens a guarded cache; it is dug up only once its guards are slain, by its own people.
    #[test]
    fn a_map_opens_a_guarded_cache() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let cid = w.characters.keys().next().unwrap().clone();
        let fid = w.characters[&cid].faction.clone();
        bag_add(&mut w.characters.get_mut(&cid).unwrap().inventory, "brigand_map", 1);
        read_maps(&mut w, &content, &mut Log::default(), &mut rand::thread_rng());
        assert_eq!(w.treasures.len(), 1);
        assert!(!w.characters[&cid].inventory.contains_key("brigand_map"));
        let t = w.treasures[0].clone();
        assert_eq!(t.faction, fid);
        assert!(w.creatures.iter().any(|m| m.guards == t.id));
        let c = w.characters.get_mut(&cid).unwrap();
        (c.place, c.asleep, c.activity) = (t.place.clone(), false, None);
        let coins = c.coins;
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.treasures.len(), 1, "guarded, it is not dug up");
        w.creatures.retain(|m| m.guards != t.id);
        hour(&mut w, &content, &mut Log::default());
        assert!(w.treasures.is_empty());
        assert!(w.characters[&cid].coins > coins);
        // A fleet buys from the pack of one standing at its harbour, no more than it wants.
        let coins = w.characters[&cid].coins;
        bag_add(&mut w.characters.get_mut(&cid).unwrap().inventory, "mead", 30);
        // Rule: a fleet only sighted buys nothing until it puts in.
        w.fleets.push(Fleet { place: t.place.clone(), until: w.tick + 96, wants: [("mead".to_string(), 20)].into(), prices: [("mead".to_string(), 100)].into(), comes: w.tick + 1, crew: 0, ashore: 0 });
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.characters[&cid].coins, coins, "sighted, not yet in");
        w.fleets[0].comes = w.tick;
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.characters[&cid].coins, coins + 2000);
        assert_eq!(w.characters[&cid].inventory["mead"], 10);
        assert!(w.fleets.is_empty(), "sated, it sails");
        // Rule: another people's scour-gate at the harbour takes a tenth of the sale to its treasury.
        let other = w.factions.keys().find(|f| **f != fid).unwrap().clone();
        let treasury = w.factions[&other].treasury;
        w.places.get_mut(&t.place).unwrap().buildings.push(crate::state::Building { id: 995, kind: "scour_gate".into(), faction: Some(other.clone()), ..Default::default() });
        w.fleets.push(Fleet { place: t.place.clone(), until: w.tick + 48, wants: [("mead".to_string(), 10)].into(), prices: [("mead".to_string(), 100)].into(), comes: 0, crew: 0, ashore: 0 });
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.characters[&cid].coins, coins + 2900);
        assert_eq!(w.factions[&other].treasury, treasury + 100);
        // Rule: a fleet's sailors ashore buy drink from packs at its harbour, a fifth of the crew in
        // cups an hour at three times its worth, paid from their shore pay and no more.
        w.characters.get_mut(&cid).unwrap().inventory = [("kilju".to_string(), 20)].into();
        w.fleets.push(Fleet { place: t.place.clone(), until: w.tick + 48, wants: [("pearl".to_string(), 5)].into(), prices: [("pearl".to_string(), 100)].into(), comes: 0, crew: 10, ashore: 30 });
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.characters[&cid].coins, coins + 2924);
        assert_eq!((w.characters[&cid].inventory["kilju"], w.fleets[0].ashore), (18, 6));
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.fleets[0].ashore, 6, "a cup they cannot pay for is not drunk");
    }

    // Rule: a Free Company rides on the fattest treasury only, and on none below its floor.
    #[test]
    fn a_free_company_rides_on_the_richest() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let mut content = Content::load(&dir).unwrap();
        content.loot.raids.retain(|r| r.richest);
        content.loot.raids[0].chance = 1.0;
        content.loot.fleets.clear();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let homes = peopled_homes(&w);
        assert!(homes.len() > 1);
        for f in w.factions.values_mut() {
            f.treasury = 100;
        }
        dawn(&mut w, &content, &mut Log::default());
        assert!(w.creatures.iter().all(|m| m.kind != "free_lance"), "no fat treasury, no company");
        let (rich, home) = homes[1].clone();
        w.factions.get_mut(&rich).unwrap().treasury = 5000;
        dawn(&mut w, &content, &mut Log::default());
        let lances: Vec<&Creature> = w.creatures.iter().filter(|m| m.kind == "free_lance").collect();
        assert!(lances.len() >= 5 && lances.iter().all(|m| m.place == home));
    }
}
