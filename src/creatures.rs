//! Rule-driven creatures (skeletons and the like). No model calls: they follow
//! standing orders given by characters.

use crate::actions;
use std::collections::BTreeMap;
use crate::combat;
use crate::content::{Bag, Content};
use crate::events::Log;
use crate::state::*;
use rand::seq::SliceRandom;
use rand::Rng;

/// What a store holds of a good before characters are told it has enough of it (hints, a mill's
/// grinding). Minions gather on past it (the user, Nov 16 2026: Velora's five sent for wood stopped
/// at 30 and she had to find them other work; "I want resources gathered").
pub const STOCK_ENOUGH: u32 = 30;

/// Whether a people's stockpile has no room for an item: it is full, and no site of theirs at home
/// still wants it, for that draws the store (Petra's sellswords stopped while the Crossroads quarter
/// wanted 2949 stone, w1 session 162; Stellari's quarrymen stood idle at a full store while the
/// League's forge wanted 193 stone, session 1548). A drawn good (well water) takes no room, so it is
/// enough at STOCK_ENOUGH: the Brotherhood's hands went to draw water over 3,917 held (Nov 16 2026).
pub fn no_room(world: &World, content: &Content, fid: &str, item: &str) -> bool {
    world.factions.get(fid).is_some_and(|f| {
        let wanted = world.places[&f.home].sites.iter().any(|s| s.faction.as_deref() == Some(fid) && s.needed.contains_key(item));
        let held = f.stockpile.get(item).copied().unwrap_or(0);
        let enough = (content.items.get(item).is_some_and(|d| d.drawn) && held >= STOCK_ENOUGH) || f.hold.get(item).is_some_and(|n| held >= *n);
        !wanted && (enough || world.stock_held(fid, content) >= world.stock_capacity(fid, content))
    })
}

/// How far from where it stands an idle labourer goes to gather on the open land.
const WORK_REACH: u64 = 8;

/// Hands a production building takes a level.
pub const JOBS: usize = 2;

/// What a people's works at a place must hold between them before an idle hand goes there: one unit
/// called a hand, and skeletons went 57 times to the Necropolis ossuaries, 50 times found them spent
/// and went on, one bone a trip, the store holding 43-61 (the bug hunt, Nov 20 2026).
const WORKS_TRIP: f32 = 5.0;

/// What a minion may take: its own people's works or one open to all for free, and land not held
/// from it, as a character standing there is offered. The Pact's sellswords went on to the League's
/// closed harbour booms at Isola Ardente for plank (the bug hunt, Nov 20 2026).
fn may_take(world: &World, m: &Creature, place: &str, r: &Resource) -> bool {
    let f = m.faction.as_deref();
    let open = r.building.and_then(|id| world.places[place].buildings.iter().find(|b| b.id == id)).is_none_or(|b| f.is_some() && b.faction.as_deref() == f || b.fee == 0 && b.rule != "people" && b.rule != "owner");
    open && (!r.def.held || {
        let rulers = world.rulers(place);
        rulers.is_empty() || f.is_some_and(|f| rulers.iter().any(|x| *x == f || world.factions[*x].allies.iter().any(|a| a == f)))
    })
}

/// Where an idle labourer of a people goes to work. The engine sets its people's labourers to work
/// (the user, Nov 8 2026: no agent should keep ordering them; in w1 five of nine quarrymen and hired
/// hands stood idle at home). What the voice marks more of comes first, less of never; then its own
/// works (an iron mine, a coppice, a farm: faster than the bare land, two hands a level), then the
/// open land within WORK_REACH (anywhere for a good marked more), its own people's or no one's. Among
/// those, the good the fewest of its hands gather, then what the store holds least of, then the
/// nearest: hands set free at once all went after the same good, the store not changing till the
/// first came back, and ten goods marked more each get a hand before any gets two (the user, Nov 18 2026).
fn find_work(world: &World, content: &Content, m: &Creature, kind: Option<&crate::content::CreatureDef>) -> Option<(String, String)> {
    let f = m.faction.as_deref()?;
    let k = kind.filter(|k| k.gathers.is_some() && k.gather_rate > 0.0)?;
    let fac = &world.factions[f];
    let far = world.distances(&m.place, guide(m));
    let mut on: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let mut on_good: BTreeMap<&str, usize> = BTreeMap::new();
    for o in world.creatures.iter().filter(|o| o.id != m.id && o.faction.as_deref() == Some(f)) {
        if let Order::Gather { place, item, .. } = &o.order {
            *on.entry((place.as_str(), item.as_str())).or_default() += 1;
            *on_good.entry(item.as_str()).or_default() += 1;
        }
    }
    let mut best: Option<((i8, bool, usize, u32, u64), String, String)> = None;
    for (pid, p) in &world.places {
        let Some(h) = far.get(pid).copied().or((pid == &m.place).then_some(0)) else { continue };
        let theirs = p.owner.as_deref().is_some_and(|o| o != f);
        let own = |r: &Resource| r.building.is_some_and(|id| p.buildings.iter().any(|b| b.id == id && b.faction.as_deref() == Some(f)));
        for r in p.resources.iter().filter(|r| k.can_gather(&r.def.skill)) {
            let item = r.def.item.as_str();
            let want = fac.produce.get(item).copied().unwrap_or(0);
            if want < 0 || !content.items.contains_key(item) {
                continue;
            }
            let works = match r.building.and_then(|id| p.buildings.iter().find(|b| b.id == id)) {
                Some(b) if b.faction.as_deref() == Some(f) && r.def.stock >= 1.0 && {
                    let all = p.resources.iter().filter(|x| x.def.item == item && own(x) && k.can_gather(&x.def.skill));
                    let (stock, max) = all.fold((0.0, 0.0), |(s, m), x| (s + x.def.stock.floor(), m + x.def.max));
                    stock >= WORKS_TRIP.min(max)
                } && on.get(&(pid.as_str(), item)).copied().unwrap_or(0) < JOBS * b.level.max(1) as usize => true,
                // Ten apiece for those already going, as a spent source's hands split (below): the League's
                // eleven hounds went as one to Whale Road Skerry's 10 seal meat, all found it spent, came
                // home idle, and went again when it grew back (21 times in session 2356).
                None if !theirs && r.def.stock >= 10.0 * (on.get(&(pid.as_str(), item)).copied().unwrap_or(0) + 1) as f32 && (want > 0 || h <= WORK_REACH) => false,
                _ => continue,
            };
            let key = (-want, !works, on_good.get(item).copied().unwrap_or(0), fac.stockpile.get(item).copied().unwrap_or(0), h);
            if best.as_ref().is_none_or(|(b, ..)| key < *b) && !no_room(world, content, f, item) {
                best = Some((key, pid.clone(), item.to_string()));
            }
        }
    }
    best.map(|(_, p, i)| (p, i))
}

/// A people's hands as its voice's Workers panel shows them (the user, Nov 16 2026: a window to
/// steer the workers, so they do not just vanish): what its labourers can gather and which they
/// take next, what each kind costs and how long the store keeps it, and who leaves at dawn.
pub fn work_view(world: &World, content: &Content, fid: &str) -> serde_json::Value {
    use serde_json::json;
    let Some(f) = world.factions.get(fid) else { return json!({}) };
    let mine: Vec<&Creature> = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid)).collect();
    let kinds: Vec<&crate::content::CreatureDef> = mine.iter().filter_map(|m| world.creature_kinds.get(&m.kind)).filter(|k| k.gathers.is_some() && k.gather_rate > 0.0).collect();
    // What they could gather: its works anywhere, the open land within reach of home; nearest of each.
    let far = world.distances(&f.home, fid);
    let mut at: BTreeMap<String, (bool, u64, String)> = BTreeMap::new();
    for (pid, p) in &world.places {
        let Some(h) = far.get(pid).copied().or((pid == &f.home).then_some(0)) else { continue };
        for r in p.resources.iter().filter(|r| r.def.stock >= 1.0 && kinds.iter().any(|k| k.can_gather(&r.def.skill))) {
            let works = r.building.and_then(|id| p.buildings.iter().find(|b| b.id == id)).is_some_and(|b| b.faction.as_deref() == Some(fid));
            let wanted = f.produce.get(&r.def.item).is_some_and(|w| *w > 0) || mine.iter().any(|m| matches!(&m.order, Order::Gather { item, .. } if *item == r.def.item));
            if !works && (r.building.is_some() || (h > WORK_REACH && !wanted) || p.owner.as_deref().is_some_and(|o| o != fid)) {
                continue;
            }
            let e = at.entry(r.def.item.clone()).or_insert((works, h, p.name.clone()));
            if (!works, h) < (!e.0, e.1) {
                *e = (works, h, p.name.clone());
            }
        }
    }
    let hands = |item: &str| mine.iter().filter(|m| matches!(&m.order, Order::Gather { item: i, .. } if i == item)).count();
    let mut gather: Vec<(i8, bool, usize, u32, serde_json::Value)> = at.into_iter().map(|(item, (works, h, place))| {
        let want = f.produce.get(&item).copied().unwrap_or(0);
        let held = f.stockpile.get(&item).copied().unwrap_or(0);
        let full = no_room(world, content, fid, &item);
        (-want, !works, hands(&item), held, json!({"item": item, "held": held, "want": want, "hold": f.hold.get(&item), "works": works, "at": place, "hours": h, "hands": hands(&item), "full": full}))
    }).collect();
    // In the order find_work takes them: marked more, its works, fewest hands, least held.
    gather.sort_by(|a, b| (a.0, a.1, a.2, a.3).cmp(&(b.0, b.1, b.2, b.3)));
    // Each kind's keep a day and the days its people's stores and treasury bear it (masters pay first).
    let mut by_kind: BTreeMap<&str, u32> = BTreeMap::new();
    for m in &mine {
        *by_kind.entry(m.kind.as_str()).or_default() += 1;
    }
    let mut leaves: Vec<String> = vec![];
    let (coins, purse) = (coin_keep(world, fid), keep_purse(world, fid, ""));
    let keep: Vec<serde_json::Value> = by_kind.iter().map(|(kind, n)| {
        let options = world.upkeeps_of(fid, kind);
        let days = options.iter().filter(|b| !b.is_empty()).map(|b| b.iter().map(|(k, v)| {
            let have = if k == COINS { purse } else { f.stockpile.get(k).copied().unwrap_or(0) };
            have / (v * n).max(1)
        }).min().unwrap_or(u32::MAX)).max();
        if days == Some(0) {
            leaves.push(format!("a {kind} goes unpaid and leaves at dawn, unless its master carries its keep ({}); then one a dawn, the newest first", options.iter().map(|b| actions::bag_text_coins(content, b)).collect::<Vec<_>>().join(" or ")));
        }
        json!({"kind": kind, "n": n, "keep": options.iter().map(|b| actions::bag_text_coins(content, b)).collect::<Vec<_>>(), "days": days})
    }).collect();
    if coins > 0 && purse < RESERVE_DAYS * coins {
        let newest = mine.iter().filter(|m| world.upkeep_of(fid, &m.kind).contains_key(COINS)).max_by_key(|m| m.id);
        leaves.push(format!("the newest hired{} leaves at dawn: its people keep {coins} coins a day of hired hands and must hold a month of it ({}), but hold {purse}; one leaves each dawn until they do", newest.map_or(String::new(), |m| format!(" ({} #{})", m.kind, m.id)), RESERVE_DAYS * coins));
    }
    let (count, lodging) = (world.minion_count(fid), world.minion_capacity(fid, content));
    if count > lodging {
        leaves.push(format!("{} crumble or walk off at dawn, the idle first: your buildings lodge only {lodging}", count - lodging));
    }
    let hold = if coins > 0 { Some(purse / coins) } else { None };
    json!({"gather": gather.into_iter().map(|g| g.4).collect::<Vec<_>>(), "keep": keep, "coins_a_day": coins, "purse": purse, "coin_days": hold, "reserve_days": RESERVE_DAYS, "count": count, "lodging": lodging, "leaves": leaves, "reach": WORK_REACH})
}

/// Whose knowledge of hidden ways a creature goes by: its master's, else its people's; a beast knows none.
fn guide(m: &Creature) -> &str {
    m.owner.as_deref().or(m.faction.as_deref()).unwrap_or("")
}

