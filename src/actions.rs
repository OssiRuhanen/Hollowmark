//! Generic verbs: what a character can do here and now, validation of a
//! proposed action, and its effects. Model output is untrusted; everything is
//! checked here before it touches the world.

use crate::content::{Bag, Content};
use crate::events::Log;
use crate::state::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;

fn one() -> u32 {
    1
}
fn two() -> u32 {
    2
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "verb", rename_all = "snake_case")]
pub enum Action {
    Move { to: String },
    /// `at` is the building a resource comes from (a farm, a coppice); none for the land's own.
    Gather { item: String, #[serde(default = "two")] hours: u32, #[serde(default, skip_serializing_if = "Option::is_none")] at: Option<u64> },
    Craft { recipe: String, #[serde(default = "one")] times: u32 },
    Build { building: String },
    Upgrade { building: u64 },
    Work { site: u64, #[serde(default = "two")] hours: u32 },
    Demolish { building: u64 },
    Talk { to: String, #[serde(default)] about: String },
    Give { to: String, items: Bag },
    Offer { to: String, give: Bag, want: Bag, #[serde(default)] pay_later_hours: u32 },
    Accept { offer: u64 },
    Decline { offer: u64 },
    Deposit { items: Bag },
    Withdraw { items: Bag },
    Post { text: String },
    Attack { target: String },
    Raid { #[serde(default)] want: Bag },
    /// Take a handful from someone or a stockpile here, hoping nobody sees.
    Steal { from: String, items: Bag },
    /// Slip a dose of poison into the food of someone here.
    Poison { target: String },
    Command { order: String, #[serde(default)] place: String, #[serde(default)] item: String, #[serde(default)] count: u32 },
    Rest { #[serde(default = "one")] hours: u32 },
    Invent { text: String },
    Explore,
    /// Take what lies on the ground here (all of it when items is empty).
    Pickup { #[serde(default)] items: Bag },
    /// A motion for the council's evening vote (see state::Motion).
    Propose { motion: String, #[serde(default)] building: u64, #[serde(default)] to: String, #[serde(default)] coins: u32, #[serde(default)] faction: String, #[serde(default)] why: String },
}

/// One numbered option shown to the model. `template` is the action JSON; the
/// model fills or overrides fields with `args`.
pub struct Choice {
    pub label: String,
    pub template: Value,
    pub args: &'static str,
}

pub fn travelling(c: &Character) -> bool {
    matches!(c.activity.as_ref().map(|a| &a.action), Some(Action::Move { .. }))
}

// At most three conversations started per day; in session 2 half of all
// decisions were talk and plans stalled in coordination.
fn talks_today(world: &World, c: &Character) -> usize {
    let day_start = world.tick - hour_of(world.tick);
    c.thoughts.iter().filter(|t| t.tick >= day_start && t.action.starts_with("talk with") && t.failed.is_none()).count()
}

// Talking again within a few hours mostly repeats itself (seen in session 1).
fn talked_lately(world: &World, c: &Character, o: &Character) -> bool {
    c.mind.last_talk.get(&o.id).is_some_and(|t| world.tick < t + 4) || o.mind.last_talk.get(&c.id).is_some_and(|t| world.tick < t + 4)
}

fn can_talk(world: &World, c: &Character, o: &Character) -> bool {
    talks_today(world, c) < 3 && !talked_lately(world, c, o)
}

/// Why someone here has no "talk with" option. Without it, models tried to
/// speak through empty gives (seen in session 29).
pub fn talk_note(world: &World, cid: &str) -> Option<String> {
    let c = &world.characters[cid];
    let others = present(world, cid);
    if others.is_empty() {
        return None;
    }
    if talks_today(world, c) >= 3 {
        return Some("You have started three conversations today; talk again tomorrow, or post a notice.".into());
    }
    let waiting: Vec<&str> = others.iter().filter(|o| talked_lately(world, c, o)).map(|o| o.name.as_str()).collect();
    (!waiting.is_empty()).then(|| format!("You talked with {} in the last few hours; act on what you agreed first.", waiting.join(", ")))
}

/// Someone who left or died is not merely elsewhere; in session 29 two
/// characters spent days carrying planks to a man who had left a month before.
fn not_here(world: &World, id: &str) -> String {
    match world.characters.get(id) {
        None => format!("no one called {id} lives in the valley now"),
        Some(o) if !o.alive => format!("{} is dead", o.name),
        Some(o) => format!("{} is not here", o.name),
    }
}

/// Whether a stockpile takes these items. Water by a well need not be stored:
/// in session 29 it filled Grey Wardens' stockpile and bread no longer fit.
fn stock_room(world: &World, content: &Content, fid: &str, items: &Bag) -> Result<(), String> {
    if let Some(k) = items.keys().find(|k| world.drawn_at_home(fid, k, content)) {
        return Err(format!("{} is drawn fresh here whenever it is needed; it need not be stored", content.item_name(k)));
    }
    let adding: u32 = items.iter().filter(|(k, _)| *k != COINS).map(|(_, v)| v).sum();
    let held = world.stock_held(fid, content);
    let room = world.stock_capacity(fid, content).saturating_sub(held);
    if adding > room {
        return Err(format!("the stockpile is full ({held} items, room for {room} more); build a storehouse or use what is stored"));
    }
    Ok(())
}

/// The council meets every evening at its home; motions wait until then.
pub const COUNCIL_HOUR: u64 = 20;
/// Councils meet once a week: daily meetings turned into politicking (session 33).
pub const COUNCIL_EVERY: u64 = 7;

/// Does this faction's council meet now? Weekly, or the first evening its
/// people have no building plan (none yet, or all of it built).
pub fn council_now(world: &World, fid: &str) -> bool {
    hour_of(world.tick) == COUNCIL_HOUR && (day_of(world.tick) % COUNCIL_EVERY == 0 || world.factions[fid].plan.is_empty())
}

/// When a faction's next council meets, as the characters read it.
pub fn next_council(world: &World, fid: &str) -> String {
    let mut day = day_of(world.tick);
    if hour_of(world.tick) >= COUNCIL_HOUR {
        day += 1;
    }
    if !world.factions.get(fid).is_some_and(|f| f.plan.is_empty()) {
        day = day.div_ceil(COUNCIL_EVERY) * COUNCIL_EVERY;
    }
    format!("Day {day} {COUNCIL_HOUR}:00")
}

pub fn find_faction(world: &World, s: &str) -> String {
    // "crimson_pact", "the_grey_wardens", "ashfordfolk" all name a faction (wild session 87).
    let key = |x: &str| norm(x).trim_start_matches("the_").replace('_', "");
    let n = key(s);
    world.factions.iter().find(|(k, f)| key(k) == n || key(&f.name) == n).map(|(k, _)| k.clone()).unwrap_or_else(|| norm(s))
}

pub fn motion_text(world: &World, content: &Content, m: &Motion) -> String {
    match m {
        Motion::Demolish { building } => {
            let kind = world.places.values().flat_map(|p| &p.buildings).find(|b| b.id == *building).map_or("building".to_string(), |b| content.buildings.get(&b.kind).map_or(b.kind.clone(), |d| d.name.clone()));
            format!("tear down the {kind} #{building}")
        }
        Motion::Pay { to, coins } => format!("pay {coins} coins from the treasury to {}", world.char_name(to)),
        Motion::War { faction } => format!("declare war on {}", world.factions.get(faction).map_or(faction.as_str(), |f| &f.name)),
        Motion::Peace { faction } => format!("make peace with {}", world.factions.get(faction).map_or(faction.as_str(), |f| &f.name)),
    }
}

/// Take a building down; half its cost comes back to its owner's stockpile
/// (or the ground when that is elsewhere).
pub fn tear_down(world: &mut World, content: &Content, here: &str, building: u64) -> Bag {
    let place = world.places.get_mut(here).unwrap();
    let Some(b) = place.buildings.iter().find(|x| x.id == building).cloned() else { return Bag::new() };
    place.buildings.retain(|x| x.id != building);
    place.resources.retain(|r| r.building != Some(building));
    let back: Bag = content.buildings[&b.kind].cost.iter().map(|(k, v)| (k.clone(), v / 2)).filter(|(_, v)| *v > 0).collect();
    match b.faction.as_ref().and_then(|fid| world.factions.get_mut(fid)).filter(|f| f.home == here) {
        Some(f) => back.iter().for_each(|(k, v)| bag_add(&mut f.stockpile, k, *v)),
        None => back.iter().for_each(|(k, v)| bag_add(&mut world.places.get_mut(here).unwrap().ground, k, *v)),
    }
    back
}

/// Count a meeting's votes and carry out what passed. A motion passes with
/// more yes than no and at least two yes (one in a faction of one).
pub fn settle_motions(world: &mut World, content: &Content, fid: &str, votes: &BTreeMap<u64, (u32, u32)>, log: &mut Log) {
    let tick = world.tick;
    let members = world.characters.values().filter(|c| c.alive && c.faction == fid).count() as u32;
    let f = world.factions.get_mut(fid).unwrap();
    let (decided, waiting): (Vec<Proposal>, Vec<Proposal>) = std::mem::take(&mut f.proposals).into_iter().partition(|p| votes.contains_key(&p.id));
    f.proposals = waiting;
    let (name, home) = (f.name.clone(), f.home.clone());
    for p in decided {
        let (yes, no) = votes[&p.id];
        let what = motion_text(world, content, &p.motion);
        if yes <= no || yes < 2.min(members) {
            log.push_data(tick, "council", Some(&home), &[&p.by], format!("The {name} council rejects motion #{} to {what} ({yes} for, {no} against).", p.id), json!({"news_for": fid}));
            continue;
        }
        let mut done = format!("The {name} council passes motion #{} to {what} ({yes} for, {no} against).", p.id);
        match &p.motion {
            Motion::Demolish { building } => {
                let back = tear_down(world, content, &home, *building);
                done += &format!(" {} is salvaged.", content.bag_text(&back));
            }
            Motion::Pay { to, coins } => {
                let f = world.factions.get_mut(fid).unwrap();
                match world.characters.get_mut(to).filter(|o| o.alive) {
                    Some(o) if f.treasury >= *coins => {
                        f.treasury -= coins;
                        o.coins += coins;
                    }
                    _ => done += " But it cannot be paid now.",
                }
            }
            Motion::War { faction } => {
                world.factions.get_mut(fid).unwrap().hostile.push(faction.clone());
                log.push_data(tick, "council", None, &[], format!("The {name} have declared war on you."), json!({"news_for": faction}));
            }
            Motion::Peace { faction } => {
                world.factions.get_mut(fid).unwrap().hostile.retain(|h| h != faction);
                if world.is_hostile(fid, faction) {
                    done += &format!(" The {} must make peace too.", world.factions[faction].name);
                }
                log.push_data(tick, "council", None, &[], format!("The {name} offer peace."), json!({"news_for": faction}));
            }
        }
        log.push_data(tick, "council", Some(&home), &[&p.by], done, json!({"news_for": fid}));
    }
}

pub fn present<'a>(world: &'a World, cid: &str) -> Vec<&'a Character> {
    let me = &world.characters[cid];
    world
        .characters
        .values()
        .filter(|c| c.id != cid && c.alive && c.place == me.place && !travelling(c))
        .collect()
}

fn is_present(world: &World, cid: &str, other: &str) -> bool {
    present(world, cid).iter().any(|c| c.id == other)
}

/// Move goods or coins from one person to another beside them, at once. Used
/// by the give verb and by a gift made while talking.
pub fn hand_over(world: &mut World, content: &Content, from: &str, to: &str, items: &Bag, log: &mut Log) -> Result<(), String> {
    let items = norm_bag(content, items);
    bag_parse_check(content, &items)?;
    if !is_present(world, from, to) {
        return Err(not_here(world, to));
    }
    hand_out(world, content, from, &items)?;
    char_give(world.characters.get_mut(to).unwrap(), &items);
    let text = format!("{} gives {} to {}.", world.char_name(from), bag_text_coins(content, &items), world.char_name(to));
    log.push(world.tick, "give", Some(&world.characters[from].place.clone()), &[from, to], text);
    settle_debts(world, content, from, to, &items, log);
    Ok(())
}

pub fn skill_level(c: &Character, skill: &str) -> u32 {
    level(c.skills.get(skill).copied().unwrap_or(0.0))
}

fn skill_mult(c: &Character, skill: &str) -> f32 {
    1.0 + 0.2 * skill_level(c, skill) as f32
}

/// The best tool held for a skill.
fn tool<'a>(c: &Character, content: &'a Content, skill: &str) -> Option<(&'a str, f32)> {
    c.inventory
        .iter()
        .filter(|(_, n)| **n > 0)
        .filter_map(|(id, _)| content.items.get_key_value(id.as_str()))
        .filter(|(_, i)| i.work > 0.0 && (i.skills.is_empty() || i.skills.iter().any(|s| s == skill)))
        .map(|(id, i)| (id.as_str(), i.work))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

fn tool_mult(c: &Character, content: &Content, skill: &str) -> f32 {
    tool(c, content, skill).map_or(1.0, |t| t.1)
}

/// The best weapon and the best armor held.
fn gear<'a>(c: &Character, content: &'a Content) -> Vec<(&'a str, i32)> {
    ["weapon", "armor"]
        .iter()
        .filter_map(|kind| {
            c.inventory
                .iter()
                .filter(|(_, n)| **n > 0)
                .filter_map(|(id, _)| content.items.get_key_value(id.as_str()))
                .filter(|(_, i)| i.kind == *kind && i.power > 0)
                .map(|(id, i)| (id.as_str(), i.power))
                .max_by_key(|g| g.1)
        })
        .collect()
}

/// Tools and gear wear out: a job may break the tool used for `skill`, a
/// fight (no skill) the weapon or armor. Smiths and leatherworkers stay busy.
pub fn wear(world: &mut World, content: &Content, cid: &str, skill: Option<&str>, log: &mut Log) {
    let c = &world.characters[cid];
    let used: Vec<&str> = match skill {
        Some(s) => tool(c, content, s).map(|t| t.0).into_iter().collect(),
        None => gear(c, content).into_iter().map(|g| g.0).collect(),
    };
    let mut rng = rand::thread_rng();
    for id in used {
        if rng.gen_bool(content.items[id].wear.clamp(0.0, 1.0) as f64) {
            let c = world.characters.get_mut(cid).unwrap();
            bag_take(&mut c.inventory, id, 1);
            let place = c.place.clone();
            log.push(world.tick, "broke", Some(&place), &[cid], format!("{}'s {} breaks.", world.char_name(cid), content.item_name(id)));
        }
    }
}

pub fn practice(c: &mut Character, skill: &str, hours: f32) {
    *c.skills.entry(skill.to_string()).or_insert(0.0) += hours;
}

/// Expected units from gathering `hours` at a resource.
pub fn gather_yield(c: &Character, content: &Content, r: &Resource, hours: u32) -> u32 {
    let rate = skill_mult(c, &r.def.skill) * tool_mult(c, content, &r.def.skill) / r.def.hours_per_unit;
    ((rate * hours as f32).floor() as u32).min(r.def.stock.floor() as u32)
}

/// Everything usable for building/crafting at this place: own inventory plus
/// the faction stockpile when at home.
pub fn usable_bag(world: &World, c: &Character) -> Bag {
    let mut bag = c.inventory.clone();
    if let Some(f) = world.factions.get(&c.faction) {
        if f.home == c.place {
            for (k, v) in &f.stockpile {
                bag_add(&mut bag, k, *v);
            }
        }
    }
    bag
}

fn char_has(c: &Character, bag: &Bag) -> bool {
    bag.iter().all(|(k, v)| {
        if k == COINS { c.coins >= *v } else { c.inventory.get(k).copied().unwrap_or(0) >= *v }
    })
}

/// Take a bag from someone who gives it away, or say what they do carry: Aldric
/// deposited 102 wood that was already in eleven times (wild session 88).
fn hand_out(world: &mut World, content: &Content, cid: &str, items: &Bag) -> Result<(), String> {
    let c = world.characters.get_mut(cid).unwrap();
    if char_take(c, items) {
        return Ok(());
    }
    let have: Bag = items.keys().map(|k| (k.clone(), if k == COINS { c.coins } else { c.inventory.get(k).copied().unwrap_or(0) })).collect();
    Err(format!("you don't have {}; you carry {}", bag_text_coins(content, items), bag_text_coins(content, &have)))
}

fn char_take(c: &mut Character, bag: &Bag) -> bool {
    if !char_has(c, bag) {
        return false;
    }
    for (k, v) in bag {
        if k == COINS {
            c.coins -= v;
        } else {
            bag_take(&mut c.inventory, k, *v);
        }
    }
    true
}

pub fn char_give(c: &mut Character, bag: &Bag) {
    for (k, v) in bag {
        if k == COINS {
            c.coins += v;
        } else {
            bag_add(&mut c.inventory, k, *v);
        }
    }
}

/// Consume `cost` from inventory first, then the faction stockpile (at home).
fn consume(world: &mut World, cid: &str, cost: &Bag) -> bool {
    let c = &world.characters[cid];
    if !bag_has(&usable_bag(world, c), cost) {
        return false;
    }
    let faction = c.faction.clone();
    let at_home = world.factions.get(&faction).is_some_and(|f| f.home == c.place);
    for (k, v) in cost {
        let c = world.characters.get_mut(cid).unwrap();
        let own = c.inventory.get(k).copied().unwrap_or(0).min(*v);
        bag_take(&mut c.inventory, k, own);
        let rest = v - own;
        if rest > 0 && at_home {
            bag_take(&mut world.factions.get_mut(&faction).unwrap().stockpile, k, rest);
        }
    }
    true
}

fn bag_parse_check(content: &Content, bag: &Bag) -> Result<(), String> {
    for (k, v) in bag {
        if k != COINS && !content.items.contains_key(k) {
            return Err(format!("'{k}' is not a known item"));
        }
        if *v == 0 {
            return Err(format!("amount of '{k}' must be at least 1"));
        }
    }
    if bag.is_empty() {
        return Err("no items named; this moves goods or coins, it is not a way to speak".into());
    }
    Ok(())
}

/// Why this character cannot lay the foundations of `bid` here, if anything
/// but the materials stops them. Shared by options, validation and goal hints.
pub fn build_blocker(world: &World, content: &Content, c: &Character, at: &str, bid: &str) -> Option<String> {
    let b = &content.buildings[bid];
    if let Some(f) = world.factions.get(&c.faction).filter(|f| !f.plan.is_empty()) {
        if !f.plan.iter().any(|p| p.upgrade.is_none() && p.building == bid && p.place == at) {
            return Some(format!("a {} at {} is not in your people's building plan; build what the plan names", b.name, world.place_name(at)));
        }
    }
    let lvl = skill_level(c, "building");
    if lvl < b.min_skill {
        return Some(format!("laying the foundations of a {} needs building level {} (yours {lvl}); a skilled builder must start it, then anyone can help", b.name, b.min_skill));
    }
    site_blocker(world, content, at, bid, &c.faction)
}

/// What about the place itself stops faction `fid` putting a `bid` up there.
pub fn site_blocker(world: &World, content: &Content, at: &str, bid: &str, fid: &str) -> Option<String> {
    let b = &content.buildings[bid];
    let place = &world.places[at];
    // Ashford stood at Grey Quarry three days unable to start its own pit beside
    // the Wardens' (wild session 42): another people's workings block only walls and halls.
    let mine = |x: &Building| b.resource.is_none() || x.faction.as_deref() == Some(fid);
    if !b.stacks() && world.has_building(at, bid, content) && place.buildings.iter().any(|x| x.kind == bid && mine(x)) {
        return Some(format!("{} already has a {}; use it, or upgrade it for more", place.name, b.name));
    }
    if let Some(item) = b.needs_land.as_ref().filter(|i| !place.resources.iter().any(|r| r.building.is_none() && &r.def.item == *i)) {
        return Some(format!("a {} goes only where the land itself yields {item}, not at {}", b.name, place.name));
    }
    if let Some(r) = b.requires.iter().find(|r| !world.has_building(at, r, content)) {
        return Some(format!("a {} needs a {} at {} first", b.name, content.buildings[r].name, place.name));
    }
    if b.plots == 0 && world.free_plots(at, content) < 1 {
        // Name the walls that could go up here next: nobody guessed them.
        let walls: Vec<String> = content.buildings.iter()
            .filter(|(id, d)| d.plots > 0 && !world.has_building(at, id, content) && d.requires.iter().all(|r| world.has_building(at, r, content)))
            .map(|(_, d)| format!("build a {} (+{} plots; {})", d.name, d.plots, content.bag_text(&world.build_cost(at, d))))
            .collect();
        let grow = if walls.is_empty() { "a wall would enlarge it".to_string() } else { format!("{} to enlarge it", walls.join(" or ")) };
        // Not "tear something down": Vel razed 13 of its own buildings over
        // two sessions hunting for one plot. Point at room next door instead.
        let room: Vec<String> = world.roads_from(at).iter()
            .filter(|n| world.free_plots(n, content) > 0)
            .map(|n| format!("{} ({} free)", world.places[n].name, world.free_plots(n, content)))
            .collect();
        let next = if room.is_empty() { String::new() } else { format!(", or build next door: {}", room.join(", ")) };
        return Some(format!("no free building plot at {}; {grow}{next}", place.name));
    }
    None
}

/// What a faction could put in its building plan, numbered for the model.
/// Land-bound buildings go to the nearest place whose land fits; one upgrade
/// a kind, the lowest level first.
pub fn plan_menu(world: &World, content: &Content, fid: &str) -> Vec<(Planned, String)> {
    let home = &world.factions[fid].home;
    let nearest = |bid: &str| {
        world.places.keys()
            .filter(|p| *p == home || !world.factions.values().any(|f| &f.home == *p))
            .filter(|p| site_blocker(world, content, p, bid, fid).is_none())
            .filter_map(|p| if p == home { Some((0, p.clone())) } else { world.route(home, p).map(|(h, _)| (h, p.clone())) })
            .min()
            .map(|(_, p)| p)
    };
    // A full home left Ashford's menu with a coppice and upgrades while its
    // people begged for a well and a care house (session 54): when home has
    // no plot, offer the nearest free land that is nobody's home.
    let full = world.free_plots(home, content) < 1;
    let mut out = vec![];
    for (bid, def) in &content.buildings {
        let at = if def.needs_land.is_some() || full && def.plots == 0 {
            nearest(bid)
        } else {
            Some(home.clone()).filter(|h| site_blocker(world, content, h, bid, fid).is_none())
        };
        if let Some(at) = at {
            let cost = world.build_cost(&at, def);
            out.push((Planned { building: bid.clone(), place: at.clone(), upgrade: None }, format!("build a {} at {} ({}; {} work hours): {}", def.name, world.place_name(&at), content.bag_text(&cost), def.work, def.note)));
        }
    }
    let mut mine: Vec<(&String, &Building)> = world.places.iter().flat_map(|(pid, p)| p.buildings.iter().map(move |b| (pid, b))).filter(|(_, b)| b.faction.as_deref() == Some(fid) && b.level < MAX_LEVEL).collect();
    mine.sort_by_key(|(_, b)| b.level);
    let mut seen = std::collections::BTreeSet::new();
    for (pid, b) in mine {
        let Some(def) = content.buildings.get(&b.kind).filter(|_| seen.insert(b.kind.clone())) else { continue };
        let cost = World::upgrade_cost(def, b.level);
        out.push((Planned { building: b.kind.clone(), place: pid.clone(), upgrade: Some(b.id) }, format!("upgrade the {} #{} at {} to level {} ({}; {} work hours)", def.name, b.id, world.place_name(pid), b.level + 1, content.bag_text(&cost), def.work * b.level)));
    }
    out
}

/// The faction's plan as its members read it: what each item still needs,
/// and all that the unstarted items still lack.
pub fn plan_text(world: &World, content: &Content, fid: &str) -> (String, Bag) {
    let f = &world.factions[fid];
    let mut s = String::new();
    let mut lacks = Bag::new();
    for (i, p) in f.plan.iter().enumerate() {
        let Some(def) = content.buildings.get(&p.building) else { continue };
        let what = match p.upgrade {
            Some(id) => format!("upgrade the {} #{id} at {}", def.name, world.place_name(&p.place)),
            None => format!("a {} at {}", def.name, world.place_name(&p.place)),
        };
        let site = world.places.get(&p.place).and_then(|pl| pl.sites.iter().find(|x| x.kind == p.building && x.upgrade == p.upgrade && x.faction.as_deref() == Some(fid)));
        let state = match site {
            Some(x) => format!("under construction #{}, {:.0}/{:.0} work hours: go and work on it", x.id, x.work_done, x.work_needed),
            None => {
                let cost = match p.upgrade.and_then(|id| world.places[&p.place].buildings.iter().find(|b| b.id == id)) {
                    Some(b) => World::upgrade_cost(def, b.level),
                    None => world.build_cost(&p.place, def),
                };
                let short = if p.place == f.home { bag_missing(&f.stockpile, &cost) } else { cost.clone() };
                for (k, n) in &short { *lacks.entry(k.clone()).or_default() += n }
                let bring = if short.is_empty() { "the stockpile holds it all: start it".to_string() } else if p.place == f.home { format!("the stockpile still lacks {}", content.bag_text(&short)) } else { format!("bring {} there", content.bag_text(&short)) };
                format!("not started; costs {}; {bring}", content.bag_text(&cost))
            }
        };
        let _ = writeln!(s, "  {}. {what}: {state}", i + 1);
    }
    (s, lacks)
}

/// Why a recipe cannot be made here by this character, if it cannot. The
/// options and `begin` both ask this, so an offered craft does not fail.
pub fn craft_blocker(world: &World, content: &Content, c: &Character, rid: &str) -> Option<String> {
    let Some(r) = content.recipes.get(rid) else { return Some(format!("no recipe '{rid}'")) };
    if let Some(st) = r.station.as_ref().filter(|st| world.station_level(&c.place, st, content) == 0) {
        return Some(format!("{rid} needs a {st}, and there is none here"));
    }
    if skill_level(c, &r.skill) < r.min_skill {
        return Some(format!("{rid} needs {} level {}", r.skill, r.min_skill));
    }
    if r.creature.is_some() && world.minion_room(&c.faction, content) == 0 {
        return Some("no room for more minions; build another ossuary".into());
    }
    None
}

fn in_enemy_home(world: &World, c: &Character) -> bool {
    world.factions.iter().any(|(fid, f)| f.home == c.place && world.is_hostile(fid, &c.faction))
}

pub fn can_command(world: &World, c: &Character) -> bool {
    (c.leader || skill_level(c, "necromancy") >= 1) && world.minion_count(&c.faction) > 0
}

/// The options shown to a character this turn. Only things that can succeed
/// right now are listed; plan hints (view.rs) cover what is missing.
/// One notice a day: boards were a quarter of all decisions.
fn posted_today(world: &World, cid: &str) -> bool {
    world.places.values().flat_map(|p| &p.notices).any(|n| n.by == cid && world.tick < n.tick + 24)
}

/// Food an exploring trip eats.
const SUPPLIES: u32 = 3;

pub fn choices(world: &World, content: &Content, cid: &str) -> Vec<Choice> {
    let c = &world.characters[cid];
    let place = &world.places[&c.place];
    let mut out = vec![];
    let usable = usable_bag(world, c);

    // Gathering takes from the fullest source of an item here, so one option per item.
    let mut listed = vec![];
    let mut fullest: Vec<&Resource> = place.resources.iter().filter(|r| r.def.stock >= 1.0).collect();
    fullest.sort_by(|a, b| b.def.stock.total_cmp(&a.def.stock));
    for r in fullest {
        if listed.contains(&&r.def.item) {
            continue;
        }
        listed.push(&r.def.item);
        let y = gather_yield(c, content, r, 2);
        if y > 0 {
            // Wells and farms carry no source text; name the building instead.
            let from = match r.building.and_then(|id| place.buildings.iter().find(|b| b.id == id)) {
                Some(b) => format!("{} #{}", content.buildings[&b.kind].name, b.id),
                None => r.def.source.clone(),
            };
            out.push(Choice {
                label: format!(
                    "gather {} from {} ({} left; {} per 2h)",
                    content.item_name(&r.def.item), from, r.def.stock.floor(), y
                ),
                template: json!({"verb":"gather","item":r.def.item,"hours":2,"at":r.building}),
                args: "hours 1-6",
            });
        }
    }
    for (rid, r) in &content.recipes {
        if craft_blocker(world, content, c, rid).is_some() {
            continue;
        }
        let max = r.inputs.iter().map(|(k, v)| usable.get(k).copied().unwrap_or(0) / v).min().unwrap_or(0);
        if max == 0 {
            continue;
        }
        let out_text = match &r.creature {
            Some(k) => format!("a {k}"),
            None => content.bag_text(&r.outputs),
        };
        let hours = r.hours as f32 / r.station.as_ref().map_or(1, |st| world.station_level(&c.place, st, content)) as f32;
        out.push(Choice {
            label: format!(
                "craft {rid}: {} -> {} ({hours}h each; up to {} times)",
                content.bag_text(&r.inputs), out_text + &r.outputs.keys().map(|k| content.item_use(k)).collect::<String>(), max.min(5)
            ),
            template: json!({"verb":"craft","recipe":rid,"times":1}),
            args: "times",
        });
    }
    let hostile_home = in_enemy_home(world, c);
    if !hostile_home {
        for (bid, b) in &content.buildings {
            let cost = world.build_cost(&c.place, b);
            if bag_has(&usable, &cost) && build_blocker(world, content, c, &c.place, bid).is_none() {
                // Session 2 built a second oven right after the first was finished.
                let existing = place.buildings.iter().filter(|x| &x.kind == bid).count();
                let note = if existing > 0 { format!(" - NOTE: {existing} already stand here") } else { String::new() };
                out.push(Choice {
                    label: format!("start building a {} here (uses {}; {} work hours){note}", b.name, content.bag_text(&cost), b.work),
                    template: json!({"verb":"build","building":bid}),
                    args: "",
                });
            }
        }
        // Session 42: twelve upgrades of houses and hearths the council never
        // approved failed; offer only the ones the plan allows.
        let plan = world.factions.get(&c.faction).map(|f| &f.plan).filter(|p| !p.is_empty());
        let ups: Vec<String> = place.buildings.iter()
            .filter(|b| b.faction.as_deref() == Some(&c.faction) && b.level < MAX_LEVEL)
            .filter(|b| plan.is_none_or(|p| p.iter().any(|x| x.upgrade == Some(b.id))))
            .map(|b| format!("{} #{}", content.buildings[&b.kind].name, b.id))
            .collect();
        if !ups.is_empty() {
            out.push(Choice {
                label: format!("upgrade one of your buildings here: {} (no new plot; level n gives n times as much, up to {MAX_LEVEL}; cost and work times its level)", ups.join(", ")),
                template: json!({"verb":"upgrade","building":0}),
                args: "building #id",
            });
        }
    }
    if place.buildings.iter().any(|b| b.faction.as_deref() == Some(&c.faction)) {
        let label = match world.factions.get(&c.faction).map(|f| f.governance.as_str()) {
            Some("despot") if c.leader => Some("tear down one of your faction's buildings here (half its cost comes back; frees its plot, but a wall takes its plots with it), or abandon an unfinished foundation by its #id"),
            Some("despot") => None,
            _ if place.sites.iter().any(|s| s.faction.as_deref() == Some(&c.faction)) => Some("abandon an unfinished foundation you laid by its #id"),
            _ => None,
        };
        if let Some(label) = label {
            out.push(Choice { label: label.into(), template: json!({"verb":"demolish","building":0}), args: "building #id" });
        }
    }
    if let Some(f) = world.factions.get(&c.faction).filter(|f| f.governance != "despot" && f.home == c.place) {
        if !f.proposals.iter().any(|p| p.by == cid) {
            out.push(Choice {
                label: format!("propose a council motion (vote at {}): tear down, pay from the treasury ({} coins), war or peace; what to build is not a motion, each of you names it at the council", next_council(world, &c.faction), f.treasury),
                template: json!({"verb":"propose","motion":"","why":""}),
                args: "motion (demolish|pay|war|peace), building #id or to + coins or faction, why",
            });
        }
    }
    for s in &place.sites {
        out.push(Choice {
            label: format!(
                "work on the {} construction ({:.0}/{:.0} work done)",
                content.buildings.get(&s.kind).map_or(s.kind.clone(), |b| b.name.clone()), s.work_done, s.work_needed
            ),
            template: json!({"verb":"work","site":s.id,"hours":3}),
            args: "hours 1-6",
        });
    }
    let others = present(world, cid);
    let talkable: Vec<&str> = others.iter().filter(|o| can_talk(world, c, o)).map(|o| o.id.as_str()).collect();
    if !talkable.is_empty() {
        out.push(Choice {
            label: format!("talk with someone here: {}", talkable.join(", ")),
            template: json!({"verb":"talk","to":talkable[0],"about":""}),
            args: "to, about",
        });
    }
    let stockpile_here = world.factions.values().any(|f| f.home == c.place);
    if !others.is_empty() {
        out.push(Choice {
            label: "give items or coins to someone here (gifts, payments, repaying debts)".into(),
            template: json!({"verb":"give","to":"","items":{}}),
            // Away from home, Mordekai gave planks to "house_of_vel" 6 times in 8 (lab, Day 98).
            args: if stockpile_here { "to (character id, or a faction id here for its stockpile), items {item: n, \"coins\": n}" } else { "to (character id), items {item: n, \"coins\": n}" },
        });
        out.push(Choice {
            label: "offer a trade to someone here (pay_later_hours > 0: you get yours now and owe your side later)".into(),
            template: json!({"verb":"offer","to":"","give":{},"want":{},"pay_later_hours":0}),
            args: "to, give {item: n}, want {item: n}, pay_later_hours",
        });
    }
    for o in world.offers.iter().filter(|o| o.to == cid) {
        if is_present(world, cid, &o.from) {
            let mut have = c.inventory.clone();
            bag_add(&mut have, "coins", c.coins);
            let lacking = bag_missing(&have, &o.want);
            let terms = format!("offer #{} from {}: you get {}, you give {}", o.id, world.char_name(&o.from), bag_text_coins(content, &o.give), bag_text_coins(content, &o.want));
            // Grist accepted an offer marked "will fail" five times in six (lab, Day 98): only offer what can succeed.
            if lacking.is_empty() {
                out.push(Choice { label: format!("accept {terms}"), template: json!({"verb":"accept","offer":o.id}), args: "" });
            }
            let label = if lacking.is_empty() { format!("decline offer #{}", o.id) } else { format!("decline {terms} (you lack {} to accept)", bag_text_coins(content, &lacking)) };
            out.push(Choice { label, template: json!({"verb":"decline","offer":o.id}), args: "" });
        }
    }
    if let Some(f) = world.factions.get(&c.faction) {
        if f.home == c.place {
            if !c.inventory.is_empty() {
                out.push(Choice {
                    label: format!("deposit items into the {} stockpile", f.name),
                    template: json!({"verb":"deposit","items":{}}),
                    args: "items {item: n}",
                });
            }
            if !f.stockpile.is_empty() {
                out.push(Choice {
                    label: format!("take items from the {} stockpile (everyone sees it)", f.name),
                    template: json!({"verb":"withdraw","items":{}}),
                    args: "items {item: n}",
                });
            }
        }
    }
    if !place.ground.is_empty() {
        // Dead characters' belongings lay on the ground for good: nothing could lift them (balance study).
        out.push(Choice {
            label: format!("pick up what lies on the ground here ({})", bag_text_coins(content, &place.ground)),
            template: json!({"verb":"pickup","items":{}}),
            args: "items {item: n} (optional; everything if left empty)",
        });
    }
    if !posted_today(world, cid) {
        out.push(Choice {
            label: format!("post a notice on the {} board (one a day)", place.name),
            template: json!({"verb":"post","text":""}),
            args: "text",
        });
    }
    for o in &others {
        if world.is_hostile(&o.faction, &c.faction) {
            out.push(Choice {
                label: format!("attack {} (enemy)", o.name),
                template: json!({"verb":"attack","target":o.id}),
                args: "",
            });
        }
    }
    let band = crate::creatures::band(world, &c.faction, &c.place);
    let ours = crate::creatures::band_strength(world, content, &band);
    let company = match band.len() {
        0 | 1 => "alone".to_string(),
        n => format!("with {} of yours here", n - 1),
    };
    for m in world.creatures.iter().filter(|m| m.place == c.place && m.busy_until <= world.tick) {
        if let Some(d) = content.wild.get(&m.kind).filter(|_| m.faction.is_none()) {
            let (verb, what) = if d.aggressive { ("fight", "dangerous") } else { ("hunt", "game") };
            out.push(Choice {
                label: format!("{verb} the {} #{} ({what}; {company}: {}; it drops {})", d.name, m.id, crate::creatures::odds(ours, d.strength), content.bag_text(&d.loot)),
                template: json!({"verb":"attack","target":format!("creature:{}", m.id)}),
                args: "",
            });
        }
        if m.faction.as_deref().is_some_and(|f| world.is_hostile(f, &c.faction)) {
            out.push(Choice {
                label: format!("attack the enemy {} #{}", m.kind, m.id),
                template: json!({"verb":"attack","target":format!("creature:{}", m.id)}),
                args: "",
            });
        }
    }
    // Once a day: in the first lab run Wren emptied a treasury in five straight hours.
    let stole_today = c.thoughts.iter().any(|t| t.tick >= world.tick - hour_of(world.tick) && t.action.starts_with("steal") && t.failed.is_none());
    if !stole_today && (!others.is_empty() || stockpile_here) {
        out.push(Choice {
            label: format!("steal up to {PILFER_ITEMS} items or {PILFER_COINS} coins here, once a day (if unseen, the victim just finds it gone; more people awake, likelier caught)"),
            template: json!({"verb":"steal","from":"","items":{}}),
            args: "from (character or faction id), items {item: n, \"coins\": n}",
        });
    }
    if !others.is_empty() && c.inventory.keys().any(|k| content.items.get(k).is_some_and(|d| d.harm > 0)) {
        out.push(Choice {
            label: "slip poison into the food of someone here (if unseen, they only fall sick; each onlooker awake may catch you)".into(),
            template: json!({"verb":"poison","target":""}),
            args: "target (character id)",
        });
    }
    if hostile_home {
        out.push(Choice {
            label: "raid this settlement's stockpile (fight the defenders present, carry off goods)".into(),
            template: json!({"verb":"raid","want":{}}),
            args: "want {item: n} (optional)",
        });
    }
    if can_command(world, c) {
        out.push(Choice {
            label: "command your faction's minions: order gather (place+item), guard (home), raid (place = enemy home) or idle".into(),
            template: json!({"verb":"command","order":"","place":"","item":"","count":0}),
            args: "order, place, item, count (0 = all)",
        });
    }
    let mut dests: Vec<(u64, String)> = world
        .places
        .keys()
        .filter(|p| **p != c.place)
        .filter_map(|p| world.route(&c.place, p).map(|(h, _)| (h, p.clone())))
        .collect();
    dests.sort();
    if !dests.is_empty() {
        let list: Vec<String> = dests.iter().map(|(h, p)| format!("{} {h}h", world.place_name(p))).collect();
        out.push(Choice {
            label: format!("travel to {}", list.join(", ")),
            template: json!({"verb":"move","to":""}),
            args: "to",
        });
    }
    if world.roads_from(&c.place).iter().any(|p| world.places[p].hidden) {
        out.push(Choice {
            label: format!("explore the wild country beyond {} (4h; takes {SUPPLIES} food from your pack for the road; overgrown tracks lead somewhere unknown; exploring skill {})", place.name, skill_level(c, "exploring")),
            template: json!({"verb":"explore"}),
            args: "",
        });
    }
    out.push(Choice { label: "rest".into(), template: json!({"verb":"rest","hours":1}), args: "hours 1-4" });
    // Inventing repeats itself when the wanted action does not exist (seen
    // with drainage work): once a day is enough for the makers to hear it.
    let day_start = world.tick - hour_of(world.tick);
    let invented_today = c.thoughts.iter().any(|t| t.tick >= day_start && t.action.starts_with("try to invent") && t.failed.is_none());
    if !invented_today {
    out.push(Choice {
        label: "try to invent something the world lacks (the makers may add it)".into(),
        template: json!({"verb":"invent","text":""}),
        args: "text",
    });
    }
    out
}

/// Merge model args into a choice template and parse the action.
pub fn resolve(choice: &Choice, args: &Value) -> Result<Action, String> {
    let mut v = choice.template.clone();
    if let (Some(obj), Some(a)) = (v.as_object_mut(), args.as_object()) {
        for (k, val) in a {
            if k != "verb" && !val.is_null() {
                // Ids and counts sent as "1653", "#1653" (session 29) or "mill #304" (session 45) are numbers.
                let num = val.as_str().and_then(|s| s.rsplit('#').next()?.trim().parse::<u64>().ok());
                let numeric = matches!(k.as_str(), "site" | "building" | "offer" | "hours" | "times" | "count" | "coins" | "pay_later_hours");
                obj.insert(k.clone(), num.filter(|_| numeric).map_or_else(|| val.clone(), Value::from));
            }
        }
        // Coins sent beside items ({"items":{},"coins":41}) go into the bag, for every verb.
        if let Some(n) = obj.get("coins").and_then(Value::as_u64).filter(|_| obj.get("items").is_some_and(Value::is_object)) {
            obj.remove("coins");
            let items = obj["items"].as_object_mut().unwrap();
            let had = items.get(COINS).and_then(Value::as_u64).unwrap_or(0);
            items.insert(COINS.into(), Value::from(had + n));
        }
    }
    serde_json::from_value(v.clone()).map_err(|e| format!("could not understand the arguments: {e}"))
}

fn start(world: &mut World, cid: &str, action: Action, label: String, hours: u64, why: &str, pending: Bag) {
    let tick = world.tick;
    let c = world.characters.get_mut(cid).unwrap();
    c.activity = Some(Activity { action, label, started: tick, ends: tick + hours.max(1), why: why.to_string(), pending, spent: Bag::new() });
}

pub fn norm(s: &str) -> String {
    s.trim().to_lowercase().replace([' ', '-'], "_")
}

/// Accept ids, display names, "the X" or a first name.
pub fn find_place(world: &World, s: &str) -> String {
    let n = norm(s);
    let n2 = n.trim_start_matches("the_").to_string();
    world
        .places
        .iter()
        .find(|(id, p)| **id == n || norm(&p.name) == n || norm(&p.name).trim_start_matches("the_") == n2)
        .map(|(id, _)| id.clone())
        .unwrap_or(n)
}

pub fn find_char(world: &World, s: &str) -> String {
    if s.starts_with("creature:") {
        return s.to_string();
    }
    let n = norm(s);
    world
        .characters
        .iter()
        .find(|(id, c)| **id == n || norm(&c.name) == n || c.name.split_whitespace().any(|w| norm(w) == n))
        .map(|(id, _)| id.clone())
        // Beasts sent as "deer #2766" or "2766": 40 hunts failed so in session 46.
        .or_else(|| Some(format!("creature:{}", s.rsplit('#').next()?.trim().parse::<u64>().ok()?)))
        .unwrap_or(n)
}

/// Ids, display names and their plurals ("iron_tool" for "iron tools",
/// "healing_salves"); stray characters such as zero-width spaces are dropped
/// (all seen in session 29).
pub fn find_item(content: &Content, s: &str) -> String {
    let mut n = norm(s);
    n.retain(|ch| ch.is_alphanumeric() || ch == '_');
    if n == "coin" || n == "coins" || n == "gold" {
        return COINS.into();
    }
    let forms = [n.clone(), n.strip_suffix('s').unwrap_or(&n).to_string(), format!("{n}s")];
    forms
        .iter()
        .find(|f| content.items.contains_key(*f))
        .cloned()
        .or_else(|| content.items.iter().find(|(_, d)| forms.contains(&norm(&d.name))).map(|(k, _)| k.clone()))
        // Session 33: "healing_sal_ve" failed 11 times; a stray break is not a new item.
        .or_else(|| {
            let bare = |s: &str| s.replace('_', "");
            content.items.iter().find(|(k, d)| bare(k) == bare(&n) || bare(&norm(&d.name)) == bare(&n)).map(|(k, _)| k.clone())
        })
        .unwrap_or(n)
}

fn norm_bag(content: &Content, b: &Bag) -> Bag {
    let mut out = Bag::new();
    for (k, v) in b {
        bag_add(&mut out, &find_item(content, k), *v);
    }
    out
}

/// Models often use names instead of ids; map them before validation.
pub fn normalize(world: &World, content: &Content, a: Action) -> Action {
    match a {
        Action::Move { to } => Action::Move { to: find_place(world, &to) },
        Action::Gather { item, hours, at } => Action::Gather { item: find_item(content, &item), hours, at },
        Action::Craft { recipe, times } => Action::Craft { recipe: norm(&recipe), times },
        Action::Build { building } => Action::Build { building: norm(&building) },
        Action::Talk { to, about } => Action::Talk { to: find_char(world, &to), about },
        Action::Give { to, items } => {
            // A faction's id or name means its stockpile, even when it is also a word of someone's name ("vel").
            let f = find_faction(world, &to);
            let to = if world.factions.contains_key(&f) { f } else { find_char(world, &to) };
            Action::Give { to, items: norm_bag(content, &items) }
        }
        Action::Offer { to, give, want, pay_later_hours } => Action::Offer { to: find_char(world, &to), give: norm_bag(content, &give), want: norm_bag(content, &want), pay_later_hours },
        Action::Deposit { items } => Action::Deposit { items: norm_bag(content, &items) },
        Action::Withdraw { items } => Action::Withdraw { items: norm_bag(content, &items) },
        Action::Propose { motion, building, to, coins, faction, why } => Action::Propose { motion: norm(&motion), building, to: find_char(world, &to), coins, faction: find_faction(world, &faction), why },
        Action::Attack { target } => Action::Attack { target: find_char(world, &target) },
        Action::Raid { want } => Action::Raid { want: norm_bag(content, &want) },
        Action::Steal { from, items } => {
            let f = find_faction(world, &from);
            let from = if world.factions.contains_key(&f) { f } else { find_char(world, &from) };
            Action::Steal { from, items: norm_bag(content, &items) }
        }
        Action::Poison { target } => Action::Poison { target: find_char(world, &target) },
        Action::Command { order, place, item, count } => Action::Command { order: norm(&order), place: find_place(world, &place), item: find_item(content, &item), count },
        other => other,
    }
}

/// Validate and begin an action. Instant effects happen now; timed outputs
/// are delivered by `complete`. Talk is run by the simulation (it needs minds).
pub fn begin(world: &mut World, content: &Content, cid: &str, action: Action, why: &str, log: &mut Log) -> Result<(), String> {
    let action = normalize(world, content, action);
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = c.name.clone();
    match action.clone() {
        Action::Move { to } => {
            if !world.places.contains_key(&to) {
                return Err(format!("'{to}' is not a place"));
            }
            if to == here {
                return Err("you are already there".into());
            }
            let (hours, _) = world.route(&here, &to).ok_or("no road leads there")?;
            log.push(tick, "depart", Some(&here), &[cid], format!("{me} sets off for {} ({hours}h).", world.place_name(&to)));
            start(world, cid, action, format!("travelling to {}", world.place_name(&to)), hours, why, Bag::new());
        }
        Action::Gather { item, hours, at } => {
            let hours = hours.clamp(1, 6);
            let place = world.places.get_mut(&here).unwrap();
            // The source the option named; the richest other one if it is gone.
            let i = place.resources.iter().position(|r| r.def.item == item && r.building == at && r.def.stock >= 1.0)
                .or_else(|| place.resources.iter().enumerate().filter(|(_, r)| r.def.item == item && r.def.stock >= 1.0).max_by(|a, b| a.1.def.stock.total_cmp(&b.1.def.stock)).map(|(i, _)| i))
                .ok_or(format!("there is no {item} to gather here"))?;
            let r = &mut place.resources[i];
            let at = r.building;
            let got = gather_yield(&c, content, r, hours);
            if got == 0 {
                return Err(format!("{hours}h is too little time to gather any {item} at your skill; try more hours"));
            }
            r.def.stock -= got as f32;
            let skill = r.def.skill.clone();
            let mut pending = Bag::new();
            bag_add(&mut pending, &item, got);
            practice(world.characters.get_mut(cid).unwrap(), &skill, hours as f32);
            wear(world, content, cid, Some(&skill), log);
            start(world, cid, Action::Gather { item: item.clone(), hours, at }, format!("gathering {}", content.item_name(&item)), hours as u64, why, pending);
        }
        Action::Craft { recipe, times } => {
            if let Some(why) = craft_blocker(world, content, &c, &recipe) {
                return Err(why);
            }
            let r = content.recipes[&recipe].clone();
            let times = times.clamp(1, 5);
            let mut need = Bag::new();
            for (k, v) in &r.inputs {
                bag_add(&mut need, k, v * times);
            }
            if r.creature.is_some() {
                let room = world.minion_room(&c.faction, content);
                if room < times {
                    return Err(format!("only room for {room} more minions; build another ossuary"));
                }
            }
            if !consume(world, cid, &need) {
                let missing = bag_missing(&usable_bag(world, &c), &need);
                return Err(format!("missing {}", content.bag_text(&missing)));
            }
            let mut pending = Bag::new();
            for (k, v) in &r.outputs {
                bag_add(&mut pending, k, v * times);
            }
            // An upgraded station works faster: a level 2 oven bakes twice as fast.
            let speed = skill_mult(&c, &r.skill) * tool_mult(&c, content, &r.skill) * r.station.as_ref().map_or(1, |st| world.station_level(&here, st, content)) as f32;
            let hours = ((r.hours * times) as f32 / speed).ceil() as u64;
            practice(world.characters.get_mut(cid).unwrap(), &r.skill, hours as f32);
            wear(world, content, cid, Some(&r.skill), log);
            start(world, cid, Action::Craft { recipe: recipe.clone(), times }, format!("crafting {recipe} x{times}"), hours, why, pending);
            // What was paid is kept with the work, so a recipe changed meanwhile cannot change it.
            world.characters.get_mut(cid).unwrap().activity.as_mut().unwrap().spent = need;
        }
        Action::Build { building } => {
            let b = content.buildings.get(&building).ok_or(format!("no building type '{building}'"))?.clone();
            if in_enemy_home(world, &c) {
                return Err("you cannot build in an enemy settlement".into());
            }
            // Two people deciding in the same hour would otherwise lay two foundations.
            if let Some(site) = world.places[&here].sites.iter().find(|s| s.kind == building && s.upgrade.is_none() && s.faction.as_deref() == Some(&c.faction)).map(|s| s.id) {
                let hours = (b.work as u64).min(4);
                log.push(tick, "work", Some(&here), &[cid], format!("{me} joins the work on the {} already begun here.", b.name));
                start(world, cid, Action::Work { site, hours: hours as u32 }, format!("building a {}", b.name), hours, why, Bag::new());
                return Ok(());
            }
            if let Some(why) = build_blocker(world, content, &c, &here, &building) {
                return Err(why);
            }
            let cost = world.build_cost(&here, &b);
            if !consume(world, cid, &cost) {
                let missing = bag_missing(&usable_bag(world, &c), &cost);
                return Err(format!("missing {}", content.bag_text(&missing)));
            }
            let id = world.new_id();
            world.places.get_mut(&here).unwrap().sites.push(Site {
                id,
                kind: building.clone(),
                faction: Some(c.faction.clone()),
                started_by: cid.to_string(),
                work_done: 0.0,
                work_needed: b.work as f32,
                upgrade: None,
            });
            log.push(tick, "build_start", Some(&here), &[cid], format!("{me} lays the foundations of a {} at {}.", b.name, world.place_name(&here)));
            let hours = (b.work as u64).min(4);
            start(world, cid, Action::Work { site: id, hours: hours as u32 }, format!("building a {}", b.name), hours, why, Bag::new());
        }
        Action::Upgrade { building } => {
            if in_enemy_home(world, &c) {
                return Err("you cannot build in an enemy settlement".into());
            }
            let b = world.places[&here].buildings.iter().find(|b| b.id == building).cloned().ok_or(format!("there is no building #{building} here"))?;
            let def = content.buildings[&b.kind].clone();
            if b.faction.as_deref() != Some(&c.faction) {
                return Err(format!("the {} #{building} is not your faction's", def.name));
            }
            if let Some(site) = world.places[&here].sites.iter().find(|s| s.upgrade == Some(building)).map(|s| s.id) {
                let hours = (def.work as u64).min(4);
                log.push(tick, "work", Some(&here), &[cid], format!("{me} joins the work on upgrading the {}.", def.name));
                start(world, cid, Action::Work { site, hours: hours as u32 }, format!("upgrading the {}", def.name), hours, why, Bag::new());
                return Ok(());
            }
            if b.level >= MAX_LEVEL {
                return Err(format!("the {} is already at the highest level ({MAX_LEVEL})", def.name));
            }
            if !world.factions.get(&c.faction).is_none_or(|f| f.plan.is_empty() || f.plan.iter().any(|p| p.upgrade == Some(building))) {
                return Err(format!("upgrading the {} #{building} is not in your people's building plan; build what the plan names", def.name));
            }
            let lvl = skill_level(&c, "building");
            if lvl < def.min_skill {
                return Err(format!("upgrading a {} needs building level {} (yours {lvl})", def.name, def.min_skill));
            }
            let cost = World::upgrade_cost(&def, b.level);
            if !consume(world, cid, &cost) {
                let missing = bag_missing(&usable_bag(world, &c), &cost);
                return Err(format!("upgrading the {} to level {} needs {}; missing {}", def.name, b.level + 1, content.bag_text(&cost), content.bag_text(&missing)));
            }
            let id = world.new_id();
            world.places.get_mut(&here).unwrap().sites.push(Site {
                id,
                kind: b.kind.clone(),
                faction: Some(c.faction.clone()),
                started_by: cid.to_string(),
                work_done: 0.0,
                work_needed: (def.work * b.level) as f32,
                upgrade: Some(building),
            });
            log.push(tick, "build_start", Some(&here), &[cid], format!("{me} begins upgrading the {} #{building} at {} to level {}.", def.name, world.place_name(&here), b.level + 1));
            let hours = (def.work as u64).min(4);
            start(world, cid, Action::Work { site: id, hours: hours as u32 }, format!("upgrading the {}", def.name), hours, why, Bag::new());
        }
        Action::Work { site, hours } => {
            let hours = hours.clamp(1, 6);
            let s = world.places[&here].sites.iter().find(|s| s.id == site).ok_or("there is no such construction here")?;
            let name = content.buildings.get(&s.kind).map_or(s.kind.clone(), |b| b.name.clone());
            start(world, cid, action, format!("building a {name}"), hours as u64, why, Bag::new());
        }
        Action::Demolish { building } => {
            if let Some(s) = world.places[&here].sites.iter().find(|s| s.id == building && s.faction.as_deref() == Some(&c.faction)).cloned() {
                if s.started_by != cid && !c.leader {
                    return Err(format!("only {} or your leader can abandon this foundation", world.char_name(&s.started_by)));
                }
                world.places.get_mut(&here).unwrap().sites.retain(|x| x.id != building);
                let name = content.buildings.get(&s.kind).map_or(s.kind.clone(), |b| b.name.clone());
                log.push(tick, "abandoned", Some(&here), &[cid], format!("{me} abandons the unfinished {name} at {}.", world.place_name(&here)));
                start(world, cid, action, format!("clearing the {name} foundations"), 1, why, Bag::new());
                return Ok(());
            }
            let b =world.places[&here].buildings.iter().find(|b| b.id == building).ok_or(format!("there is no building #{building} here"))?.clone();
            if b.faction.as_deref() != Some(&c.faction) {
                return Err("you can only tear down your own faction's buildings".into());
            }
            let def = content.buildings[&b.kind].clone();
            let despot = world.factions.get(&c.faction).is_some_and(|f| f.governance == "despot");
            if despot && !c.leader {
                return Err("only your leader decides what is torn down".into());
            }
            if !despot {
                return Err(format!("in your council a building comes down only by vote: propose it (motion demolish, building {building}) and the council decides at {}", next_council(world, &c.faction)));
            }
            let back = tear_down(world, content, &here, building);
            log.push_data(tick, "demolished", Some(&here), &[cid], format!("{me} tears down the {} at {}; {} is salvaged.", def.name, world.place_name(&here), content.bag_text(&back)), json!({"building": b.kind}));
            start(world, cid, action, format!("tearing down the {}", def.name), 2, why, Bag::new());
        }
        Action::Talk { to, .. } => {
            if !is_present(world, cid, &to) {
                return Err(not_here(world, &to));
            }
            if !can_talk(world, &c, &world.characters[&to]) {
                return Err(talk_note(world, cid).unwrap_or_default());
            }
            start(world, cid, action, format!("talking with {}", world.char_name(&to)), 1, why, Bag::new());
        }
        Action::Give { to, items, .. } => {
            bag_parse_check(content, &items)?;
            // Giving to a settlement (any faction, at its home) fills its stockpile. In session 36
            // gifts to "grey_wardens" away from the Crossroads were told no such people lived.
            if let Some(f) = world.factions.get(&to).filter(|f| f.home != here) {
                return Err(format!("the {} stockpile is at {}; give it there, or to someone here", f.name, world.place_name(&f.home)));
            }
            if world.factions.contains_key(&to) {
                let fid = to.clone();
                stock_room(world, content, &fid, &items)?;
                hand_out(world, content, cid, &items)?;
                let f = world.factions.get_mut(&fid).unwrap();
                for (k, v) in &items {
                    if k == COINS {
                        f.treasury += v;
                    } else {
                        bag_add(&mut f.stockpile, k, *v);
                    }
                }
                log.push(tick, "give", Some(&here), &[cid], format!("{me} gives {} to the {} stockpile.", bag_text_coins(content, &items), f.name));
                start(world, cid, action, "giving".into(), 1, why, Bag::new());
                return Ok(());
            }
            // In session 31 Sabine starved beside bread, "giving" it to herself 14 times.
            if to == cid {
                return Err("you cannot give to yourself; to get what someone carries, offer them a trade for it".into());
            }
            hand_over(world, content, cid, &to, &items, log)?;
            start(world, cid, action, "giving".into(), 1, why, Bag::new());
        }
        Action::Offer { to, give, want, pay_later_hours } => {
            bag_parse_check(content, &give)?;
            bag_parse_check(content, &want)?;
            if !is_present(world, cid, &to) {
                return Err(not_here(world, &to));
            }
            if pay_later_hours == 0 && !char_has(&c, &give) {
                return Err(format!("you don't have {} to offer", bag_text_coins(content, &give)));
            }
            // One standing offer per person: the same terms again are refused, new terms replace the old
            // (in session 29 Hesk made Jaquki eight near-identical offers in a day).
            if let Some(o) = world.offers.iter().find(|o| o.from == cid && o.to == to && o.give == give && o.want == want) {
                return Err(format!("your offer #{} with these terms is still waiting for {}", o.id, world.char_name(&to)));
            }
            world.offers.retain(|o| !(o.from == cid && o.to == to));
            let pay_later_hours = pay_later_hours.min(96);
            let id = world.new_id();
            let later = if pay_later_hours > 0 { format!(" (paid within {pay_later_hours}h)") } else { String::new() };
            let text = format!(
                "{me} offers {} {} in exchange for {}{later}. [offer #{id}]",
                world.char_name(&to), bag_text_coins(content, &give), bag_text_coins(content, &want)
            );
            world.offers.push(Offer { id, from: cid.into(), to: to.clone(), give, want, pay_later_hours, created: tick, expires: tick + 6, note: text.clone() });
            log.push(tick, "offer", Some(&here), &[cid, &to], text);
            start(world, cid, action, "making an offer".into(), 1, why, Bag::new());
        }
        Action::Accept { offer } => {
            let o = world.offers.iter().find(|o| o.id == offer && o.to == cid).cloned().ok_or("no such offer to you")?;
            if !is_present(world, cid, &o.from) {
                return Err(format!("{} is no longer here", world.char_name(&o.from)));
            }
            if !char_has(&c, &o.want) {
                return Err(format!("you don't have {}", bag_text_coins(content, &o.want)));
            }
            let from_name = world.char_name(&o.from);
            if o.pay_later_hours == 0 {
                if !char_has(&world.characters[&o.from], &o.give) {
                    world.offers.retain(|x| x.id != offer);
                    return Err(format!("{from_name} no longer has what they offered"));
                }
                char_take(world.characters.get_mut(&o.from).unwrap(), &o.give);
                char_give(world.characters.get_mut(cid).unwrap(), &o.give);
            } else {
                let id = world.new_id();
                world.contracts.push(Contract {
                    id,
                    debtor: o.from.clone(),
                    creditor: cid.into(),
                    owed: o.give.clone(),
                    due: tick + o.pay_later_hours as u64,
                    status: Deal::Open,
                    created: tick,
                });
            }
            char_take(world.characters.get_mut(cid).unwrap(), &o.want);
            char_give(world.characters.get_mut(&o.from).unwrap(), &o.want);
            world.offers.retain(|x| x.id != offer);
            // "accepts offer #2142: 4 bread for 2 wheat" left Edda handing Petra the bread again (lab, Day 98).
            let (give, want) = (bag_text_coins(content, &o.give), bag_text_coins(content, &o.want));
            let done = if o.pay_later_hours > 0 { format!("{from_name} gets {want} now and owes {me} {give} within {}h", o.pay_later_hours) } else { format!("the trade is done: {me} got {give}, {from_name} got {want}") };
            log.push(tick, "trade", Some(&here), &[cid, &o.from], format!("{me} accepts {from_name}'s offer #{offer}; {done}."));
            start(world, cid, action, "trading".into(), 1, why, Bag::new());
        }
        Action::Decline { offer } => {
            let o = world.offers.iter().find(|o| o.id == offer && o.to == cid).cloned().ok_or("no such offer to you")?;
            world.offers.retain(|x| x.id != offer);
            log.push(tick, "decline", Some(&here), &[cid, &o.from], format!("{me} declines {}'s offer #{offer}.", world.char_name(&o.from)));
            // Declining is instant: no activity, the character decides again next hour.
            let c = world.characters.get_mut(cid).unwrap();
            c.activity = Some(Activity { action, label: "declining".into(), started: tick, ends: tick + 1, why: why.into(), pending: Bag::new(), spent: Bag::new() });
        }
        Action::Deposit { items } => {
            bag_parse_check(content, &items)?;
            let f = world.factions.get(&c.faction).ok_or("you have no faction")?;
            if f.home != here {
                return Err("you can only deposit at your home settlement".into());
            }
            stock_room(world, content, &c.faction, &items)?;
            hand_out(world, content, cid, &items)?;
            let f = world.factions.get_mut(&c.faction).unwrap();
            for (k, v) in &items {
                if k == COINS { f.treasury += v } else { bag_add(&mut f.stockpile, k, *v) }
            }
            log.push(tick, "deposit", Some(&here), &[cid], format!("{me} adds {} to the stockpile.", bag_text_coins(content, &items)));
            start(world, cid, action, "storing goods".into(), 1, why, Bag::new());
        }
        Action::Withdraw { items } => {
            bag_parse_check(content, &items)?;
            let f = world.factions.get_mut(&c.faction).ok_or("you have no faction")?;
            if f.home != here {
                return Err("the stockpile is at your home settlement".into());
            }
            let coins = items.get(COINS).copied().unwrap_or(0);
            if coins > 0 && f.governance != "despot" {
                return Err(format!("the treasury is spent only by council vote: propose a payment (motion pay, to, coins); the council meets at {}", next_council(world, &c.faction)));
            }
            let goods: Bag = items.iter().filter(|(k, _)| *k != COINS).map(|(k, v)| (k.clone(), *v)).collect();
            if f.treasury < coins || !bag_has(&f.stockpile, &goods) {
                return Err(format!("the stockpile does not hold {}", bag_text_coins(content, &items)));
            }
            f.treasury -= coins;
            for (k, v) in &goods {
                bag_take(&mut f.stockpile, k, *v);
            }
            char_give(world.characters.get_mut(cid).unwrap(), &items);
            log.push(tick, "withdraw", Some(&here), &[cid], format!("{me} takes {} from the stockpile.", bag_text_coins(content, &items)));
            start(world, cid, action, "taking goods".into(), 1, why, Bag::new());
        }
        Action::Post { text } => {
            let text: String = text.trim().chars().take(300).collect();
            if text.is_empty() {
                return Err("the notice is empty".into());
            }
            if posted_today(world, cid) {
                return Err("you already posted a notice today; talk to people instead".into());
            }
            let id = world.new_id();
            let place = world.places.get_mut(&here).unwrap();
            place.notices.retain(|n| n.by != cid);
            place.notices.push(Notice { id, by: cid.into(), tick, text: text.clone() });
            if place.notices.len() > 8 {
                place.notices.remove(0);
            }
            log.push(tick, "notice", Some(&here), &[cid], format!("{me} posts a notice: \"{text}\""));
            start(world, cid, action, "writing a notice".into(), 1, why, Bag::new());
        }
        Action::Attack { target } => {
            attack(world, content, cid, &target, log)?;
            start(world, cid, action, "fighting".into(), 1, why, Bag::new());
        }
        Action::Raid { want } => {
            raid(world, content, cid, &want, log)?;
            start(world, cid, action, "raiding".into(), 1, why, Bag::new());
        }
        Action::Steal { from, items } => {
            pilfer(world, content, cid, &from, &items, log)?;
            // Onlookers see only this.
            start(world, cid, action, "lingering".into(), 1, why, Bag::new());
        }
        Action::Poison { target } => {
            slip_poison(world, content, cid, &target, log)?;
            start(world, cid, action, "lingering".into(), 1, why, Bag::new());
        }
        Action::Command { order, place, item, count } => {
            if !can_command(world, &c) {
                return Err("you cannot command any minions".into());
            }
            if world.places.contains_key(&place) && matches!(order.as_str(), "gather" | "raid") && world.route(&here, &place).is_none() {
                return Err(format!("no known road leads to {}", world.place_name(&place)));
            }
            let new = match order.as_str() {
                "gather" => {
                    let p = world.places.get(&place).ok_or(format!("'{place}' is not a place"))?;
                    if !p.resources.iter().any(|r| r.def.item == item) {
                        return Err(format!("there is no {item} at {}", p.name));
                    }
                    if p.resources.iter().filter(|r| r.def.item == item).map(|r| r.def.stock).sum::<f32>() < 1.0 {
                        return Err(format!("{} has no {item} left to gather; an enemy stockpile may hold some", p.name));
                    }
                    Order::Gather { place: place.clone(), item: item.clone() }
                }
                "guard" => Order::Guard,
                "idle" => Order::Idle,
                "raid" => {
                    let target = world.factions.iter().find(|(_, f)| f.home == place).map(|(k, _)| k.clone());
                    match target {
                        Some(t) if world.is_hostile(&t, &c.faction) => Order::Raid { place: place.clone() },
                        _ => return Err(format!("'{place}' is not an enemy settlement")),
                    }
                }
                _ => return Err("order must be gather, guard, raid or idle".into()),
            };
            // Idle minions take new orders first, so "1 to gather bones, 1 to gather
            // stone" assigns two different skeletons (bug seen in session 1).
            let mut ids: Vec<(bool, u64)> = world
                .creatures
                .iter()
                .filter(|m| m.faction.as_deref() == Some(&c.faction))
                .map(|m| (m.order != Order::Idle, m.id))
                .collect();
            ids.sort();
            let take = if count == 0 { ids.len() } else { count as usize };
            let chosen: Vec<u64> = ids.into_iter().take(take).map(|(_, id)| id).collect();
            for m in world.creatures.iter_mut().filter(|m| chosen.contains(&m.id)) {
                m.order = new.clone();
            }
            let n = chosen.len();
            log.push(tick, "command", Some(&here), &[cid], format!("{me} orders {n} minions: {}.", order_text(world, content, &new)));
            start(world, cid, action, "giving orders".into(), 1, why, Bag::new());
        }
        Action::Rest { hours } => {
            let hours = hours.clamp(1, 4);
            start(world, cid, Action::Rest { hours }, "resting".into(), hours as u64, why, Bag::new());
        }
        Action::Propose { motion, building, to, coins, faction, why: reason } => {
            let f = world.factions.get(&c.faction).ok_or("you have no faction")?;
            if f.governance == "despot" {
                return Err("your leader decides alone; there is no council to propose to".into());
            }
            if f.home != here {
                return Err(format!("motions are made at {}, where the council meets", world.place_name(&f.home)));
            }
            if let Some(p) = f.proposals.iter().find(|p| p.by == cid) {
                return Err(format!("your motion #{} is still waiting for the council", p.id));
            }
            let motion = match motion.as_str() {
                "demolish" => {
                    world.places[&here].buildings.iter().find(|b| b.id == building && b.faction.as_deref() == Some(&c.faction)).ok_or(format!("your faction has no building #{building} here"))?;
                    Motion::Demolish { building }
                }
                "pay" => {
                    if coins == 0 || coins > f.treasury {
                        return Err(format!("the treasury holds {} coins; name 1-{} coins", f.treasury, f.treasury));
                    }
                    if !world.characters.get(&to).is_some_and(|o| o.alive) {
                        return Err(not_here(world, &to));
                    }
                    Motion::Pay { to, coins }
                }
                "war" | "peace" => {
                    if !world.factions.contains_key(&faction) || faction == c.faction {
                        return Err(format!("'{faction}' is not another faction; to put a building in the plan, name it at the council at {}", next_council(world, &c.faction)));
                    }
                    let at_war = f.hostile.contains(&faction);
                    match (motion.as_str(), at_war) {
                        ("war", false) => Motion::War { faction },
                        ("peace", true) => Motion::Peace { faction },
                        ("war", true) => return Err(format!("you are already at war with {}", world.factions[&faction].name)),
                        _ => return Err(format!("you are not at war with {}", world.factions[&faction].name)),
                    }
                }
                _ => return Err(format!("motion must be demolish, pay, war or peace; what to build each member names at the council at {}", next_council(world, &c.faction))),
            };
            let council = f.name.clone();
            let id = world.new_id();
            let reason: String = reason.trim().chars().take(200).collect();
            let text = format!("{me} puts a motion #{id} to the {council} council: {} - \"{reason}\". The council votes at {}.", motion_text(world, content, &motion), next_council(world, &c.faction));
            let fid = c.faction.clone();
            world.factions.get_mut(&fid).unwrap().proposals.push(Proposal { id, by: cid.into(), motion, why: reason, tick });
            log.push_data(tick, "council", Some(&here), &[cid], text, json!({"news_for": fid}));
            start(world, cid, action, "putting a motion to the council".into(), 1, why, Bag::new());
        }
        Action::Pickup { items } => {
            let ground = &mut world.places.get_mut(&here).unwrap().ground;
            let want = if items.is_empty() { ground.clone() } else { norm_bag(content, &items) };
            let mut got = Bag::new();
            for (k, v) in &want {
                let n = ground.get(k).copied().unwrap_or(0).min(*v);
                bag_take(ground, k, n);
                bag_add(&mut got, k, n);
            }
            got.retain(|_, v| *v > 0);
            if got.is_empty() {
                return Err("nothing of that lies on the ground here".into());
            }
            char_give(world.characters.get_mut(cid).unwrap(), &got);
            log.push(tick, "gathered", Some(&here), &[cid], format!("{me} picks up {} from the ground.", bag_text_coins(content, &got)));
            start(world, cid, action, "picking things up".into(), 1, why, Bag::new());
        }
        Action::Explore => {
            let unknown: Vec<String> = world.roads_from(&here).into_iter().filter(|p| world.places[p].hidden).collect();
            if unknown.is_empty() {
                return Err("every track from here is already known".into());
            }
            // Supplies for the road: whatever food the explorer carries most of.
            let mut food: Vec<(String, u32)> = c.inventory.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|i| i.kind == "food")).map(|(k, v)| (k.clone(), *v)).collect();
            food.sort_by(|a, b| b.1.cmp(&a.1));
            if food.iter().map(|(_, v)| v).sum::<u32>() < SUPPLIES {
                return Err(format!("exploring takes {SUPPLIES} food for the road (bread, cooked fish...); carry some first"));
            }
            let mut need = SUPPLIES;
            let me_c = world.characters.get_mut(cid).unwrap();
            for (k, v) in food {
                let n = v.min(need);
                bag_take(&mut me_c.inventory, &k, n);
                need -= n;
                if need == 0 {
                    break;
                }
            }
            practice(world.characters.get_mut(cid).unwrap(), "exploring", 4.0);
            let chance = 0.25 + 0.1 * skill_level(&c, "exploring") as f64;
            if rand::thread_rng().gen_bool(chance.min(0.8)) {
                let found = &unknown[0];
                world.places.get_mut(found).unwrap().hidden = false;
                let p = &world.places[found];
                log.push(tick, "discovered", Some(&here), &[cid], format!("{me} finds a way from {} to a place no one knew: {}. {}", world.place_name(&here), p.name, p.description));
            } else {
                log.push(tick, "explore", Some(&here), &[cid], format!("{me} searches the wild country beyond {} and finds only old tracks.", world.place_name(&here)));
            }
            start(world, cid, action, "exploring".into(), 4, why, Bag::new());
        }
        Action::Invent { text } => {
            let text: String = text.trim().chars().take(400).collect();
            if text.is_empty() {
                return Err("describe what you try to invent".into());
            }
            log.push(tick, "invent", Some(&here), &[cid], format!("{me} tinkers with an idea: \"{text}\""));
            start(world, cid, action, "thinking up something new".into(), 2, why, Bag::new());
        }
    }
    Ok(())
}

pub fn order_text(world: &World, content: &Content, o: &Order) -> String {
    match o {
        Order::Idle => "idle".into(),
        Order::Guard => "guard home".into(),
        Order::Gather { place, item } => format!("gather {} at {}", content.item_name(item), world.place_name(place)),
        Order::Raid { place } => format!("raid {}", world.place_name(place)),
    }
}

pub fn bag_text_coins(content: &Content, bag: &Bag) -> String {
    bag.iter()
        .map(|(k, v)| if k == COINS { format!("{v} coins") } else { format!("{v} {}", content.item_name(k)) })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Gifts from a debtor to a creditor pay down open contracts.
fn settle_debts(world: &mut World, content: &Content, from: &str, to: &str, items: &Bag, log: &mut Log) {
    let tick = world.tick;
    let mut left = items.clone();
    let mut done = vec![];
    for k in world.contracts.iter_mut().filter(|k| k.status == Deal::Open && k.debtor == from && k.creditor == to) {
        for (item, owed) in k.owed.iter_mut() {
            let pay = left.get(item).copied().unwrap_or(0).min(*owed);
            *owed -= pay;
            if pay > 0 {
                bag_take(&mut left, item, pay);
            }
        }
        k.owed.retain(|_, v| *v > 0);
        if k.owed.is_empty() {
            k.status = Deal::Fulfilled;
            done.push(k.id);
        }
    }
    for id in done {
        if let Some(c) = world.characters.get_mut(from) {
            c.reputation += 1;
        }
        let place = world.characters[from].place.clone();
        log.push(tick, "debt_paid", Some(&place), &[from, to], format!("{} has repaid their debt to {} (contract #{id}).", world.char_name(from), world.char_name(to)));
    }
    let _ = content;
}

pub fn strength(c: &Character, content: &Content) -> i32 {
    5 + 2 * skill_level(c, "combat") as i32 + gear(c, content).iter().map(|g| g.1).sum::<i32>() + (c.health / 25.0) as i32
}

fn attack(world: &mut World, content: &Content, cid: &str, target: &str, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let mut rng = rand::thread_rng();
    let me = world.characters[cid].clone();
    let here = me.place.clone();
    let mine = strength(&me, content) + rng.gen_range(1..=20);
    if let Some(mid) = target.strip_prefix("creature:") {
        let mid: u64 = mid.parse().map_err(|_| "bad creature id")?;
        let m = world.creatures.iter().find(|m| m.id == mid && m.place == here).cloned().ok_or("that creature is not here")?;
        if m.faction.is_none() && content.wild.contains_key(&m.kind) {
            crate::creatures::fight_wild(world, content, mid, cid, false, log);
            return Ok(());
        }
        let theirs = world.creature_kinds.get(&m.kind).map_or(3, |k| k.strength) + rng.gen_range(1..=20);
        if mine >= theirs {
            world.creatures.retain(|x| x.id != mid);
            for (k, v) in &m.carrying {
                bag_add(&mut world.places.get_mut(&here).unwrap().ground, k, *v);
            }
            // The minion's masters feel the loss even far away.
            let news = m.faction.as_ref().map_or(serde_json::Value::Null, |f| serde_json::json!({"news_for": f}));
            log.push_data(tick, "combat", Some(&here), &[cid], format!("{} destroys a {} of {} at {}.", me.name, m.kind, m.faction.as_ref().and_then(|f| world.factions.get(f)).map_or("nobody".into(), |f| f.name.clone()), world.place_name(&here)), news);
        } else {
            hurt(world, content, cid, 12.0, &format!("a {}", m.kind), log);
            log.push(tick, "combat", Some(&here), &[cid], format!("{} fights a {} and is wounded.", me.name, m.kind));
        }
        practice(world.characters.get_mut(cid).unwrap(), "combat", 1.0);
        return Ok(());
    }
    if !is_present(world, cid, target) {
        return Err(not_here(world, target));
    }
    let them = world.characters[target].clone();
    let theirs = strength(&them, content) + rng.gen_range(1..=20);
    let hostile = world.is_hostile(&me.faction, &them.faction);
    if !hostile {
        world.characters.get_mut(cid).unwrap().reputation -= 5;
    }
    let dmg = 10.0 + (mine - theirs).abs() as f32;
    let (winner, loser) = if mine >= theirs { (cid, target) } else { (target, cid) };
    log.push(
        tick,
        "combat",
        Some(&here),
        &[cid, target],
        format!(
            "{} attacks {}{}! {} gets the better of it.",
            me.name, them.name, if hostile { "" } else { " (an unprovoked assault)" }, world.char_name(winner)
        ),
    );
    hurt(world, content, loser, dmg, &world.char_name(winner), log);
    practice(world.characters.get_mut(cid).unwrap(), "combat", 1.0);
    practice(world.characters.get_mut(target).unwrap(), "combat", 1.0);
    wear(world, content, cid, None, log);
    wear(world, content, target, None, log);
    if let Some(t) = world.characters.get_mut(target) {
        if t.alive {
            t.mind.relations.entry(cid.to_string()).or_default().trust -= 3;
        }
    }
    Ok(())
}

/// A happening the game master (Logos) sets off between sessions, often from
/// a player's proposal: news heard nearby for a day, plus optional effects.
#[derive(Deserialize)]
pub struct WorldEvent {
    pub text: String,
    #[serde(default)]
    pub place: Option<String>,
    /// Change a resource's stock at the place.
    #[serde(default)]
    pub resource: Option<ResourceChange>,
    /// Add to or take from a faction's stockpile (coins: its treasury).
    #[serde(default)]
    pub stockpile: Option<StockpileChange>,
    /// Health everyone at the place loses (a sickness, an attack); at most 40.
    #[serde(default)]
    pub harm: f32,
}

#[derive(Deserialize)]
pub struct ResourceChange {
    pub item: String,
    pub delta: f32,
}

#[derive(Deserialize)]
pub struct StockpileChange {
    pub faction: String,
    pub items: BTreeMap<String, i64>,
}

pub fn world_event(world: &mut World, content: &Content, ev: &WorldEvent, log: &mut Log) -> Result<(), String> {
    let text = ev.text.trim();
    if text.is_empty() {
        return Err("the event needs a text".into());
    }
    let place = match &ev.place {
        Some(p) if !world.places.contains_key(p) => return Err(format!("unknown place {p}")),
        p => p.clone(),
    };
    let needs_place = || place.clone().ok_or_else(|| "this effect needs a place".to_string());
    if let Some(r) = &ev.resource {
        let p = needs_place()?;
        if !world.places[&p].resources.iter().any(|x| x.def.item == r.item) {
            return Err(format!("no {} at {p}", r.item));
        }
    }
    if let Some(sc) = &ev.stockpile {
        if !world.factions.contains_key(&sc.faction) {
            return Err(format!("unknown faction {}", sc.faction));
        }
        if let Some(k) = sc.items.keys().find(|k| *k != COINS && !content.items.contains_key(*k)) {
            return Err(format!("unknown item {k}"));
        }
    }
    if ev.harm > 0.0 {
        needs_place()?;
    }
    let tick = world.tick;
    if let Some(r) = &ev.resource {
        let res = world.places.get_mut(place.as_ref().unwrap()).unwrap().resources.iter_mut().find(|x| x.def.item == r.item).unwrap();
        res.def.stock = (res.def.stock + r.delta).max(0.0);
    }
    if let Some(sc) = &ev.stockpile {
        let f = world.factions.get_mut(&sc.faction).unwrap();
        for (k, v) in &sc.items {
            let held = if k == COINS { &mut f.treasury } else { f.stockpile.entry(k.clone()).or_default() };
            *held = (*held as i64 + v).max(0) as u32;
        }
        f.stockpile.retain(|_, v| *v > 0);
    }
    log.push(tick, "world_event", place.as_deref(), &[], text.to_string());
    if ev.harm > 0.0 {
        let p = place.as_ref().unwrap();
        let here: Vec<String> = world.characters.values().filter(|c| c.alive && &c.place == p).map(|c| c.id.clone()).collect();
        for id in here {
            hurt(world, content, &id, ev.harm.min(40.0), "hard times", log);
        }
    }
    world.news.push(News { tick, place, text: text.to_string() });
    world.news.retain(|n| tick < n.tick + 24);
    Ok(())
}

pub fn hurt(world: &mut World, _content: &Content, cid: &str, dmg: f32, by: &str, log: &mut Log) {
    let tick = world.tick;
    let c = world.characters.get_mut(cid).unwrap();
    c.health -= dmg;
    if c.health <= 0.0 && c.alive {
        c.alive = false;
        c.health = 0.0;
        c.activity = None;
        let inv = std::mem::take(&mut c.inventory);
        let coins = std::mem::take(&mut c.coins);
        let place = c.place.clone();
        let name = c.name.clone();
        let ground = &mut world.places.get_mut(&place).unwrap().ground;
        for (k, v) in inv {
            bag_add(ground, &k, v);
        }
        bag_add(ground, COINS, coins);
        let (leader, faction) = (c.leader, c.faction.clone());
        c.leader = false;
        world.offers.retain(|o| o.from != cid && o.to != cid);
        world.contracts.retain(|k| k.debtor != cid && k.creditor != cid);
        if leader {
            world.pass_leadership(&faction);
        }
        log.push(tick, "death", Some(&place), &[cid], format!("{name} dies, killed by {by}. Their belongings lie on the ground at {}.", world.place_name(&place)));
    }
}

fn raid(world: &mut World, content: &Content, cid: &str, want: &Bag, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let me = world.characters[cid].clone();
    let here = me.place.clone();
    let (fid, _) = world
        .factions
        .iter()
        .find(|(fid, f)| f.home == here && world.is_hostile(fid, &me.faction))
        .map(|(k, f)| (k.clone(), f.clone()))
        .ok_or("this is not an enemy settlement")?;
    let mut rng = rand::thread_rng();
    let my_minions: Vec<u64> = world
        .creatures
        .iter()
        .filter(|m| m.place == here && m.busy_until <= tick && m.faction.as_deref() == Some(&me.faction))
        .map(|m| m.id)
        .collect();
    let kind_str = |w: &World, m: &Creature| w.creature_kinds.get(&m.kind).map_or(3, |k| k.strength);
    let atk: i32 = strength(&me, content)
        + my_minions.iter().map(|id| kind_str(world, world.creatures.iter().find(|m| m.id == *id).unwrap())).sum::<i32>()
        + rng.gen_range(1..=20);
    let defenders: Vec<String> = world
        .characters
        .values()
        .filter(|c| c.alive && c.place == here && c.faction == fid && !travelling(c))
        .map(|c| c.id.clone())
        .collect();
    let guards: i32 = world
        .creatures
        .iter()
        .filter(|m| m.place == here && m.faction.as_deref() == Some(&fid))
        .map(|m| kind_str(world, m))
        .sum();
    let def: i32 = defenders.iter().map(|d| strength(&world.characters[d], content)).sum::<i32>() + guards + world.defense_at(&here, content) * 3 + rng.gen_range(1..=20);
    let fname = world.factions[&fid].name.clone();
    if atk > def {
        let carry = 8 + my_minions.len() as u32 * 6;
        let stolen = steal(world, &fid, want, carry);
        char_give(world.characters.get_mut(cid).unwrap(), &stolen);
        for d in &defenders {
            hurt(world, content, d, 6.0, &me.name, log);
        }
        log.push_data(
            tick,
            "raid",
            Some(&here),
            &[cid],
            format!("{} raids {} and carries off {}!", me.name, fname, if stolen.is_empty() { "nothing of value".into() } else { bag_text_coins(content, &stolen) }),
            json!({"success": true, "attack": atk, "defense": def}),
        );
    } else {
        log.push_data(tick, "raid", Some(&here), &[cid], format!("{} tries to raid {} but is driven off.", me.name, fname), json!({"success": false, "attack": atk, "defense": def}));
        hurt(world, content, cid, 15.0, &format!("the defenders of {fname}"), log);
    }
    for c in world.characters.values_mut().filter(|c| c.faction == fid && c.alive) {
        c.mind.relations.entry(cid.to_string()).or_default().trust -= 2;
    }
    Ok(())
}

pub const PILFER_ITEMS: u32 = 4;
pub const PILFER_COINS: u32 = 10;

/// Unseen, the thief keeps the goods and the victim only learns they are
/// gone; seen, everyone here learns who tried.
fn pilfer(world: &mut World, content: &Content, cid: &str, from: &str, items: &Bag, log: &mut Log) -> Result<(), String> {
    bag_parse_check(content, items)?;
    let tick = world.tick;
    let me = world.characters[cid].name.clone();
    let here = world.characters[cid].place.clone();
    let coins = items.get(COINS).copied().unwrap_or(0);
    let goods: Bag = items.iter().filter(|(k, v)| *k != COINS && **v > 0).map(|(k, v)| (k.clone(), *v)).collect();
    let count: u32 = goods.values().sum();
    if count + coins == 0 || count > PILFER_ITEMS || coins > PILFER_COINS {
        return Err(format!("you can slip away with a handful: up to {PILFER_ITEMS} items or {PILFER_COINS} coins"));
    }
    let victim_faction = world.factions.get(from).filter(|f| f.home == here).map(|_| from.to_string());
    let (victim_name, victim_awake) = match &victim_faction {
        Some(fid) => {
            let f = &world.factions[fid];
            if f.treasury < coins || !bag_has(&f.stockpile, &goods) {
                return Err(format!("that stockpile does not hold {}", bag_text_coins(content, items)));
            }
            let the = if f.name.starts_with("The ") { "" } else { "the " };
            (format!("{the}{} stockpile", f.name), false)
        }
        None => {
            // Edda tried Ashford's store from the Crossroads 11 times (wild session 76).
            if let Some(f) = world.factions.get(from) {
                return Err(format!("the {} stockpile is at {}, not here", f.name, world.place_name(&f.home)));
            }
            if !is_present(world, cid, from) {
                return Err(format!("'{from}' is neither someone here nor a stockpile here"));
            }
            let v = &world.characters[from];
            if !char_has(v, items) {
                return Err(format!("{} does not carry {}", v.name, bag_text_coins(content, items)));
            }
            (v.name.clone(), !v.asleep)
        }
    };
    let watchers: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep && o.id != from).map(|o| o.id.clone()).collect();
    // Nobody awake, nobody to catch the thief: picking a catcher from no
    // watchers crashed session 37.
    let risk = if watchers.is_empty() && !victim_awake { 0.0 } else { (0.1 + 0.15 * watchers.len() as f64 + if victim_awake { 0.35 } else { 0.0 }).min(0.9) };
    let mut rng = rand::thread_rng();
    if rng.gen_bool(risk) {
        let catcher = if victim_awake && (watchers.is_empty() || rng.gen_bool(0.5)) { from.to_string() } else { watchers[rng.gen_range(0..watchers.len())].clone() };
        log.push(tick, "steal", Some(&here), &[cid, &catcher], format!("{} catches {me} trying to steal {} from {victim_name}!", world.char_name(&catcher), bag_text_coins(content, items)));
        let wronged: Vec<String> = match &victim_faction {
            Some(fid) => world.characters.values().filter(|c| &c.faction == fid).map(|c| c.id.clone()).collect(),
            None => vec![from.to_string()],
        };
        for id in wronged.iter().chain([&catcher]) {
            if id != cid {
                world.characters.get_mut(id).unwrap().mind.relations.entry(cid.to_string()).or_default().trust -= 2;
            }
        }
        return Ok(());
    }
    match &victim_faction {
        Some(fid) => {
            let f = world.factions.get_mut(fid).unwrap();
            f.treasury -= coins;
            for (k, v) in &goods {
                bag_take(&mut f.stockpile, k, *v);
            }
            log.push_data(tick, "theft", None, &[], format!("{} has gone missing from {victim_name}.", bag_text_coins(content, items)), json!({"news_for": fid}));
        }
        None => {
            char_take(world.characters.get_mut(from).unwrap(), items);
            log.push(tick, "theft", None, &[from], format!("{victim_name} finds {} missing from their pack.", bag_text_coins(content, items)));
        }
    }
    char_give(world.characters.get_mut(cid).unwrap(), items);
    log.push(tick, "steal", None, &[cid], format!("{me} quietly takes {} from {victim_name}, unseen.", bag_text_coins(content, items)));
    Ok(())
}

/// Unseen, the victim only falls sick and the death, if it comes, names the
/// poison, not the poisoner; seen, the victim and the onlooker learn who.
fn slip_poison(world: &mut World, content: &Content, cid: &str, target: &str, log: &mut Log) -> Result<(), String> {
    let c = &world.characters[cid];
    let dose = c.inventory.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.harm > 0)).map(|(k, _)| k.clone()).next().ok_or("you carry no poison")?;
    if !is_present(world, cid, target) {
        return Err(format!("'{target}' is not here"));
    }
    let (tick, me, here) = (world.tick, c.name.clone(), c.place.clone());
    let (what, harm) = (content.items[&dose].name.clone(), content.items[&dose].harm);
    bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &dose, 1);
    let victim = world.characters[target].name.clone();
    let watchers: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep && o.id != target).map(|o| o.id.clone()).collect();
    let mut rng = rand::thread_rng();
    if !watchers.is_empty() && rng.gen_bool((0.1 * watchers.len() as f64).min(0.6)) {
        let catcher = watchers[rng.gen_range(0..watchers.len())].clone();
        log.push(tick, "poison", Some(&here), &[cid, &catcher], format!("{} catches {me} slipping {what} into {victim}'s food!", world.char_name(&catcher)));
        for id in [target, catcher.as_str()] {
            world.characters.get_mut(id).unwrap().mind.relations.entry(cid.to_string()).or_default().trust -= 3;
        }
        return Ok(());
    }
    log.push(tick, "poison", None, &[target], format!("{victim} turns pale and sick after eating."));
    log.push(tick, "poison", None, &[cid], format!("{me} slips {what} into {victim}'s food, unseen."));
    hurt(world, content, target, harm as f32, "poison", log);
    Ok(())
}

/// Take up to `carry` units from a faction stockpile, preferring `want`, then valuable goods.
pub fn steal(world: &mut World, fid: &str, want: &Bag, carry: u32) -> Bag {
    let f = world.factions.get_mut(fid).unwrap();
    let mut out = Bag::new();
    let mut left = carry;
    let mut order: Vec<(String, u32)> = want.iter().map(|(k, v)| (k.clone(), *v)).collect();
    let mut rest: Vec<(String, u32)> = f.stockpile.iter().map(|(k, v)| (k.clone(), *v)).collect();
    rest.sort_by_key(|(_, v)| std::cmp::Reverse(*v));
    order.extend(rest);
    for (k, n) in order {
        if left == 0 {
            break;
        }
        let have = f.stockpile.get(&k).copied().unwrap_or(0);
        let take = have.min(n).min(left);
        if take > 0 {
            bag_take(&mut f.stockpile, &k, take);
            bag_add(&mut out, &k, take);
            left -= take;
        }
    }
    out
}

/// A finished building leaves its faction's plan, and so does any other
/// people's unstarted build it left no room for: Ashford's pit took the
/// Delving's one plot and the Wardens and the Pact, whose only plan it was,
/// could start nothing for days (session 48).
fn plan_done(world: &mut World, content: &Content, s: &Site, at: &str) {
    if let Some(f) = s.faction.as_ref().and_then(|f| world.factions.get_mut(f)) {
        f.plan.retain(|p| !(p.place == at && p.building == s.kind && p.upgrade == s.upgrade));
    }
    let plans: Vec<(String, Vec<Planned>)> = world.factions.iter().map(|(fid, f)| {
        let keep = |p: &&Planned| p.upgrade.is_some()
            || world.places[&p.place].sites.iter().any(|x| x.kind == p.building && x.upgrade.is_none() && x.faction.as_deref() == Some(fid))
            || site_blocker(world, content, &p.place, &p.building, fid).is_none();
        (fid.clone(), f.plan.iter().filter(keep).cloned().collect())
    }).collect();
    for (fid, plan) in plans {
        world.factions.get_mut(&fid).unwrap().plan = plan;
    }
}

/// Finish an activity whose time is up.
pub fn complete(world: &mut World, content: &Content, cid: &str, log: &mut Log) {
    let tick = world.tick;
    let Some(act) = world.characters.get_mut(cid).and_then(|c| c.activity.take()) else { return };
    let name = world.characters[cid].name.clone();
    let here = world.characters[cid].place.clone();
    match &act.action {
        Action::Move { to } => {
            world.characters.get_mut(cid).unwrap().place = to.clone();
            log.push(tick, "arrive", Some(to), &[cid], format!("{name} arrives at {}.", world.place_name(to)));
        }
        Action::Gather { item, at, .. } => {
            // Gathering cut short yields a share; the rest stays in the ground.
            let planned = act.pending.get(item).copied().unwrap_or(0);
            let share = (act.ends.min(tick) - act.started) as f32 / (act.ends - act.started).max(1) as f32;
            let got = ((planned as f32 * share).round() as u32).min(planned);
            if let Some(r) = world.places.get_mut(&here).and_then(|p| p.resources.iter_mut().find(|r| &r.def.item == item && r.building == *at)) {
                r.def.stock += (planned - got) as f32;
            }
            bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, item, got);
            log.push(tick, "gathered", Some(&here), &[cid], format!("{name} gathers {got} {}.", content.item_name(item)));
        }
        Action::Craft { recipe, times } => {
            // Crafting cut short (e.g. by nightfall) makes only the finished batches; the rest's inputs come back.
            let share = (act.ends.min(tick) - act.started) as f32 / (act.ends - act.started).max(1) as f32;
            let done = ((*times as f32 * share + 0.01).floor() as u32).min(*times);
            // Work begun before `spent` was kept falls back to the recipe.
            let spent = if act.spent.is_empty() { content.recipes.get(recipe).map(|r| r.inputs.iter().map(|(k, v)| (k.clone(), v * times)).collect()).unwrap_or_default() } else { act.spent.clone() };
            let c = world.characters.get_mut(cid).unwrap();
            for (k, v) in &spent {
                bag_add(&mut c.inventory, k, v / times * (times - done));
            }
            if let Some(kind) = content.recipes.get(recipe).and_then(|r| r.creature.as_ref()) {
                let faction = world.characters[cid].faction.clone();
                for _ in 0..done {
                    let id = world.new_id();
                    world.creatures.push(Creature {
                        id,
                        kind: kind.clone(),
                        faction: Some(faction.clone()),
                        place: here.clone(),
                        order: Order::Idle,
                        carrying: Bag::new(),
                        health: 30.0,
                        busy_until: 0,
                        heading: None,
                    });
                }
                log.push(tick, "raised", Some(&here), &[cid], format!("{name} raises {done} {kind}(s) from the bones."));
            } else if done > 0 {
                let mut made = Bag::new();
                for (k, v) in &act.pending {
                    bag_add(&mut made, k, v / times * done);
                }
                char_give(world.characters.get_mut(cid).unwrap(), &made);
                log.push(tick, "crafted", Some(&here), &[cid], format!("{name} makes {}.", content.bag_text(&made)));
            }
        }
        Action::Work { site, .. } => {
            // Work cut short (e.g. by nightfall) counts only the hours actually spent.
            let hours = (act.ends.min(tick) - act.started).max(1) as f32;
            let c = &world.characters[cid];
            let speed = skill_mult(c, "building") * tool_mult(c, content, "building");
            practice(world.characters.get_mut(cid).unwrap(), "building", hours);
            wear(world, content, cid, Some("building"), log);
            let place = world.places.get_mut(&here).unwrap();
            if let Some(s) = place.sites.iter_mut().find(|s| s.id == *site) {
                s.work_done += hours * speed;
                if s.work_done >= s.work_needed {
                    let s = s.clone();
                    place.sites.retain(|x| x.id != s.id);
                    let def = &content.buildings[&s.kind];
                    if let Some(bid) = s.upgrade {
                        let Some(b) = place.buildings.iter_mut().find(|b| b.id == bid) else { return };
                        let scale = (b.level + 1) as f32 / b.level as f32;
                        b.level += 1;
                        let lvl = b.level;
                        if let Some(r) = place.resources.iter_mut().find(|r| r.building == Some(bid)) {
                            r.def.max *= scale;
                            r.def.regen_per_day *= scale;
                        }
                        log.push_data(tick, "built", Some(&here), &[cid], format!("The {} at {} is upgraded to level {lvl}! ({name} completed the work.)", def.name, world.place_name(&here)), json!({"building": s.kind}));
                        plan_done(world, content, &s, &here);
                        return;
                    }
                    if let Some(old) = &def.replaces {
                        place.buildings.retain(|b| &b.kind != old);
                    }
                    place.buildings.push(Building { id: s.id, kind: s.kind.clone(), faction: s.faction.clone(), built_tick: tick, level: 1 });
                    if let Some(r) = &def.resource {
                        let mut r = r.clone();
                        r.stock = r.max / 2.0;
                        place.resources.push(Resource { def: r, building: Some(s.id) });
                    }
                    log.push_data(tick, "built", Some(&here), &[cid], format!("The {} at {} is finished! ({name} completed the work.)", def.name, world.place_name(&here)), json!({"building": s.kind}));
                    plan_done(world, content, &s, &here);
                } else {
                    log.push(tick, "work", Some(&here), &[cid], format!("{name} works on the {} ({:.0}/{:.0}).", s.kind, s.work_done, s.work_needed));
                }
            }
        }
        Action::Rest { .. } => {
            let hours = act.ends.min(tick) - act.started;
            let c = world.characters.get_mut(cid).unwrap();
            c.health = (c.health + 3.0 * hours as f32).min(100.0);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> (World, Content) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let def = crate::content::load_world_def(&dir, &content).unwrap();
        (World::from_def(&def, &content), content)
    }

    // Bug seen in the first live session: Luna wrote "Old Barrow" for a place id.
    #[test]
    fn names_resolve_to_ids() {
        let (w, c) = world();
        assert_eq!(find_place(&w, "Old Barrow"), "barrow");
        assert_eq!(find_place(&w, "the crossroads"), "crossroads");
        assert_eq!(find_char(&w, "Mordekai"), "mordekai");
        assert_eq!(find_char(&w, "Sister Ysolde"), "ysolde");
        assert_eq!(find_char(&w, "deer #2766"), "creature:2766");
        assert_eq!(find_char(&w, "2766"), "creature:2766");
        assert_eq!(find_item(&c, "iron ore"), "iron_ore");
        assert_eq!(find_item(&c, "planks"), "plank");
        assert_eq!(find_item(&c, "coins"), COINS);
        assert_eq!(find_item(&c, "bone"), "bones");
        assert_eq!(find_item(&c, "iron_tool"), "tools");
        assert_eq!(find_item(&c, "healing salves"), "salve");
        assert_eq!(find_item(&c, "healing_sal\u{200b}ve"), "salve");
        assert_eq!(find_item(&c, "healing_sal_ve"), "salve");
    }

    // Bugs seen in review: "times": 1000 made 1000 batches for the price of
    // five, and a craft cut short at nightfall still gave every batch.
    #[test]
    fn craft_is_clamped_and_cut_short() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let edda = w.characters.get_mut("edda").unwrap();
        edda.inventory.insert("wood".into(), 20);
        edda.inventory.remove("plank");
        begin(&mut w, &c, "edda", Action::Craft { recipe: "saw_planks".into(), times: 1000 }, "", &mut log).unwrap();
        assert_eq!(w.characters["edda"].inventory["wood"], 10);
        let act = w.characters["edda"].activity.as_ref().unwrap();
        w.tick = act.started + (act.ends - act.started) / 2;
        complete(&mut w, &c, "edda", &mut log);
        let inv = &w.characters["edda"].inventory;
        assert!(inv["plank"] < 10 && inv["wood"] + inv["plank"] == 20, "{inv:?}");
    }

