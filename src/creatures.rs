//! Rule-driven creatures (skeletons and the like). No model calls: they follow
//! standing orders given by characters.

use crate::actions;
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
const WILD_FLOOR: f32 = 10.0;
/// At most this many wild creatures live at a place.
const WILD_PER_PLACE: usize = 3;
/// Chance an hour that a dangerous creature falls on someone at its place.
const AMBUSH: f64 = 0.08;
/// Chance a day that a beast moves into a place that has none. At 1.0 the
/// quarry, lake, crossroads and barrow always held one and killing it bought
/// a single night's peace (balance study, docs/research/balance.md).
const LAIR: f64 = 0.3;
/// Chance a day that a pack sets off for the nearest settlement.
const PACK_RAID: f64 = 0.25;
/// Hour a pack sets off for a settlement.
const DUSK: u64 = 17;

/// The characters of a faction at a place and not on the road: they fight
/// a beast together.
pub fn band(world: &World, faction: &str, place: &str) -> Vec<String> {
    world.characters.values().filter(|c| c.alive && c.place == place && c.faction == faction && !actions::travelling(c)).map(|c| c.id.clone()).collect()
}

pub fn band_strength(world: &World, band: &[String]) -> i32 {
    band.iter().map(|b| actions::strength(&world.characters[b])).sum()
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

/// `cid` and their band fight wild creature `mid`, hunting it or set upon by it.
pub fn fight_wild(world: &mut World, content: &Content, mid: u64, cid: &str, ambush: bool, log: &mut Log) {
    let mut rng = rand::thread_rng();
    let Some(m) = world.creatures.iter().find(|m| m.id == mid).cloned() else { return };
    let def = &content.wild[&m.kind];
    let me = world.characters[cid].name.clone();
    let band = band(world, &world.characters[cid].faction, &m.place);
    let ours = band_strength(world, &band) + rng.gen_range(1..=20);
    let theirs = def.strength + rng.gen_range(1..=20);
    for b in &band {
        actions::practice(world.characters.get_mut(b).unwrap(), "combat", def.strength as f32 / 4.0);
    }
    let others: Vec<String> = band.iter().filter(|b| *b != cid).map(|b| world.char_name(b)).collect();
    let with = if others.is_empty() { String::new() } else { format!(" (with {})", others.join(", ")) };
    let here = world.place_name(&m.place);
    let actors: Vec<&str> = band.iter().map(|b| b.as_str()).collect();
    let text = if ours >= theirs {
        world.creatures.retain(|x| x.id != mid);
        actions::char_give(world.characters.get_mut(cid).unwrap(), &def.loot);
        let loot = content.bag_text(&def.loot);
        if ambush {
            format!("A {} falls on {me}{with} at {here} and dies for it. {me} takes {loot}.", def.name)
        } else {
            format!("{me}{with} kills a {} at {here} and takes {loot}.", def.name)
        }
    } else if def.aggressive || def.strength >= 8 {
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
    world.creatures.retain(|x| !pack.iter().any(|p| p.id == x.id));
    let kin = |x: &Creature| world.creature_kinds.get(&x.kind).map_or(3, |k| k.strength);
    let defenders = band(world, fid, place);
    let def = band_strength(world, &defenders)
        + world.creatures.iter().filter(|x| x.place == place && x.heading.is_none() && x.faction.as_deref() == Some(fid)).map(kin).sum::<i32>()
        + world.defense_at(place, content) * 3
        + rng.gen_range(1..=20);
    let atk = pack.iter().map(|x| content.wild[&x.kind].strength).sum::<i32>() + rng.gen_range(1..=20);
    let names = pack.iter().map(|x| content.wild[&x.kind].name.clone()).collect::<Vec<_>>().join(", ");
    let fname = world.factions[fid].name.clone();
    let actors: Vec<&str> = defenders.iter().map(|b| b.as_str()).collect();
    let text = if def >= atk {
        // Into the stockpile: nobody can pick things up from the ground, so
        // a wight's coins lay unclaimed at the Crossroads (w1, day 95).
        let mut loot = Bag::new();
        for x in &pack {
            for (k, v) in &content.wild[&x.kind].loot {
                bag_add(&mut loot, k, *v);
            }
        }
        let f = world.factions.get_mut(fid).unwrap();
        for (k, v) in &loot {
            if k == COINS { f.treasury += v } else { bag_add(&mut f.stockpile, k, *v) }
        }
        for b in &defenders {
            actions::practice(world.characters.get_mut(b).unwrap(), "combat", 2.0);
        }
        format!("Beasts from the wilds ({names}) fall on {} and are slain, leaving {} for the settlement's stores.", world.place_name(place), actions::bag_text_coins(content, &loot))
    } else {
        let f = &world.factions[fid];
        let food: Bag = f.stockpile.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.kind.contains("food"))).map(|(k, v)| (k.clone(), *v)).collect();
        // Beasts take only food; with none in store they leave empty-mouthed.
        let lost = actions::steal(world, fid, &food, (4 * pack.len() as u32).min(food.values().sum()));
        if let Some(v) = defenders.choose(&mut rng) {
            maul(world, content, v, 15.0, "beasts from the wilds", log);
        }
        format!("Beasts from the wilds ({names}) break into {}, carry off {} and slink back to the wilds.", world.place_name(place), content.bag_text(&lost))
    };
    log.push_data(tick, "combat", Some(place), &actors, format!("{text} ({fname})"), serde_json::json!({"news_for": fid}));
}