fn travel(world: &World, m: &mut Creature, to: &str) {
    if let Some((h, _)) = world.route(&m.place, to, guide(m)) {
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
/// Chance a dawn that a bounty hunter comes after the most wanted head.
const HUNTER_COMES: f64 = 0.15;
/// Chance a day that two or more of a herd at a place gain one more.
const BREED: f64 = 0.25;
/// Chance a day that a predator with prey beside it kills one.
const PREY: f64 = 0.3;
/// Chance a day that game appears at an empty place from nothing (else it wanders in or breeds).
const SEED: f64 = 0.1;
/// Chance an hour that a wild creature moves on to a neighbouring place.
const WANDER: f64 = 0.03;
/// Chance an hour that a raiding band moves on; bands roam more.
const ROAM: f64 = 0.06;
/// Raiders in the whole valley at most (two or three bands).
const RAIDERS: usize = 8;
/// Chance an hour that minions holding a place fall on an enemy there.
const HOLD_AMBUSH: f64 = 0.25;

/// The characters of a faction at a place, awake, free and not on the road: they fight
/// a beast together.
pub fn band(world: &World, faction: &str, place: &str) -> Vec<String> {
    // Not the asleep, the senseless, the gaoled or the bound: Mordekai, lying senseless, was robbed
    // again in every fight his people had beside him, and sleeping brothers were dragged into raids.
    world.characters.values()
        .filter(|c| c.place == place && c.faction == faction && !actions::travelling(c) && !crate::wyrm::is(c) && actions::able(world, c))
        .map(|c| c.id.clone()).collect()
}

/// Who stands when a people's home is raided: its own able folk there and, at its home, its
/// allies' (the user, Nov 16 2026: an alliance meant nothing in peace while all stood at 100).
pub fn home_guard(world: &World, faction: &str, place: &str) -> Vec<String> {
    let allies = world.factions.get(faction).filter(|f| f.home == place).map_or(&[][..], |f| &f.allies[..]);
    allies.iter().fold(band(world, faction, place), |mut all, a| { all.extend(band(world, a, place)); all })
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

/// The gear a kill turns up: each of its kind's drops on its own roll.
pub fn roll_drops(content: &Content, kind: &str, rng: &mut impl Rng) -> Bag {
    content.wild[kind].drops.iter().filter(|(_, p)| rng.gen_range(0..100) < **p).map(|(k, _)| (k.clone(), 1)).collect()
}

/// What may turn up on a kill, for the fight option: "; maybe mail coat 10%, dagger 25%".
pub fn drops_text(content: &Content, kind: &str) -> String {
    let w = &content.wild[kind];
    let mut d: Vec<String> = w.drops.iter().map(|(k, p)| format!("{} {p}%", content.item_name(k))).collect();
    // A beast of renown always leaves a piece of magic gear (actions::spoils_gear).
    if w.glory > 0 {
        d.push("magic gear 100%".into());
    }
    if d.is_empty() {
        return String::new();
    }
    format!("; maybe {}", d.join(", "))
}

/// Days of its minions' coins a people keeps in hand: past that, the newest hired leaves.
pub const RESERVE_DAYS: u32 = 30;

/// The coins a people's minions take a day, all told.
pub fn coin_keep(world: &World, fid: &str) -> u32 {
    world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid) && m.post == 0).map(|m| world.upkeep_of(fid, &m.kind).get(COINS).copied().unwrap_or(0)).sum()
}

/// The coins a people's treasury and its minions' masters (and `hirer`) hold toward their keep.
pub fn keep_purse(world: &World, fid: &str, hirer: &str) -> u32 {
    let masters: std::collections::BTreeSet<&str> = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid)).filter_map(|m| m.owner.as_deref()).chain([hirer]).collect();
    world.factions.get(fid).map_or(0, |f| f.treasury) + masters.iter().filter_map(|o| world.characters.get(*o)).filter(|c| c.alive).map(|c| c.coins).sum::<u32>()
}

/// The coins a people must hold to pay out `spend` and keep a month of its minions' coins with one more of `kind`.
pub fn one_more_needs(world: &World, fid: &str, kind: &str, spend: u32) -> u32 {
    let base = world.creature_kinds.get(kind).and_then(|d| d.upkeep.get(COINS)).copied().unwrap_or(0);
    let n = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid) && m.kind == kind && m.post == 0).count() as u32;
    let keep = coin_keep(world, fid) - n * world.keep_for(fid, base, n) + (n + 1) * world.keep_for(fid, base, n + 1);
    spend + RESERVE_DAYS * keep
}

/// Whether a people could keep a month of its minions' coins with one more of `kind`, `spend` paid out first.
pub fn keeps_one_more(world: &World, fid: &str, kind: &str, hirer: &str, spend: u32) -> bool {
    keep_purse(world, fid, hirer) >= one_more_needs(world, fid, kind, spend)
}

/// At dawn each people's war works set what its minions' keep is cut by, how much stronger they
/// fight and whether it besieges at half the roads (the war path's ladder, Ossi Nov 30 2026).
pub fn war_works(world: &mut World, content: &Content) {
    for f in world.factions.values_mut() {
        (f.keep_cut, f.drills, f.besieges) = (0, 0, false);
    }
    let works: Vec<(String, u32, u32, bool)> = world.places.values().flat_map(|p| p.buildings.iter())
        .filter_map(|b| Some((b.faction.clone()?, content.buildings.get(&b.kind)?, b.level)))
        .filter(|(_, d, _)| d.keep_cut > 0 || d.drills > 0 || d.besieges)
        .map(|(fid, d, lvl)| (fid, d.keep_cut * lvl, d.drills * lvl, d.besieges)).collect();
    for fid in world.factions.keys().cloned().collect::<Vec<_>>() {
        if !crate::state::founded_with(world, &fid, "holy_war").is_empty() {
            world.factions.get_mut(&fid).unwrap().drills += 10;
        }
    }
    for (fid, cut, drills, besieges) in works {
        if let Some(f) = world.factions.get_mut(&fid) {
            f.keep_cut += cut;
            f.drills += drills;
            f.besieges |= besieges;
        }
    }
}

/// At dawn each building with a `garrison` musters one more of each kind it lacks at its place, on
/// no wage; one whose building has fallen or changed hands goes home to its own fields.
pub fn garrisons(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    // One of a kind a place: a full keep may have a second laid beside it (as eight pyramids stood at
    // the Necropolis), and walls do not muster twice.
    let mut seen = std::collections::BTreeSet::new();
    let posts: BTreeMap<u64, (String, String, String, Bag)> = world.places.iter().flat_map(|(pid, p)| p.buildings.iter().map(move |b| (pid, b)))
        .filter(|(pid, b)| seen.insert(((*pid).clone(), b.kind.clone())))
        .filter_map(|(pid, b)| { let d = content.buildings.get(&b.kind).filter(|d| !d.garrison.is_empty())?; Some((b.id, (b.faction.clone()?, pid.clone(), d.name.clone(), d.garrison.iter().map(|(k, n)| (k.clone(), n * b.level.max(1))).collect()))) })
        .collect();
    world.creatures.retain(|m| m.post == 0 || posts.get(&m.post).is_some_and(|p| m.faction.as_deref() == Some(p.0.as_str())));
    for (id, (fid, place, name, want)) in posts {
        for (kind, n) in want {
            if world.creatures.iter().filter(|m| m.post == id && m.kind == kind).count() as u32 >= n {
                continue;
            }
            let nid = world.new_id();
            let order = if world.factions[&fid].home == place { Order::Guard } else { Order::Hold { place: place.clone() } };
            world.creatures.push(Creature { order, post: id, ..Creature::new(nid, &kind, Some(&fid), &place) });
            let text = format!("A {} takes up its post in the {} of {} at {}, kept by its walls.", world.kind_name(&kind), name, world.factions[&fid].name, world.place_name(&place));
            log.push_data(tick, "garrison", Some(&place), &[], text, serde_json::json!({"news_for": fid}));
        }
    }
}

/// At dawn hired and sworn minions take their keep from whoever commands them,
/// or else from their people's stores; unpaid, the newest of a people leaves, one a dawn (the
/// dead took no keep till Oct 26 2026, and Vel's fifteen would all have crumbled at once). They served for
/// nothing once paid for, and Raivo kept seven at Old Barrow for months (w1).
/// A people whose treasury and masters' purses do not hold a month of its minions' coins lets
/// the newest go, one a dawn, so a force shrinks to what its income bears and never empties
/// the treasury.
pub fn upkeep(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    for fid in world.factions.keys().cloned().collect::<Vec<_>>() {
        let mine: Vec<&Creature> = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(&fid) && m.post == 0).collect();
        let coins = coin_keep(world, &fid);
        let purse = keep_purse(world, &fid, "");
        let newest = mine.iter().filter(|m| world.upkeep_of(&fid, &m.kind).contains_key(COINS)).map(|m| m.id).max();
        if let Some(id) = newest.filter(|_| purse < RESERVE_DAYS * coins) {
            let m = world.creatures.iter().find(|m| m.id == id).unwrap().clone();
            let text = format!("A {} of {} leaves: its people keep {} coins a day of hired hands and hold less than a month of it ({purse} coins); each costs more the more are kept.", world.kind_name(&m.kind), world.factions[&fid].name, coins);
            log.push_data(tick, "leave", Some(&m.place), &[], text, serde_json::json!({"news_for": fid}));
            fall(world, id);
        }
    }
    let costs: BTreeMap<(String, String), Vec<Bag>> = world.creatures.iter().filter_map(|m| m.faction.clone().map(|f| (f, m.kind.clone()))).map(|(f, k)| { let b = world.upkeeps_of(&f, &k); ((f, k), b) }).collect();
    let mut kept: BTreeMap<(String, String, Option<String>), (u32, Bag)> = BTreeMap::new();
    let mut unpaid: BTreeMap<String, (u64, Option<String>, String, Bag)> = BTreeMap::new();
    for m in world.creatures.clone().into_iter().filter(|m| m.post == 0) {
        let Some(fid) = m.faction.clone() else { continue };
        let options = costs.get(&(fid.clone(), m.kind.clone())).cloned().unwrap_or_default();
        if options.first().is_none_or(|b| b.is_empty()) {
            continue;
        }
        let owner = m.owner.clone().filter(|o| world.characters.get(o).is_some_and(|c| c.alive));
        // The keep paid: goods before
        // bare coins, so a sellsword drinks a beekeeper's mead where there is one (Nov 14 2026).
        let wage = |b: &&Bag| b.keys().all(|k| k == COINS);
        let order: Vec<&Bag> = options.iter().filter(|b| !wage(b)).chain(options.iter().filter(wage)).collect();
        let stored = world.factions.get(&fid).and_then(|f| order.iter().copied().find(|b| {
            let goods: Bag = b.iter().filter(|(k, _)| *k != COINS).map(|(k, v)| (k.clone(), *v)).collect();
            f.treasury >= b.get(COINS).copied().unwrap_or(0) && bag_has(&f.stockpile, &goods)
        }));
        // Hands that work for the people's store are kept by its treasury first, their master paying
        // only what it lacks, and in coins, never the bread in their pack: Velora's 5 hired hands and
        // 2 quarrymen gathered for the Brotherhood's store while she paid 80,308 coins and 777 bread
        // of their keep in 2,350 days, starving 36 times, its treasury untouched at 4,354 (Dec 2026).
        // A beast one tamed and the dead one raised stay their master's own.
        let personal = content.wild.values().filter_map(|d| d.tame.as_ref()).any(|t| t.into == m.kind)
            || content.recipes.values().any(|r| r.skill == "necromancy" && r.creature.as_deref() == Some(m.kind.as_str()));
        let common = !personal && stored.is_some();
        let carried = owner.as_ref().filter(|_| !common).and_then(|o| order.iter().copied().find(|b| (personal || wage(b)) && actions::char_has(&world.characters[o], b)));
        // Raivo's tamed bear left unfed at dawn while his home at Ashford held 4 jerky (session 858):
        // the master's home pays as if carried, as it does for crafts and gifts.
        let homed = owner.as_ref().filter(|_| carried.is_none() && !common).and_then(|o| actions::home_of(world, content, o)).and_then(|(pid, h)| {
            order.iter().copied().find(|b| bag_has(&h.stash, b)).map(|b| (pid.to_string(), h.id, b))
        });
        let cost = carried.or(homed.as_ref().map(|h| h.2)).or(stored).unwrap_or(&options[0]).clone();
        let by_master = match &homed {
            _ if carried.is_some() => actions::char_take(world.characters.get_mut(owner.as_ref().unwrap()).unwrap(), &cost),
            Some((pid, hid, _)) => {
                let h = world.places.get_mut(pid).unwrap().buildings.iter_mut().find(|b| b.id == *hid).unwrap();
                cost.iter().all(|(k, v)| bag_take(&mut h.stash, k, *v))
            }
            None => false,
        };
        let payer = if by_master {
            // Who feeds a beast they tamed learns its ways: husbandry rose only by taming tries.
            if content.wild.values().filter_map(|d| d.tame.as_ref()).any(|t| t.into == m.kind) {
                actions::practice(tick, world.characters.get_mut(owner.as_ref().unwrap()).unwrap(), "husbandry", 1.0);
            }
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
                if f.name.starts_with("The ") { format!("{} stores", f.name) } else { format!("the {} stores", f.name) }
            })
        };
        match payer {
            Some(p) => {
                // Who keeps the dead they raised learns the art: necromancy rose only by rites, and
                // Nagash, keeping ten skeletons, learnt 37 hours in 76 days (Oct 27 2026).
                if let Some(o) = &owner {
                    if content.recipes.values().any(|r| r.skill == "necromancy" && r.creature.as_deref() == Some(m.kind.as_str())) {
                        actions::practice(tick, world.characters.get_mut(o).unwrap(), "necromancy", 0.5);
                    }
                }
                let e = kept.entry((p, m.kind.clone(), owner)).or_default();
                e.0 += 1;
                for (k, v) in &cost {
                    bag_add(&mut e.1, k, *v);
                }
            }
            None => {
                if unpaid.get(&fid).is_none_or(|u| u.0 < m.id) {
                    unpaid.insert(fid, (m.id, owner, m.place.clone(), cost));
                }
            }
        }
    }
    for (fid, (id, owner, place, cost)) in unpaid {
        let kind = world.creatures.iter().find(|m| m.id == id).map_or(String::new(), |m| m.kind.clone());
        let whose = owner.as_ref().map(|o| world.char_name(o)).unwrap_or_else(|| world.factions[&fid].name.clone());
        let actors: Vec<&str> = owner.iter().map(String::as_str).collect();
        let keep = actions::bag_text_coins(content, &cost);
        // A tamed beast unfed runs wild where it stands, to be tamed again or slain: the Pact's
        // wyrmling hatched at Bloodbriar with 2 of its 3 raw meat in store and was gone from the
        // valley at the dawn six hours on, ten dawns of charcoal and every plot on the egg for nothing (session 1640).
        if let Some((wild, d)) = content.wild.iter().find(|(_, d)| d.tame.as_ref().is_some_and(|t| t.into == kind)) {
            let bait = actions::bag_text_coins(content, &d.tame.as_ref().unwrap().bait);
            log.push(tick, "leave", Some(&place), &actors, format!("{whose}'s {} #{id} goes unpaid ({keep} a day) and runs wild at {}, to be tamed again with {bait} or slain.", world.kind_name(&kind), world.place_name(&place)));
            let m = world.creatures.iter_mut().find(|m| m.id == id).unwrap();
            let carried = std::mem::take(&mut m.carrying);
            *m = Creature { health: m.health, ..Creature::new(id, wild, None, &place) };
            let ground = &mut world.places.get_mut(&place).unwrap().ground;
            for (k, v) in &carried {
                bag_add(ground, k, *v);
            }
            continue;
        }
        log.push(tick, "leave", Some(&place), &actors, format!("{whose}'s {} #{id} goes unpaid ({keep} a day) and leaves; another will each dawn its keep is short.", world.kind_name(&kind)));
        // What it carried stays on the ground, as with one that falls: it went with it (Oct 29 2026).
        let m = world.creatures.iter_mut().find(|m| m.id == id).unwrap();
        let carried = std::mem::take(&mut m.carrying);
        world.creatures.retain(|m| m.id != id);
        let ground = &mut world.places.get_mut(&place).unwrap().ground;
        for (k, v) in &carried {
            bag_add(ground, k, *v);
        }
    }
    for ((payer, kind, owner), (n, bag)) in kept {
        let actors: Vec<&str> = owner.iter().map(String::as_str).collect();
        let place = owner.as_ref().map(|o| world.characters[o].place.clone());
        log.push(tick, "upkeep", place.as_deref(), &actors, format!("{payer} keep{} {n} {}: {}.", if payer.ends_with(" stores") { "" } else { "s" }, if n == 1 { world.kind_name(&kind).to_string() } else { crate::combat::many(world.kind_name(&kind)) }, actions::bag_text_coins(content, &bag)));
    }
}

