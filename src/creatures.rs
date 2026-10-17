//! Rule-driven creatures (skeletons and the like). No model calls: they follow
//! standing orders given by characters.

use crate::actions;
use std::collections::BTreeMap;
use crate::content::{Bag, Content};
use crate::events::Log;
use crate::state::*;
use rand::seq::SliceRandom;
use rand::Rng;

/// Stockpile amount at which gathering minions stop.
pub const STOCK_ENOUGH: u32 = 30;

fn travel(world: &World, m: &mut Creature, to: &str) {
    if let Some((h, _)) = world.route(&m.place, to) {
        m.busy_until = world.tick + h.max(1);
        m.heading = Some(to.to_string());
    }
}

/// A wild beast leaves a character this much health: people can always flee.
pub const WILD_FLOOR: f32 = 10.0;
/// At most this many wild creatures live at a place.
const WILD_PER_PLACE: usize = 3;
/// Chance an hour that a dangerous creature falls on someone at its place.
const AMBUSH: f64 = 0.08;
/// Chance a day that a beast moves into a place that has none. At 1.0 the
/// quarry, lake, crossroads and barrow always held one and killing it bought
/// a single night's peace (balance study, docs/research/balance.md).
const LAIR: f64 = 0.3;
/// Chance an hour that a wild creature moves on to a neighbouring place.
const WANDER: f64 = 0.03;
/// Chance an hour that a raiding band moves on; bands roam more.
const ROAM: f64 = 0.06;
/// Raiders in the whole valley at most (two or three bands).
const RAIDERS: usize = 8;
/// Chance an hour that minions holding a place fall on an enemy there.
const HOLD_AMBUSH: f64 = 0.25;

/// The characters of a faction at a place and not on the road: they fight
/// a beast together.
pub fn band(world: &World, faction: &str, place: &str) -> Vec<String> {
    world.characters.values().filter(|c| c.alive && c.place == place && c.faction == faction && !actions::travelling(c)).map(|c| c.id.clone()).collect()
}

pub fn band_strength(world: &World, content: &Content, band: &[String]) -> i32 {
    band.iter().map(|b| actions::strength(&world.characters[b], content)).sum()
}

/// How a fight looks before it starts, in words a model weighs well.
pub fn odds(ours: i32, theirs: i32) -> &'static str {
    match ours - theirs {
        d if d >= 6 => "likely win",
        d if d >= -5 => "even fight",
        _ => "risky",
    }
}

/// Wound someone, never below WILD_FLOOR; false when there was nothing left to take.
fn maul(world: &mut World, content: &Content, cid: &str, dmg: f32, by: &str, log: &mut Log) -> bool {
    let dmg = dmg.min((world.characters[cid].health - WILD_FLOOR).max(0.0));
    if dmg > 0.0 {
        actions::hurt(world, content, cid, dmg, by, log);
    }
    dmg > 0.0
}

/// What its killer takes: its own loot and whatever it plundered.
pub fn drops(content: &Content, m: &Creature) -> Bag {
    let mut loot = content.wild[&m.kind].loot.clone();
    for (k, v) in &m.carrying {
        bag_add(&mut loot, k, *v);
    }
    loot
}

/// `cid` and their band fight wild creature `mid`, hunting it or set upon by it.
/// At dawn hired and sworn minions take their keep from whoever commands them,
/// or else from their people's stores; unpaid, they leave. They served for
/// nothing once paid for, and Raivo kept seven at Old Barrow for months (w1).
pub fn upkeep(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    let mut kept: BTreeMap<(String, String, Option<String>), (u32, Bag)> = BTreeMap::new();
    let mut gone = vec![];
    for m in world.creatures.clone() {
        let Some(fid) = m.faction.clone() else { continue };
        let cost = world.creature_kinds.get(&m.kind).map(|d| d.upkeep.clone()).unwrap_or_default();
        if cost.is_empty() {
            continue;
        }
        let owner = m.owner.clone().filter(|o| world.characters.get(o).is_some_and(|c| c.alive));
        let payer = if owner.as_ref().is_some_and(|o| actions::char_take(world.characters.get_mut(o).unwrap(), &cost)) {
            Some(world.char_name(owner.as_ref().unwrap()))
        } else {
            world.factions.get_mut(&fid).filter(|f| {
                let coins = cost.get(COINS).copied().unwrap_or(0);
                let goods: Bag = cost.iter().filter(|(k, _)| *k != COINS).map(|(k, v)| (k.clone(), *v)).collect();
                f.treasury >= coins && bag_has(&f.stockpile, &goods)
            }).map(|f| {
                f.treasury -= cost.get(COINS).copied().unwrap_or(0);
                for (k, v) in cost.iter().filter(|(k, _)| *k != COINS) {
                    bag_take(&mut f.stockpile, k, *v);
                }
                format!("the {} stores", f.name)
            })
        };
        match payer {
            Some(p) => {
                let e = kept.entry((p, m.kind.clone(), owner)).or_default();
                e.0 += 1;
                for (k, v) in &cost {
                    bag_add(&mut e.1, k, *v);
                }
            }
            None => {
                gone.push(m.id);
                let whose = owner.as_ref().map(|o| world.char_name(o)).unwrap_or_else(|| world.factions[&fid].name.clone());
                let actors: Vec<&str> = owner.iter().map(String::as_str).collect();
                log.push(tick, "leave", Some(&m.place), &actors, format!("{whose}'s {} #{} goes unpaid ({} a day) and leaves.", m.kind, m.id, actions::bag_text_coins(content, &cost)));
            }
        }
    }
    world.creatures.retain(|m| !gone.contains(&m.id));
    for ((payer, kind, owner), (n, bag)) in kept {
        let actors: Vec<&str> = owner.iter().map(String::as_str).collect();
        let place = owner.as_ref().map(|o| world.characters[o].place.clone());
        log.push(tick, "upkeep", place.as_deref(), &actors, format!("{payer} keep{} {n} {kind}: {}.", if payer.starts_with("the ") { "" } else { "s" }, actions::bag_text_coins(content, &bag)));
    }
}