    // Rule: a region behind hidden places stays out of reach; exploring
    // reveals one place at a time.
    #[test]
    fn hidden_places_open_one_at_a_time() {
        let (mut w, c) = world();
        let mut log = Log::default();
        assert!(w.route("quarry", "saltmere").is_none());
        let grist = w.characters.get_mut("grist").unwrap();
        grist.place = "quarry".into();
        grist.inventory.insert("bread".into(), 200);
        for _ in 0..40 {
            if !w.places["rustwater"].hidden {
                break;
            }
            begin(&mut w, &c, "grist", Action::Explore, "", &mut log).unwrap();
        }
        assert!(w.route("quarry", "rustwater").is_some());
        assert!(w.route("quarry", "saltmere").is_none());
    }

    // Rule: a player group always fits; non-player characters leave for it,
    // players never do.
    #[test]
    fn players_join_a_full_valley() {
        let (mut w, _) = world();
        let group = |name: &str, n: usize, player: bool| GroupDef {
            faction: name.into(),
            name: name.into(),
            home: "ashford".into(),
            governance: "council".into(),
            hostile: vec![],
            characters: (0..n).map(|i| NewCharacter { name: format!("{name} {i}"), persona: "p".into(), seed_goal: "g".into(), secret: String::new(), species: "human".into() }).collect(),
            player,
        };
        w.add_group(&group("first", 3, true)).unwrap();
        while w.characters.values().filter(|c| c.alive).count() < MAX_CHARACTERS {
            w.add_group(&group("filler", 1, false)).unwrap();
        }
        let (ids, left) = w.add_group(&group("second", 3, true)).unwrap();
        assert_eq!((ids.len(), left.len()), (3, 3));
        assert_eq!(w.characters.values().filter(|c| c.player).count(), 6);
        assert_eq!(w.characters.values().filter(|c| c.alive).count(), MAX_CHARACTERS);
    }