/// `cid` and their band fight wild creature `mid`, hunting it or set upon by it.
/// No one is asked: people run at a quarter of their health.
pub fn fight_wild(world: &mut World, content: &Content, mid: u64, cid: &str, ambush: bool, log: &mut Log) {
    let Some(m) = world.creatures.iter().find(|m| m.id == mid).cloned() else { return };
    // The one set upon fights, asleep or not: the Barrow King fell on sleeping Edda 18 times and
    // each fight was the King alone, as a band leaves sleepers out (review of Oct 23).
    if world.characters[cid].asleep {
        actions::interrupt(world, content, cid, log);
        let c = world.characters.get_mut(cid).unwrap();
        (c.asleep, c.activity) = (false, None);
    }
    let mut ids = band(world, &world.characters[cid].faction, &m.place);
    if !ids.iter().any(|b| b == cid) {
        ids.insert(0, cid.to_string());
    }
    // A band raised against this beast stands together, whatever their peoples.
    if let Some(b) = world.band_of(cid).filter(|b| b.target == format!("creature:{mid}")) {
        let more: Vec<String> = std::iter::once(&b.leader).chain(&b.members).filter(|x| !ids.contains(x) && world.characters.get(*x).is_some_and(|o| o.place == m.place && !actions::travelling(o) && actions::able(world, o))).cloned().collect();
        ids.extend(more);
    }
    let mut fighters: Vec<combat::Fighter> = ids.iter().map(|b| combat::person(&world.characters[b], content, 0, "steady", "rob")).collect();
    fighters.push(combat::creature(world, content, &m, 1));
    combat::hold_seats(world, &mut fighters);
    crate::mood::steel(world, content, &mut fighters);
    let mut fight = combat::Fight::new(fighters);
    fight.ground(world, &m.place);
    fight.run(&mut rand::thread_rng());
    let (me, name, here) = (world.char_name(cid), fight.fighters.last().unwrap().name.clone(), world.place_name(&m.place));
    // A living waylayer's fall names the mantle that would have turned it aside: some 200 such falls in
    // 29 sessions and no march-mantle worn, as none of those fallen on was ever told of it (uptake wake 1831).
    let waits = ambush && m.preys.is_none() && content.wild.get(&m.kind).is_some_and(|d| d.species.is_empty() && !d.bounty && d.seeks.is_none());
    let mantle = if waits { " (a march-mantle carried, sewn by weavers of 20, would have had it pass them by)" } else { "" };
    let opening = if ambush { format!("{} falls on {me} at {here}{mantle}", combat::capital(&combat::a(&name))) } else { format!("{me} goes after {} at {here}", combat::a(&name)) };
    combat::settle(world, content, &fight, &m.place, &opening, log);
}

/// A minion falls: what it carried and its remains lie on the ground where it stood.
/// Cerys broke four skeletons in six hours and Vel had nothing to raise again (lab).
pub fn fall(world: &mut World, mid: u64) {
    let Some(i) = world.creatures.iter().position(|m| m.id == mid) else { return };
    let m = world.creatures.remove(i);
    // A garrison's arms are its walls': one free each dawn must not leave a sword each death.
    let remains = world.creature_kinds.get(&m.kind).filter(|_| m.post == 0).map(|k| k.remains.clone()).unwrap_or_default();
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
        .filter(|m| m.order == Order::Hold { place: place.to_string() } || m.order == Order::Patrol || (home && m.order == Order::Guard))
        .map(|m| m.id)
        .collect()
}

/// How many minions of an enemy people hold `place` and toll whoever of `c`'s side comes there, and
/// whose. Alban kept a stall at Necropolis of Vel and went back to it three times in session 585,
/// beaten and robbed by Vel's six bone knights each time, told nowhere that they held it.
pub fn held_against(world: &World, c: &Character, place: &str) -> Option<(usize, String)> {
    world.factions.iter().filter(|(fid, _)| world.is_hostile(&c.faction, fid)).find_map(|(fid, f)| {
        let n = holders(world, fid, place).len();
        (n > 0).then(|| (n, f.name.clone()))
    })
}

pub fn holders_strength(world: &World, ids: &[u64]) -> i32 {
    world.creatures.iter().filter(|m| ids.contains(&m.id)).map(|m| world.minion_strength(m)).sum()
}

/// Minions holding a place fall on the weakest enemy there, with any of their own
/// people at hand, but only when the fight looks even or better: six skeletons fell on
/// Cerys one by one and were gone in 17 hours (lab). They queue an ambush, fought out
/// in rounds like any fight.
fn hold_fight(world: &mut World, content: &Content, faction: &str, place: &str, log: &mut Log) {
    let ids = holders(world, faction, place);
    let side: Vec<String> = against(world, faction, place).into_iter().filter(|id| !in_livery(world, content, &world.characters[id], faction)).collect();
    // A toll, not a death trap: once a day a person, and never one in fever (holds beat Oswin
    // ten times in ten hours and Jaquki three in six, and a fever finished each, w1 sessions 113, 118).
    // Chosen before the odds, which play 200 fights: most hours there is nobody left to toll.
    let Some(victim) = side
        .iter()
        .map(|id| &world.characters[id])
        .filter(|c| c.health > WILD_FLOOR && c.fever.is_none() && world.tick >= c.held_up + 24 && !actions::in_sanctuary(c))
        .min_by_key(|c| actions::strength(c, content))
        .map(|c| c.id.clone())
    else {
        return;
    };
    // They strike only when they would beat everyone here who stands against them.
    let us = ids.iter().filter_map(|id| world.creatures.iter().find(|m| m.id == *id)).map(|m| combat::creature(world, content, m, 0));
    let them = side.iter().map(|id| combat::person(&world.characters[id], content, 1, "steady", ""));
    if combat::chance(&us.chain(them).collect::<Vec<_>>()) < 0.5 {
        return;
    }
    world.characters.get_mut(&victim).unwrap().held_up = world.tick;
    // A sealed safe-conduct turns the toll aside once: Vel's holds fell on Sister Ysolde,
    // Petra, Rowena and Corvin Slate on the roads with nothing to bargain (sessions 317-319).
    // A toll-token passes only the holds of the people whose mark it bears.
    if let Some(w) = world.characters[&victim].inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.passes_hold && d.pass_of.as_deref().is_none_or(|f| f == faction))).cloned() {
        bag_take(&mut world.characters.get_mut(&victim).unwrap().inventory, &w, 1);
        let fname = world.factions.get(faction).map_or(String::new(), |f| f.name.clone());
        let text = format!("The minions of {fname} holding {} close on {}, who shows them a {}; they read its seal and let them pass.", world.place_name(place), world.char_name(&victim), content.item_name(&w));
        log.push(world.tick, "pass", Some(place), &[&victim], text);
        return;
    }
    world.ambushes.push(Ambush { faction: faction.into(), place: place.into(), victim, ..Default::default() });
}

/// Masked as one of a people not hostile to `holder`, a livery carried: minions read colours,
/// not faces. Archeon, the valley's best weaver, sought a disguise that worked (session 1093).
pub fn in_livery(world: &World, content: &Content, c: &Character, holder: &str) -> bool {
    world.guise(c).is_some_and(|g| !g.faction.is_empty() && !world.is_hostile(&g.faction, holder))
        && c.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.livery))
}

/// Everyone at `place` who stands against `enemy`: the living stand together against the dead.
pub fn against(world: &World, enemy: &str, place: &str) -> Vec<String> {
    // The Old Wyrm stands with no one and is fallen on by nothing (wyrm.rs).
    world.characters.values().filter(|c| c.alive && c.place == place && !actions::travelling(c) && !crate::wyrm::is(c) && world.is_hostile(&c.faction, enemy)).map(|c| c.id.clone()).collect()
}

/// The goods (not gear) the holders can carry off, and how many that is.
pub fn hold_carry(world: &World, ids: &[u64]) -> u32 {
    world.creatures.iter().filter(|m| ids.contains(&m.id)).map(|m| world.creature_kinds.get(&m.kind).map_or(4, |k| k.carry)).sum()
}

/// Chance to get away from a hold: a heavy load slows you, most from weight 80 on
/// (a cart pulled along is no lighter), stealth helps you slip off (2 points a level), and
/// a smoke pot broken underfoot more (Corvin and Malachias were cut off and fell, session 379).
pub fn flee_chance(c: &Character, content: &Content) -> f64 {
    let load = content.weight(&c.inventory) as f64 / (0.8 * crate::content::PACK as f64);
    let smoke = smoke(c, content).map_or(0.0, |(_, s)| s as f64);
    let heavy = 0.1 * actions::burden(c, content).0 as f64;
    ((0.65 - 0.35 * load.min(1.0) - heavy + 0.2 * (actions::sly(c, content) - 1.0)).min(0.9).max(0.05) + smoke).min(0.97)
}

/// The thickest smoke carried.
pub fn smoke(c: &Character, content: &Content) -> Option<(String, f32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k).filter(|d| d.smoke > 0.0).map(|d| (k.clone(), d.smoke))).max_by(|a, b| a.1.total_cmp(&b.1))
}