pub fn fight_wild(world: &mut World, content: &Content, mid: u64, cid: &str, ambush: bool, log: &mut Log) {
    let mut rng = rand::thread_rng();
    let Some(m) = world.creatures.iter().find(|m| m.id == mid).cloned() else { return };
    let def = &content.wild[&m.kind];
    let me = world.characters[cid].name.clone();
    let band = band(world, &world.characters[cid].faction, &m.place);
    let ours = band_strength(world, content, &band) + rng.gen_range(1..=20);
    let theirs = def.strength + rng.gen_range(1..=20);
    for b in &band {
        actions::practice(world.tick, world.characters.get_mut(b).unwrap(), "combat", def.strength as f32 / 4.0);
        actions::wear(world, content, b, None, log);
    }
    let others: Vec<String> = band.iter().filter(|b| *b != cid).map(|b| world.char_name(b)).collect();
    let with = if others.is_empty() { String::new() } else { format!(" (with {})", others.join(", ")) };
    let here = world.place_name(&m.place);
    let actors: Vec<&str> = band.iter().map(|b| b.as_str()).collect();
    let text = if ours >= theirs {
        world.creatures.retain(|x| x.id != mid);
        let loot = drops(content, &m);
        actions::char_give(world.characters.get_mut(cid).unwrap(), &loot);
        let loot = content.bag_text(&loot);
        if ambush {
            format!("A {} falls on {me}{with} at {here} and dies for it. {me} takes {loot}.", def.name)
        } else {
            format!("{me}{with} kills a {} at {here} and takes {loot}.", def.name)
        }
    } else if def.aggressive || def.strength >= 8 {
        // A plunderer cuts a quarter of the purse (at most 100) and keeps it for its killer:
        // Mira walked the Fields with 11648 coins and nothing on the roads could touch them (w1, session 146).
        let took = if def.plunders { (world.characters[cid].coins / 4).min(100) } else { 0 };
        if took > 0 {
            world.characters.get_mut(cid).unwrap().coins -= took;
            bag_add(&mut world.creatures.iter_mut().find(|x| x.id == mid).unwrap().carrying, COINS, took);
            log.push(world.tick, "theft", Some(&m.place), &[cid], format!("The {} cuts {took} coins from {me}'s purse and keeps them.", def.name));
        }
        if let Some(item) = def.seeks.as_ref().filter(|i| world.characters[cid].inventory.contains_key(*i)) {
            bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, item, 1);
            bag_add(&mut world.creatures.iter_mut().find(|x| x.id == mid).unwrap().carrying, item, 1);
            log.push(world.tick, "theft", Some(&m.place), &[cid], format!("The {} tears {} from {me}'s hands and keeps it.", def.name, content.item_name(item)));
        }
        if maul(world, content, cid, def.strength as f32 + 4.0, &format!("a {}", def.name), log) {
            format!("A {} wounds {me}{with} at {here}.", def.name)
        } else {
            format!("A {} gets the better of {me}{with} at {here}, but {me}, already battered, gets away.", def.name)
        }
    } else {
        format!("{me}{with} hunts a {} at {here}, but it gets away.", def.name)
    };
    log.push(world.tick, "combat", Some(&m.place), &actors, text);
}

/// A minion falls: what it carried and its remains lie on the ground where it stood.
/// Cerys broke four skeletons in six hours and Vel had nothing to raise again (lab).
pub fn fall(world: &mut World, mid: u64) {
    let Some(i) = world.creatures.iter().position(|m| m.id == mid) else { return };
    let m = world.creatures.remove(i);
    let remains = world.creature_kinds.get(&m.kind).map(|k| k.remains.clone()).unwrap_or_default();
    let ground = &mut world.places.get_mut(&m.place).unwrap().ground;
    for (k, v) in m.carrying.iter().chain(remains.iter()) {
        bag_add(ground, k, *v);
    }
}

/// The minions of `faction` standing at `place` to hold it (or guarding it as home), ready to fight.
/// Raivo broke Vel's home guards one by one at the Necropolis (lab): guards stand together too.
pub fn holders(world: &World, faction: &str, place: &str) -> Vec<u64> {
    let tick = world.tick;
    let home = world.factions.get(faction).is_some_and(|f| f.home == place);
    world
        .creatures
        .iter()
        .filter(|m| m.place == place && m.heading.is_none() && m.busy_until <= tick && m.faction.as_deref() == Some(faction))
        .filter(|m| m.order == Order::Hold { place: place.to_string() } || (home && m.order == Order::Guard))
        .map(|m| m.id)
        .collect()
}