/// Dawn in the wilds: beasts breed where there are few, and now and then a
/// pack sets off for the nearest settlement.
pub fn daily(world: &mut World, content: &Content, log: &mut Log) {
    let mut rng = rand::thread_rng();
    let homes: Vec<(String, String)> = world.factions.iter().map(|(k, f)| (f.home.clone(), k.clone())).collect();
    let wilds: Vec<String> = world.places.iter().filter(|(id, p)| !p.hidden && !homes.iter().any(|(h, _)| h == *id)).map(|(id, _)| id.clone()).collect();
    for pid in &wilds {
        if world.creatures.iter().filter(|m| m.faction.is_none() && &m.place == pid).count() >= WILD_PER_PLACE {
            continue;
        }
        // One dangerous creature a place at most, so gathering is not a brawl,
        // and a cleared lair stays quiet for a few days.
        let fierce = world.creatures.iter().any(|m| m.faction.is_none() && &m.place == pid && content.wild.get(&m.kind).is_some_and(|d| d.aggressive));
        let lair = !fierce && rng.gen_bool(LAIR);
        let kind = &world.places[pid].kind;
        let kinds: Vec<&String> = content.wild.iter().filter(|(_, d)| d.haunts.contains(kind) && (lair || !d.aggressive)).map(|(k, _)| k).collect();
        if let Some(k) = kinds.choose(&mut rng) {
            let id = world.new_id();
            world.creatures.push(Creature { id, kind: (*k).clone(), faction: None, place: pid.clone(), order: Order::Idle, carrying: Bag::new(), health: 30.0, busy_until: 0, heading: None });
        }
    }
    if !rng.gen_bool(PACK_RAID) {
        return;
    }
    let dangerous = |m: &Creature| m.faction.is_none() && m.heading.is_none() && content.wild.get(&m.kind).is_some_and(|d| d.aggressive);
    let lairs: Vec<(String, String, String, u64)> = wilds
        .iter()
        .filter(|p| world.creatures.iter().any(|m| dangerous(m) && &m.place == *p))
        .filter_map(|p| homes.iter().filter_map(|(h, f)| world.route(p, h).map(|(t, _)| (p.clone(), h.clone(), f.clone(), t))).filter(|x| x.3 <= 8).min_by_key(|x| x.3))
        .collect();
    let Some((lair, home, fid, hours)) = lairs.choose(&mut rng).cloned() else { return };
    let tick = world.tick;
    // They set off at dusk and arrive when people are home and awake; at
    // midnight arrival everyone slept through the warning (balance study).
    let at = tick + DUSK + hours.max(1);
    for m in world.creatures.iter_mut().filter(|m| dangerous(m) && m.place == lair) {
        m.busy_until = at;
        m.heading = Some(home.clone());
    }
    log.push_data(tick, "beasts", Some(&lair), &[], format!("Beasts stir at {}: tonight around {}:00 they will come for {}.", world.place_name(&lair), hour_of(at), world.place_name(&home)), serde_json::json!({"news_for": fid}));
}

pub fn step(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    let mut rng = rand::thread_rng();
    let ids: Vec<u64> = world.creatures.iter().map(|m| m.id).collect();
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
                if !def.aggressive {
                    continue;
                }
                if let Some(fid) = world.factions.iter().find(|(_, f)| f.home == place).map(|(k, _)| k.clone()) {
                    beasts_attack(world, content, &fid, &place, log);
                } else if rng.gen_bool(AMBUSH) {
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
        if loaded > 0 && (loaded >= carry || matches!(m.order, Order::Raid { .. } | Order::Idle | Order::Guard)) {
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
                    }
                }
            }
            Order::Gather { place, item } => {
                // Minions stop when the stockpile already holds plenty; the leader re-tasks them.
                let enough = m.faction.as_ref().and_then(|f| world.factions.get(f).map(|d| (f, d))).is_some_and(|(fid, f)| {
                    f.stockpile.get(&item).copied().unwrap_or(0) >= STOCK_ENOUGH || world.stock_held(fid, content) >= world.stock_capacity(fid, content)
                });
                if enough {
                    m.order = Order::Idle;
                    log.push(tick, "minion_idle", Some(&m.place), &[], format!("A {} of {} stops gathering {item}: the stockpile holds plenty.", m.kind, m.faction.as_deref().and_then(|f| world.factions.get(f)).map_or(String::new(), |f| f.name.clone())));
                } else if m.place != place {
                    travel(world, &mut m, &place);
                } else if let Some(r) = world.places.get_mut(&place).and_then(|p| p.resources.iter_mut().find(|r| r.def.item == item)) {
                    let rate = kind.as_ref().map_or(0.5, |k| k.gather_rate) / r.def.hours_per_unit;
                    let got = if rng.gen_bool((rate.fract() as f64).clamp(0.0, 1.0)) { rate.ceil() } else { rate.floor() } as u32;
                    let got = got.min(r.def.stock.floor() as u32);
                    r.def.stock -= got as f32;
                    bag_add(&mut m.carrying, &item, got);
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
                        let defenders: i32 = world
                            .characters
                            .values()
                            .filter(|c| c.alive && c.place == place && c.faction == fid && !actions::travelling(c))
                            .map(actions::strength)
                            .sum::<i32>()
                            + world.creatures.iter().filter(|x| x.place == place && x.heading.is_none() && x.faction.as_deref() == Some(&fid)).map(kin).sum::<i32>()
                            + world.defense_at(&place, content) * 3;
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
                            log.push_data(tick, "raid", Some(&place), &[], format!("A raiding {} is beaten back at {} and crumbles to dust.", m.kind, fname), serde_json::json!({"news_for": m.faction}));
                            world.creatures.remove(idx);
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