pub fn rob_goods(world: &mut World, content: &Content, ids: &[u64], victim: &str) -> String {
    let carry = hold_carry(world, ids);
    let mut loot = Bag::new();
    let v = world.characters.get_mut(victim).unwrap();
    // Goods, not gear: a robbed traveller keeps their weapons and tools, and food and drink,
    // which the dead do not eat: Raivo and Björn, beaten down and robbed of their water, starved.
    for (k, n) in v.inventory.clone() {
        if content.items.get(&k).is_some_and(|i| i.power > 0 || i.work > 0.0 || i.hunger > 0 || i.thirst > 0) {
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
    let took = if loot.is_empty() { String::new() } else { format!(" and is robbed of {}", content.bag_text(&loot)) };
    if let Some(m) = world.creatures.iter_mut().find(|m| m.id == ids[0]) {
        for (k, n) in loot {
            bag_add(&mut m.carrying, &k, n);
        }
    }
    took
}

/// Minions of hostile factions holding the same place fight every hour, with their
/// people at hand, and one of the losing side falls: Vel's 24 skeletons and Ashford's
/// 5 sellswords both held the East Road Verge side by side all of session 122.
fn clash(world: &mut World, content: &Content, faction: &str, place: &str, log: &mut Log) -> bool {
    let mut rng = rand::thread_rng();
    let Some(foe) = world.factions.keys().find(|f| *f != faction && world.is_hostile(f, faction) && !holders(world, f, place).is_empty()).cloned() else { return false };
    let mut side = |f: &str| {
        let ids = holders(world, f, place);
        let kind = world.creatures.iter().find(|m| m.id == ids[0]).map_or("minion".into(), |m| world.kind_name(&m.kind).to_string());
        let roll = actions::raid_roll(holders_strength(world, &ids) + band_strength(world, content, &band(world, f, place)), rng.gen_range(1..=20));
        (f.to_string(), format!("{} {} of {}", ids.len(), if ids.len() > 1 { crate::combat::many(&kind) } else { kind.clone() }, world.factions[f].name), roll, ids[0], kind)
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
        // A company of the roads lying in wait for a wagon at a home is no part of a beast's assault on it:
        // swept in, the defenders slew the lances by lot before the wagon came (flaky gate, Nov 28).
        .filter(|x| x.faction.is_none() && x.preys.is_none() && x.busy_until <= tick && (x.heading.as_deref() == Some(place) || (x.place == place && x.heading.is_none())))
        .filter(|x| content.wild.get(&x.kind).is_some_and(|d| d.aggressive))
        .cloned()
        .collect();
    if pack.is_empty() {
        return;
    }
    // A giant batters the strongest wall down a level first; a level-1 wall falls.
    let mut battered = Vec::new();
    for _ in pack.iter().filter(|x| content.wild[&x.kind].breaches) {
        let Some(name) = world.batter_wall(place, content) else { break };
        battered.push(name);
    }
    let mut battered = if battered.is_empty() { String::new() } else { format!("They batter the {} down a level. ", battered.join(" and the ")) };
    // A wyrm takes a quarter of the store worth most, or of the fattest purse there if that is worth more,
    // at most 100, whatever the walls; its killer gets it back. Mira sat on 3349 coins in Ashford (w1, session 95).
    // Only treasure, worth 5 a piece or more: it carried off 100 of Vel's water (lab, session 182).
    for x in pack.iter().filter(|x| content.wild[&x.kind].hoards) {
        // A decoy strongbox in the store draws the grab instead, and a rigged one makes him drop
        // part of his hoard: the warlord got over the walls for 100 coins twice in session 562.
        let name = content.wild[&x.kind].name.clone();
        let f = world.factions.get_mut(fid).unwrap();
        let decoy = f.stockpile.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k).and_then(|d| d.decoy).map(|p| (k.clone(), p))).max_by_key(|d| d.1);
        if let Some((k, pct)) = decoy {
            bag_take(&mut f.stockpile, &k, 1);
            let m = world.creatures.iter_mut().find(|c| c.id == x.id).unwrap();
            let spilt: Bag = m.carrying.iter().map(|(k, v)| (k.clone(), v * pct / 100)).filter(|(_, v)| *v > 0).collect();
            for (k, v) in &spilt {
                bag_take(&mut m.carrying, k, *v);
                if k == COINS { f.treasury += v } else { bag_add(&mut f.stockpile, k, *v) }
            }
            let drop = if spilt.is_empty() { String::new() } else { format!("; it bursts in his face and he drops {} of his hoard into the store", actions::bag_text_coins(content, &spilt)) };
            battered += &format!("The {name} gets over the walls but carries off only a {}{drop}. ", content.item_name(&k));
            continue;
        }
        let worth = |k: &str, n: u32| n * if k == COINS { 1 } else { content.items.get(k).map_or(0, |d| if d.value >= 5 { d.value } else { 0 }) };
        let f = &world.factions[fid];
        let (k, n) = f.stockpile.iter().map(|(k, v)| (k.clone(), *v)).chain([(COINS.to_string(), f.treasury)]).max_by_key(|(k, v)| worth(k, *v)).unwrap();
        let rich = world.characters.values().filter(|c| c.alive && c.place == place && !actions::travelling(c) && !crate::wyrm::is(c)).max_by_key(|c| c.coins).filter(|c| c.coins > worth(&k, n)).map(|c| c.id.clone());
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
            if k == COINS { f.treasury -= n; f.flow("troops", -(n as i64)); } else { bag_take(&mut f.stockpile, &k, n); }
            String::new()
        };
        bag_add(&mut world.creatures.iter_mut().find(|c| c.id == x.id).unwrap().carrying, &k, n);
        // The robbed are told what would have drawn the grab, as a robbed store is told of locks.
        // And of the rigged ones that make him drop his hoard: Ashford lost 100 coins to the warlord 3 times
        // in session 1186 while he sat at its gate on 309 of its coins.
        let rigged: Vec<String> = content.items.values().filter(|d| d.decoy.is_some_and(|p| p > 0)).map(|d| d.name.clone()).collect();
        let rigged = if rigged.is_empty() { String::new() } else { format!(", and a rigged one ({}) made him drop his hoard", rigged.join(", ")) };
        let lure = content.items.values().filter(|d| d.decoy == Some(0)).map(|d| format!("; a {} in the store would have drawn his grab{rigged}", d.name)).next().unwrap_or_default();
        battered += &format!("The {name} gets over the walls and carries off {}{from}{lure}. ", actions::bag_text_coins(content, &[(k, n)].into()));
    }
    let defenders = home_guard(world, fid, place);
    let def = actions::raid_roll(actions::settlement_defense(world, content, fid, place), rng.gen_range(1..=20));
    let atk = actions::raid_roll(pack.iter().map(|x| content.wild[&x.kind].strength).sum::<i32>(), rng.gen_range(1..=20));
    let names = pack.iter().map(|x| content.wild[&x.kind].name.clone()).collect::<Vec<_>>().join(", ");
    let fname = world.factions[fid].name.clone();
    let actors: Vec<&str> = defenders.iter().map(|b| b.as_str()).collect();
    let text = if def >= atk {
        let (giants, slain): (Vec<&Creature>, Vec<&Creature>) = pack.iter().partition(|x| content.wild[&x.kind].breaches || content.wild[&x.kind].hoards);
        world.creatures.retain(|x| !slain.iter().any(|p| p.id == x.id));
        // Only the slain are named slain: a warlord beaten back with his orcs read as dead (lab, session 269).
        let names = slain.iter().map(|x| content.wild[&x.kind].name.clone()).collect::<Vec<_>>().join(", ");
        if !giants.is_empty() {
            // Each moves on or lies low, as a fed band does: one left behind, or one with no road, came again within the hour (Oct 29 2026).
            for g in &giants {
                if world.creatures.iter().any(|c| c.id == g.id && c.busy_until <= tick) {
                    wander(world, content, g.id, &mut rng);
                }
                if let Some(c) = world.creatures.iter_mut().find(|c| c.id == g.id && c.busy_until <= tick) {
                    c.busy_until = tick + 6;
                }
            }
            let gone = giants.iter().map(|x| content.wild[&x.kind].name.clone()).collect::<Vec<_>>().join(", ");
            if slain.is_empty() {
                return log.push_data(tick, "combat", Some(place), &actors, format!("Raiders ({gone}) fall on {}. {battered}Beaten back, the {gone} makes off to come again. ({fname})", world.place_name(place)), serde_json::json!({"news_for": fid}));
            }
            battered += &format!("Beaten back, the {gone} makes off to come again. ");
        }
        // Into the stockpile: nobody can pick things up from the ground, so
        // a wight's coins lay unclaimed at the Crossroads (w1, day 95).
        let mut loot = Bag::new();
        for x in &slain {
            let dropped = actions::spoils_gear(world, content, &x.kind, roll_drops(content, &x.kind, &mut rng));
            for (k, v) in content.wild[&x.kind].loot.iter().chain(&x.carrying).chain(&dropped) {
                bag_add(&mut loot, k, *v);
            }
        }
        let f = world.factions.get_mut(fid).unwrap();
        for (k, v) in &loot {
            if k == COINS { f.treasury += v } else { bag_add(&mut f.stockpile, k, *v) }
        }
        for b in &defenders {
            let c = world.characters.get_mut(b).unwrap();
            if let Some(a) = actions::arm(c, content) {
                actions::practice(world.tick, c, a, 2.0);
            }
            actions::wear(world, content, b, None, log);
        }
        format!("Raiders ({names}) fall on {} and are slain, leaving {} for the settlement's stores.", world.place_name(place), actions::bag_text_coins(content, &loot))
    } else {
        let f = &world.factions[fid];
        let plunder = pack.iter().any(|x| content.wild[&x.kind].plunders);
        let mut want: Vec<(&String, &u32)> = f.stockpile.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| plunder || d.kind.contains("food"))).collect();
        want.sort_by_key(|(k, _)| std::cmp::Reverse(content.items[*k].value));
        // What a band craves (sea-wolves drink) it carries off first, a dozen each: the cellars stand empty.
        let craves: Vec<&String> = pack.iter().flat_map(|x| &content.wild[&x.kind].craves).collect();
        let craved = |k: &String| content.items.get(k).is_some_and(|d| craves.contains(&&d.kind));
        let mut want: Bag = want.iter().filter(|(k, _)| !craved(k)).take(3).chain(want.iter().filter(|(k, _)| craved(k))).map(|(k, v)| ((*k).clone(), **v)).collect();
        let feast: u32 = want.iter().filter(|(k, _)| craved(k)).map(|(_, v)| *v).sum::<u32>().min(12 * pack.len() as u32);
        // Beasts take only food; with none in store they leave empty-mouthed.
        // A warband takes the three costliest goods and some coin, and carries them.
        let mut lost = Bag::new();
        if feast > 0 {
            let craved: Bag = want.iter().filter(|(k, _)| craved(k)).map(|(k, v)| (k.clone(), *v)).collect();
            lost = actions::steal(world, content, fid, &craved, feast);
            want.retain(|k, _| !craved.contains_key(k));
        }
        for (k, v) in actions::steal(world, content, fid, &want, (if plunder { 6 } else { 4 } * pack.len() as u32).min(want.values().sum())) {
            bag_add(&mut lost, &k, v);
        }
        if plunder {
            let f = world.factions.get_mut(fid).unwrap();
            let pillage: u32 = pack.iter().map(|x| content.wild[&x.kind].pillage).sum();
            let coins = if pillage > 0 { (f.treasury / 10).min(pillage) } else { f.treasury.min(10 * pack.len() as u32) };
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
        // Fed, the whole band moves on, or lies low where no road suits it, rather than sack
        // the place every hour: two highwaymen broke into Smugglers' Stair twice an hour all
        // evening, each raiding for itself (w1, session 198).
        for x in &pack {
            if world.creatures.iter().any(|c| c.id == x.id && c.busy_until <= tick) {
                wander(world, content, x.id, &mut rng);
            }
            if let Some(c) = world.creatures.iter_mut().find(|c| c.id == x.id && c.busy_until <= tick) {
                c.busy_until = tick + 6;
            }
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
/// The recipes making ward `item` at a building only some peoples may lay: (recipe, its def, building, its def).
fn ward_stills<'a>(content: &'a Content, item: &str) -> Vec<(&'a String, &'a crate::content::RecipeDef, &'a String, &'a crate::content::BuildingDef)> {
    content.recipes.iter().filter(|(_, r)| r.outputs.contains_key(item)).filter_map(|(rid, r)| {
        let st = r.station.as_deref()?;
        let (bid, b) = content.buildings.iter().find(|(_, b)| b.station.as_deref() == Some(st) && !b.factions.is_empty())?;
        Some((rid, r, bid, b))
    }).collect()
}

/// A fever comes for these at their people's home: a ward in the store holds for one who carries
/// none, and is spent (the Brotherhood kept 43 thieves' vinegar and 23 fever veils in its store,
/// carried none, and five took the fever, w1 session 1165). Returns who fell ill and wards spent.
fn sicken_home(world: &mut World, content: &Content, fid: &str, here: Vec<String>, log: &mut Log) -> (Vec<String>, u32) {
    let ward = |d: Option<&crate::content::ItemDef>| d.is_some_and(|d| d.wards_fever);
    let (mut sick, mut stored) = (Vec::new(), 0);
    for id in here {
        let carries = world.characters[&id].inventory.iter().any(|(k, n)| *n > 0 && ward(content.items.get(k)));
        let store = &mut world.factions.get_mut(fid).unwrap().stockpile;
        match store.iter().find(|(k, n)| **n > 0 && ward(content.items.get(*k))).map(|(k, _)| k.clone()) {
            Some(w) if !carries => { bag_take(store, &w, 1); stored += 1; }
            _ => if actions::fall_ill(world, content, &id, log) { sick.push(id) },
        }
    }
    (sick, stored)
}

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
        let text = format!("{over} of {}'s minions crumble or walk off: its buildings lodge only {}.", world.factions[&fid].name, world.minion_capacity(&fid, content));
        log.push_data(world.tick, "beasts", None, &[], text, serde_json::json!({"news_for": fid}));
    }
    for (k, d) in content.wild.iter().filter(|(_, d)| d.keeps) {
        let (Some(item), Some(grave)) = (&d.seeks, &d.rests) else { continue };
        if world.relics_found.contains(item) || !world.places.contains_key(grave) {
            continue;
        }
        world.relics_found.insert(item.clone());
        let mut m = Creature::new(world.new_id(), k, None, grave);
        m.carrying.insert(item.clone(), 1);
        world.creatures.push(m);
        let text = format!("Word runs along every road: the {} has come to {}, and keeps {} there.", d.name, world.place_name(grave), content.item_name(item));
        log.push(world.tick, "world_event", Some(grave), &[], text);
    }
    let mut rng = rand::thread_rng();
    // A price past HUNTED draws a hunter from outside, one at a time, on one dawn in seven: 5,800 coins
    // of the Pact's 48 bounties lay on Rufus Slyshread's head and nobody went after him (w1, session 1103).
    let kind = content.wild.iter().find(|(_, d)| d.bounty).map(|(k, _)| k.clone());
    if let (Some(k), Some(mark)) = (kind.filter(|k| !world.creatures.iter().any(|m| &m.kind == k)), most_wanted(world)) {
        if rng.gen_bool(HUNTER_COMES) {
            let near = world.characters[&mark].place.clone();
            let at = world.roads_from(&near).choose(&mut rng).cloned().unwrap_or(near);
            let id = world.new_id();
            world.creatures.push(Creature::new(id, &k, None, &at));
            let setters: Vec<String> = world.bounties.iter().filter(|b| b.target == mark).map(|b| b.by.clone()).collect();
            let mut told: Vec<&str> = setters.iter().map(|s| s.as_str()).collect();
            told.push(&mark);
            let text = format!("A bounty hunter rides into the valley at {} after the {} coins on {}'s head. Away from their people's home it will fall on them; beaten, they lose their head and it leaves with the bounty.", world.place_name(&at), actions::bounty_on(world, &mark), world.char_name(&mark));
            log.push(world.tick, "world_event", Some(&at), &told, text);
        }
    }
    // A lord whose breath sickens sends a fever over a people's home now and then until a band
    // kills it: the peoples kept a truce, nothing called them together, and herbalism, tending and
    // the fever wards went unused for 20 sessions (w1, session 1109).
    let sickeners: Vec<(u64, String, f64, String, u32)> = world.creatures.iter().filter(|m| m.faction.is_none())
        .filter_map(|m| content.wild.get(&m.kind).filter(|d| d.sickens > 0.0).map(|d| (m.id, d.name.clone(), d.sickens, m.place.clone(), d.tithe))).collect();
    for (mid, name, chance, lair, tithe) in sickeners {
        let peopled = |fid: &str, home: &str| world.characters.values().any(|c| c.alive && c.faction == fid && c.place == home && world.has_needs(c));
        let homes: Vec<(String, String)> = world.factions.iter().filter(|(fid, f)| peopled(fid, &f.home)).map(|(fid, f)| (fid.clone(), f.home.clone())).collect();
        let Some((fid, home)) = homes.choose(&mut rng).cloned().filter(|_| rng.gen_bool(chance.min(1.0))) else { continue };
        if world.places[&home].cleansed > world.tick {
            let text = format!("A sick yellow wind blows out of {} toward {}, but the place was cleansed and it turns aside.", world.place_name(&lair), world.place_name(&home));
            log.push_data(world.tick, "fever", Some(&home), &[], text, serde_json::json!({"news_for": fid}));
            continue;
        }
        let here: Vec<String> = world.characters.values().filter(|c| c.alive && c.faction == fid && c.place == home && world.has_needs(c) && c.fever.is_none()).map(|c| c.id.clone()).collect();
        let (sick, stored) = sicken_home(world, content, &fid, here, log);
        let taken = if sick.is_empty() { "the fever finds no one unwarded".to_string() } else { format!("a fever takes {}", sick.iter().map(|id| world.char_name(id)).collect::<Vec<_>>().join(", ")) };
        let taken = if stored > 0 { format!("{taken}; {stored} kept off by wards from the store") } else { taken };
        // The fever's tithe: coins blow from the treasury to the lair, the killer's to take. The
        // Plague-Bearer went unhunted four sessions while the Pact sat on 110k and every goal was a
        // private purse, the Beak's renown no draw (w1, session 1112).
        let f = world.factions.get_mut(&fid).unwrap();
        let toll: u32 = (0..sick.len()).map(|_| { let t = tithe.min(f.treasury / 20); f.treasury -= t; t }).sum();
        let hoard = world.creatures.iter_mut().find(|m| m.id == mid).map(|m| { bag_add(&mut m.carrying, COINS, toll); m.carrying.get(COINS).copied().unwrap_or(0) }).unwrap_or(0);
        let toll = if toll > 0 { format!(" {toll} coins blow out of their treasury with it, down into the pit, where {hoard} now lie for whoever kills it.") } else { String::new() };
        let text = format!("A sick yellow wind blows out of {} over {}: {taken}.{toll} The {name} breathes it, and will again until a band slays it; tending with a healing item breaks a fever, a fever ward or veil carried, or one each in the store at home, keeps it off, a cook's fever broth (ladle_fever_broth, cooking 45: bones, herbs, honey at a hearth) breaks every fever there and turns it 3 days.", world.place_name(&lair), world.place_name(&home));
        log.push_data(world.tick, "fever", Some(&home), &[], text, serde_json::json!({"news_for": fid}));
    }
    // A sickness breaks out by itself now and then among a few at one home, and spreads from them
    // (sim.rs): the valley was "too healthy", and healers and infirmaries had nothing to answer (session 1520).
    let homes: Vec<(String, String)> = world.factions.iter().filter(|(fid, f)| world.characters.values().any(|c| c.alive && &c.faction == *fid && c.place == f.home && world.has_needs(c))).map(|(fid, f)| (fid.clone(), f.home.clone())).collect();
    if let Some((fid, home)) = homes.choose(&mut rng).cloned().filter(|_| rng.gen_bool(content.fever.outbreak.clamp(0.0, 1.0))) {
        let what = ["A sweating sickness", "A spotted fever", "A bloody flux", "A lung-rot cough"].choose(&mut rng).copied().unwrap_or("A fever");
        let level = world.station_level(&home, "infirmary", content);
        // A cleansing (broth, or Aki's fever vigil, world wake 2202) kept off only a lord's wind,
        // while plain outbreaks took Aki at Ashford four times in 40 sessions.
        let text = if world.places[&home].cleansed > world.tick {
            format!("{what} stirs at {}, but the place was cleansed and it dies away.", world.place_name(&home))
        } else if rng.gen_bool((0.4 * level as f64).min(0.8)) {
            format!("{what} stirs at {}, but the infirmary's sickbeds take the first sick in, and it goes no further.", world.place_name(&home))
        } else {
            let mut here: Vec<String> = world.characters.values().filter(|c| c.alive && c.faction == fid && c.place == home && world.has_needs(c) && c.fever.is_none()).map(|c| c.id.clone()).collect();
            here.shuffle(&mut rng);
            here.truncate(3);
            let (sick, stored) = sicken_home(world, content, &fid, here, log);
            let names = if sick.is_empty() { "it finds no one unwarded".to_string() } else { format!("it takes {}", sick.iter().map(|id| world.char_name(id)).collect::<Vec<_>>().join(", ")) };
            let stored = if stored > 0 { format!(" ({stored} kept off by wards from the store)") } else { String::new() };
            // Session 1907: angelica water and theriac ward fevers too, but the news named only "a fever
            // ward", and in 85 sessions angelica water was distilled once while 44 outbreaks came.
            // Uptake wake 2203: Aki ordered a "league_fever_ward" that is no good, and the alchemist's
            // cellar, the only still of fever wards, stood nowhere though the Brotherhood's store held
            // all it and its wards take, as no one told them a cure was wanted. A ward named by its id
            // and maker; a people that alone may lay the still hears who fell sick unwarded.
            let mut wards: Vec<String> = content.items.iter().filter(|(_, d)| d.wards_fever).map(|(k, d)| {
                let only: Vec<String> = ward_stills(content, k).iter().flat_map(|(_, _, _, b)| &b.factions).map(|f| world.people_name(f)).collect();
                if only.is_empty() { format!("{} [{k}]", d.name) } else { format!("{} [{k}] (only {} make it)", d.name, only.join(", ")) }
            }).collect();
            wards.sort();
            if !sick.is_empty() && stored.is_empty() {
                let sick: Vec<String> = sick.iter().map(|id| world.char_name(id)).collect();
                // Only stills of wards: every people-only station was told its craft (a gilded
                // night-sceptre, messenger bats) was "a cure they would pay for" (session 2300).
                for (rid, r, bid, b) in content.items.iter().filter(|(_, d)| d.wards_fever).flat_map(|(k, _)| ward_stills(content, k)) {
                    for f in b.factions.iter().filter(|f| **f != fid && world.factions.contains_key(*f)) {
                        let text = format!("Word comes from {}: {} took {}, and {} kept no ward. Only your people may lay a {} [{bid}] ({}), whose {rid} ({} {}: {}) makes {}: a cure they would pay for.", world.place_name(&home), what.to_lowercase(), sick.join(", "), world.people_name(&fid), b.name, content.bag_text(&b.cost), r.skill, r.min_skill, content.bag_text(&r.inputs), content.bag_text(&r.outputs));
                        log.push_data(world.tick, "fever", None, &[], text, serde_json::json!({"news_for": f}));
                    }
                }
            }
            let mut cleanses: Vec<String> = content.recipes.iter().filter(|(_, r)| r.rite.as_ref().is_some_and(|r| r.cleanse > 0)).map(|(k, r)| format!("{k}, {} {}", r.skill, r.min_skill)).collect();
            cleanses.sort();
            format!("{} breaks out at {}: {names}{stored}. It passes to anyone beside the sick, awake or asleep, wherever no infirmary keeps them apart; a healing item tended by a herbalist breaks it, surer in an infirmary, and a ward carried, or one each in the store at home, keeps it off: {}; a cleansing breaks every fever here and keeps the place for days: {}.", what, world.place_name(&home), wards.join(", "), cleanses.join("; "))
        };
        log.push_data(world.tick, "fever", Some(&home), &[], text, serde_json::json!({"news_for": fid}));
    }
    // A lord whose dead drag a people's best thing down to its lair, its killer's to take: the
    // Plague-Bearer's tithe drew the first hunt of a lord in a long while, and the Drowned Reeve
    // was the last one left, unhunted (w1, session 1115). A decoy is taken first; laid dead keep off.
    let draggers: Vec<(u64, String, f64, String)> = world.creatures.iter().filter(|m| m.faction.is_none())
        .filter_map(|m| content.wild.get(&m.kind).filter(|d| d.drags > 0.0).map(|d| (m.id, d.name.clone(), d.drags, m.place.clone()))).collect();
    for (mid, name, chance, lair) in draggers {
        let homes: Vec<(String, String)> = world.factions.iter().filter(|(fid, f)| world.characters.values().any(|c| c.alive && &c.faction == *fid && c.place == f.home && world.has_needs(c))).map(|(fid, f)| (fid.clone(), f.home.clone())).collect();
        let Some((fid, home)) = homes.choose(&mut rng).cloned().filter(|_| rng.gen_bool(chance.min(1.0))) else { continue };
        let (lair_name, home_name) = (world.place_name(&lair), world.place_name(&home));
        if world.places[&home].hallowed > world.tick {
            let text = format!("Black water wells up in the wells of {home_name}, but the dead laid there will not let the {name}'s drowned climb out.");
            log.push_data(world.tick, "world_event", Some(&home), &[], text, serde_json::json!({"news_for": fid}));
            continue;
        }
        let store = &world.factions[&fid].stockpile;
        let decoy = store.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.decoy.is_some())).map(|(k, _)| k.clone()).next();
        let best = store.iter().filter(|(k, n)| **n > 0 && content.items.contains_key(*k)).max_by_key(|(k, _)| content.items[*k].value).map(|(k, _)| k.clone());
        let Some(k) = decoy.clone().or(best) else { continue };
        bag_take(&mut world.factions.get_mut(&fid).unwrap().stockpile, &k, 1);
        let what = content.item_name(&k);
        let text = if decoy.is_some() {
            format!("Black water wells up in the wells of {home_name} at dawn and the {name}'s drowned climb out, but they drag only a {what} down to {lair_name}.")
        } else {
            if let Some(m) = world.creatures.iter_mut().find(|m| m.id == mid) { bag_add(&mut m.carrying, &k, 1) }
            format!("Black water wells up in the wells of {home_name} at dawn: the {name}'s drowned climb out of it and drag the {what} from the store down to {lair_name}, where it lies with all it has taken for whoever slays the {name}, or a thief who lifts it from its keep unseen. They will come again until a band slays it; a decoy strongbox in the store draws their grab, and dead laid at a home (a knell tolled, toll_knell) keep them off.")
        };
        log.push_data(world.tick, "world_event", Some(&home), &[], text, serde_json::json!({"news_for": fid}));
    }
    // A lord who covets coin flies over the fattest treasury's home and carries a share to its
    // nest: the Brotherhood sat on 157,478 coins through 21 sessions without a raid, and no
    // people had a reason to go after it or anyone else (w1, session 1199).
    let coveters: Vec<(u64, String, f64, String)> = world.creatures.iter().filter(|m| m.faction.is_none())
        .filter_map(|m| content.wild.get(&m.kind).filter(|d| d.covets > 0.0).map(|d| (m.id, d.name.clone(), d.covets, m.place.clone()))).collect();
    for (mid, name, chance, lair) in coveters {
        let peopled = |fid: &str, home: &str| world.characters.values().any(|c| c.alive && c.faction == fid && c.place == home && world.has_needs(c));
        let richest = world.factions.iter().filter(|(fid, f)| crate::wyrm::of_people(world, fid).is_none() && peopled(fid, &f.home)).max_by_key(|(_, f)| f.treasury).map(|(fid, f)| (fid.clone(), f.home.clone()));
        let Some((fid, home)) = richest.filter(|_| rng.gen_bool(chance.min(1.0))) else { continue };
        let (lair_name, home_name) = (world.place_name(&lair), world.place_name(&home));
        let f = world.factions.get_mut(&fid).unwrap();
        // A decoy strongbox in the store draws the grab, and a rigged one makes her drop part of her hoard.
        let decoy = f.stockpile.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k).and_then(|d| d.decoy).map(|p| (k.clone(), p))).max_by_key(|d| d.1);
        let m = world.creatures.iter_mut().find(|m| m.id == mid).unwrap();
        let text = if let Some((k, pct)) = decoy {
            bag_take(&mut f.stockpile, &k, 1);
            let spilt = m.carrying.get(COINS).copied().unwrap_or(0) * pct / 100;
            bag_take(&mut m.carrying, COINS, spilt);
            f.treasury += spilt;
            let drop = if spilt > 0 { format!("; it bursts open in its claws and {spilt} coins of its hoard rain down into the treasury") } else { String::new() };
            format!("The {name} swoops out of {lair_name} over {home_name} at dawn, but carries off only a {}{drop}.", content.item_name(&k))
        } else {
            let n = (f.treasury / 40).min(COVET_MAX);
            if n < 50 { continue }
            f.treasury -= n;
            bag_add(&mut m.carrying, COINS, n);
            format!("The {name} swoops out of {lair_name} over {home_name} at dawn, the fattest treasury in the valley, and carries {n} coins back to its nest, where {} now lie for whoever slays it or a thief who lifts them unseen. It will come again until a band slays it; a decoy strongbox in the store draws its grab, and a rigged one makes it drop part of its hoard.", m.carrying.get(COINS).copied().unwrap_or(0))
        };
        log.push_data(world.tick, "world_event", Some(&home), &[], text, serde_json::json!({"news_for": fid}));
    }
    let homes: Vec<String> = world.factions.values().map(|f| f.home.clone()).collect();
    let wilds: Vec<String> = world.places.iter().filter(|(id, p)| !p.hidden && !homes.contains(id)).map(|(id, _)| id.clone()).collect();
    // The wilds as a small ecosystem: herds breed where two of a kind graze, wolves and bears
    // eat them, and hunted out a place stays empty until game wanders back. Before, every place
    // under three creatures drew a new one each dawn, so hunting it out did nothing.
    let herd = |d: &crate::content::WildDef| d.game && !d.aggressive;
    for pid in &wilds {
        let here: Vec<(u64, String)> = world.creatures.iter().filter(|m| m.faction.is_none() && &m.place == pid && m.heading.is_none()).map(|m| (m.id, m.kind.clone())).collect();
        let prey: Vec<&(u64, String)> = here.iter().filter(|(_, k)| content.wild.get(k).is_some_and(herd)).collect();
        let hunters = here.iter().filter(|(_, k)| content.wild.get(k).is_some_and(|d| d.game && d.aggressive)).count();
        if let Some((id, _)) = prey.iter().min_by_key(|(_, k)| content.wild[k].strength).filter(|_| hunters > 0 && rng.gen_bool(PREY)) {
            let id = *id;
            world.creatures.retain(|m| m.id != id);
            continue;
        }
        let kinds: Vec<&String> = prey.iter().map(|(_, k)| k).filter(|k| prey.iter().filter(|(_, x)| x == *k).count() >= 2).collect();
        if let Some(k) = kinds.first().filter(|_| wild_bound(world, pid) < WILD_PER_PLACE && rng.gen_bool(BREED)) {
            let (id, k) = (world.new_id(), (*k).clone());
            world.creatures.push(Creature::new(id, &k, None, pid));
        }
    }
    for pid in &wilds {
        // One dangerous creature a place at most, so gathering is not a brawl,
        // and a cleared lair stays quiet for a few days.
        let fierce = world.creatures.iter().any(|m| m.faction.is_none() && &m.place == pid && content.wild.get(&m.kind).is_some_and(|d| d.aggressive));
        let lair = !fierce && rng.gen_bool(LAIR);
        // A full herd kept every beast out for good: the Blackthorn's three breeding boars held the one
        // known deepwood, so no thorn spider came and no thorn-spider silk was had in some 100 sessions
        // (Adanneon's 11 orders for it in session 1944). A beast moving in drives one of a full herd off.
        let flock: Vec<u64> = world.creatures.iter().filter(|m| m.faction.is_none() && &m.place == pid && content.wild.get(&m.kind).is_some_and(herd)).map(|m| m.id).collect();
        let full = wild_bound(world, pid) >= WILD_PER_PLACE;
        if full && !(lair && flock.len() >= WILD_PER_PLACE) {
            continue;
        }
        let raiders = world.creatures.iter().filter(|m| m.faction.is_none() && content.wild.get(&m.kind).is_some_and(|d| d.roams)).count();
        let kind = &world.places[pid].kind;
        // Dead laid by a requiem stay down a while: five travellers fell to the dead in session 865.
        let hallowed = world.places[pid].hallowed > world.tick;
        // Game comes from nothing only now and then; a wolf or bear only where there is game to eat.
        let seed = rng.gen_bool(SEED);
        let fed = world.creatures.iter().any(|m| m.faction.is_none() && &m.place == pid && content.wild.get(&m.kind).is_some_and(herd));
        let kinds: Vec<&String> = content.wild.iter().filter(|(_, d)| d.haunts.contains(kind) && !(hallowed && d.species == "undead") && (lair || !d.aggressive) && (!d.roams || raiders + 3 <= RAIDERS) && (!d.game || if d.aggressive { fed } else { seed }) && (!full || d.aggressive && !d.roams)).map(|(k, _)| k).collect();
        if let Some(k) = kinds.choose(&mut rng) {
            if full {
                world.creatures.retain(|m| m.id != flock[0]);
            }
            for _ in 0..if content.wild[*k].roams { 3 } else { 1 } {
                let id = world.new_id();
                world.creatures.push(Creature::new(id, k, None, pid));
            }
        }
    }
}