pub fn holders_strength(world: &World, ids: &[u64]) -> i32 {
    world.creatures.iter().filter(|m| ids.contains(&m.id)).map(|m| world.creature_kinds.get(&m.kind).map_or(3, |k| k.strength)).sum()
}

/// Minions holding a place fall on the weakest enemy band there, with any of their own
/// people at hand, but only when the fight looks even or better: six skeletons fell on
/// Cerys one by one and were gone in 17 hours (lab). Won, the enemy is hurt (never below
/// the wild floor) and robbed of goods (not gear) the band can carry, which go home; lost, one falls.
fn hold_fight(world: &mut World, content: &Content, faction: &str, place: &str, log: &mut Log) {
    let ids = holders(world, faction, place);
    let ours = holders_strength(world, &ids) + band_strength(world, content, &band(world, faction, place));
    let side = against(world, faction, place);
    if side.is_empty() || odds(ours, band_strength(world, content, &side)) == "risky" {
        return;
    }
    // A toll, not a death trap: once a day a person, and never one in fever (holds beat Oswin
    // ten times in ten hours and Jaquki three in six, and a fever finished each, w1 sessions 113, 118).
    let Some(victim) = side
        .iter()
        .map(|id| &world.characters[id])
        .filter(|c| c.health > WILD_FLOOR && c.fever.is_none() && world.tick >= c.held_up + 24)
        .min_by_key(|c| actions::strength(c, content))
        .map(|c| c.id.clone())
    else {
        return;
    };
    world.characters.get_mut(&victim).unwrap().held_up = world.tick;
    let a = Ambush { faction: faction.into(), place: place.into(), victim };
    // The sleeping cannot choose: they wake fighting.
    if world.characters[&a.victim].asleep {
        ambush(world, content, &a, "fight", "", log);
    } else {
        world.ambushes.push(a);
    }
}

/// Everyone at `place` who stands against `enemy`: the living stand together against the dead.
pub fn against(world: &World, enemy: &str, place: &str) -> Vec<String> {
    world.characters.values().filter(|c| c.alive && c.place == place && !actions::travelling(c) && world.is_hostile(&c.faction, enemy)).map(|c| c.id.clone()).collect()
}

/// How many holders a won fight breaks: one, and one more for each holder's worth the winners beat them by.
pub fn broken(world: &World, ids: &[u64], margin: i32) -> usize {
    let each = (holders_strength(world, ids) / ids.len().max(1) as i32).max(1);
    (1 + (margin.max(0) / each) as usize).min(ids.len())
}

/// The goods (not gear) the holders can carry off, and how many that is.
pub fn hold_carry(world: &World, ids: &[u64]) -> u32 {
    world.creatures.iter().filter(|m| ids.contains(&m.id)).map(|m| world.creature_kinds.get(&m.kind).map_or(4, |k| k.carry)).sum()
}

/// Chance to get away from a hold: a heavy load slows you.
pub fn flee_chance(c: &Character) -> f64 {
    let load: u32 = c.inventory.values().sum();
    0.65 - 0.35 * (load as f64 / 80.0).min(1.0)
}

fn rob_goods(world: &mut World, content: &Content, ids: &[u64], victim: &str) -> String {
    let carry = hold_carry(world, ids);
    let mut loot = Bag::new();
    let v = world.characters.get_mut(victim).unwrap();
    // Goods, not gear: a robbed traveller keeps their weapons and tools.
    for (k, n) in v.inventory.clone() {
        if content.items.get(&k).is_some_and(|i| i.power > 0 || i.work > 0.0) {
            continue;
        }
        let left = carry - loot.values().sum::<u32>();
        if left == 0 {
            break;
        }
        let take = n.min(left);
        bag_add(&mut loot, &k, take);
        bag_take(&mut v.inventory, &k, take);
    }
    let took = if loot.is_empty() { String::new() } else { format!(" and carry off {}", content.bag_text(&loot)) };
    if let Some(m) = world.creatures.iter_mut().find(|m| m.id == ids[0]) {
        for (k, n) in loot {
            bag_add(&mut m.carrying, &k, n);
        }
    }
    took
}