    // Rule: in a council a building comes down only by the evening vote, and
    // one voice is not enough.
    #[test]
    fn council_demolition_needs_a_vote() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let house = w.places["ashford"].buildings.iter().find(|b| b.kind == "house").unwrap().id;
        assert!(begin(&mut w, &c, "edda", Action::Demolish { building: house }, "", &mut log).is_err());
        let propose = Action::Propose { motion: "demolish".into(), building: house, to: String::new(), coins: 0, faction: String::new(), why: "x".into() };
        begin(&mut w, &c, "edda", propose.clone(), "", &mut log).unwrap();
        assert!(begin(&mut w, &c, "edda", propose.clone(), "", &mut log).is_err());
        let id = w.factions["ashford"].proposals[0].id;
        settle_motions(&mut w, &c, "ashford", &BTreeMap::from([(id, (1, 0))]), &mut log);
        assert!(w.places["ashford"].buildings.iter().any(|b| b.id == house));
        assert!(w.factions["ashford"].proposals.is_empty());
        begin(&mut w, &c, "edda", propose, "", &mut log).unwrap();
        let id = w.factions["ashford"].proposals[0].id;
        settle_motions(&mut w, &c, "ashford", &BTreeMap::from([(id, (2, 1))]), &mut log);
        assert!(!w.places["ashford"].buildings.iter().any(|b| b.id == house));
    }

    // Rule: walls add plots without taking one; everything else takes one.
    #[test]
    fn walls_add_plots() {
        let (mut w, c) = world();
        let free = w.free_plots("ashford", &c);
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 999, kind: "palisade".into(), faction: Some("ashford".into()), built_tick: 0, level: 1 });
        assert_eq!(w.free_plots("ashford", &c), free + 4);
    }

    // Rule: with a building plan, only what it names may be started (session 33
    // spent every day negotiating permissions instead of building).
    #[test]
    fn only_planned_buildings_start() {
        let (mut w, c) = world();
        let menu = plan_menu(&w, &c, "ashford");
        let (well, _) = menu.iter().find(|(p, _)| p.building == "well" || p.building == "house").unwrap().clone();
        let other = menu.iter().find(|(p, _)| p.building != well.building && p.upgrade.is_none() && p.place == well.place).unwrap().0.clone();
        w.factions.get_mut("ashford").unwrap().plan = vec![well.clone()];
        let edda = w.characters["edda"].clone();
        assert!(build_blocker(&w, &c, &edda, &well.place, &well.building).is_none_or(|e| !e.contains("plan")));
        assert!(build_blocker(&w, &c, &edda, &other.place, &other.building).is_some_and(|e| e.contains("plan")));
    }

    // Rule: wild beasts wound but never kill, so people can always flee.
    #[test]
    fn beasts_never_kill() {
        let (mut w, c) = world();
        let mut log = Log::default();
        for _ in 0..50 {
            let id = w.new_id();
            w.creatures.push(Creature { id, kind: "wight".into(), faction: None, place: "ashford".into(), order: Order::Idle, carrying: Bag::new(), health: 30.0, busy_until: 0, heading: None });
            w.characters.get_mut("edda").unwrap().health = 12.0;
            crate::creatures::fight_wild(&mut w, &c, id, "edda", true, &mut log);
            assert!(w.characters["edda"].alive);
        }
    }

    // Rule: an upgrade takes no plot and multiplies what the building gives.
    #[test]
    fn upgrades_take_no_plot() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "storehouse".into(), faction: Some("ashford".into()), built_tick: 0, level: 1 });
        let (free, room) = (w.free_plots("ashford", &c), w.stock_capacity("ashford", &c));
        let edda = w.characters.get_mut("edda").unwrap();
        edda.skills.insert("building".into(), 100.0);
        edda.inventory.extend([("plank".to_string(), 99), ("stone".to_string(), 99)]);
        begin(&mut w, &c, "edda", Action::Upgrade { building: 998 }, "", &mut log).unwrap();
        assert_eq!(w.free_plots("ashford", &c), free);
        w.places.get_mut("ashford").unwrap().sites[0].work_done = 99.0;
        complete(&mut w, &c, "edda", &mut log);
        assert_eq!(w.stock_capacity("ashford", &c), room + 200);
    }

    // Bug seen in session 48: Ashford's pit took the Delving's one plot, and
    // the Wardens and the Pact kept planning it with nothing else allowed.
    #[test]
    fn plan_drops_builds_with_no_room() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let pit = Planned { building: "stone_pit".into(), place: "delving".into(), upgrade: None };
        w.factions.get_mut("vel").unwrap().plan = vec![pit];
        w.places.get_mut("delving").unwrap().buildings.push(Building { id: 997, kind: "stone_pit".into(), faction: Some("ashford".into()), built_tick: 0, level: 1 });
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "storehouse".into(), faction: Some("ashford".into()), built_tick: 0, level: 1 });
        let edda = w.characters.get_mut("edda").unwrap();
        edda.skills.insert("building".into(), 100.0);
        edda.inventory.extend([("plank".to_string(), 99), ("stone".to_string(), 99)]);
        begin(&mut w, &c, "edda", Action::Upgrade { building: 998 }, "", &mut log).unwrap();
        w.places.get_mut("ashford").unwrap().sites[0].work_done = 99.0;
        complete(&mut w, &c, "edda", &mut log);
        assert!(w.factions["vel"].plan.is_empty());
    }

    // Bug seen in session 22: payments sent as {"to":..,"items":{},"coins":1} failed "no items given";
    // in wild session 76 a reeve's withdraw {"items":{},"coins":41} failed the same way.
    #[test]
    fn coins_beside_items_go_into_the_bag() {
        let give = Choice { label: String::new(), template: json!({"verb":"give","to":"","items":{}}), args: "" };
        let Ok(Action::Give { items, .. }) = resolve(&give, &json!({"to":"brann","items":{},"coins":1})) else { panic!() };
        assert_eq!(items[COINS], 1);
        let withdraw = Choice { label: String::new(), template: json!({"verb":"withdraw","items":{}}), args: "" };
        let Ok(Action::Withdraw { items }) = resolve(&withdraw, &json!({"items":{},"coins":"41"})) else { panic!() };
        assert_eq!(items[COINS], 41);
    }

    // Bug seen in session 29: Mordekai's {"building": "#1056"} could not be understood.
    #[test]
    fn ids_sent_as_strings_are_numbers() {
        let ch = Choice { label: String::new(), template: json!({"verb":"demolish","building":0}), args: "" };
        let Ok(Action::Demolish { building }) = resolve(&ch, &json!({"building":"#1056"})) else { panic!() };
        assert_eq!(building, 1056);
        // Session 45: the upgrade option lists "mill #304", and models sent that whole label.
        let Ok(Action::Demolish { building }) = resolve(&ch, &json!({"building":"mill #304"})) else { panic!() };
        assert_eq!(building, 304);
    }

    // Bug found in review: "vel" (the faction) resolved to Lord Mordekai Vel.
    #[test]
    fn faction_id_means_the_stockpile() {
        let (w, c) = world();
        let a: Action = serde_json::from_str(r#"{"verb":"give","to":"vel","items":{"bones":1}}"#).unwrap();
        let Action::Give { to, .. } = normalize(&w, &c, a) else { panic!() };
        assert_eq!(to, "vel");
    }
}