/// Chance a dawn that a wolf or bear next to a home where nobody guards takes one of its livestock.
const STOCK_PREY: f64 = 0.3;

/// Dawn in the pens: a people's livestock eats from its store at home, those its pens hold give
/// their yield into them for someone to gather by husbandry, and pairs breed while there is
/// room. A wolf or bear next to an unguarded home takes one now and then. Each people hears
/// in one line what changed.
pub fn herds(world: &mut World, content: &Content, log: &mut Log) {
    let mut rng = rand::thread_rng();
    for fid in world.factions.keys().cloned().collect::<Vec<_>>() {
        let home = world.factions[&fid].home.clone();
        let stock: Vec<(String, u32)> = world.factions[&fid].stockpile.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.herd.is_some())).map(|(k, n)| (k.clone(), *n)).collect();
        if stock.is_empty() {
            continue;
        }
        let mut news = vec![];
        for (kind, n) in &stock {
            let (d, h) = (&content.items[kind], content.items[kind].herd.as_ref().unwrap());
            let f = world.factions.get_mut(&fid).unwrap();
            let fed = h.eats.iter().map(|(food, per)| (f.stockpile.get(food).copied().unwrap_or(0) as f32 / per) as u32).fold(*n, u32::min);
            for (food, per) in &h.eats {
                bag_take(&mut f.stockpile, food, (per * fed as f32).ceil() as u32);
            }
            // The unfed stray one a dawn, not all at once: a store short of corn is a warning.
            if fed < *n {
                bag_take(&mut f.stockpile, kind, 1);
                let food: Vec<&str> = h.eats.keys().map(|k| content.items.get(k).map_or(k.as_str(), |i| i.name.as_str())).collect();
                news.push(format!("a {} strays for want of {} in the store", d.name, food.join(" and ")));
            }
            let pens: Vec<(u64, u32)> = world.places[&home].buildings.iter().filter(|b| b.kind == h.pen && b.faction.as_deref() == Some(&fid)).map(|b| (b.id, content.buildings.get(&b.kind).map_or(0, |p| p.pens) * b.level)).collect();
            let room: u32 = pens.iter().map(|(_, r)| r).sum();
            let penned = fed.min(room);
            let mut gives = h.gives * penned as f32;
            for r in world.places.get_mut(&home).unwrap().resources.iter_mut().filter(|r| r.building.is_some_and(|b| pens.iter().any(|(id, _)| *id == b))) {
                let add = gives.min((r.def.max - r.def.stock).max(0.0));
                r.def.stock += add;
                gives -= add;
            }
            let born = (0..penned / 2).filter(|_| rng.gen_bool(h.breed)).count() as u32;
            let born = born.min(room.saturating_sub(*n));
            if born > 0 {
                bag_add(&mut world.factions.get_mut(&fid).unwrap().stockpile, kind, born);
                news.push(format!("{born} {} born", d.name));
            }
        }
        let guarded = world.creatures.iter().any(|m| m.faction.as_deref() == Some(&fid) && m.place == home && m.order == Order::Guard);
        let near: Vec<String> = std::iter::once(home.clone()).chain(world.roads_from(&home)).collect();
        let beast = world.creatures.iter().find(|m| m.faction.is_none() && near.contains(&m.place) && content.wild.get(&m.kind).is_some_and(|d| d.game && d.aggressive)).map(|m| (content.wild[&m.kind].name.clone(), m.place.clone()));
        if let Some((beast, from)) = beast.filter(|_| !guarded && rng.gen_bool(STOCK_PREY)) {
            let (kind, _) = stock.choose(&mut rng).unwrap();
            bag_take(&mut world.factions.get_mut(&fid).unwrap().stockpile, kind, 1);
            news.push(format!("a {beast} from {} takes a {} in the night (nobody guards home)", world.place_name(&from), content.items[kind].name));
        }
        if !news.is_empty() {
            let text = format!("{}'s livestock: {}.", world.factions[&fid].name, news.join("; "));
            log.push_data(world.tick, "herd", Some(&home), &[], text, serde_json::json!({"news_for": fid}));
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
    let roads: Vec<String> = world.neighbors(&m.place, guide(&m));
    let to = if def.roams {
        let fed: Vec<&String> = roads.iter().filter(|p| world.factions.values().any(|f| &f.home == *p && f.stockpile.iter().any(|(k, v)| *v > 0 && content.items.get(k).is_some_and(|d| d.kind.contains("food"))))).collect();
        if !fed.is_empty() && rng.gen_bool(0.5) { fed.choose(rng).map(|p| (*p).clone()) } else { roads.choose(rng).cloned() }
    } else {
        let fits: Vec<&String> = roads.iter().filter(|p| !homes.contains(p) && def.haunts.contains(&world.places[*p].kind) && !crowded(p)).collect();
        fits.choose(rng).map(|p| (*p).clone())
    };
    let Some(to) = to else { return };
    let Some((hours, _)) = world.route(&m.place, &to, guide(&m)) else { return };
    let tick = world.tick;
    let band: Vec<u64> = if def.roams {
        // A cache's guards stay by it: a roaming reaver led off the reavers over the Library's map at
        // Hartsfell Downs and two over the Keep's, and the caches lay undiggable (session 1867).
        world.creatures.iter().filter(|x| x.faction.is_none() && x.guards == 0 && x.place == m.place && x.kind == m.kind && x.busy_until <= tick).map(|x| x.id).collect()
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
    if content.wild.get(&m.kind)?.bounty {
        return most_wanted(world);
    }
    let item = content.wild.get(&m.kind)?.seeks.as_ref().filter(|i| !m.carrying.contains_key(*i))?;
    world.characters.values().find(|c| c.alive && c.inventory.contains_key(item)).map(|c| c.id.clone())
}

/// The price on a head that draws a bounty hunter into the valley. At 2,000 none had come since
/// slain hunters cut Rufus's 5,800 to 1,748, while 1,634 lay on Ted and 1,400 on Alban, and bands
/// raised against them disbanded at a fifth's odds (w1, session 1556).
pub const HUNTED: u32 = 1500;

/// The living one with the highest price on their head, at least HUNTED.
pub fn most_wanted(world: &World) -> Option<String> {
    world.characters.values().filter(|c| c.alive && !crate::wyrm::is(c)).map(|c| (actions::bounty_on(world, &c.id), c.id.clone())).filter(|(n, _)| *n >= HUNTED).max().map(|(_, id)| id)
}

/// Coins at which a hoarder with a den stops raiding and goes to sleep on its hoard there:
/// the hoard wyrm took 100 a raid until it carried 1950, and nobody went after it on the road (w1, session 623).
const GORGED: u32 = 1500;

/// The most coins a coveting lord carries off a dawn.
const COVET_MAX: u32 = 3000;

/// A hoarder with a den, sleeping on its hoard there or on the way.
pub fn gorged(content: &Content, m: &Creature) -> bool {
    content.wild.get(&m.kind).is_some_and(|d| d.hoards && d.rests.is_some()) && m.carrying.get(COINS).is_some_and(|n| *n >= GORGED)
}

/// A seeking creature goes road by road to whoever carries its quarry, a little slower
/// than a walker, and there falls on them (with their people at hand) a few times a day,
/// behind walls or not. True when it acted.
fn hunt(world: &mut World, content: &Content, id: u64, rng: &mut impl Rng, log: &mut Log) -> bool {
    let m = world.creatures.iter().find(|m| m.id == id).unwrap().clone();
    // Its prize back, or nobody to follow, it goes home to its grave rather than
    // camp in the village it followed someone into and fall on it every hour.
    let hunter = content.wild.get(&m.kind).is_some_and(|d| d.bounty);
    let Some(who) = quarry(world, content, &m) else {
        if hunter {
            world.creatures.retain(|x| x.id != id);
            log.push(world.tick, "world_event", Some(&m.place), &[], "With no price left worth the ride, the bounty hunter leaves the valley.".into());
            return true;
        }
        let grave = content.wild.get(&m.kind).filter(|d| d.seeks.is_some() || gorged(content, &m)).and_then(|d| d.rests.clone()).filter(|g| *g != m.place);
        return grave.is_some_and(|g| walk(world, &m, &g));
    };
    let there = world.characters[&who].place.clone();
    // A bounty hunter waits out its mark at their people's home, and strikes when they step out.
    let sheltered = hunter && world.factions.get(&world.characters[&who].faction).is_some_and(|f| f.home == there);
    if there == m.place {
        if !sheltered && !actions::travelling(&world.characters[&who]) && rng.gen_bool(0.25) {
            fight_wild(world, content, id, &who, true, log);
        }
        return true;
    }
    walk(world, &m, &there) || hunter
}

/// A seeker takes the next road toward a place, a little slower than a walker.
fn walk(world: &mut World, m: &Creature, to: &str) -> bool {
    let id = m.id;
    let Some(next) = world.route(&m.place, to, guide(m)).and_then(|(_, p)| p.first().cloned()) else { return false };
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
    // Menders who stop are told once a people, not once a skeleton.
    let mut stopped: Vec<String> = vec![];
    // Raiders beaten back, told once a place: Severine's 27 skeletons made 27 lines (session 479).
    let mut beaten: Vec<(String, String, Option<String>, String, u32)> = vec![];
    for id in ids {
        let Some(idx) = world.creatures.iter().position(|m| m.id == id) else { continue };
        let mut m = world.creatures[idx].clone();
        if m.busy_until > tick {
            continue;
        }
        let arrived = m.heading.is_some();
        if let Some(h) = m.heading.take() {
            m.place = h;
        }
        if m.faction.is_none() {
            if let Some(def) = content.wild.get(&m.kind) {
                let place = m.place.clone();
                world.creatures[idx] = m;
                // A company of the roads (loot.rs) makes for where its prey's fattest wagon calls next, off the
                // prey's own home, and lies in wait there: economy::waylaid falls on the wagon as it comes in.
                // Other peoples' markets count: kept off every home, it found no stop in 20 sessions, as the
                // Pact's and the Library's bare wagons call only at other homes (session 1802).
                if let Some(prey) = world.creatures[idx].preys.clone() {
                    let m = world.creatures[idx].clone();
                    let roads = |to: &String| *to == place || world.route(&place, to, guide(&m)).is_some();
                    let stop = world.factions.get(&prey).and_then(|f| f.wagons.iter().filter(|w| w.heading.as_ref().is_some_and(|h| *h != f.home && roads(h))).max_by_key(|w| w.purse)).and_then(|w| w.heading.clone());
                    // With no wagon in reach by road it rides on the prey's folk out at work off any home: the
                    // Pact's wagons all sailed for Isola Ardente, an island no lance rides to, and the company sat
                    // below Bloodbriar its 3 days, three times in 20 sessions, and nothing came of it (session 1814).
                    let homes: Vec<&String> = world.factions.values().map(|f| &f.home).collect();
                    let out: Vec<&Character> = world.characters.values().filter(|c| c.alive && c.faction == prey && !homes.contains(&&c.place) && !actions::travelling(c) && !actions::senseless(c) && roads(&c.place)).collect();
                    let field = stop.is_none().then(|| out.iter().map(|c| &c.place).max_by_key(|p| out.iter().filter(|c| c.place == **p).count()).cloned()).flatten();
                    let folk: Vec<String> = out.iter().filter(|c| c.place == place).map(|c| c.id.clone()).collect();
                    match stop.or(field) {
                        Some(to) if to != place && walk(world, &m, &to) => {}
                        _ => {
                            // Lying in wait is not busy: busy_until an hour on hid the company from every
                            // fight option, and the League, 2059 coins of its wagons on 5 slave-takers at
                            // its own home (win ~100%), was offered only a band (session 2086).
                            if let Some(v) = folk.choose(&mut rng).filter(|_| rng.gen_bool(AMBUSH)) {
                                fight_wild(world, content, id, v, true, log);
                            }
                        }
                    }
                    continue;
                }
                if hunt(world, content, id, &mut rng, log) {
                    continue;
                }
                // Wights and the drowned let Vel's dead walk the barrows unharmed: the graves are theirs to rob.
                let kin = |c: &Character| !def.species.is_empty() && c.species == def.species;
                let home = world.factions.iter().find(|(_, f)| f.home == place).map(|(k, _)| k.clone());
                if let Some(fid) = home.filter(|f| def.aggressive && !world.characters.values().filter(|c| c.alive && &c.faction == f).all(kin)) {
                    beasts_attack(world, content, &fid, &place, log);
                } else if world.creatures[idx].guards == 0 && !gorged(content, &world.creatures[idx]) && rng.gen_bool(if def.roams { ROAM } else { WANDER }) {
                    wander(world, content, id, &mut rng);
                } else if def.aggressive && rng.gen_bool(AMBUSH) {
                    // A beast leaves the senseless lie: a troll felled Mordekai six times in a day at the
                    // Deep Stair, each fall keeping him down for the next, so he never woke to flee (w1, session 261).
                    let all: Vec<&Character> = world.characters.values().filter(|c| c.alive && c.place == place && !actions::travelling(c) && !kin(c) && !actions::senseless(c) && !crate::wyrm::is(c)).collect();
                    // Jaquki's march-mantle (session 1691): the living lying in wait pass its wearer over; the dead do not.
                    let (hid, near): (Vec<&Character>, Vec<&Character>) = all.into_iter().partition(|c| def.species.is_empty() && actions::mantle(c, content).is_some());
                    let (hid, near): (Vec<String>, Vec<String>) = (hid.iter().map(|c| c.id.clone()).collect(), near.iter().map(|c| c.id.clone()).collect());
                    for h in &hid {
                        actions::wear(world, content, h, Some("mantle"), log);
                    }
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
        if loaded > 0 && (loaded >= carry || matches!(m.order, Order::Raid { .. } | Order::Idle | Order::Guard | Order::Hold { .. } | Order::Mend | Order::Patrol)) {
            // Where its people's wagons call, a labourer leaves its load in the work's store and
            // goes back to work: the wagon brings it home (regions, Nov 8 2026).
            let fid = m.faction.clone().unwrap_or_default();
            let wagons = world.factions.get(&fid).is_some_and(|f| !f.wagons.is_empty());
            if wagons && matches!(m.order, Order::Gather { .. }) && home.as_ref() != Some(&m.place) {
                let place = m.place.clone();
                if let Some(b) = world.places.get_mut(&place).and_then(|p| {
                    let works: Vec<u64> = p.resources.iter().filter_map(|r| r.building).collect();
                    p.buildings.iter_mut().find(|b| b.faction.as_deref() == Some(fid.as_str()) && works.contains(&b.id))
                }) {
                    for (k, v) in std::mem::take(&mut m.carrying) {
                        bag_add(&mut b.stash, &k, v);
                    }
                    world.creatures[idx] = m;
                    continue;
                }
            }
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
            Order::Idle => {
                if let Some((place, item)) = find_work(world, content, &m, kind.as_ref()) {
                    let what = world.places[&place].buildings.iter().find(|b| world.places[&place].resources.iter().any(|r| r.building == Some(b.id) && r.def.item == item)).map_or(format!("gather {}", content.item_name(&item)), |b| format!("work the {}", content.building_name(&b.kind)));
                    log.push(tick, "minion_work", Some(&m.place), &[], format!("A {} of {} goes to {what} at {}.", world.kind_name(&m.kind), world.factions[m.faction.as_ref().unwrap()].name, world.places[&place].name));
                    m.order = Order::Gather { place: place.clone(), item, mend: false };
                    travel(world, &mut m, &place);
                }
            }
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
            Order::Gather { place, item, mend } => {
                // Spies may stir a people's labourers to half pace (spy.rs).
                let stirred = if m.faction.as_deref().is_some_and(|f| crate::spy::slowed(world, f)) { 0.5 } else { 1.0 };
                // Minions gather till the store is full. Sent by mending, they go back to it once it holds
                // what mending wanted: the Pact's five fetched bones for the wall of skulls, then idled, and
                // Handyman ordered mending five times in a day, never done (w1, session 1362).
                let done = mend && m.faction.as_deref().is_some_and(|f| world.factions[f].stockpile.get(&item).copied().unwrap_or(0) >= STOCK_ENOUGH);
                let can = |p: &str, r: &Resource| r.def.item == item && kind.as_ref().is_none_or(|k| k.can_gather(&r.def.skill)) && may_take(world, &m, p, r);
                let ok: Vec<bool> = world.places[&place].resources.iter().map(|r| can(&place, r)).collect();
                let dry = m.place == place && world.places[&place].resources.iter().zip(&ok).filter(|(_, ok)| **ok).all(|(r, _)| r.def.stock < 1.0);
                // No one goes on after a good its people's voice wants less of: the Brotherhood set stone
                // -1 and held 1,219, yet Velora's five quarrymen went from pit to pit after it (w1, session
                // 1671, chat note 452.1); they idle, and find_work sets them to what is wanted.
                // The voice's less stops them at once, not only at a spent source (the user, Nov 18 2026:
                // the panel's − changed nothing one could see while the hands went on).
                let less = !mend && m.faction.as_deref().is_some_and(|f| world.factions[f].produce.get(&item).is_some_and(|w| *w < 0));
                if less {
                    m.order = Order::Idle;
                    log.push(tick, "minion_idle", Some(&m.place), &[], format!("A {} of {} stops gathering {item}: its people want less of it.", world.kind_name(&m.kind), m.faction.as_deref().and_then(|f| world.factions.get(f)).map_or(String::new(), |f| f.name.clone())));
                } else if done || m.faction.as_deref().is_some_and(|f| no_room(world, content, f, &item)) {
                    m.order = if mend { Order::Mend } else { Order::Idle };
                    let held = m.faction.as_deref().is_some_and(|f| world.factions[f].hold.get(&item).is_some_and(|n| world.factions[f].stockpile.get(&item).copied().unwrap_or(0) >= *n));
                    let why = if done { "the stockpile holds enough; it goes back to mending" } else if mend { "the stockpile is full; it goes back to mending" } else if held { "the stockpile holds what its people would keep of it" } else { "the stockpile is full" };
                    log.push(tick, "minion_idle", Some(&m.place), &[], format!("A {} of {} stops gathering {item}: {why}.", world.kind_name(&m.kind), m.faction.as_deref().and_then(|f| world.factions.get(f)).map_or(String::new(), |f| f.name.clone())));
                } else if m.place != place {
                    travel(world, &mut m, &place);
                // A spent source with plenty of it in store sends them back to the people's spread of work
                // (find_work): eight hands sent for wood went as one herd from wood to wood for days, the store
                // holding 241, while its marked goods lay ungathered (w1, sessions 1683-1712).
                } else if let Some(n) = m.faction.as_deref().map(|f| world.factions[f].stockpile.get(&item).copied().unwrap_or(0)).filter(|n| dry && !mend && *n >= STOCK_ENOUGH) {
                    log.push(tick, "minion_idle", Some(&m.place), &[], format!("A {} of {} finds the {item} at {} spent and goes to other work: the store holds {n}.", world.kind_name(&m.kind), m.faction.as_deref().map_or(String::new(), |f| world.factions[f].name.clone()), world.places[&place].name));
                    m.order = Order::Idle;
                // A dry source sends them on to the nearest place that holds some: Nagash's four skeletons
                // dug Grey Quarry's spent stone for days, and he ordered them there again 7 times (w1, session 682).
                // Enough for those already going there too, so a herd splits over the sources: seven hands
                // after berries emptied each bush in an hour and went on together, 176 times, bringing none home.
                // Within their leash of home or a shrine, as a command is: the Library's skeletons went on to
                // the Fir Windthrow and Timber Hulk, 10h out, and Bennet, shown them there, was refused
                // sending more after them 5 times (w1, session 2388).
                } else if let Some(next) = {
                    let far = if dry { world.distances(&m.place, guide(&m)) } else { BTreeMap::new() };
                    let going = |p: &str| world.creatures.iter().filter(|o| o.id != m.id && o.faction == m.faction && o.owner == m.owner && matches!(&o.order, Order::Gather { place: q, item: i, .. } if q == p && *i == item)).count() as f32;
                    let leash = kind.as_ref().map_or(0, |k| k.leash);
                    let anchors: Vec<(String, BTreeMap<String, u64>)> = match (&home, &m.faction) {
                        (Some(h), Some(f)) if dry && leash > 0 => std::iter::once(h.clone())
                            .chain(world.places.iter().filter(|(_, p)| p.buildings.iter().any(|b| b.faction.as_ref() == Some(f) && content.buildings.get(&b.kind).is_some_and(|d| d.anchor))).map(|(pid, _)| pid.clone()))
                            .map(|a| { let d = world.distances(&a, f); (a, d) }).collect(),
                        _ => vec![],
                    };
                    let tethered = |p: &str| anchors.is_empty() || anchors.iter().any(|(a, d)| a == p || d.get(p).is_some_and(|h| *h <= leash));
                    far.into_iter().filter(|(p, _)| *p != place && tethered(p) && world.places[p].resources.iter().filter(|r| can(p, r)).map(|r| r.def.stock).sum::<f32>() >= 10.0 * (going(p) + 1.0)).min_by_key(|(_, h)| *h).map(|(p, _)| p)
                } {
                    let (from, to) = (world.places[&place].name.clone(), world.places[&next].name.clone());
                    log.push(tick, "minion_move", Some(&m.place), &[], format!("A {} of {} finds the {item} at {from} spent and goes on to gather it at {to}.", world.kind_name(&m.kind), m.faction.as_deref().and_then(|f| world.factions.get(f)).map_or(String::new(), |f| f.name.clone())));
                    m.order = Order::Gather { place: next.clone(), item, mend };
                    travel(world, &mut m, &next);
                // Sent by mending to a spent source with none other near, they go back to mend what the store covers.
                } else if dry && mend {
                    m.order = Order::Mend;
                // The richest source: the Verge's bare roadside stone held 1 while its two pits held 100,
                // and the sellswords dug the bare one (w1, session 162).
                // Its own people's works before the bare land: a mine's ore face before the
                // seam by hand, four times slower (regions, Nov 8 2026).
                } else if let Some(r) = world.places.get_mut(&place).and_then(|p| {
                    let own: Vec<u64> = p.buildings.iter().filter(|b| b.faction.is_some() && b.faction == m.faction).map(|b| b.id).collect();
                    let works = |r: &Resource| r.building.is_some_and(|b| own.contains(&b)) && r.def.stock >= 1.0;
                    p.resources.iter_mut().zip(&ok).filter(|(_, ok)| **ok).map(|(r, _)| r).max_by(|a, b| works(a).cmp(&works(b)).then(a.def.stock.total_cmp(&b.def.stock)))
                }) {
                    let rate = stirred * kind.as_ref().map_or(0.5, |k| k.gather_rate) / r.def.hours_per_unit;
                    let got = if rng.gen_bool((rate.fract() as f64).clamp(0.0, 1.0)) { rate.ceil() } else { rate.floor() } as u32;
                    let got = got.min(r.def.stock.floor() as u32);
                    r.def.stock -= got as f32;
                    r.used = tick;
                    bag_add(&mut m.carrying, &item, got);
                }
            }
            // The most worn of their people's buildings at home, an hour's mending at their pace
            // (a builder's at gather rate x), its materials from the stockpile; done or short, they idle.
            Order::Mend => match (&home, m.faction.clone()) {
                (Some(h), _) if &m.place != h => travel(world, &mut m, h),
                (Some(h), Some(f)) => {
                    let pts = actions::REPAIR_PER_HOUR * kind.as_ref().map_or(0.5, |k| k.gather_rate);
                    // What the store covers first, the most worn of those; only when it covers none do they
                    // fetch: the Pact's 12 waited at spent Mirelake for the clay of one house while some 30 of
                    // its buildings stood at 26-30% (w1, session 2200).
                    let free = |b: &Building| actions::unclaimed(world, content, &f, world.factions[&f].stockpile.clone(), &content.buildings[&b.kind].cost);
                    let ready = |b: &Building| actions::covers(content, &free(b), &actions::mend_need(content, b, pts.min(100.0 - b.condition)));
                    let worn = world.places[h].buildings.iter().filter(|b| b.faction.as_deref() == Some(f.as_str()) && b.condition < 100.0).min_by(|a, b| ready(b).cmp(&ready(a)).then(a.condition.total_cmp(&b.condition))).map(|b| (b.id, b.clone()));
                    let why = match worn {
                        None => Some(("every building at home is sound".to_string(), Bag::new())),
                        Some((bid, b)) => {
                            let pts = pts.min(100.0 - b.condition);
                            let need = actions::mend_need(content, &b, pts);
                            let held = free(&b);
                            let store = &mut world.factions.get_mut(&f).unwrap().stockpile;
                            if actions::covers(content, &held, &need) {
                                let (give, spare) = actions::mend_spend(content, &held, &need);
                                for (k, v) in &give {
                                    crate::state::bag_take(store, k, *v);
                                }
                                for (k, v) in &spare {
                                    crate::state::bag_add(store, k, *v);
                                }
                                let x = world.places.get_mut(h).unwrap().buildings.iter_mut().find(|x| x.id == bid).unwrap();
                                (x.condition, x.used) = ((x.condition + pts).min(100.0), tick);
                                None
                            } else {
                                let short = crate::state::bag_missing(&actions::cover(content, &held, &need).1, &need);
                                Some((format!("the stockpile lacks {} to mend the {}", content.bag_text(&short), content.building_name(&b.kind)), short))
                            }
                        }
                    };
                    if let Some((why, short)) = why {
                        // Short, they go and gather what is lacking: Nagash ordered his knights to mend 30 times
                        // in a day while they idled for want of 2 stone, 5h from stone (w1, session 780).
                        let far = if short.is_empty() { BTreeMap::new() } else { world.distances(&m.place, guide(&m)) };
                        let fetch = short.keys().filter(|item| !no_room(world, content, &f, item)).find_map(|item| {
                            let can = |p: &str, r: &Resource| &r.def.item == item && r.def.stock >= 10.0 && kind.as_ref().is_none_or(|k| k.can_gather(&r.def.skill)) && may_take(world, &m, p, r);
                            far.iter().filter(|(p, _)| world.places[*p].resources.iter().any(|r| can(p, r))).min_by_key(|(_, h)| **h).map(|(p, _)| (p.clone(), item.clone()))
                        });
                        let then = fetch.as_ref().map_or(String::new(), |(p, item)| format!("; they go to gather {} at {}", content.item_name(item), world.places[p].name));
                        m.order = fetch.map_or(Order::Idle, |(place, item)| Order::Gather { place, item, mend: true });
                        if !stopped.contains(&f) {
                            log.push(tick, "minion_idle", Some(h), &[], format!("{}'s minions stop mending: {why}{then}.", world.factions[&f].name));
                            stopped.push(f.clone());
                        }
                    }
                }
                _ => m.order = Order::Idle,
            },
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
            // Burn what of the enemy's stands unguarded here, else fall on its weaker folk here, else go
            // for the nearest such within 12h (and their leash), else home.
            Order::Patrol => {
                let Some(f) = m.faction.clone() else { m.order = Order::Idle; world.creatures[idx] = m; continue };
                let here = m.place.clone();
                let name = kind.as_ref().map_or(m.kind.clone(), |k| k.name.clone());
                // Set alight, it burns down once the fire has taken (4h), if its people have not come:
                // six men-at-arms burnt 30 of the Brotherhood's buildings in 48 scripted hours, each at once.
                // The fire set, not any here: with A's and B's buildings side by side, A's defender came
                // to put out A's, and it burnt down all the same as B's stood unguarded (Dec 2 2026).
                let lit = m.burning.take().filter(|bid| world.places[&here].buildings.iter().any(|b| b.id == *bid && actions::can_burn(world, &f, &here, b)));
                if let Some(bid) = lit {
                    let b = world.places[&here].buildings.iter().find(|b| b.id == bid).cloned().unwrap();
                    let owner = b.faction.clone().unwrap();
                    actions::tear_down(world, content, &here, bid, true);
                    actions::scorch(world, content, &here, &owner);
                    crate::war::points(world, &f, &owner, crate::war::BURNT);
                    let text = format!("A {name} of {} burns down {}' {} at {}!", world.factions[&f].name, world.factions[&owner].name, content.building_name(&b.kind), world.place_name(&here));
                    log.push_data(tick, "raze", Some(&here), &[], text, serde_json::json!({"news_for": owner}));
                } else if let Some(bid) = actions::burnable(world, &f, &here) {
                    let b = world.places[&here].buildings.iter().find(|b| b.id == bid).cloned().unwrap();
                    let owner = b.faction.clone().unwrap();
                    // Those of a patrol together tend one fire, told once.
                    if !world.creatures.iter().any(|x| x.id != m.id && x.faction == m.faction && x.place == here && x.burning == Some(bid)) {
                        let text = format!("A {name} of {} sets fire to {}' {} at {}: it burns down in 4 hours unless they come.", world.factions[&f].name, world.factions[&owner].name, content.building_name(&b.kind), world.place_name(&here));
                        log.push_data(tick, "raze", Some(&here), &[], text, serde_json::json!({"news_for": owner}));
                    }
                    (m.burning, m.busy_until) = (Some(bid), tick + 4);
                } else if against(world, &f, &here).is_empty() || fought.contains(&here) {
                    let home_from = home.as_ref().map(|h| world.distances(h, guide(&m))).unwrap_or_default();
                    let leash = kind.as_ref().map_or(0, |k| k.leash);
                    let goal = world.distances(&here, guide(&m)).into_iter()
                        .filter(|(p, h)| *p != here && *h <= 12 && (leash == 0 || home_from.get(p).is_some_and(|d| *d <= leash)) && actions::burnable(world, &f, p).is_some())
                        .min_by_key(|(_, h)| *h).map(|(p, _)| p);
                    match (goal, &home) {
                        (Some(p), _) => travel(world, &mut m, &p),
                        (None, Some(h)) if &here != h => travel(world, &mut m, h),
                        _ => {}
                    }
                } else {
                    fought.push(here.clone());
                    world.creatures[idx] = m.clone();
                    if !clash(world, content, &f, &here, log) {
                        hold_fight(world, content, &f, &here, log);
                    }
                    continue;
                }
            }
            Order::Raid { place } => {
                if m.place != place {
                    travel(world, &mut m, &place);
                } else if arrived || (!crate::sim::is_night(tick) && world.factions.values().any(|f| f.home == place)) {
                    // Come by day, they lie up outside and strike after dark, when its sleepers do not stand.
                    // Come by night, they lie up the hour they arrive, so the company strikes together: each
                    // struck as it landed, before the rest had, and fell alone; the Pact's 44, told 100 in 100,
                    // lost 22 at the Stair and every minion raid in 40 sessions failed (w1, session 2206).
                } else {
                    let target = world.factions.iter().find(|(fid, f)| f.home == place && !world.sheltered(fid, &place)).map(|(k, _)| k.clone());
                    if let Some(fid) = target {
                        // Raiders at the target fight together; alone a skeleton almost always fell (review).
                        let kin = |x: &Creature| world.minion_strength(x);
                        let strength = world.minion_strength(&m)
                            + world.creatures.iter().filter(|x| x.id != m.id && x.place == place && x.heading.is_none() && x.faction == m.faction && x.order == m.order).map(kin).sum::<i32>();
                        let defenders = actions::minion_raid_defense(world, content, &fid, &place);
                        let atk = actions::raid_roll(strength, rng.gen_range(1..=20));
                        let def = actions::raid_roll(defenders, rng.gen_range(1..=20));
                        let fname = world.factions[&fid].name.clone();
                        if atk > def {
                            let stolen = actions::steal(world, content, &fid, &Default::default(), carry);
                            log.push_data(tick, "raid", Some(&place), &[], format!("A {} of {} raids {} and makes off with {}!", world.kind_name(&m.kind), m.faction.as_deref().and_then(|f| world.factions.get(f)).map_or("nobody".into(), |f| f.name.clone()), fname, if stolen.is_empty() { "nothing".into() } else { content.bag_text(&stolen) }), serde_json::json!({"news_for": fid}));
                            m.carrying = stolen;
                            if m.carrying.is_empty() {
                                m.order = Order::Idle;
                            }
                        } else {
                            match beaten.iter_mut().find(|b| b.0 == place && b.1 == world.kind_name(&m.kind) && b.2 == m.faction) {
                                Some(b) => b.4 += 1,
                                None => beaten.push((place.clone(), world.kind_name(&m.kind).to_string(), m.faction.clone(), fname, 1)),
                            }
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
    for (place, kind, faction, fname, n) in beaten {
        let text = if n == 1 { format!("A raiding {kind} is beaten back at {fname} and falls.") } else { format!("{n} raiding {} are beaten back at {fname} and fall.", crate::combat::many(&kind)) };
        log.push_data(tick, "raid", Some(&place), &[], text, serde_json::json!({"news_for": faction}));
    }
}