/// A hold falls on someone, who answers: fight (with everyone here who stands against the
/// holders), flee, or yield their goods unhurt. Oswin and Jaquki had no say (w1).
pub fn ambush(world: &mut World, content: &Content, a: &Ambush, answer: &str, said: &str, log: &mut Log) {
    let mut rng = rand::thread_rng();
    let ids = holders(world, &a.faction, &a.place);
    if ids.is_empty() || !world.characters[&a.victim].alive {
        return;
    }
    let side = against(world, &a.faction, &a.place);
    let (fname, vname, here) = (world.factions.get(&a.faction).map_or(String::new(), |f| f.name.clone()), world.char_name(&a.victim), world.place_name(&a.place));
    let what = format!("{} {}{} of {fname}", ids.len(), world.creatures.iter().find(|m| m.id == ids[0]).map_or("minion".into(), |m| m.kind.clone()), if ids.len() > 1 { "s" } else { "" });
    let said = if said.is_empty() { String::new() } else { format!(" (\"{said}\")") };
    // The victim's people hear of it wherever they are: a village can only answer a threat it knows.
    let news = serde_json::json!({"news_for": world.characters[&a.victim].faction});
    let victim = a.victim.as_str();
    let text = match answer {
        "yield" => {
            let took = rob_goods(world, content, &ids, victim);
            format!("{what}, holding {here}, fall on {vname}, who yields{said}; they let them go unhurt{took}.")
        }
        "flee" if rng.gen_bool(flee_chance(&world.characters[victim])) => {
            world.characters.get_mut(victim).unwrap().activity = None;
            format!("{what}, holding {here}, fall on {vname}, who runs{said} and gets away with all they carry.")
        }
        _ => {
            let fled = answer == "flee";
            let (mine, theirs) = if fled { (0, 1) } else {
                let ours = holders_strength(world, &ids) + band_strength(world, content, &band(world, &a.faction, &a.place)) + rng.gen_range(1..=20);
                (band_strength(world, content, &side) + rng.gen_range(1..=20), ours)
            };
            if !fled {
                for b in &side {
                    actions::practice(world.tick, world.characters.get_mut(b).unwrap(), "combat", 1.0);
                }
            }
            if mine > theirs {
                let n = broken(world, &ids, mine - theirs);
                for id in ids.iter().take(n) {
                    fall(world, *id);
                }
                let with: Vec<String> = side.iter().filter(|b| b.as_str() != victim).map(|b| world.char_name(b)).collect();
                let with = if with.is_empty() { String::new() } else { format!(" with {}", with.join(", ")) };
                format!("{what}, holding {here}, fall on {vname}, who stands and fights{said}{with}; they are beaten off and {n} crumble.")
            } else {
                maul(world, content, victim, 6.0 + (theirs - mine).min(10) as f32, &what, log);
                let took = rob_goods(world, content, &ids, victim);
                if fled { format!("{what}, holding {here}, fall on {vname}, who tries to run{said} and is caught{took}.") } else { format!("{what}, holding {here}, fall on {vname}, who fights{said} and is beaten down{took}.") }
            }
        }
    };
    let actors: Vec<&str> = side.iter().map(|b| b.as_str()).collect();
    log.push_data(world.tick, "combat", Some(&a.place), &actors, text, news);
}

/// Minions of hostile factions holding the same place fight every hour, with their
/// people at hand, and one of the losing side falls: Vel's 24 skeletons and Ashford's
/// 5 sellswords both held the East Road Verge side by side all of session 122.
fn clash(world: &mut World, content: &Content, faction: &str, place: &str, log: &mut Log) -> bool {
    let mut rng = rand::thread_rng();
    let Some(foe) = world.factions.keys().find(|f| *f != faction && world.is_hostile(f, faction) && !holders(world, f, place).is_empty()).cloned() else { return false };
    let mut side = |f: &str| {
        let ids = holders(world, f, place);
        let kind = world.creatures.iter().find(|m| m.id == ids[0]).map_or("minion".into(), |m| m.kind.clone());
        let roll = holders_strength(world, &ids) + band_strength(world, content, &band(world, f, place)) + rng.gen_range(1..=20);
        (f.to_string(), format!("{} {kind}{} of {}", ids.len(), if ids.len() > 1 { "s" } else { "" }, world.factions[f].name), roll, ids[0], kind)
    };
    let (a, b) = (side(faction), side(&foe));
    let lost = if a.2 >= b.2 { &b } else { &a };
    let text = format!("{} and {} clash over {}: one {} of {} falls.", a.1, b.1, world.place_name(place), lost.4, world.factions[&lost.0].name);
    let news = serde_json::json!({"news_for": lost.0});
    fall(world, lost.3);
    log.push_data(world.tick, "combat", Some(place), &[], text, news);
    true
}

/// Dangerous beasts at a settlement fight its people, walls and minions.
fn beasts_attack(world: &mut World, content: &Content, fid: &str, place: &str, log: &mut Log) {
    let (tick, mut rng) = (world.tick, rand::thread_rng());
    let pack: Vec<Creature> = world
        .creatures
        .iter()
        .filter(|x| x.faction.is_none() && x.busy_until <= tick && (x.heading.as_deref() == Some(place) || (x.place == place && x.heading.is_none())))
        .filter(|x| content.wild.get(&x.kind).is_some_and(|d| d.aggressive))
        .cloned()
        .collect();
    if pack.is_empty() {
        return;
    }
    // A giant batters the strongest wall down a level first; a level-1 wall falls.
    let mut battered = Vec::new();
    for _ in pack.iter().filter(|x| content.wild[&x.kind].breaches) {
        let p = world.places.get_mut(place).unwrap();
        let wall = |b: &Building| content.buildings.get(&b.kind).map_or(0, |d| d.defense) * b.level as i32;
        let Some(i) = (0..p.buildings.len()).filter(|i| wall(&p.buildings[*i]) > 0).max_by_key(|i| wall(&p.buildings[*i])) else { break };
        battered.push(content.buildings[&p.buildings[i].kind].name.clone());
        if p.buildings[i].level > 1 {
            p.buildings[i].level -= 1;
        } else {
            p.buildings.remove(i);
        }
    }
    let mut battered = if battered.is_empty() { String::new() } else { format!("They batter the {} down a level. ", battered.join(" and the ")) };
    // A wyrm takes a quarter of the store worth most, or of the fattest purse there if that is worth more,
    // at most 100, whatever the walls; its killer gets it back. Mira sat on 3349 coins in Ashford (w1, session 95).
    for x in pack.iter().filter(|x| content.wild[&x.kind].hoards) {
        let worth = |k: &str, n: u32| n * if k == COINS { 1 } else { content.items.get(k).map_or(0, |d| d.value) };
        let f = &world.factions[fid];
        let (k, n) = f.stockpile.iter().map(|(k, v)| (k.clone(), *v)).chain([(COINS.to_string(), f.treasury)]).max_by_key(|(k, v)| worth(k, *v)).unwrap();
        let rich = world.characters.values().filter(|c| c.alive && c.place == place && !actions::travelling(c)).max_by_key(|c| c.coins).filter(|c| c.coins > worth(&k, n)).map(|c| c.id.clone());
        let (k, n) = match &rich {
            Some(c) => (COINS.to_string(), (world.characters[c].coins / 4).min(100)),
            None => (k, (n / 4).min(100)),
        };
        if n == 0 {
            continue;
        }
        let from = if let Some(c) = &rich {
            world.characters.get_mut(c).unwrap().coins -= n;
            format!(" from {}'s purse", world.char_name(c))
        } else {
            let f = world.factions.get_mut(fid).unwrap();
            if k == COINS { f.treasury -= n } else { bag_take(&mut f.stockpile, &k, n); }
            String::new()
        };
        bag_add(&mut world.creatures.iter_mut().find(|c| c.id == x.id).unwrap().carrying, &k, n);
        battered += &format!("The {} swoops over the walls and carries off {}{from}. ", content.wild[&x.kind].name, actions::bag_text_coins(content, &[(k, n)].into()));
    }
    let kin = |x: &Creature| world.creature_kinds.get(&x.kind).map_or(3, |k| k.strength);
    let defenders = band(world, fid, place);
    let def = band_strength(world, content, &defenders)
        + world.creatures.iter().filter(|x| x.place == place && x.heading.is_none() && x.faction.as_deref() == Some(fid)).map(kin).sum::<i32>()
        + world.defense_at(place, content) * 3
        + rng.gen_range(1..=20);
    let atk = pack.iter().map(|x| content.wild[&x.kind].strength).sum::<i32>() + rng.gen_range(1..=20);
    let names = pack.iter().map(|x| content.wild[&x.kind].name.clone()).collect::<Vec<_>>().join(", ");
    let fname = world.factions[fid].name.clone();
    let actors: Vec<&str> = defenders.iter().map(|b| b.as_str()).collect();
    let text = if def >= atk {
        let (giants, slain): (Vec<&Creature>, Vec<&Creature>) = pack.iter().partition(|x| content.wild[&x.kind].breaches || content.wild[&x.kind].hoards);
        world.creatures.retain(|x| !slain.iter().any(|p| p.id == x.id));
        if let Some(g) = giants.first() {
            wander(world, content, g.id, &mut rng);
            let gone = giants.iter().map(|x| content.wild[&x.kind].name.clone()).collect::<Vec<_>>().join(", ");
            if slain.is_empty() {
                return log.push_data(tick, "combat", Some(place), &actors, format!("Raiders ({names}) fall on {}. {battered}Beaten back, the {gone} makes off to come again. ({fname})", world.place_name(place)), serde_json::json!({"news_for": fid}));
            }
        }
        // Into the stockpile: nobody can pick things up from the ground, so
        // a wight's coins lay unclaimed at the Crossroads (w1, day 95).
        let mut loot = Bag::new();
        for x in &slain {
            for (k, v) in content.wild[&x.kind].loot.iter().chain(&x.carrying) {
                bag_add(&mut loot, k, *v);
            }
        }
        let f = world.factions.get_mut(fid).unwrap();
        for (k, v) in &loot {
            if k == COINS { f.treasury += v } else { bag_add(&mut f.stockpile, k, *v) }
        }
        for b in &defenders {
            actions::practice(world.tick, world.characters.get_mut(b).unwrap(), "combat", 2.0);
            actions::wear(world, content, b, None, log);
        }
        format!("Raiders ({names}) fall on {} and are slain, leaving {} for the settlement's stores.", world.place_name(place), actions::bag_text_coins(content, &loot))
    } else {
        let f = &world.factions[fid];
        let plunder = pack.iter().any(|x| content.wild[&x.kind].plunders);
        let mut want: Vec<(&String, &u32)> = f.stockpile.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| plunder || d.kind.contains("food"))).collect();
        want.sort_by_key(|(k, _)| std::cmp::Reverse(content.items[*k].value));
        let want: Bag = want.into_iter().take(3).map(|(k, v)| (k.clone(), *v)).collect();
        // Beasts take only food; with none in store they leave empty-mouthed.
        // A warband takes the three costliest goods and some coin, and carries them.
        let mut lost = actions::steal(world, fid, &want, (if plunder { 6 } else { 4 } * pack.len() as u32).min(want.values().sum()));
        if plunder {
            let f = world.factions.get_mut(fid).unwrap();
            let coins = f.treasury.min(10 * pack.len() as u32);
            f.treasury -= coins;
            bag_add(&mut lost, COINS, coins);
            let first = pack[0].id;
            let m = world.creatures.iter_mut().find(|x| x.id == first).unwrap();
            for (k, v) in &lost {
                bag_add(&mut m.carrying, k, *v);
            }
        }
        if let Some(v) = defenders.choose(&mut rng) {
            maul(world, content, v, 15.0, "raiders", log);
        }
        // Fed, they move on rather than sack the place every hour.
        if let Some(first) = pack.first() {
            wander(world, content, first.id, &mut rng);
        }
        let took = if lost.is_empty() { "find no food to take".to_string() } else { format!("carry off {}", actions::bag_text_coins(content, &lost)) };
        format!("Raiders ({names}) break into {} and {took}.", world.place_name(place))
    };
    log.push_data(tick, "combat", Some(place), &actors, format!("{text} {battered}({fname})"), serde_json::json!({"news_for": fid}));
}

/// Wild creatures at a place or on their way there.
fn wild_bound(world: &World, place: &str) -> usize {
    world.creatures.iter().filter(|m| m.faction.is_none() && m.heading.as_deref().unwrap_or(&m.place) == place).count()
}

/// Dawn in the wilds: beasts breed where there are few. Raiders come as a
/// band of three, while the valley holds few of them.
pub fn daily(world: &mut World, content: &Content, log: &mut Log) {
    // Minions past what their faction can keep crumble, the idle first.
    for fid in world.factions.keys().cloned().collect::<Vec<_>>() {
        let over = world.minion_count(&fid).saturating_sub(world.minion_capacity(&fid, content));
        if over == 0 {
            continue;
        }
        let mut ids: Vec<(bool, u64)> = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(&fid)).map(|m| (m.order != Order::Idle, m.id)).collect();
        ids.sort();
        for (_, id) in ids.into_iter().take(over as usize) {
            fall(world, id);
        }
        let text = format!("{over} of {}'s minions crumble or walk off: it can keep only {} ({} for each of its people, and room for them).", world.factions[&fid].name, world.minion_capacity(&fid, content), crate::state::MINIONS_PER_MEMBER);
        log.push_data(world.tick, "beasts", None, &[], text, serde_json::json!({"news_for": fid}));
    }
    let mut rng = rand::thread_rng();
    let homes: Vec<String> = world.factions.values().map(|f| f.home.clone()).collect();
    let wilds: Vec<String> = world.places.iter().filter(|(id, p)| !p.hidden && !homes.contains(id)).map(|(id, _)| id.clone()).collect();
    for pid in &wilds {
        if wild_bound(world, pid) >= WILD_PER_PLACE {
            continue;
        }
        // One dangerous creature a place at most, so gathering is not a brawl,
        // and a cleared lair stays quiet for a few days.
        let fierce = world.creatures.iter().any(|m| m.faction.is_none() && &m.place == pid && content.wild.get(&m.kind).is_some_and(|d| d.aggressive));
        let lair = !fierce && rng.gen_bool(LAIR);
        let raiders = world.creatures.iter().filter(|m| m.faction.is_none() && content.wild.get(&m.kind).is_some_and(|d| d.roams)).count();
        let kind = &world.places[pid].kind;
        let kinds: Vec<&String> = content.wild.iter().filter(|(_, d)| d.haunts.contains(kind) && (lair || !d.aggressive) && (!d.roams || raiders + 3 <= RAIDERS)).map(|(k, _)| k).collect();
        if let Some(k) = kinds.choose(&mut rng) {
            for _ in 0..if content.wild[*k].roams { 3 } else { 1 } {
                let id = world.new_id();
                world.creatures.push(Creature { id, kind: (*k).clone(), faction: None, place: pid.clone(), order: Order::Idle, carrying: Bag::new(), health: 30.0, busy_until: 0, heading: None, owner: None });
            }
        }
    }
}

/// A wild creature moves on along a road. Beasts keep to their kind of
/// country and shun settlements; a raiding band takes everyone at its place
/// along and goes anywhere, and a settlement with food in store draws it.
fn wander(world: &mut World, content: &Content, id: u64, rng: &mut impl Rng) {
    let m = world.creatures.iter().find(|m| m.id == id).unwrap().clone();
    let def = &content.wild[&m.kind];
    let homes: Vec<&String> = world.factions.values().map(|f| &f.home).collect();
    let crowded = |p: &str| wild_bound(world, p) >= WILD_PER_PLACE;
    let roads: Vec<String> = world.roads_from(&m.place).into_iter().filter(|p| !world.places[p].hidden).collect();
    let to = if def.roams {
        let fed: Vec<&String> = roads.iter().filter(|p| world.factions.values().any(|f| &f.home == *p && f.stockpile.iter().any(|(k, v)| *v > 0 && content.items.get(k).is_some_and(|d| d.kind.contains("food"))))).collect();
        if !fed.is_empty() && rng.gen_bool(0.5) { fed.choose(rng).map(|p| (*p).clone()) } else { roads.choose(rng).cloned() }
    } else {
        let fits: Vec<&String> = roads.iter().filter(|p| !homes.contains(p) && def.haunts.contains(&world.places[*p].kind) && !crowded(p)).collect();
        fits.choose(rng).map(|p| (*p).clone())
    };
    let Some(to) = to else { return };
    let Some((hours, _)) = world.route(&m.place, &to) else { return };
    let tick = world.tick;
    let band: Vec<u64> = if def.roams {
        world.creatures.iter().filter(|x| x.faction.is_none() && x.place == m.place && x.kind == m.kind && x.busy_until <= tick).map(|x| x.id).collect()
    } else {
        vec![id]
    };
    // A giant lumbers: half a day more on every road, so it breaches a few walls a session, not one an hour.
    let slow = if def.breaches || def.hoards { 12 } else { 0 };
    for x in world.creatures.iter_mut().filter(|x| band.contains(&x.id)) {
        x.busy_until = tick + hours.max(1) + slow;
        x.heading = Some(to.clone());
    }
}

/// Who carries what a seeking creature hunts, while it does not hold it itself.
pub fn quarry(world: &World, content: &Content, m: &Creature) -> Option<String> {
    let item = content.wild.get(&m.kind)?.seeks.as_ref().filter(|i| !m.carrying.contains_key(*i))?;
    world.characters.values().find(|c| c.alive && c.inventory.contains_key(item)).map(|c| c.id.clone())
}

/// A seeking creature goes road by road to whoever carries its quarry, a little slower
/// than a walker, and there falls on them (with their people at hand) a few times a day,
/// behind walls or not. True when it acted.
fn hunt(world: &mut World, content: &Content, id: u64, rng: &mut impl Rng, log: &mut Log) -> bool {
    let m = world.creatures.iter().find(|m| m.id == id).unwrap().clone();
    let Some(who) = quarry(world, content, &m) else { return false };
    let there = world.characters[&who].place.clone();
    if there == m.place {
        if !actions::travelling(&world.characters[&who]) && rng.gen_bool(0.25) {
            fight_wild(world, content, id, &who, true, log);
        }
        return true;
    }
    let Some(next) = world.route(&m.place, &there).and_then(|(_, p)| p.first().cloned()) else { return false };
    let until = world.tick + world.road_hours(&m.place, &next) + 2;
    let x = world.creatures.iter_mut().find(|x| x.id == id).unwrap();
    x.busy_until = until;
    x.heading = Some(next);
    true
}

pub fn step(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    let mut rng = rand::thread_rng();
    let ids: Vec<u64> = world.creatures.iter().map(|m| m.id).collect();
    let mut fought: Vec<String> = vec![];
    for id in ids {
        let Some(idx) = world.creatures.iter().position(|m| m.id == id) else { continue };
        let mut m = world.creatures[idx].clone();
        if m.busy_until > tick {
            continue;
        }
        if let Some(h) = m.heading.take() {
            m.place = h;
        }
        if m.faction.is_none() {
            if let Some(def) = content.wild.get(&m.kind) {
                let place = m.place.clone();
                world.creatures[idx] = m;
                if hunt(world, content, id, &mut rng, log) {
                    continue;
                }
                if let Some(fid) = world.factions.iter().find(|(_, f)| f.home == place).map(|(k, _)| k.clone()).filter(|_| def.aggressive) {
                    beasts_attack(world, content, &fid, &place, log);
                } else if rng.gen_bool(if def.roams { ROAM } else { WANDER }) {
                    wander(world, content, id, &mut rng);
                } else if def.aggressive && rng.gen_bool(AMBUSH) {
                    let near: Vec<String> = world.characters.values().filter(|c| c.alive && c.place == place && !actions::travelling(c)).map(|c| c.id.clone()).collect();
                    if let Some(v) = near.choose(&mut rng) {
                        fight_wild(world, content, id, v, true, log);
                    }
                }
                continue;
            }
        }
        let kind = world.creature_kinds.get(&m.kind).cloned();
        let carry = kind.as_ref().map_or(4, |k| k.carry);
        let home = m.faction.as_ref().and_then(|f| world.factions.get(f)).map(|f| f.home.clone());
        let loaded: u32 = m.carrying.values().sum();
        // Anyone carrying goods brings them home first.
        if loaded > 0 && (loaded >= carry || matches!(m.order, Order::Raid { .. } | Order::Idle | Order::Guard | Order::Hold { .. })) {
            if let Some(home) = &home {
                if &m.place == home {
                    let f = world.factions.get_mut(m.faction.as_ref().unwrap()).unwrap();
                    for (k, v) in std::mem::take(&mut m.carrying) {
                        bag_add(&mut f.stockpile, &k, v);
                    }
                    if matches!(m.order, Order::Raid { .. }) {
                        m.order = Order::Idle;
                    }
                } else {
                    travel(world, &mut m, home);
                }
            }
            world.creatures[idx] = m;
            continue;
        }
        match m.order.clone() {
            Order::Idle => {}
            Order::Guard => {
                if let Some(home) = &home {
                    if &m.place != home {
                        travel(world, &mut m, home);
                    } else if !fought.contains(home) {
                        // One roll an hour for the place, not one per minion.
                        fought.push(home.clone());
                        world.creatures[idx] = m.clone();
                        let f = m.faction.as_deref().unwrap_or("");
                        if clash(world, content, f, home, log) {
                            continue;
                        }
                        if rng.gen_bool(HOLD_AMBUSH) {
                            hold_fight(world, content, f, home, log);
                            continue;
                        }
                    }
                }
            }
            Order::Gather { place, item } => {
                // Minions stop when the stockpile already holds plenty; the leader re-tasks them.
                // A site at home still wanting it draws the stockpile, so that is not plenty: Petra's
                // eight sellswords stopped at 30 stone while the Crossroads quarter wanted 2949 (w1, session 162).
                let wanted = |w: &World, fid: &str| w.factions.get(fid).is_some_and(|f| w.places[&f.home].sites.iter().any(|s| s.faction.as_deref() == Some(fid) && s.needed.contains_key(&item)));
                let enough = m.faction.as_ref().and_then(|f| world.factions.get(f).map(|d| (f, d))).is_some_and(|(fid, f)| {
                    (f.stockpile.get(&item).copied().unwrap_or(0) >= STOCK_ENOUGH && !wanted(world, fid)) || world.stock_held(fid, content) >= world.stock_capacity(fid, content)
                });
                if enough {
                    m.order = Order::Idle;
                    log.push(tick, "minion_idle", Some(&m.place), &[], format!("A {} of {} stops gathering {item}: the stockpile holds plenty.", m.kind, m.faction.as_deref().and_then(|f| world.factions.get(f)).map_or(String::new(), |f| f.name.clone())));
                } else if m.place != place {
                    travel(world, &mut m, &place);
                // The richest source: the Verge's bare roadside stone held 1 while its two pits held 100,
                // and the sellswords dug the bare one (w1, session 162).
                } else if let Some(r) = world.places.get_mut(&place).and_then(|p| p.resources.iter_mut().filter(|r| r.def.item == item).max_by(|a, b| a.def.stock.total_cmp(&b.def.stock))) {
                    let rate = kind.as_ref().map_or(0.5, |k| k.gather_rate) / r.def.hours_per_unit;
                    let got = if rng.gen_bool((rate.fract() as f64).clamp(0.0, 1.0)) { rate.ceil() } else { rate.floor() } as u32;
                    let got = got.min(r.def.stock.floor() as u32);
                    r.def.stock -= got as f32;
                    bag_add(&mut m.carrying, &item, got);
                }
            }
            Order::Hold { place } => {
                if m.place != place {
                    travel(world, &mut m, &place);
                } else {
                    world.creatures[idx] = m.clone();
                    // One roll an hour for the place, not one per minion.
                    if !fought.contains(&place) {
                        fought.push(place.clone());
                        let f = m.faction.as_deref().unwrap_or("");
                        if !clash(world, content, f, &place, log) && rng.gen_bool(HOLD_AMBUSH) {
                            hold_fight(world, content, f, &place, log);
                        }
                    }
                    continue;
                }
            }
            Order::Raid { place } => {
                if m.place != place {
                    travel(world, &mut m, &place);
                } else {
                    let target = world.factions.iter().find(|(_, f)| f.home == place).map(|(k, _)| k.clone());
                    if let Some(fid) = target {
                        // Raiders at the target fight together; alone a skeleton almost always fell (review).
                        let kin = |x: &Creature| world.creature_kinds.get(&x.kind).map_or(3, |k| k.strength);
                        let strength = kind.as_ref().map_or(3, |k| k.strength)
                            + world.creatures.iter().filter(|x| x.id != m.id && x.place == place && x.heading.is_none() && x.faction == m.faction && x.order == m.order).map(kin).sum::<i32>();
                        let defenders = actions::settlement_defense(world, content, &fid, &place);
                        let atk = strength + rng.gen_range(1..=20);
                        let def = defenders + rng.gen_range(1..=20);
                        let fname = world.factions[&fid].name.clone();
                        if atk > def {
                            let stolen = actions::steal(world, &fid, &Default::default(), carry);
                            log.push_data(tick, "raid", Some(&place), &[], format!("A {} of {} raids {} and makes off with {}!", m.kind, m.faction.as_deref().and_then(|f| world.factions.get(f)).map_or("nobody".into(), |f| f.name.clone()), fname, if stolen.is_empty() { "nothing".into() } else { content.bag_text(&stolen) }), serde_json::json!({"news_for": fid}));
                            m.carrying = stolen;
                            if m.carrying.is_empty() {
                                m.order = Order::Idle;
                            }
                        } else {
                            log.push_data(tick, "raid", Some(&place), &[], format!("A raiding {} is beaten back at {} and falls.", m.kind, fname), serde_json::json!({"news_for": m.faction}));
                            let id = m.id;
                            world.creatures[idx] = m;
                            fall(world, id);
                            continue;
                        }
                    } else {
                        m.order = Order::Idle;
                    }
                }
            }
        }
        world.creatures[idx] = m;
    }
}
