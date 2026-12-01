//! The Old Wyrm: a great beast with a mind of its own (a model, as any character) that sleeps
//! long on its hoard in a lair no road leads to, wakes for a few days, and falls on each people's
//! treasury in its turn. It kills no one and no one slays it on the wing: whoever stands at home
//! when it swoops strikes at it, and the more harm they deal the less it carries off (the user,
//! Nov 2 2026: a raid takes a tenth, comes round to every people, and is a test of who stands
//! there, not a fight to the death). The lair's mystery comes later: docs/dragon.md.

use crate::actions::{self, Action, Choice};
use crate::combat::{self, Fight, Out};
use crate::content::{Bag, Content, WorldDef};
use crate::events::Log;
use crate::state::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::fmt::Write;

pub const SPECIES: &str = "dragon";
/// The share of a treasury a strike carries off when nobody stands against it.
const TAKE: f32 = 0.10;
/// Hours between circling over a home and falling on it: a day for its folk to gather.
const WARNING: u64 = 24;
/// Hours awake once woken, and the days of sleep after.
const AWAKE: u64 = 72;
const SLEEP_DAYS: (u64, u64) = (30, 60);
/// Harm that drives it off with nothing, and the rounds of its rush at the treasury: the
/// Brotherhood's seven at home dealt 359 and the Pact's eleven and five guards 644 (lab wyrm2,
/// Nov 3 2026), so one people alone drives off a third to two thirds of it, and allies all.
const DREAD: f32 = 1000.0;
const ROUNDS: u32 = 4;
/// The share of its hoard a swoop driven off with full harm spills into the defenders' treasury.
const SPILL: f32 = 0.01;
/// A treasury below this does not draw it, and it is offered this many peoples, left alone longest.
const MIN_TREASURY: u32 = 200;
/// A hoard this big sates it: it sleeps on in its lair and falls on no one, until thieves lift it
/// below. It held 268,000 of the valley's ~284,000 coins, the Pact's 78,000 among them, and trade
/// between peoples starved for coin (the user, Nov 15 2026).
const SATED: u32 = 200_000;
const OFFERED: usize = 3;
/// Hours on the wing to any place, and the longest it waits awake before it is asked again.
const FLIGHT: u64 = 2;
const WAIT: u64 = 3;
/// The most it sets on one head from its hoard.
pub const PRICE: u32 = 3000;
/// A scorpion's shot hits this often, for its quiver's power times SHOT: plain bolts some 25 a
/// shot, wyrm-scale quarrels some 67, so a level-3 scorpion fed quarrels nearly drives it off alone.
const HIT: f64 = 0.7;
const SHOT: f32 = 12.0;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Wyrm {
    /// The tick each people was last fallen on: the turn comes round to those left alone longest.
    #[serde(default)]
    pub raided: BTreeMap<String, u64>,
    #[serde(default)]
    pub strike: Option<Strike>,
    /// Asleep in its lair until this tick (0 while awake).
    #[serde(default)]
    pub sleeps_until: u64,
    /// Awake until this tick, then home to sleep (0 before it first wakes).
    #[serde(default)]
    pub awake_until: u64,
    /// Coins once heaped apart; now its people's treasury in the lair is the hoard, where a thief may reach.
    #[serde(default)]
    pub hoard: u32,
    /// The people of the last thief caught at its hoard: offered first when it next circles.
    #[serde(default)]
    pub wronged: Option<String>,
    /// The wardens' seals on the way to its lair, born one at a time (docs/dragon.md).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seals: Vec<Seal>,
    /// Rites worked on the seals, the newest last: what each tried, and what it felt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rites: Vec<Rite>,
    /// The weapon whose blows alone wound it, written in the wardens' last carving in its lair.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bane: Option<String>,
    /// Harm dealt to it in its lair, mending day by day; at LIFE it falls.
    #[serde(default)]
    pub wounds: f32,
    /// Where its sated hoard washes out each dawn: the world file's `seep` place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outflow: Option<String>,
    /// Dawns its egg has been kept warm at a people's fire; at HATCH it hatches.
    #[serde(default)]
    pub egg_warmth: u32,
}

/// Coins a sated hoard spills each dawn into the stream under its hall, while it stays sated: it
/// slept on 229,000 of the valley's ~273,000 coins, every treasury but one under 400, and the hoard-seep
/// trial found no verdict (session 1616). Some 60 days take it down to SATED, when it wakes hungry.
const SEEP: u32 = 500;

fn seep(world: &mut World, id: &str, log: &mut Log) {
    let Some(p) = world.wyrm.outflow.clone().filter(|p| world.places.contains_key(p)) else { return };
    let fid = world.characters[id].faction.clone();
    let Some(f) = world.factions.get_mut(&fid) else { return };
    let n = SEEP.min(f.treasury.saturating_sub(SATED));
    if n == 0 {
        return;
    }
    f.treasury -= n;
    let ground = &mut world.places.get_mut(&p).unwrap().ground;
    bag_add(ground, "coins", n);
    let lying = ground.get("coins").copied().unwrap_or(0);
    let text = format!("At dawn {} runs yellow: {n} of the Old Wyrm's coins wash out of the dark under its hoard-hall into the silt, where {lying} now lie for whoever comes.", world.place_name(&p));
    log.push(world.tick, "world_event", Some(&p), &[id], text);
    // The mere's eel-fishers see the sluice run yellow: 6,000 coins lay there unknown 12 days
    // (sessions 1616-1619), as the dawn spill was seen only by whoever stood at the hidden sluice.
    if lying / TOLD > (lying - n) / TOLD {
        crate::actions::word_goes_round(world, &p);
    }
}

/// Each time the coins lying at the outflow pass a multiple of this, the word goes round.
const TOLD: u32 = 2000;

/// A thief at the hoard carries off this many times a purse's coins: gold lies heaped.
pub const HEAP: u32 = 10;
/// The chance a lift wakes it, divided by the thief's stealth, the night and their cloak.
const WAKE: f64 = 0.6;

/// The wyrm whose hoard is the store of `fid`, if any.
pub fn of_people(world: &World, fid: &str) -> Option<String> {
    world.characters.values().find(|c| is(c) && c.alive && c.faction == fid).map(|c| c.id.clone())
}

fn heap(world: &mut World, id: &str, coins: u32) {
    let fid = world.characters[id].faction.clone();
    if let Some(f) = world.factions.get_mut(&fid) {
        f.treasury += coins;
    }
}

/// All seven seals broken, it sleeps on in its lair for good: no waking for raids, and a thief or a
/// band's blows only stir it there. Woken by Archeon's blow it flew to Isola Ardente the next hour
/// and mended its wounds abroad, while bands went in to fight it (session 1630; the user, Nov 16
/// 2026: now it should lie in its lair for them to kill).
pub fn homebound(world: &World) -> bool {
    world.wyrm.seals.len() == 7 && world.wyrm.seals.iter().all(|x| x.opened.is_some())
}

/// A lift from the sleeping wyrm's hoard (`sly` from the thief's stealth): it may wake. Woken, it
/// scorches the thief, who drops the take and flees, learns who they are, and their people's turn comes first.
pub fn stirs(world: &mut World, content: &Content, cid: &str, id: &str, sly: f64, log: &mut Log) -> bool {
    if world.wyrm.sleeps_until == 0 || world.characters[id].place != world.characters[cid].place {
        return false;
    }
    let pot = world.characters[cid].inventory.iter().filter(|(_, n)| **n > 0).find_map(|(k, _)| content.items.get(k).filter(|d| d.drowses > 0.0).map(|d| (k.clone(), d.drowses)));
    let mut odds = (WAKE / sly).min(0.9);
    if let Some((k, d)) = pot {
        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1);
        odds *= 1.0 - d as f64;
    }
    if !rand::thread_rng().gen_bool(odds) {
        return false;
    }
    let tick = world.tick;
    let (thief, fid, place) = (world.true_name(cid), world.characters[cid].faction.clone(), world.characters[cid].place.clone());
    let folk = people(world, &fid);
    if !homebound(world) {
        world.wyrm.sleeps_until = tick;
        world.wyrm.wronged = Some(fid).filter(|f| world.factions.contains_key(f));
        world.characters.get_mut(id).unwrap().activity = None;
    }
    let w = world.characters.get_mut(id).unwrap();
    w.mind.knowledge.push(format!("{thief} of {folk} crept into my lair and reached for my hoard (Day {}).", day_of(tick)));
    // It kills no one: scorched, never below 5, never healed.
    let t = world.characters.get_mut(cid).unwrap();
    t.health = (t.health - 20.0).max(t.health.min(5.0));
    let text = format!("A roar shakes the hills: the Old Wyrm wakes in its lair with a thief's hand in its gold. {thief} of {folk} flees scorched and empty-handed, and the wyrm has their scent.");
    log.push(tick, "world_event", Some(&place), &[cid, id], text);
    true
}

/// One of the seven seals the old kings' wardens laid on the way to the lair. Its answer is a
/// rite: given things laid at a place, in an hour of the day, by one of a skill. The answer lives
/// only here, never in content, the wiki or what the night may look up.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Seal {
    pub n: u8,
    /// Where its riddle is carved.
    pub source: String,
    pub place: String,
    pub items: Bag,
    /// The first hour of the four the rite must be worked in; None for any hour.
    #[serde(default)]
    pub hour: Option<u64>,
    /// A skill and level the one working it must have.
    #[serde(default)]
    pub skill: Option<(String, u32)>,
    /// Others who must stand awake beside the one working it; asked in place of an hour.
    #[serde(default)]
    pub witnesses: u8,
    /// Peoples whose hands must be at the rite, the worker's and those awake beside (the seventh: two).
    #[serde(default)]
    pub peoples: u8,
    /// The riddle, written by Logos's hand (the night model) at the session's start, and plainer readings after.
    #[serde(default)]
    pub riddle: String,
    #[serde(default)]
    pub hints: Vec<String>,
    pub born: u64,
    /// When it was first read, and when it last grew plainer.
    #[serde(default)]
    pub read: Option<u64>,
    #[serde(default)]
    pub hinted: u64,
    #[serde(default)]
    pub rumoured: bool,
    #[serde(default)]
    pub opened: Option<(String, u64)>,
    /// What its chart piece shows of the lair.
    #[serde(default)]
    pub chart: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rite {
    pub who: String,
    pub seal: u8,
    pub tick: u64,
    pub place: String,
    pub items: Bag,
    /// The place was right: the stones were warm.
    pub warm: bool,
    pub opened: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Strike {
    pub people: String,
    pub at: u64,
    /// Worth of the tribute paid it, in coin and in living beasts devoured. Counted as paid, not from its
    /// purse: it gave the Pact's 584 back to Mikey (session 1188), the count fell to its own 257, and
    /// Beard paid 298 more for a peace already bought (chat 138.1).
    #[serde(default, alias = "fed")]
    pub paid: u32,
    /// Worth of the dear goods in their store when it began to circle: a tenth of it is in its tenth.
    #[serde(default)]
    pub goods: u32,
}

/// A living beast paid in tribute counts so many times its worth: it hungers for flesh more than gold.
const FLESH: u32 = 2;

fn flesh(content: &Content, k: &str) -> Option<u32> {
    content.items.get(k).filter(|d| d.kind == "livestock").map(|d| d.value * FLESH)
}

pub fn is(c: &Character) -> bool {
    c.species == SPECIES
}

/// Awake and abroad, someone to talk with.
pub fn awake(world: &World, c: &Character) -> bool {
    is(c) && c.alive && world.wyrm.sleeps_until == 0 && world.wyrm.awake_until > 0
}

/// The wyrm of the world file comes to a world that has none (w1, Nov 2026).
pub fn come(world: &mut World, def: &WorldDef) {
    world.wyrm.outflow = def.places.iter().find(|(_, p)| p.seep).map(|(k, _)| k.clone());
    if world.characters.values().any(is) {
        return;
    }
    for (id, d) in def.characters.iter().filter(|(_, d)| d.species == SPECIES) {
        let Some(f) = def.factions.get(&d.faction) else { continue };
        if !world.places.contains_key(&d.place) || world.departed.contains(id) || world.characters.contains_key(id) {
            continue;
        }
        world.factions.entry(d.faction.clone()).or_insert_with(|| Faction {
            name: f.name.clone(),
            home: f.home.clone(),
            governance: f.governance.clone(),
            governance_note: f.governance_note.clone(),
            ..Default::default()
        });
        let mut c = Character::new(id, &d.name, &d.faction, &d.species, &d.place, &d.persona, &d.seed_goal);
        c.leader = d.leader;
        // An old prince's tongue and wits: without them every thief's charm won it over, and it spared
        // three treasuries in four for a promise or 500 coins (lab wyrm, Nov 3 2026).
        c.skills = d.skills.iter().map(|(k, v)| (k.clone(), (*v * *v) as f32)).collect();
        world.characters.insert(id.clone(), c);
    }
}

/// The wyrm's hour: it wakes, swoops on the treasury it circled, or goes home to sleep. The id
/// when it has just woken, to think over the valley before it flies.
pub fn step(world: &mut World, content: &Content, log: &mut Log) -> Option<String> {
    let id = world.characters.values().find(|c| is(c) && c.alive)?.id.clone();
    let tick = world.tick;
    let old = std::mem::take(&mut world.wyrm.hoard);
    heap(world, &id, old);
    world.wyrm.wounds = (world.wyrm.wounds - MENDS).max(0.0);
    let c = world.characters.get_mut(&id).unwrap();
    (c.tired, c.health, c.asleep) = (0.0, 100.0, false);
    // Chart pieces given it lie on its hoard, a thief's to lift: Roadman gave it all seven for
    // peace and they sat in its pack, out of every thief's reach (session 1598).
    let chart: Bag = (1..=7).map(chart_item).filter_map(|k| Some((k.clone(), c.inventory.remove(&k).unwrap_or(0) + c.chest.remove(&k).unwrap_or(0))).filter(|(_, n)| *n > 0)).collect();
    if !chart.is_empty() {
        let fid = c.faction.clone();
        if let Some(f) = world.factions.get_mut(&fid) {
            for (k, n) in chart {
                bag_add(&mut f.stockpile, &k, n);
            }
        }
    }
    let c = world.characters.get_mut(&id).unwrap();
    // Awake, it waits at most a few hours at a time: waiting 23h over the Brotherhood's Stair, it
    // was asked nothing while they came and went (lab wyrm, Nov 3 2026).
    if let Some(a) = c.activity.as_mut().filter(|a| matches!(a.action, Action::Rest { .. }) && world.wyrm.sleeps_until == 0) {
        a.ends = a.ends.min(a.started + WAIT);
    }
    if let Some(s) = world.wyrm.strike.clone() {
        if tick >= s.at {
            strike(world, content, &id, &s, log);
        }
        return None;
    }
    // Above SATED, not at it: the seep stops at SATED exactly, and `>=` kept it asleep there for
    // good, the dawn spill dry and no swoop (200,000 from session 1627).
    let sated = world.factions.get(&world.characters[&id].faction).is_some_and(|f| f.treasury > SATED);
    if sated && world.wyrm.sleeps_until > 0 && hour_of(tick) == crate::sim::DAWN_HOUR {
        seep(world, &id, log);
    }
    let w = &world.wyrm;
    if (sated || homebound(world)) && w.sleeps_until > 0 && tick >= w.sleeps_until {
        if world.characters[&id].activity.is_none() {
            slumber(world, &id, log);
        }
        return None;
    }
    if (w.sleeps_until == 0 && w.awake_until == 0) || (w.sleeps_until > 0 && tick >= w.sleeps_until) {
        (world.wyrm.sleeps_until, world.wyrm.awake_until) = (0, tick + AWAKE);
        let c = world.characters.get_mut(&id).unwrap();
        c.activity = None;
        let text = format!("{} wakes on its hoard: smoke rises over the far hills, and all the valley smells the Old Wyrm on the wind.", c.name);
        log.push(tick, "world_event", None, &[&id], text);
        return Some(id);
    }
    if w.sleeps_until == 0 && tick >= w.awake_until && world.characters[&id].activity.is_none() {
        slumber(world, &id, log);
    }
    None
}

fn slumber(world: &mut World, id: &str, log: &mut Log) {
    let tick = world.tick;
    let hours = 24 * rand::thread_rng().gen_range(SLEEP_DAYS.0..=SLEEP_DAYS.1);
    let c = &world.characters[id];
    let (from, home) = (c.place.clone(), world.factions.get(&c.faction).map_or(c.place.clone(), |f| f.home.clone()));
    let text = if from == home { format!("{} coils on its hoard to sleep.", c.name) } else { format!("{} rises over {} and flies off {}, home to sleep on its hoard.", c.name, world.place_name(&from), heading(world, &from, &home)) };
    let coins = std::mem::take(&mut world.characters.get_mut(id).unwrap().coins);
    heap(world, id, coins);
    let c = world.characters.get_mut(id).unwrap();
    c.place = home;
    c.mind.today.clear();
    c.steady = None;
    actions::start(world, id, Action::Rest { hours: hours as u32 }, "asleep on its hoard".into(), hours, "", Bag::new());
    (world.wyrm.sleeps_until, world.wyrm.awake_until) = (tick + hours, 0);
    log.push(tick, "wyrm", Some(&from), &[id], text);
}

/// Which way `to` lies from `from` (north is up the map).
fn heading(world: &World, from: &str, to: &str) -> &'static str {
    let (Some(a), Some(b)) = (world.places.get(from), world.places.get(to)) else { return "away" };
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    if dx.abs() < 0.01 && dy.abs() < 0.01 {
        return "away";
    }
    const WAYS: [&str; 8] = ["east", "north-east", "north", "north-west", "west", "south-west", "south", "south-east"];
    let a = dy.atan2(dx).to_degrees().rem_euclid(360.0);
    WAYS[((a + 22.5) / 45.0) as usize % 8]
}

/// What the night tells of the chart and the waking wyrm.
const SMELT: &str = "Waking, the Old Wyrm smells its chart: it circles first over the home of a people holding any piece, even one it fell on last, for a tenth of their treasury.";

/// Whether a people holds a piece of the Wardens' Chart (store, packs, chests, homes).
fn holds_chart(world: &World, fid: &str) -> bool {
    let h = world.holdings(fid);
    (1..=7).any(|n| h.get(&chart_item(n)).is_some_and(|k| *k > 0))
}

/// Whether it has fallen on or spared a people this waking.
fn fed(world: &World) -> bool {
    world.wyrm.raided.values().any(|t| *t + AWAKE >= world.wyrm.awake_until)
}

/// A store good this dear or dearer glitters for it, relics and fool's gold aside: every people's
/// treasury stood at 0 but the Brotherhood's 429 (session 1508), while the Pact's store held 106
/// tumbler locks and ten valley-steel greataxes, so it could fall on none but the Stair, for 43 coins.
const GLITTER: u32 = 10;

/// The worth of the dear goods in a people's store, and those goods.
fn dear_goods(world: &World, content: &Content, fid: &str) -> Vec<(String, u32, u32)> {
    world.factions.get(fid).map_or(vec![], |f| f.stockpile.iter().filter(|(_, n)| **n > 0)
        .filter_map(|(k, n)| content.items.get(k).filter(|d| d.value >= GLITTER && d.gulls == 0 && !actions::unique(content, k)).map(|d| (k.clone(), *n, d.value))).collect())
}

fn glitter(world: &World, content: &Content, fid: &str) -> u32 {
    dear_goods(world, content, fid).iter().map(|(_, n, v)| n * v).sum()
}

/// The peoples it may circle over now: those with gold or dear goods enough, left alone longest,
/// never the one it last fell on unless they hold its chart.
fn targets(world: &World, content: &Content, c: &Character) -> Vec<String> {
    let last = world.wyrm.raided.iter().max_by_key(|(_, t)| **t).map(|(f, _)| f.clone());
    let mut t: Vec<(String, u64, bool)> = world.factions.iter()
        .filter(|(fid, f)| **fid != c.faction && f.treasury + glitter(world, content, fid) >= MIN_TREASURY && world.characters.values().any(|o| o.alive && o.faction == **fid))
        .map(|(fid, _)| (fid.clone(), world.wyrm.raided.get(fid).copied().unwrap_or(0), holds_chart(world, fid)))
        .filter(|x| x.2 || last.as_ref() != Some(&x.0))
        .collect();
    // A thief's people come first: the wyrm has their scent. Then who holds its chart: the Pact kept
    // all seven pieces in its store some 100 sessions while every people's aim asked "a willing
    // bearer" and none went, and no raid was made in 20 sessions (session 1457).
    t.sort_by_key(|x| (world.wyrm.wronged.as_ref() != Some(&x.0), !x.2, x.1));
    t.into_iter().take(OFFERED).map(|x| x.0).collect()
}

/// Coins given the circling wyrm, by gift or deal, count as tribute; what it gives away takes none back.
pub fn received(world: &mut World, to: &str, items: &Bag) {
    let coins = items.get(crate::state::COINS).copied().unwrap_or(0);
    if coins > 0 && world.characters.get(to).is_some_and(is) {
        if let Some(s) = world.wyrm.strike.as_mut() {
            s.paid += coins;
        }
    }
}

/// Tribute paid it since it began to circle, and the tenth of the treasury and dear goods it came for.
fn tribute(world: &World, s: &Strike) -> (u32, u32) {
    let tenth = world.factions.get(&s.people).map_or(0, |f| ((f.treasury + s.goods) as f32 * TAKE).round() as u32);
    (s.paid, tenth)
}

fn people(world: &World, fid: &str) -> String {
    world.factions.get(fid).map_or(fid.to_string(), |f| f.name.clone())
}

pub fn choices(world: &World, content: &Content, cid: &str) -> Vec<Choice> {
    let c = &world.characters[cid];
    let mut out = vec![];
    let others = actions::present(world, cid);
    let talkable: Vec<&Character> = others.iter().copied().filter(|o| !o.asleep && actions::can_talk(world, c, o)).collect();
    if let Some(first) = talkable.first() {
        let names: Vec<String> = talkable.iter().map(|o| format!("{} [{}] of {}", o.name, o.id, people(world, &o.faction))).collect();
        out.push(Choice {
            label: format!("talk with someone here (bargain, threaten, take tribute, swear or break an oath): {}", names.join(", ")),
            template: json!({"verb": "talk", "to": first.id, "about": ""}),
            args: "to, about",
        });
    }
    match &world.wyrm.strike {
        Some(s) => {
            let (name, home) = (people(world, &s.people), world.factions.get(&s.people).map_or(String::new(), |f| world.place_name(&f.home)));
            out.push(Choice {
                label: format!("wait over {home} (up to {WAIT}h), hearing any who come to bargain, until you fall on {name}'s treasury at {}", clock(s.at)),
                template: json!({"verb": "rest", "hours": 1}),
                args: "hours",
            });
            // Its peace is bought with gold in its claws, half its tenth or more: it spared Bloodbriar for
            // 1,000 coins of 30,943 promised and the Stair for 26, shown what it held (lab wyrm2, Nov 3 2026).
            let (paid, tenth) = tribute(world, s);
            if paid >= tenth / 2 {
                out.push(Choice { label: format!("relent: spare {name} this time; their turn is spent (they paid you {paid} coins since you began to circle, of your tenth of {tenth})"), template: json!({"verb": "relent"}), args: "" });
            }
        }
        // Its waking spent, it goes home: it circled the Stair again right after Bloodbriar, its
        // three days past (lab wyrm2).
        None if world.tick >= world.wyrm.awake_until => {
            out.push(Choice { label: "fly home and sleep on your hoard: your waking is spent".into(), template: json!({"verb": "slumber"}), args: "" });
        }
        None => {
            let t = targets(world, content, c);
            // The hunger that woke it is not fed by sleep: in 7 of its last 10 wakings it took "sleep
            // on your hoard" or waited out its waking at the lair, fell on no one, and the Pact kept
            // the chart it smells untouched (session 1460).
            let hungry = !t.is_empty() && !fed(world);
            if !t.is_empty() {
                let list: Vec<String> = t.iter().map(|fid| {
                    let f = &world.factions[fid];
                    format!("{} [{fid}] at {}, treasury {}, dear goods worth {}", f.name, world.place_name(&f.home), f.treasury, glitter(world, content, fid))
                }).collect();
                out.push(Choice {
                    label: format!("circle over a people's home: they see you, and at this hour tomorrow you fall on its treasury and store: {}", list.join("; ")),
                    template: json!({"verb": "circle", "people": t[0]}),
                    args: "people",
                });
            }
            out.push(Choice { label: format!("fly to any place, roads or none ({FLIGHT}h)"), template: json!({"verb": "fly", "to": ""}), args: "to (a place id)" });
            // Its gold buys hands: it sat on 279,882 of the valley's ~295,000 coins while every people's
            // aim was upkeep and sales (session 1553), and its goal to destroy Roadman George had no deed.
            if !world.bounties.iter().any(|b| b.by == c.faction) {
                let foes: Vec<String> = c.mind.relations.iter().filter(|(_, r)| r.trust <= -3).filter_map(|(id, _)| world.characters.get(id)).filter(|o| o.alive && !is(o)).map(|o| format!("{} [{}]", o.name, o.id)).take(3).collect();
                let foes = if foes.is_empty() { String::new() } else { format!(" ({})", foes.join(", ")) };
                out.push(Choice {
                    label: format!("set a price from your hoard on a foe's head{foes}, {}-{PRICE} coins: whoever kills them in a fight takes it; at {} any outsider may band against them, at {} a bounty hunter rides in; one price of yours stands at a time", actions::BOUNTY_MIN, actions::OUTLAW, crate::creatures::HUNTED),
                    template: json!({"verb": "bounty", "target": "", "coins": actions::OUTLAW}),
                    args: "target, coins",
                });
            }
            if !hungry {
                out.push(Choice { label: format!("wait here (up to {WAIT}h)"), template: json!({"verb": "rest", "hours": 1}), args: "hours" });
                out.push(Choice { label: "fly home and sleep on your hoard until the hunger for gold wakes you".into(), template: json!({"verb": "slumber"}), args: "" });
            }
        }
    }
    out
}

/// Paying the circling wyrm's tribute, for one of the circled people at home, while half its tenth is unpaid.
pub fn tribute_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let Some(st) = world.wyrm.strike.as_ref().filter(|st| st.people == c.faction) else { return };
    let (Some(f), Some(_)) = (world.factions.get(&c.faction), world.characters.values().find(|o| is(o) && o.alive)) else { return };
    let (paid, tenth) = tribute(world, st);
    let need = (tenth / 2).saturating_sub(paid);
    if c.place != f.home || actions::travelling(c) || need == 0 {
        return;
    }
    let pens: Vec<String> = f.stockpile.iter().filter(|(_, n)| **n > 0).filter_map(|(k, n)| Some(format!("{n} {k} ({} each)", flesh(content, k)?))).collect();
    let pens = if pens.is_empty() { String::new() } else { format!("; pens: {}", pens.join(", ")) };
    out.push(Choice {
        label: format!("pay the Old Wyrm tribute from the treasury ({} coins) or living beasts: {need} coins' worth more is half its tenth{pens}", f.treasury),
        template: json!({"verb": "tribute", "coins": need.min(f.treasury), "items": {}}),
        args: "coins, items (living beasts from the store)",
    });
}

pub fn pay(world: &mut World, content: &Content, cid: &str, coins: u32, items: &Bag, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let Some(st) = world.wyrm.strike.clone().filter(|st| st.people == c.faction) else {
        return Err("the Old Wyrm circles over no home of your people: tribute is paid only while it does".into());
    };
    let Some(id) = world.characters.values().find(|o| is(o) && o.alive).map(|o| o.id.clone()) else { return Err("no wyrm to pay".into()) };
    let home = world.factions[&c.faction].home.clone();
    if c.place != home {
        return Err(format!("tribute is paid at your home {}, where it circles", world.place_name(&home)));
    }
    // Coins beside the template's `items` are moved into the bag for every verb, so no tribute in
    // coin was ever paid: the Brotherhood failed 29 times in sessions 1127-1128, "coins is no living beast".
    let mut items = actions::norm_bag(content, items);
    let coins = coins + items.remove(COINS).unwrap_or(0);
    let mut fed = 0;
    let mut top = 0;
    for (k, n) in &items {
        let Some(each) = flesh(content, k) else { return Err(format!("{} is no living beast: it takes coins or beasts from your pens", content.item_name(k))) };
        let held = world.factions[&c.faction].stockpile.get(k).copied().unwrap_or(0);
        if *n == 0 || *n > held {
            return Err(format!("your people's store holds {held} {}", content.item_name(k)));
        }
        (fed, top) = (fed + each * n, top.max(each));
    }
    let treasury = world.factions[&c.faction].treasury;
    if coins > treasury {
        return Err(format!("the treasury holds {treasury} coins"));
    }
    let (paid, tenth) = tribute(world, &st);
    let need = (tenth / 2).saturating_sub(paid);
    if coins + fed == 0 {
        return Err(format!("name coins from the treasury or living beasts from your people's store: {need} coins' worth more is half its tenth"));
    }
    if need == 0 || coins + fed >= need + top.max(1) {
        return Err(format!("{need} coins' worth more is all of half its tenth: pay no more than that; whether it spares you is its choice"));
    }
    let f = world.factions.get_mut(&c.faction).unwrap();
    f.treasury -= coins;
    for (k, n) in &items {
        bag_take(&mut f.stockpile, k, *n);
    }
    world.characters.get_mut(&id).unwrap().coins += coins;
    if let Some(s) = world.wyrm.strike.as_mut() {
        s.paid += coins + fed;
    }
    let beasts = if items.is_empty() { String::new() } else { format!("{}, which it devours", content.bag_text(&items)) };
    let what = [(coins > 0).then(|| format!("{coins} coins from the treasury")), (!beasts.is_empty()).then_some(beasts)].into_iter().flatten().collect::<Vec<_>>().join(" and ");
    let (paid, tenth) = tribute(world, world.wyrm.strike.as_ref().unwrap());
    let text = format!("{} pays the Old Wyrm tribute for {}: {what}. It has been paid {paid} of the {} coins' worth that may buy their peace.", world.char_name(cid), people(world, &c.faction), tenth / 2);
    log.push(world.tick, "wyrm", Some(&home), &[cid, &id], text);
    Ok(())
}

/// No blade, theft, bond or lesson touches the wyrm; talk, gifts, offers and letters reach it.
pub fn beyond(world: &World, action: &Action) -> Option<String> {
    let v = serde_json::to_value(action).ok()?;
    // A band may be raised on it: it is fought only in its lair (assail), by those who bear the bane.
    if matches!(v["verb"].as_str()?, "talk" | "give" | "offer" | "send" | "band") {
        return None;
    }
    let w = ["target", "to", "who", "whom", "from"].iter().filter_map(|k| v.get(*k)?.as_str()).find_map(|t| world.characters.get(t).filter(|o| is(o)))?;
    Some(format!("{} is beyond your blades and tricks: drive it off when it falls on a treasury (all who stand there strike at it), or deal with it in talk", w.name))
}

pub fn begin(world: &mut World, content: &Content, cid: &str, action: Action, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    if !is(&c) {
        return Err("only the Old Wyrm flies so".into());
    }
    let tick = world.tick;
    let here = c.place.clone();
    match action {
        Action::Fly { to } => {
            let to = actions::find_place(world, &to);
            if !world.places.contains_key(&to) {
                return Err(format!("'{to}' is not a place; name one by its id"));
            }
            if to == here {
                return Err(format!("you are at {} already", world.place_name(&here)));
            }
            if world.wyrm.strike.is_some() {
                return Err("you circle where you mean to strike: relent first to fly elsewhere".into());
            }
            log.push(tick, "wyrm", Some(&here), &[cid], format!("{} takes wing from {}, flying {}.", c.name, world.place_name(&here), heading(world, &here, &to)));
            let label = format!("on the wing to {}", world.place_name(&to));
            actions::start(world, cid, Action::Move { to, carry: Bag::new() }, label, FLIGHT, "", Bag::new());
        }
        Action::Circle { people } => {
            // "the_brotherhood_of_thieves" failed 6 times and the wyrm fell on the Pact instead (session 1578).
            let n = actions::find_faction(world, &people);
            let t = targets(world, content, &c);
            let Some(fid) = t.iter().find(|f| **f == n).cloned() else {
                return Err(format!("you may fall now only on {}", t.iter().map(|f| format!("{} [{f}]", world.factions[f].name)).collect::<Vec<_>>().join(", ")));
            };
            if world.wyrm.strike.is_some() {
                return Err("you circle over another already".into());
            }
            let home = world.factions[&fid].home.clone();
            // On the wing, not in a blink: it rose from the Stair and was over Bloodbriar the same hour (Nov 3 2026).
            if home != here {
                log.push(tick, "wyrm", Some(&here), &[cid], format!("{} takes wing from {}, flying {}.", c.name, world.place_name(&here), heading(world, &here, &home)));
                let label = format!("on the wing to circle over {}", world.place_name(&home));
                actions::start(world, cid, Action::Move { to: home.clone(), carry: Bag::new() }, label, FLIGHT, "", Bag::new());
            }
            world.wyrm.strike = Some(Strike { people: fid.clone(), at: tick + WARNING, paid: 0, goods: glitter(world, content, &fid) });
            let text = format!("A great shadow circles over {}: {} has smelt {}'s gold and dear goods and will fall on their treasury and store at {}. All who stand there then may strike at it; the more harm, the less it carries off.", world.place_name(&home), c.name, world.factions[&fid].name, clock(tick + WARNING));
            log.push(tick, "wyrm", Some(&home), &[cid], text);
            for o in world.characters.values_mut().filter(|o| o.alive && o.faction == fid) {
                o.stirred = true;
            }
        }
        Action::Relent => {
            let Some(s) = world.wyrm.strike.clone() else { return Err("you circle over no one".into()) };
            let (paid, tenth) = tribute(world, &s);
            if paid < tenth / 2 {
                return Err(format!("{paid} coins paid is less than half your tenth ({}): a promise is not gold, so you fall on them at {}", tenth / 2, clock(s.at)));
            }
            world.wyrm.strike = None;
            world.wyrm.raided.insert(s.people.clone(), tick);
            log.push(tick, "wyrm", Some(&here), &[cid], format!("{} rises from over {} and leaves {} in peace this time.", c.name, world.place_name(&here), people(world, &s.people)));
        }
        Action::Slumber => {
            if world.wyrm.strike.is_some() {
                return Err("you circle over a treasury: fall on it or relent first".into());
            }
            if tick < world.wyrm.awake_until && !fed(world) && !targets(world, content, &c).is_empty() {
                return Err("the hunger for gold that woke you is not fed: circle over a people's home first".into());
            }
            slumber(world, cid, log);
        }
        _ => return Err("not the Old Wyrm's".into()),
    }
    Ok(())
}

/// The swoop: all at the home strike at it for a few rounds as it bursts through to the treasury.
fn strike(world: &mut World, content: &Content, id: &str, s: &Strike, log: &mut Log) {
    world.wyrm.strike = None;
    let tick = world.tick;
    let Some(f) = world.factions.get(&s.people).cloned() else { return };
    let home = f.home.clone();
    world.characters.get_mut(id).unwrap().place = home.clone();
    let ids: Vec<String> = world.characters.values().filter(|o| o.alive && !is(o) && o.place == home && !actions::travelling(o) && o.gaoled <= tick).map(|o| o.id.clone()).collect();
    // The roar wakes the house and stops all work.
    for d in &ids {
        actions::interrupt(world, content, d, log);
        world.characters.get_mut(d).unwrap().asleep = false;
    }
    let mut fighters: Vec<combat::Fighter> = ids.iter().map(|d| combat::person(&world.characters[d], content, 0, "bold", "spare")).collect();
    let guards = combat::guards(world, content, &s.people, &home, 0);
    let kept = guards.len();
    fighters.extend(guards);
    let mut beast = combat::person(&world.characters[id], content, 1, "bold", "spare");
    (beast.hp, beast.max, beast.hit, beast.ac, beast.dice, beast.bonus) = (DREAD, DREAD, 9, 17, (3, 10), 6);
    (beast.stands, beast.flee, beast.beast) = (true, 0.0, true);
    fighters.push(beast);
    let mut fight = Fight::new(fighters);
    fight.rounds = ROUNDS;
    let mut rng = rand::thread_rng();
    while fight.run(&mut rng).is_some() {}
    let wyrm = fight.fighters.last().unwrap();
    let (fired, shot) = volleys(world, content, &s.people, &home, &mut rng);
    let harm = (DREAD - wyrm.hp.max(0.0)).max(0.0) + shot;
    let share = (harm / DREAD).min(1.0);
    // It kills no one: the felled lie hurt.
    let mut felled = vec![];
    for fi in fight.fighters.iter().filter(|x| x.side == 0 && x.person) {
        let Some(tough) = world.characters.get(&fi.id).map(|o| combat::toughness(o, content)) else { continue };
        let o = world.characters.get_mut(&fi.id).unwrap();
        // Never raises health, and lays no one below 5 who stood above it: one already at 4.5 crashed the clamp (session 1099).
        o.health = o.health.min((fi.hp / tough).max(5.0));
        if fi.out == Out::Down {
            felled.push(o.name.clone());
        }
    }
    let mut taken = (f.treasury as f32 * TAKE * (1.0 - share)).round() as u32;
    let (gulled, fooled) = gull(world, content, &s.people, taken);
    let gulled = gulled.min(taken);
    taken -= gulled;
    world.factions.get_mut(&s.people).unwrap().treasury -= taken;
    heap(world, id, taken);
    // The dearest goods of the store too, a tenth of their worth less for blows, into its lair's store.
    let mut left = (glitter(world, content, &s.people) as f32 * TAKE * (1.0 - share)).round() as u32;
    let mut dear = dear_goods(world, content, &s.people);
    dear.sort_by_key(|x| std::cmp::Reverse(x.2));
    let (lair, mut tore) = (world.characters[id].faction.clone(), Bag::new());
    for (k, n, v) in dear {
        let take = left.div_ceil(v).min(n);
        if take == 0 {
            break;
        }
        left = left.saturating_sub(take * v);
        bag_take(&mut world.factions.get_mut(&s.people).unwrap().stockpile, &k, take);
        bag_add(&mut tore, &k, take);
    }
    if let Some(f) = world.factions.get_mut(&lair) {
        for (k, n) in &tore {
            bag_add(&mut f.stockpile, k, *n);
        }
    }
    let spilt = spill(world, &lair, share);
    world.factions.get_mut(&s.people).unwrap().treasury += spilt;
    let tore = if tore.is_empty() { String::new() } else { format!(" and tears {} from their store", content.bag_text(&tore)) };
    world.wyrm.raided.insert(s.people.clone(), tick);
    if world.wyrm.wronged.as_ref() == Some(&s.people) {
        world.wyrm.wronged = None;
    }
    let names: Vec<String> = ids.iter().map(|d| world.char_name(d)).chain((kept > 0).then(|| format!("{kept} guards"))).chain((fired > 0).then(|| format!("scorpions loosing {fired} quivers"))).collect();
    let foes = if names.is_empty() { "none stand against it".to_string() } else { format!("{} strike at it ({harm:.0} harm)", names.join(", ")) };
    let felled = if felled.is_empty() { String::new() } else { format!(", and it bowls over {}", felled.join(", ")) };
    let end = if !fooled.is_empty() {
        format!("it seizes {fooled} for its hoard, taken for {gulled} coins, carries off {taken} coins besides{tore}, and rises again")
    } else if taken == 0 && tore.is_empty() {
        "driven off empty-clawed and bleeding, it flees into the sky".to_string()
    } else if share > 0.0 {
        format!("it carries off {taken} coins{tore}, {:.0}% fewer for their blows, and rises again", share * 100.0)
    } else {
        format!("it carries off {taken} coins{tore} and rises again")
    };
    let name = world.characters[id].name.clone();
    let mut actors: Vec<&str> = vec![id];
    actors.extend(ids.iter().map(String::as_str));
    let spilt = if spilt > 0 { format!("; {spilt} coins of its hoard spill from its torn belly-scales into {}'s treasury", f.name) } else { String::new() };
    log.push(tick, "wyrm", Some(&home), &actors, format!("{name} falls on {}'s treasury at {}: {foes}{felled}; {end}{spilt}.", f.name, world.place_name(&home)));
    // It stays over the home it struck and flies on from there: it was set down in its lair at once (Nov 3 2026).
    let c = world.characters.get_mut(id).unwrap();
    (c.activity, c.steady) = (None, None);
}

/// Gold the struck wyrm spills from the hoard it carries, `share` of SPILL of it: the Pact drove it
/// off with 1,469 harm and got nothing for it, while it held 278,009 coins and every people's
/// treasury stood at 0-78 (session 1595). Taken from the lair's treasury, returned to be given.
fn spill(world: &mut World, lair: &str, share: f32) -> u32 {
    let Some(f) = world.factions.get_mut(lair) else { return 0 };
    let n = ((f.treasury as f32 * SPILL * share) as u32).min(f.treasury);
    f.treasury -= n;
    n
}

/// What a full drive-off would spill now, told to those it circles.
fn spill_at_most(world: &World) -> u32 {
    let hoard = world.characters.values().find(|o| is(o) && o.alive).and_then(|w| world.factions.get(&w.faction)).map_or(0, |f| f.treasury);
    (hoard as f32 * SPILL) as u32
}

/// Fool's-gold hoards in the store go first, each for its worth of the take, as many as the
/// take asks: coins they stand for (a used hoard may stand for more than was left) and their names.
fn gull(world: &mut World, content: &Content, fid: &str, take: u32) -> (u32, String) {
    let Some(f) = world.factions.get_mut(fid) else { return (0, String::new()) };
    let (mut gulled, mut used) = (0, Bag::new());
    let mut held: Vec<(String, u32, u32)> = f.stockpile.iter().filter_map(|(k, n)| content.items.get(k).filter(|d| d.gulls > 0 && *n > 0).map(|d| (k.clone(), *n, d.gulls))).collect();
    held.sort_by_key(|h| std::cmp::Reverse(h.2));
    for (k, n, worth) in held {
        let want = take.saturating_sub(gulled).div_ceil(worth).min(n);
        if want > 0 {
            gulled += want * worth;
            bag_take(&mut f.stockpile, &k, want);
            *used.entry(k).or_default() += want;
        }
    }
    (gulled, if used.is_empty() { String::new() } else { content.bag_text(&used) })
}

/// Shots a round from a people's scorpions at their home.
fn scorpions(world: &World, content: &Content, fid: &str, home: &str) -> u32 {
    world.places.get(home).map_or(0, |p| p.buildings.iter().filter(|b| b.faction.as_deref() == Some(fid)).map(|b| content.buildings.get(&b.kind).map_or(0, |d| d.skyward) * b.level).sum())
}

/// Bolts of the store a scorpion may shoot (crossbow quivers), strongest first.
fn quivers(world: &World, content: &Content, fid: &str) -> Vec<(String, u32, i32)> {
    let mut q: Vec<(String, u32, i32)> = world.factions.get(fid).map_or(vec![], |f| f.stockpile.iter().filter(|(_, n)| **n > 0)
        .filter_map(|(k, n)| content.items.get(k).filter(|i| i.kind == "ammo" && i.with.iter().any(|w| w == "crossbow")).map(|i| (k.clone(), *n, i.power))).collect());
    q.sort_by_key(|x| -x.2);
    q
}

/// The scorpions on a people's walls shoot at the swooping wyrm each round, a quiver from their
/// store a shot: built so that the bolts the smiths forge and the scales the lair sheds answer the
/// wyrm, which took 21,494 coins from the Stair and 2,879 from Bloodbriar in its first waking
/// (session 1069), its 61 and 32 quivers of bolts lying in their stores. Quivers fired, harm dealt.
fn volleys(world: &mut World, content: &Content, fid: &str, home: &str, rng: &mut impl Rng) -> (u32, f32) {
    let shots = scorpions(world, content, fid, home) * ROUNDS;
    let (mut fired, mut harm) = (0, 0.0);
    for (k, n, power) in quivers(world, content, fid) {
        let take = n.min(shots - fired);
        fired += take;
        harm += (0..take).filter(|_| rng.gen_bool(HIT)).count() as f32 * power as f32 * SHOT;
        bag_take(&mut world.factions.get_mut(fid).unwrap().stockpile, &k, take);
    }
    (fired, harm)
}

/// What others are told of the wyrm: their home circled, or the beast beside them.
pub fn line(world: &World, content: &Content, c: &Character, day: bool) -> String {
    if is(c) {
        return String::new();
    }
    let egg = if day { String::new() } else { egg_line(world, content, c) };
    // Slain, it is gone: twelve sessions after Vharrun fell the Pact drilled a Wyrm company and
    // passed a council aim to slay it, its nights silent on its death (session 1649).
    let Some(w) = world.characters.values().find(|o| is(o) && o.alive) else {
        // Said for a month, then only to one whose goals or plan still name it: 390 days after it
        // fell every night still told all of it (Day 6815), paying for the named works for sale.
        let named = |w: &Character| { let n = w.name.split_whitespace().next().unwrap_or_default().to_lowercase(); c.mind.plan.to_lowercase().contains(&n) || c.mind.goals.iter().any(|g| g.text.to_lowercase().contains(&n)) };
        let dead = world.characters.values().find(|o| is(o)).filter(|w| !day && (world.tick < w.died + 30 * 24 || named(w))).map_or(String::new(), |w| format!("{} is dead, slain by {} on {}: no wyrm is left to hunt, and a goal or aim against it is spent.\n", w.name, w.died_of, clock(w.died)));
        return egg + &dead;
    };
    let mut s = if day { String::new() } else { seals_line(world, c) + &egg };
    if let Some(st) = &world.wyrm.strike {
        let f = &world.factions[&st.people];
        if c.faction == st.people {
            let _ = writeln!(s, "THE OLD WYRM circles over your home {}: at {} {} [{}] falls on your people's treasury ({} coins) and store and carries off a tenth of the coins and of the dear goods' worth ({}), dearest first, less for every blow struck at it by those there then, your guards too; enough harm drives it off with nothing, and spills gold from its hoard into your treasury as it flees, as much as the harm, up to {} coins; it kills no one. Be there armed, bring friends, or bargain with it in talk.", world.place_name(&f.home), clock(st.at), w.name, w.id, f.treasury, glitter(world, content, &st.people), spill_at_most(world));
            // No one could pay: the treasury opens only at the weekly council, and no purse held half a tenth (Nov 3 2026).
            let (paid, tenth) = tribute(world, st);
            let _ = writeln!(s, "Tribute of half its tenth ({} coins' worth; paid so far {paid}) may buy your peace if it keeps faith: any of you at home may pay it from the treasury, or in living beasts from your people's pens, each counted {FLESH} times its worth.", tenth / 2);
            let shots = scorpions(world, content, &st.people, &f.home) * ROUNDS;
            let held: u32 = quivers(world, content, &st.people).iter().map(|q| q.1).sum();
            if shots > 0 {
                let _ = writeln!(s, "Your scorpions on the walls will loose up to {shots} quivers of bolts at it from your store, which holds {held}; wyrm-scale quarrels strike hardest.");
            } else if !day {
                let _ = writeln!(s, "A wyrm scorpion on your walls would shoot your store's bolts at it.");
            }
            let tenth = (f.treasury as f32 * TAKE) as u32;
            if let Some((k, d)) = content.items.iter().find(|(_, d)| d.gulls > 0).filter(|_| tenth > 1000) {
                let n = f.stockpile.get(k).copied().unwrap_or(0);
                let how = content.recipes.iter().find(|(_, r)| r.outputs.contains_key(k)).map_or(String::new(), |(rid, r)| format!(", made by {rid} at {} {}", r.skill, r.min_skill));
                let _ = writeln!(s, "A {} in your people's store passes with it for {} coins of its take (your store holds {n}{how}).", d.name, d.gulls);
            }
            // Seven cooks stood at 34-40 with no recipe past 30, and the Stair's spice lay idle (session 1072).
            if actions::skill_level(c, "cooking") >= 40 {
                let _ = writeln!(s, "You may lay a war-supper (lay_war_supper) at a hearth at home on the eve: all at table fight surer and tire slower for a day.");
            }
        } else if c.place == f.home {
            let _ = writeln!(s, "THE OLD WYRM circles over {}: at {} it falls on {}'s treasury here; any who stand here then may strike at it.", world.place_name(&f.home), clock(st.at), f.name);
        }
    }
    if awake(world, w) && w.place == c.place && !actions::travelling(w) {
        let _ = writeln!(s, "{} [{}] is here: no blade or trick of yours touches it; talk with it if you dare.", w.name, w.id);
    }
    s
}

fn view(world: &World, c: &Character) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "You are {} [{}]. {}", c.name, c.id, c.persona);
    let _ = writeln!(s, "Your ambition: {}", c.seed_goal);
    let _ = writeln!(s, "\n== HOW YOU HUNT ==\nYou sleep long on your hoard in a lair one hidden way leads to, from the Kings' Barrow, behind the wardens' sealed door; one who carries all seven pieces of their chart may pass it and lift your gold while you sleep, and may wake you. You wake for a few days at a time. To fall on a people's treasury you circle over their home: all see you, and at the same hour next day you swoop. All who stand there then strike at you, their guards too: you burst through, take a tenth of the treasury and of the store's dear goods (dearest first, to your lair), less for every blow (enough harm drives you off with nothing, and blows spill up to a hundredth of your hoard into their treasury), and rise again. You kill no one, and nothing of theirs can slay you on the wing. Each people's turn comes round: you may fall on those you have left alone longest, never the one you last fell on. While you circle, any may come to bargain: half your tenth or more given you in tribute (coins, or living beasts from their pens at twice their worth, which you devour) may buy their peace (relent); a promise is only words. You fly to any place in {FLIGHT} hours. Coins you carry go to your hoard when you go home to sleep.");
    let _ = writeln!(s, "\n== NOW ==\nIt is {}. You are at {}.", clock(world.tick), world.place_name(&c.place));
    if world.wyrm.awake_until > 0 {
        let _ = writeln!(s, "You are awake until {}, then you fly home to sleep.", clock(world.wyrm.awake_until));
    }
    let _ = writeln!(s, "Your hoard: {} coins heaped in your lair; you carry {}.", world.factions.get(&c.faction).map_or(0, |f| f.treasury), c.coins);
    if !world.wyrm.seals.is_empty() {
        let _ = writeln!(s, "The old wardens' seven seals hide the way to your lair, and you know not how they were made: {} broken. You feel each rite worked on them (LATELY); who holds the chart pieces of broken ones may find you.", world.wyrm.seals.iter().filter(|x| x.opened.is_some()).count());
        // In its lair alone it can be slain, by the weapon the wardens wrote there.
        let _ = writeln!(s, "Deep in your lair the wardens carved, you dimly recall, what alone wounds you: there, and only there, a band bearing it may bring you down, though you fight to kill there. Wounds borne: {:.0} of {LIFE:.0}, mending {:.0} a day.", world.wyrm.wounds, MENDS * 24.0);
    }
    if let Some(st) = &world.wyrm.strike {
        let (paid, tenth) = tribute(world, st);
        let _ = writeln!(s, "You circle over {}'s home: you fall on their treasury and store at {}, its tenth {tenth} coins' worth less what blows cost you. Tribute paid you since you began to circle: {paid} coins' worth; at {} or more given you may spare them, and a promise of more is not gold.", people(world, &st.people), clock(st.at), tenth / 2);
    }
    if !c.mind.goals.is_empty() {
        let _ = writeln!(s, "Your goals: {}", c.mind.goals.iter().map(|g| g.text.as_str()).collect::<Vec<_>>().join(" | "));
    }
    if !c.mind.plan.is_empty() {
        let _ = writeln!(s, "Your plan: {}", c.mind.plan);
    }
    let mems: Vec<&str> = c.mind.memories.iter().rev().take(6).map(|m| m.text.as_str()).collect();
    if !mems.is_empty() {
        let _ = writeln!(s, "You remember: {}", mems.join(" | "));
    }
    if !c.mind.knowledge.is_empty() {
        let _ = writeln!(s, "You believe: {}", c.mind.knowledge.join(" | "));
    }
    let _ = writeln!(s, "\n== THE PEOPLES ==");
    for (fid, f) in world.factions.iter().filter(|(fid, _)| **fid != c.faction) {
        let folk = world.characters.values().filter(|o| o.alive && o.faction == *fid).count();
        if folk == 0 {
            continue;
        }
        let last = world.wyrm.raided.get(fid).map_or("never fallen on".into(), |t| format!("last fallen on {}", clock(*t)));
        let chart = if holds_chart(world, fid) { "; you smell your chart on them" } else { "" };
        let _ = writeln!(s, "- {} [{fid}] at {} [{}]: {folk} folk, treasury {}; {last}{chart}", f.name, world.place_name(&f.home), f.home, f.treasury);
    }
    let known: Vec<String> = c.mind.relations.iter().filter(|(_, r)| !r.note.is_empty() || r.trust != 0).filter_map(|(id, r)| {
        let o = world.characters.get(id).filter(|o| o.alive)?;
        Some(format!("{} [{id}] of {}: trust {}{}", o.name, people(world, &o.faction), r.trust, if r.note.is_empty() { String::new() } else { format!(" ({})", crate::view::clip(&r.note, 100)) }))
    }).take(12).collect();
    if !known.is_empty() {
        let _ = writeln!(s, "Those you know: {}", known.join("; "));
    }
    let today: Vec<&String> = c.mind.today.iter().rev().take(15).collect();
    if !today.is_empty() {
        let _ = writeln!(s, "\n== LATELY ==");
        for l in today.into_iter().rev() {
            let _ = writeln!(s, "{l}");
        }
    }
    s
}

pub fn day_prompt(world: &World, _content: &Content, c: &Character, choices: &[Choice]) -> String {
    let mut s = view(world, c);
    let others = actions::present(world, &c.id);
    let _ = writeln!(s, "\n== HERE ==");
    if others.is_empty() {
        let _ = writeln!(s, "Nobody else is here.");
    }
    for o in &others {
        let trust = c.mind.relations.get(&o.id).map_or(String::new(), |r| format!("; trust {}", r.trust));
        let doing = if o.asleep { "asleep".to_string() } else { o.activity.as_ref().map_or("idle".into(), |a| a.label.clone()) };
        let _ = writeln!(s, "- {} [{}] of {}: {doing}{trust}", o.name, o.id, people(world, &o.faction));
    }
    if let Some(f) = &c.last_failure {
        let _ = writeln!(s, "YOUR LAST ATTEMPT FAILED: {f}");
    }
    let _ = writeln!(s, "\n== WHAT YOU CAN DO NOW ==");
    for (i, ch) in choices.iter().enumerate() {
        let args = if ch.args.is_empty() { String::new() } else { format!(" [args: {}]", ch.args) };
        let _ = writeln!(s, "{}. {}{}", i + 1, ch.label, args);
    }
    let _ = writeln!(s, "\nChoose ONE action. Reply with only JSON: {{\"choice\": <number>, \"args\": {{...fields from [args], if any}}, \"why\": \"<one or two sentences, in character>\", \"plan\": \"<only if it changes: the rest of your waking, short>\"}}");
    s
}

pub fn night_prompt(world: &World, _content: &Content, c: &Character) -> String {
    let mut s = view(world, c);
    let _ = writeln!(s, "\nThink over the valley and plan this waking. Reply with only JSON: {{\"memories\": [\"<up to 4 things worth remembering>\"], \"relations\": {{\"<id>\": {{\"trust\": <-5..5>, \"feeling\": \"<a word or two>\", \"note\": \"<why, short>\"}}}}, \"knowledge\": [\"<what you believe of the valley and its peoples, up to 8>\"], \"goals\": [{{\"text\": \"<an aim for this waking>\"}}], \"plan\": \"<your concrete steps this waking, in order, under 400 characters>\"}}");
    s
}

// ---- The wardens' seals (phase 2, docs/dragon.md) ----

const ORD: [&str; 7] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh"];
/// Seals that come into the world now; the rest, the lair's opening and the wyrm's weakness wait.
pub const SEALS_NOW: u8 = 7;
/// Seal by seal: the dearest thing laid, the skill asked of the worker (none for the first), and
/// the others who must stand witness in place of an hour (none: an hour is asked). Seals 4-6 ask a
/// level at least two living characters hold (w1 Nov 5 2026: 75+ in three skills, 90+ in two).
/// The sixth asks two witnesses instead of an hour, to try whether others are brought along (the user, Nov 5 2026).
/// The seventh asks two peoples' hands: one of another people awake beside the worker, when the
/// chart pieces lie with different peoples (the user, Nov 6 2026).
const DEAR: [(u32, u32, u8); 7] = [(20, 0, 0), (60, 30, 0), (200, 50, 0), (300, 60, 0), (400, 70, 0), (500, 75, 2), (600, 75, 1)];
/// Days a wrong rite bars its worker, days a read riddle waits before it reads plainer (three
/// times at most), and days an unread carving waits before old folk speak of where it lies.
const RITE_BAR: u64 = 3;
const HINT_DAYS: u64 = 100;
const RUMOUR_DAYS: u64 = 60;
/// Kinds of place old carvings lie in.
const OLD: [&str; 9] = ["ruin", "ruins", "barrow", "necropolis", "abbey", "strongroom", "archive", "crag", "queensbarrow"];

fn ord(n: u8) -> &'static str {
    ORD[(n.max(1) as usize - 1).min(6)]
}

pub fn chart_item(n: u8) -> String {
    format!("wyrm_chart_{n}")
}

/// What one finds at the lair's door without the whole chart.
pub const DOOR: &str = "the wardens' sealed door bars the way into the Old Wyrm's lair: it opens only to one who carries all seven pieces of the Wardens' Chart, won by breaking the seals, or has stood in the lair before and keeps its way by heart, and to the company that sets off with them";

/// The lair's door: its way may be found, but only the wyrm's own and one who carries all seven
/// pieces of the chart pass it (the user's rule: the lair is won by the seals, not by exploring).
pub fn sealed(world: &World, who: &str, place: &str) -> bool {
    if world.places.get(place).map_or(true, |p| p.kind != "lair") {
        return false;
    }
    let people = world.characters.get(who).map_or(who, |c| c.faction.as_str());
    if world.factions.get(people).is_some_and(|f| f.home == place) {
        return false;
    }
    !knows_lair(world, who)
}

/// One who carries the whole chart, or has stood in the lair and keeps its way by heart: Roadman
/// gave all seven pieces to the wyrm for peace as the Pact gathered its band, and the door shut on
/// the valley while the wyrm slept on them in its lair (session 1598; the user: the way is remembered).
pub fn knows_lair(world: &World, who: &str) -> bool {
    whole_chart(world, who) || lair_of(world).is_some_and(|l| world.characters.get(who).is_some_and(|c| c.seen.get(&l).is_some_and(|s| s.stock.is_some())))
}

/// Where a chart piece lies, as its kin feel it.
fn chart_lies(world: &World, item: &str) -> Option<String> {
    let has = |b: &Bag| b.get(item).is_some_and(|n| *n > 0);
    let folk = |fid: &str| world.factions.get(fid).map_or_else(|| fid.to_string(), |f| f.name.clone());
    if let Some(c) = world.characters.values().find(|c| c.alive && (has(&c.inventory) || has(&c.chest))) {
        let how = if has(&c.inventory) { "carried by" } else { "in the chest of" };
        return Some(format!("{how} {} of {}", c.name, folk(&c.faction)));
    }
    if let Some((id, s)) = world.stalls.iter().find(|(_, s)| has(&s.goods)) {
        return Some(format!("on {}'s stall at {}", world.characters.get(id).map_or(id.as_str(), |c| &c.name), world.place_name(&s.place)));
    }
    for (pid, p) in &world.places {
        if has(&p.ground) {
            return Some(format!("on the ground at {}", world.place_name(pid)));
        }
        if let Some(b) = p.buildings.iter().find(|b| has(&b.stash)) {
            let who = b.owner.as_ref().and_then(|o| world.characters.get(o)).map_or_else(|| folk(b.faction.as_deref().unwrap_or("")), |c| c.name.clone());
            return Some(format!("in {who}'s home #{} at {}", b.id, world.place_name(pid)));
        }
    }
    let (fid, f) = world.factions.iter().find(|(_, f)| has(&f.stockpile))?;
    // A hideout's store no thief finds: the Pact's Roadman went at the Stair's with picks (session 1239).
    if of_people(world, fid).is_some() {
        return Some(format!("on the Old Wyrm's hoard in its lair at {}: a thief who knows the way may lift it there (name it in what you take), and a lift may wake it", world.place_name(&f.home)));
    }
    let hid = if world.hideout(fid, &f.home) { ", hidden in their hideout: no thief finds it, only a raid reaches it" } else { "" };
    Some(format!("in the store of {} at {}{hid}", f.name, world.place_name(&f.home)))
}

/// One carrying all seven chart pieces: the whole chart shows the way to the lair and opens its door.
pub fn whole_chart(world: &World, who: &str) -> bool {
    world.characters.get(who).is_some_and(|c| (1..=7).all(|n| c.inventory.get(&chart_item(n)).copied().unwrap_or(0) > 0))
}

// ---- The lair: the wardens' last carving and the wyrm's fall (phase 3, docs/dragon.md) ----

/// Harm it takes to fall, and what of it mends in an hour (a month to mend whole). At 3,000 the
/// bands of two or three that went in dealt 41-125 a fall and it mended 100 a day: eight falls in
/// sessions 1620-1630 came to nothing; at 400 such a band brings it down in two or three falls
/// (the user, Nov 16 2026).
pub const LIFE: f32 = 400.0;
const MENDS: f32 = LIFE / 30.0 / 24.0;
/// Renown its slaying wins every people of the band, kept for good, and its egg's.
pub const SLAYER_GLORY: u32 = 300;
pub const EGG: &str = "wyrm_egg";
const BANE_KEY: &str = "wyrm:bane";

fn lair_of(world: &World) -> Option<String> {
    world.characters.values().find(|c| is(c)).and_then(|c| world.factions.get(&c.faction)).map(|f| f.home.clone())
}

/// Whether all seven chart pieces are at `c`'s hand: carried, in one's home or chest here, or in
/// one's people's store when at home.
fn chart_at_hand(world: &World, c: &Character) -> bool {
    let store = world.factions.get(&c.faction).filter(|f| f.home == c.place).map(|f| &f.stockpile);
    let own = actions::own_goods(world, c);
    (1..=7).all(|n| {
        let k = chart_item(n);
        own.get(&k).copied().unwrap_or(0) + store.and_then(|s| s.get(&k)).copied().unwrap_or(0) > 0
    })
}

/// One setting off for the lair takes up the whole chart where it lies at hand (home, chest, the
/// people's store at home), so a voice's gathering sent on to the lair goes in: the Brotherhood kept
/// all seven in its store at the Stair while the wyrm slept a month, its player whispered "rob the
/// old wyrm" for three days, and its thieves met over shares and oaths instead (sessions 1297-1299).
pub fn take_up_chart(world: &mut World, cid: &str) {
    if whole_chart(world, cid) || !chart_at_hand(world, &world.characters[cid]) {
        return;
    }
    actions::bring_out(world, cid, &(1..=7).map(|n| (chart_item(n), 1)).collect());
    let fid = world.characters[cid].faction.clone();
    for k in (1..=7).map(chart_item) {
        if world.characters[cid].inventory.get(&k).copied().unwrap_or(0) == 0 {
            if let Some(f) = world.factions.get_mut(&fid) {
                bag_take(&mut f.stockpile, &k, 1);
            }
            bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1);
        }
    }
}

/// A gathering sent on to the lair passes its own folk's chart pieces to its leader: Bob led the
/// Pact's gathering at Bloodbriar on to the lair while Archeon, met with him, carried the pieces,
/// and the door turned them all back (session 1562); the scheme had waited 434 days.
pub fn chart_from_company(world: &mut World, lead: &str, company: &[String]) {
    let fid = world.characters[lead].faction.clone();
    for k in (1..=7).map(chart_item) {
        if world.characters[lead].inventory.get(&k).copied().unwrap_or(0) > 0 {
            continue;
        }
        let from = company.iter().find(|x| *x != lead && world.characters.get(*x).is_some_and(|o| o.faction == fid && o.inventory.get(&k).copied().unwrap_or(0) > 0)).cloned();
        if let Some(x) = from {
            bag_take(&mut world.characters.get_mut(&x).unwrap().inventory, &k, 1);
            bag_add(&mut world.characters.get_mut(lead).unwrap().inventory, &k, 1);
        }
    }
}

/// One stands in the lair as one who came in by the chart (not the wyrm's own).
fn in_lair(world: &World, c: &Character) -> bool {
    !is(c) && lair_of(world).is_some_and(|l| l == c.place)
}

pub fn knows_bane(c: &Character) -> bool {
    c.intel.iter().any(|i| i.about == BANE_KEY)
}

/// The weapon written in the last carving: drawn once, from blades someone living can make, so the
/// band must win one from a smith of the valley.
fn bane(world: &mut World, content: &Content) -> Option<String> {
    if world.wyrm.bane.is_none() {
        let living: Vec<&Character> = world.characters.values().filter(|c| c.alive && !is(c)).collect();
        let mut arms: Vec<String> = content.recipes.values().filter(|r| r.creature.is_none() && r.species.is_empty() && r.factions.is_empty() && living.iter().any(|c| actions::skill_level(c, &r.skill) >= r.min_skill))
            .flat_map(|r| r.outputs.keys()).filter(|k| content.items.get(*k).is_some_and(|d| !d.arm.is_empty() && d.power >= 6 && d.value >= 40 && !d.treasure && d.renown == 0)).cloned().collect();
        // A valley none of whose hands can forge such a blade yet is told of one all the same.
        if arms.is_empty() {
            arms = content.items.iter().filter(|(_, d)| !d.arm.is_empty() && d.power >= 6 && d.value >= 40 && !d.treasure && d.renown == 0).map(|(k, _)| k.clone()).collect();
        }
        arms.sort();
        arms.dedup();
        if arms.is_empty() {
            return None;
        }
        world.wyrm.bane = Some(arms[rand::thread_rng().gen_range(0..arms.len())].clone());
    }
    world.wyrm.bane.clone()
}

/// The last carving's words: its numbers are said afresh when shown, so they follow the engine's
/// (LIFE fell from 3,000 to 400 after ten had read it).
const MENDING: &str = " and mends ";
fn mending() -> String {
    format!("{MENDING}{:.0} harm a day of the {LIFE:.0} it takes to fall.\"", MENDS * 24.0)
}

pub fn read_bane(world: &mut World, content: &Content, cid: &str, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    if !in_lair(world, &c) || knows_bane(&c) {
        return Err("no carving of the wardens you have not read is here".into());
    }
    let b = bane(world, content).ok_or("the carving is worn past reading")?;
    let text = format!("The wardens' last carving, deep in the Old Wyrm's lair: \"We could not kill it, so we bound it. Its scales part only to {} [{b}]: blows of anything else glance off. Let a band that bears it fall on the wyrm here, in its lair, and it may be brought down; it fights to kill here, as it does not abroad,{}", content.item_name(&b), mending());
    let tick = world.tick;
    world.note(cid, Intel { tick, about: BANE_KEY.to_string(), text, pacts: vec![], from: None, guard: None }, true, content);
    let here = c.place.clone();
    log.push(tick, "seal_read", Some(&here), &[cid], format!("{} reads the wardens' last carving deep in the Old Wyrm's lair.", c.name));
    if let Some(w) = world.characters.values_mut().find(|o| is(o) && o.alive) {
        w.mind.today.push_back(format!("{}: {} stood in your lair and read the wardens' last carving: what wounds you is known now", clock(tick), c.name));
    }
    Ok(())
}

/// The band's fall on the wyrm in its lair: all awake there who bear the bane strike for a few
/// rounds; it fights to kill. Its harm stays and mends slowly; at LIFE it is slain.
pub fn assail(world: &mut World, content: &Content, cid: &str, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let Some(id) = world.characters.values().find(|o| is(o) && o.alive).map(|o| o.id.clone()) else { return Err("the Old Wyrm is no more".into()) };
    if !in_lair(world, &c) || world.characters[&id].place != c.place {
        return Err("the Old Wyrm is not here: it may be fought only in its lair, when it is home".into());
    }
    let Some(b) = world.wyrm.bane.clone().filter(|_| knows_bane(&c)) else { return Err("you know no way to wound it: read the wardens' last carving here".into()) };
    let bears = |o: &Character| o.inventory.get(&b).copied().unwrap_or(0) > 0;
    if !bears(&c) {
        return Err(format!("only {} wounds it, and you carry none", content.item_name(&b)));
    }
    let tick = world.tick;
    let here = c.place.clone();
    let band: Vec<String> = world.characters.values().filter(|o| o.alive && !is(o) && o.place == here && !o.asleep && !actions::travelling(o) && bears(o)).map(|o| o.id.clone()).collect();
    let glance: Vec<String> = world.characters.values().filter(|o| o.alive && !is(o) && o.place == here && !o.asleep && !actions::travelling(o) && !bears(o)).map(|o| o.name.clone()).collect();
    for d in &band {
        actions::interrupt(world, content, d, log);
    }
    // Woken in its hoard, it fights; once homebound it sleeps on after.
    if world.wyrm.sleeps_until > tick && !homebound(world) {
        world.wyrm.sleeps_until = tick;
    }
    let mut fighters: Vec<combat::Fighter> = band.iter().map(|d| combat::person(&world.characters[d], content, 0, "bold", "kill")).collect();
    let mut beast = combat::person(&world.characters[&id], content, 1, "bold", "kill");
    let left = (LIFE - world.wyrm.wounds).max(1.0);
    (beast.hp, beast.max, beast.hit, beast.ac, beast.dice, beast.bonus) = (left, LIFE, 9, 17, (3, 10), 6);
    (beast.stands, beast.flee, beast.beast) = (true, 0.0, true);
    fighters.push(beast);
    let mut fight = Fight::new(fighters);
    fight.rounds = ROUNDS;
    let mut rng = rand::thread_rng();
    while fight.run(&mut rng).is_some() {}
    let harm = (left - fight.fighters.last().unwrap().hp.max(0.0)).max(0.0);
    world.wyrm.wounds += harm;
    let name = world.characters[&id].name.clone();
    let mut fallen = vec![];
    for fi in fight.fighters.iter().filter(|x| x.side == 0 && x.person) {
        let Some(tough) = world.characters.get(&fi.id).map(|o| combat::toughness(o, content)) else { continue };
        if fi.out == Out::Down {
            fallen.push(world.char_name(&fi.id));
            actions::hurt(world, content, &fi.id, 1000.0, &name, log);
        } else if let Some(o) = world.characters.get_mut(&fi.id) {
            o.health = o.health.min((fi.hp / tough).max(5.0));
        }
    }
    let names: Vec<String> = band.iter().map(|d| world.char_name(d)).collect();
    let glanced = if glance.is_empty() { String::new() } else { format!(" ({}'s blows glance off its scales)", glance.join(", ")) };
    let fell = if fallen.is_empty() { String::new() } else { format!("; it kills {}", fallen.join(", ")) };
    let mut actors: Vec<&str> = vec![&id];
    actors.extend(band.iter().map(String::as_str));
    let line = format!("{}: {} fell on you in your lair with {}: {harm:.0} harm, {:.0} of {LIFE:.0} borne{}", clock(tick), names.join(", "), content.item_name(&b), world.wyrm.wounds.min(LIFE), if world.wyrm.wounds >= LIFE { "; you fall" } else { "" });
    world.characters.get_mut(&id).unwrap().mind.today.push_back(line);
    if world.wyrm.wounds < LIFE {
        log.push(tick, "wyrm", Some(&here), &actors, format!("In the Old Wyrm's lair {} fall on {name} with {}{glanced}: {harm:.0} harm, {:.0} of the {LIFE:.0} it takes to fall{fell}.", names.join(", "), content.item_name(&b), world.wyrm.wounds));
        return Ok(());
    }
    log.push(tick, "wyrm", Some(&here), &actors, format!("In the Old Wyrm's lair {} fall on {name} with {}{glanced}{fell}.", names.join(", "), content.item_name(&b)));
    let standing: Vec<String> = fight.fighters.iter().filter(|x| x.side == 0 && x.person && x.out == Out::Standing).map(|x| x.id.clone()).collect();
    slain(world, content, &id, if standing.is_empty() { &band } else { &standing }, log);
    Ok(())
}

/// The wyrm falls: its hoard to the peoples of those who stood at the end, shared alike, renown
/// to each for good, and its egg to the first of them, from which another may come one day.
fn slain(world: &mut World, content: &Content, id: &str, band: &[String], log: &mut Log) {
    let tick = world.tick;
    let here = world.characters[id].place.clone();
    let name = world.characters[id].name.clone();
    let mut peoples: Vec<String> = band.iter().filter_map(|d| world.characters.get(d)).map(|o| o.faction.clone()).collect();
    peoples.sort();
    peoples.dedup();
    let own = world.characters[id].faction.clone();
    let hoard = world.factions.get_mut(&own).map_or(0, |f| std::mem::take(&mut f.treasury));
    let goods = world.factions.get_mut(&own).map(|f| std::mem::take(&mut f.stockpile)).unwrap_or_default();
    if let Some(f) = peoples.first().and_then(|p| world.factions.get_mut(p)) {
        for (k, n) in &goods {
            bag_add(&mut f.stockpile, k, *n);
        }
    }
    let share = hoard / peoples.len().max(1) as u32;
    for (i, fid) in peoples.iter().enumerate() {
        if let Some(f) = world.factions.get_mut(fid) {
            f.treasury += share + if i == 0 { hoard - share * peoples.len().max(1) as u32 } else { 0 };
            *f.glory.entry(format!("slew {name}")).or_default() += SLAYER_GLORY;
        }
    }
    // Among its bones lies the best gear of those it ate: a rare piece or one of the world's uniques.
    let mut found = String::new();
    if let Some(first) = band.iter().find(|d| world.characters.get(*d).is_some_and(|o| o.alive)).cloned() {
        bag_add(&mut world.characters.get_mut(&first).unwrap().inventory, EGG, 1);
        if let Some(w) = actions::hoard_piece(world, content, actions::GRANDMASTER, 50) {
            let k = actions::add_work(world, w);
            bag_add(&mut world.characters.get_mut(&first).unwrap().inventory, &k, 1);
            found = format!(" and {}", content.item_name(&k));
        }
    }
    let who: Vec<String> = band.iter().map(|d| world.char_name(d)).collect();
    let folk: Vec<String> = peoples.iter().map(|f| people(world, f)).collect();
    actions::hurt(world, content, id, 1.0e6, &who.join(" and "), log);
    let text = format!("The Old Wyrm is slain! In its lair {} bring {name} down at last, as the kings' wardens could not. Its hoard of {hoard} coins goes to {}, {share} each{}, and {SLAYER_GLORY} renown for good; among the bones and gold lie {}, warm{found}.", who.join(", "), folk.join(" and "), if goods.is_empty() { String::new() } else { format!(", and the goods it tore from stores ({}) to {}", content.bag_text(&goods), folk[0]) }, content.item_name(EGG));
    log.push(tick, "world_event", Some(&here), &[], text);
}

/// Dawns its egg must lie warm at a people's fire before it hatches, and the charcoal each dawn burns.
const HATCH: u32 = 10;
const FIRE: u32 = 5;

/// The people whose home holds the egg, in their store or in the pack of one of them standing
/// there, and that one. The Pact slew the wyrm and Archeon carried its egg about (session 1637).
fn egg_home(world: &World) -> Option<(String, Option<String>)> {
    world.factions.iter().find_map(|(fid, f)| {
        let carrier = world.characters.values().find(|c| c.alive && &c.faction == fid && c.place == f.home && c.inventory.get(EGG).copied().unwrap_or(0) > 0).map(|c| c.id.clone());
        (f.stockpile.get(EGG).copied().unwrap_or(0) > 0 || carrier.is_some()).then(|| (fid.clone(), carrier))
    })
}

/// A forge or hearth of the people's at home, to warm the egg in.
fn egg_fire(world: &World, content: &Content, fid: &str) -> Option<String> {
    let home = &world.factions.get(fid)?.home;
    world.places.get(home)?.buildings.iter().find(|b| b.faction.as_deref() == Some(fid) && (b.kind == "forge" || b.kind == "hearth")).map(|b| content.buildings.get(&b.kind).map_or(b.kind.clone(), |d| d.name.clone()))
}

/// Dawn: the egg at a people's home, by their fire, burns FIRE charcoal from the store and warms a
/// dawn; at HATCH it hatches a wyrmling that is theirs (wild, if they have no room for it).
pub fn warm_egg(world: &mut World, content: &Content, log: &mut Log) {
    let Some((fid, carrier)) = egg_home(world) else { return };
    let Some(fire) = egg_fire(world, content, &fid) else { return };
    let f = world.factions.get_mut(&fid).unwrap();
    if f.stockpile.get("charcoal").copied().unwrap_or(0) < FIRE {
        return;
    }
    bag_take(&mut f.stockpile, "charcoal", FIRE);
    let (folk, home) = (f.name.clone(), f.home.clone());
    world.wyrm.egg_warmth += 1;
    let n = world.wyrm.egg_warmth;
    if n < HATCH {
        let text = format!("At {}, the Old Wyrm's egg lies in {folk}'s {fire} and burns {FIRE} charcoal: it rocks and ticks, warm {n} of the {HATCH} dawns it wants to hatch.", world.place_name(&home));
        log.push(world.tick, "world_event", Some(&home), &[], text);
        if n == 1 {
            actions::word_goes_round(world, &home);
        }
        return;
    }
    world.wyrm.egg_warmth = 0;
    match carrier.as_ref().and_then(|c| world.characters.get_mut(c)) {
        Some(c) => bag_take(&mut c.inventory, EGG, 1),
        None => bag_take(&mut world.factions.get_mut(&fid).unwrap().stockpile, EGG, 1),
    };
    let id = world.new_id();
    let tamed = world.minion_room(&fid, content) > 0;
    let text = if tamed {
        let owner = carrier.or_else(|| world.characters.values().find(|c| c.alive && c.faction == fid && c.place == home).map(|c| c.id.clone()));
        world.creatures.push(Creature { owner, ..Creature::new(id, "tamed_wyrmling", Some(&fid), &home) });
        format!("At {} the Old Wyrm's egg cracks in {folk}'s {fire}: a wyrmling #{id} crawls out hissing and takes the hand that fed the fire. It is {folk}'s, to guard, raid and fight; the valley will hear of it.", world.place_name(&home))
    } else {
        world.creatures.push(Creature::new(id, "wyrmling", None, &home));
        format!("At {} the Old Wyrm's egg cracks in {folk}'s {fire}: a wyrmling #{id} crawls out, and with no room among {folk}'s beasts it runs wild, to be tamed with raw meat or slain.", world.place_name(&home))
    };
    log.push(world.tick, "world_event", Some(&home), &[], text);
    actions::word_goes_round(world, &home);
}

/// The egg's line in the night of those whose people hold it, or who carry it.
fn egg_line(world: &World, content: &Content, c: &Character) -> String {
    let mine = c.inventory.get(EGG).copied().unwrap_or(0) > 0 || world.factions.get(&c.faction).is_some_and(|f| f.stockpile.get(EGG).copied().unwrap_or(0) > 0);
    if !mine {
        return String::new();
    }
    let want = match egg_fire(world, content, &c.faction) {
        None => "no forge or hearth of your people's stands at home".to_string(),
        Some(_) => {
            let coal = world.factions[&c.faction].stockpile.get("charcoal").copied().unwrap_or(0);
            if coal < FIRE { format!("your store holds only {coal} charcoal") } else { "your fire and charcoal are ready".to_string() }
        }
    };
    format!("The Old Wyrm's egg, warm {} of {HATCH} dawns: it warms each dawn it lies at your home, in the store or carried there, by a forge or hearth of your people's, burning {FIRE} charcoal from the store, and then hatches a wyrmling of your people's ({want}). Thieves will want it.\n", world.wyrm.egg_warmth)
}

/// The lair's options for one who came in by the whole chart.
pub fn lair_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    if !in_lair(world, c) {
        return;
    }
    if !knows_bane(c) {
        out.push(Choice { label: "read the wardens' last carving here: what can wound the Old Wyrm (2h)".into(), template: json!({"verb": "read_seal"}), args: "" });
        return;
    }
    let home = world.characters.values().any(|o| is(o) && o.alive && o.place == c.place);
    if let Some(b) = world.wyrm.bane.as_ref().filter(|_| home) {
        let with = actions::present(world, &c.id).iter().filter(|o| !o.asleep && o.inventory.get(b).copied().unwrap_or(0) > 0).count();
        out.push(Choice { label: format!("fall on the Old Wyrm here with all who bear {} awake beside you ({with} besides you; it has borne {:.0} of {LIFE:.0}; it fights to kill)", content.item_name(b), world.wyrm.wounds), template: json!({"verb": "assail"}), args: "" });
    }
}

fn seal_key(n: u8) -> String {
    format!("seal:{n}")
}

/// One knows a seal's riddle by having it among one's findings: told, sold or read oneself.
pub fn knows(c: &Character, n: u8) -> bool {
    let k = seal_key(n);
    c.intel.iter().any(|i| i.about == k)
}

fn hours_text(h: u64) -> String {
    format!("between {:02}:00 and {:02}:00", h, (h + 4) % 24)
}

/// The tick a character may work a rite again after a wrong one.
fn barred_until(world: &World, cid: &str) -> u64 {
    world.wyrm.rites.iter().rev().find(|r| r.who == cid && !r.opened).map_or(0, |r| r.tick + RITE_BAR * 24)
}

/// A new seal: its carving's place and its rite, drawn from what this world has. The first is
/// carved in the Kings' Strongroom, as the tale says the kings' seal opens the kings' seals.
fn birth(world: &mut World, content: &Content, n: u8) {
    let mut rng = rand::thread_rng();
    let homes: Vec<&String> = world.factions.values().map(|f| &f.home).collect();
    let used: Vec<&String> = world.wyrm.seals.iter().flat_map(|s| [&s.source, &s.place]).collect();
    let open: Vec<String> = world.places.iter().filter(|(id, p)| !p.hidden && p.kind != "lair" && !homes.contains(id) && !used.contains(id)).map(|(id, _)| id.clone()).collect();
    if open.len() < 2 {
        return;
    }
    let old: Vec<&String> = open.iter().filter(|id| OLD.contains(&world.places[*id].kind.as_str())).collect();
    let source = if n == 1 && open.iter().any(|p| p == "strongroom") {
        "strongroom".to_string()
    } else if !old.is_empty() {
        old[rng.gen_range(0..old.len())].clone()
    } else {
        open[rng.gen_range(0..open.len())].clone()
    };
    let rest: Vec<&String> = open.iter().filter(|p| **p != source).collect();
    let place = rest[rng.gen_range(0..rest.len())].clone();
    // Things someone living can make, or gather here, dearer seal by seal.
    let (cap, level, witnesses) = DEAR[(n as usize - 1).min(DEAR.len() - 1)];
    let living: Vec<&Character> = world.characters.values().filter(|c| c.alive && !is(c)).collect();
    let made = content.recipes.values().filter(|r| r.creature.is_none() && r.species.is_empty() && r.factions.is_empty() && living.iter().any(|c| actions::skill_level(c, &r.skill) >= r.min_skill)).flat_map(|r| r.outputs.keys());
    let grown = world.places.values().flat_map(|p| p.resources.iter().map(|r| &r.def.item));
    let mut goods: Vec<String> = made.chain(grown).filter(|k| content.items.get(*k).is_some_and(|d| d.value >= 2 && d.value <= cap && !d.treasure && d.renown == 0)).cloned().collect();
    goods.sort();
    goods.dedup();
    let mut items = Bag::new();
    while items.len() < if n == 1 { 1 } else { 2 } && items.len() < goods.len() {
        items.insert(goods[rng.gen_range(0..goods.len())].clone(), rng.gen_range(1..=3));
    }
    // A skill at least two living hold to the level: none of a trade nobody keeps.
    let mut skills: Vec<&String> = content.recipes.values().map(|r| &r.skill).filter(|k| !k.is_empty() && living.iter().filter(|c| actions::skill_level(c, k) >= level).count() >= 2).collect();
    skills.sort();
    skills.dedup();
    let (hour, skill) = if level == 0 || skills.is_empty() { (None, None) } else { ((witnesses == 0).then(|| 4 * rng.gen_range(0..6)), Some((skills[rng.gen_range(0..skills.len())].clone(), level))) };
    let lair = world.characters.values().find(|c| is(c)).and_then(|c| world.factions.get(&c.faction)).map_or("wyrmlair".to_string(), |f| f.home.clone());
    let chart = match (world.places.get(&place), world.places.get(&lair)) {
        (Some(a), Some(b)) => format!("drawn from {}: the lair lies {} of it, some {:.0} leagues off", a.name, heading(world, &place, &lair), (b.x - a.x).hypot(b.y - a.y)),
        _ => String::new(),
    };
    let peoples = if n == 7 { 2 } else { 0 };
    world.wyrm.seals.push(Seal { n, source, place, items, hour, skill, witnesses, peoples, born: world.tick, chart, ..Default::default() });
}

/// What the carving tells, as one who read it keeps it.
fn carving(world: &World, s: &Seal) -> String {
    let mut t = format!("The Old Wyrm's {} seal, as the old kings' wardens carved it at {}: \"{}\"", ord(s.n), world.place_name(&s.source), s.riddle);
    for (i, h) in s.hints.iter().enumerate() {
        let _ = write!(t, " | plainer reading {}: \"{h}\"", i + 1);
    }
    t
}

/// The options of the seals for one who is not the wyrm: reading a carving where one stands, and
/// the rite for one who knows a riddle. Nobody else's menu grows.
pub fn seal_choices(world: &World, c: &Character, out: &mut Vec<Choice>) {
    for s in world.wyrm.seals.iter().filter(|s| s.opened.is_none() && !s.riddle.is_empty() && s.source == c.place && !knows(c, s.n)) {
        out.push(Choice { label: format!("read the old kings' wardens' carving here: the riddle of the Old Wyrm's {} seal (2h)", ord(s.n)), template: json!({"verb": "read_seal"}), args: "" });
    }
    let known = world.wyrm.seals.iter().any(|s| s.opened.is_none() && knows(c, s.n));
    if known && world.tick >= barred_until(world, &c.id) {
        out.push(Choice {
            label: format!("work the wardens' rite for a seal whose riddle you know, here and now ({:02}:00, {} others awake beside you): lay its things from your pack and speak (1h; what you lay is spent; a wrong rite bars you {RITE_BAR} days; name the hour you read in it, 0-23, and outside it nothing is spent)", hour_of(world.tick), actions::present(world, &c.id).iter().filter(|o| !o.asleep).count()),
            template: json!({"verb": "rite", "items": {}, "words": "", "hour": null}),
            args: "items, words, hour",
        });
    }
}

pub fn read_seal(world: &mut World, content: &Content, cid: &str, log: &mut Log) -> Result<(), String> {
    let c = &world.characters[cid];
    let Some(i) = world.wyrm.seals.iter().position(|s| s.opened.is_none() && !s.riddle.is_empty() && s.source == c.place && !knows(c, s.n)) else {
        return Err("no carving of the wardens you have not read is here".into());
    };
    let tick = world.tick;
    let s = &mut world.wyrm.seals[i];
    s.read.get_or_insert(tick);
    let s = s.clone();
    world.note(cid, Intel { tick, about: seal_key(s.n), text: carving(world, &s), pacts: vec![], from: None, guard: None }, true, content);
    let text = format!("{} reads the old kings' wardens' carving at {}: the riddle of the Old Wyrm's {} seal.", world.char_name(cid), world.place_name(&s.source), ord(s.n));
    log.push(tick, "seal_read", Some(&s.source), &[cid], text);
    Ok(())
}

/// The wardens' rite: what is laid is spent. Laid at the seal's place, in its hour, by one of its
/// skill, with its things among them, it breaks the seal and gives its chart piece; at the right
/// place but wrong otherwise, the stones are warm and nothing more.
pub fn rite(world: &mut World, content: &Content, cid: &str, items: &Bag, words: &str, read: Option<u64>, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let known: Vec<u8> = world.wyrm.seals.iter().filter(|s| s.opened.is_none() && knows(&c, s.n)).map(|s| s.n).collect();
    if known.is_empty() {
        return Err("you know no riddle of an unbroken seal: read a wardens' carving first, or be told one".into());
    }
    let bar = barred_until(world, cid);
    if tick < bar {
        return Err(format!("your last rite went unanswered; you may work another at {}", clock(bar)));
    }
    let items = actions::norm_bag(content, items);
    if items.is_empty() || items.contains_key(COINS) {
        return Err("name the things to lay from your pack: items {\"<item>\": n}".into());
    }
    let hour = hour_of(tick);
    let awake: Vec<&Character> = actions::present(world, cid).into_iter().filter(|o| !o.asleep).collect();
    let witnesses = awake.len();
    let mut hands: Vec<&str> = awake.iter().map(|o| o.faction.as_str()).chain([c.faction.as_str()]).collect();
    hands.sort();
    hands.dedup();
    let hands = hands.len();
    // The Pact's proposal (session 1161): Archeon, George and Bob knew a riddle's hour and laid
    // whole offerings just outside it. An hour the worker reads is kept before anything is spent.
    if let Some(h) = read.map(|h| h % 24).filter(|h| (hour + 24 - h) % 24 >= 4) {
        let next = tick - hour + h + if h < hour { 24 } else { 0 };
        return Err(format!("it is {hour:02}:00, not within the hour you read ({h:02}:00 to {:02}:00); nothing is laid or spent, and the hour comes next at {}", (h + 4) % 24, clock(next)));
    }
    actions::hand_out(world, content, cid, &items)?;
    let here = c.place.clone();
    let fits = |s: &Seal| s.place == here
        && s.items.iter().all(|(k, n)| items.get(k).copied().unwrap_or(0) >= *n)
        && s.hour.is_none_or(|h| (hour + 24 - h) % 24 < 4)
        && s.skill.as_ref().is_none_or(|(k, l)| actions::skill_level(&c, k) >= *l)
        && witnesses >= s.witnesses as usize
        && hands >= s.peoples as usize;
    let hit = world.wyrm.seals.iter().position(|s| known.contains(&s.n) && fits(s));
    let warm = world.wyrm.seals.iter().find(|s| known.contains(&s.n) && s.place == here).map(|s| s.n);
    let n = hit.map(|i| world.wyrm.seals[i].n).or(warm).unwrap_or(known[0]);
    let words: String = words.trim().chars().take(200).collect();
    let said = if words.is_empty() { String::new() } else { format!(", speaking \"{words}\"") };
    let me = world.char_name(cid);
    world.wyrm.rites.push(Rite { who: cid.to_string(), seal: n, tick, place: here.clone(), items: items.clone(), warm: warm.is_some(), opened: hit.is_some() });
    if world.wyrm.rites.len() > 300 {
        world.wyrm.rites.remove(0);
    }
    let wyrm = world.characters.values().find(|o| is(o)).map(|o| o.id.clone());
    if let Some(w) = &wyrm {
        let line = format!("{}: someone worked a rite on your {} seal at {}{}", clock(tick), ord(n), world.place_name(&here), if hit.is_some() { ", and it BROKE" } else { "; it held" });
        world.characters.get_mut(w).unwrap().mind.today.push_back(line);
    }
    let Some(i) = hit else {
        let felt = if warm.is_some() { "; nothing answers, but the stones under their hands are warm" } else { "; nothing answers" };
        log.push(tick, "seal_rite", Some(&here), &[cid], format!("{me} lays {} at {}{said}, working the wardens' rite{felt}.", content.bag_text(&items), world.place_name(&here)));
        return Ok(());
    };
    world.wyrm.seals[i].opened = Some((cid.to_string(), tick));
    bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, &chart_item(n), 1);
    let key = seal_key(n);
    for o in world.characters.values_mut() {
        o.intel.retain(|x| x.about != key);
    }
    // Each broken seal frays its sleep: it wakes the sooner.
    if world.wyrm.sleeps_until > tick {
        world.wyrm.sleeps_until = tick + (world.wyrm.sleeps_until - tick) / 2;
    }
    log.push(tick, "seal_broken", Some(&here), &[cid], format!("The earth groans at {}: {me} lays {}{said}, and the Old Wyrm's {} seal breaks. {} comes to their hand, and far off the wyrm stirs in its sleep.", world.place_name(&here), content.bag_text(&items), ord(n), content.item_name(&chart_item(n))));
    next_seal(world, content, n, cid);
    Ok(())
}

/// After seal n breaks, the next comes into the world and its breaker learns where it is carved.
fn next_seal(world: &mut World, content: &Content, n: u8, cid: &str) {
    if n >= SEALS_NOW || world.wyrm.seals.iter().any(|s| s.n == n + 1) {
        return;
    }
    birth(world, content, n + 1);
    if let Some(s) = world.wyrm.seals.iter().find(|s| s.n == n + 1) {
        let text = format!("The {} chart piece shows where the wardens carved the riddle of the {} seal: {} [{}].", ord(n), ord(n + 1), world.place_name(&s.source), s.source);
        world.note(cid, Intel { tick: world.tick, about: format!("sealway:{}", n + 1), text, pacts: vec![], from: None, guard: None }, true, content);
    }
}

const SCRIBE: &str = "You are Logos, who keeps the world of Hollowmark, a valley played by AI characters. You write the riddles the old kings' wardens carved on the seals that hide the Old Wyrm's lair. The old kingdom fell not to war but to a dragon that carried off the kings' gold; its last wardens followed it to its lair, bound it in sleep and hid the way behind seven seals. Each seal breaks by a rite: certain things laid at a certain place, sometimes in an hour of the day, sometimes by one of a skill, sometimes before witnesses. Your riddle is all the characters get: it must be solvable by careful reasoning about the valley (they know its places by their names and descriptions, and its goods), yet name nothing outright. Write in the voice of an old carving: 2 to 5 short lines, no rhyme needed. Every part of the rite must be in it. Reply with only JSON: {\"text\": \"<the carving>\"}";

/// Logos's riddle for a seal, or a plainer reading of it (level 1-3): None when the model gave none.
fn write(world: &World, content: &Content, brain: &dyn crate::brain::Brain, w: &Character, s: &Seal) -> Option<String> {
    let p = &world.places[&s.place];
    let mut a = format!("The rite of the {} seal:\n- the place: {} (a {}): {}\n- the things laid: ", ord(s.n), p.name, p.kind, p.description);
    a += &s.items.iter().map(|(k, n)| format!("{n} {}", content.item_name(k))).collect::<Vec<_>>().join(", ");
    if let Some(h) = s.hour {
        let _ = write!(a, "\n- the hour: {}", hours_text(h));
    }
    if let Some((k, l)) = &s.skill {
        let _ = write!(a, "\n- worked by one of {k} {l} or more");
    }
    if s.witnesses > 0 {
        let _ = write!(a, "\n- worked with {} other{} standing awake beside the worker{}", s.witnesses, if s.witnesses == 1 { "" } else { "s" }, if s.peoples > 1 { ", who must be of another people than the worker: two peoples' hands" } else { ", of any people" });
    }
    let level = s.hints.len();
    let ask = if level == 0 {
        "Write the riddle carved on the seal.".to_string()
    } else {
        format!("The riddle has been read and the seal stands unbroken for a long while. The riddle so far: \"{}\"{}\nWrite plainer reading {} of 3: {}", s.riddle, s.hints.iter().map(|h| format!(" / \"{h}\"")).collect::<String>(), level + 1, ["", "one part, the hardest, made clearer", "every part clearer; a name may be hinted by its sound or meaning", "almost plain: name the place's kind and its neighbours, the things by their trade, the hour"][level.min(3)])
    };
    let v = brain.reflect(w, SCRIBE, &format!("{a}\n\n{ask}")).ok()?;
    let t: String = v["text"].as_str()?.trim().chars().take(700).collect();
    (!t.is_empty()).then_some(t)
}

/// Before a session: the first seal comes into the world, riddles get written, a riddle read and
/// unsolved for long grows plainer, and an unread carving's place is spoken of.
pub fn scribe(world: &mut World, content: &Content, brain: &dyn crate::brain::Brain, log: &mut Log) {
    let Some(w) = world.characters.values().find(|c| is(c) && c.alive).cloned() else { return };
    let tick = world.tick;
    if world.wyrm.seals.is_empty() {
        birth(world, content, 1);
        if let Some(s) = world.wyrm.seals.first() {
            log.push(tick, "world_event", None, &[], format!("Old tales stir: the kings' last wardens bound the Old Wyrm in sleep and hid the way to its lair behind seven seals, and their riddles are carved in stone. The first, they say, is carved at {}. Who breaks a seal takes a piece of the wardens' chart to the lair.", world.place_name(&s.source)));
        }
    }
    // A seal broken while the next did not yet exist (SEALS_NOW raised): the next comes now.
    if let Some((n, who)) = world.wyrm.seals.last().and_then(|s| s.opened.clone().map(|(w, _)| (s.n, w))) {
        next_seal(world, content, n, &who);
    }
    for i in 0..world.wyrm.seals.len() {
        let s = world.wyrm.seals[i].clone();
        if s.opened.is_some() {
            continue;
        }
        let due = s.read.map_or(false, |r| s.hints.len() < 3 && tick >= s.hinted.max(r) + HINT_DAYS * 24);
        if s.riddle.is_empty() || due {
            let Some(text) = write(world, content, brain, &w, &s) else { continue };
            let s = &mut world.wyrm.seals[i];
            if s.riddle.is_empty() {
                s.riddle = text;
            } else {
                s.hints.push(text);
                s.hinted = tick;
                let (s, key) = (s.clone(), seal_key(s.n));
                let t = carving(world, &s);
                for o in world.characters.values_mut() {
                    for x in o.intel.iter_mut().filter(|x| x.about == key) {
                        x.text = t.clone();
                    }
                }
                log.push(tick, "world_event", Some(&s.source), &[], format!("Moss falls from the wardens' carving at {}: more of the {} seal's riddle can be read there now.", world.place_name(&s.source), ord(s.n)));
            }
        }
        let s = &world.wyrm.seals[i];
        if s.read.is_none() && !s.rumoured && s.n > 1 && tick >= s.born + RUMOUR_DAYS * 24 {
            let text = format!("Old folk say the kings' wardens carved words at {}: the riddle of the Old Wyrm's {} seal, unread.", world.place_name(&s.source), ord(s.n));
            world.wyrm.seals[i].rumoured = true;
            log.push(tick, "world_event", None, &[], text);
        }
    }
}

/// The lair's name, id, and what lies within it and how the wyrm keeps it now.
fn lair_within(world: &World) -> Option<(String, String, String)> {
    let lair = lair_of(world)?;
    let place = world.place_name(&lair);
    let wyrm = world.characters.values().find(|o| is(o) && o.alive);
    let hoard = wyrm.and_then(|w| world.factions.get(&w.faction)).map_or(0, |f| f.treasury);
    // The Brotherhood bore the whole chart as the wyrm woke and swore to set out "only if the Wyrm
    // sleeps" (session 1280), as this line said a lift works while it sleeps; none wakes what is awake.
    let sleep = wyrm.map_or(String::new(), |w| if w.place != lair || actions::travelling(w) { " The wyrm is abroad now: its heap lies unwatched, and no lift wakes it till it flies home.".into() } else if homebound(world) { " The wyrm sleeps there for good now: a lift or a blow only stirs it.".into() } else if world.wyrm.sleeps_until > world.tick { format!(" The wyrm sleeps there until {}.", clock(world.wyrm.sleeps_until)) } else { " The wyrm is awake there now: no lift wakes it, but it sees who comes and may bargain or threaten.".into() });
    // What the fall brings: the Brotherhood lifted 810 coins beside the carving and left it unread (session 1263).
    // The Pact held the whole chart nine sessions beside a 243k hoard, its aims barring any
    // expedition "without agreed limits", as "a lift may wake it" said nothing of what waking costs
    // (session 1343).
    let within = format!("its door opens to the bearer and the company that sets off with them (who follows them goes in too). Within lie the wyrm's hoard ({hoard} coins, heaped: a thief lifts a 3000th of it for each level of stealing, some {} coins at stealing 50, and while it sleeps there a lift may wake it, less often the stealthier the thief: woken, it kills no one, but scorches the lifter (20 health), who flees empty-handed{}; each lift is shared by itself, a fifth to the lifter's people and the rest alike to the lifter and each of their folk and company awake beside them, so no share wants settling first) and the wardens' last carving, which names what wounds it, so a band bearing that may fall on it there: slain, its whole hoard goes to the peoples of those who stood at the end, each winning {SLAYER_GLORY} renown for good.{sleep}", hoard / 60, if homebound(world) { ", and it sleeps on" } else { ", and wakes with their people first on its list for a swoop" });
    Some((place, lair, within))
}

/// The night's lines of the seals: what one knows of them, the rites one worked, the chart pieces
/// one's people hold. One line for others while a carving's place is known to all and unread.
fn seals_line(world: &World, c: &Character) -> String {
    let seals = &world.wyrm.seals;
    if seals.is_empty() {
        return String::new();
    }
    let mut s = String::new();
    let broken = seals.iter().filter(|x| x.opened.is_some()).count();
    let known: Vec<&Seal> = seals.iter().filter(|x| x.opened.is_none() && knows(c, x.n)).collect();
    // Pieces in a member's home or chest count too: the Pact kept four of its five in Archeon's and
    // Jaquki's houses, and its night named only the sixth (session 1238).
    let ours = world.holdings(&c.faction);
    let held: Vec<(&Seal, String)> = seals.iter().filter(|x| ours.get(&chart_item(x.n)).is_some_and(|n| *n > 0)).map(|x| (x, chart_lies(world, &chart_item(x.n)).unwrap_or_else(|| "your people".into()))).collect();
    // The pieces feel their kin: who holds one knows where the others lie. The Brotherhood stole the
    // third from Roadman, and the Pact, five pieces in hand, would not march without a firsthand
    // report of where it lay (no band or raid in 20 sessions, session 1238).
    let kin: Vec<String> = if held.is_empty() { Vec::new() } else {
        seals.iter().filter(|x| !held.iter().any(|(h, _)| h.n == x.n)).filter_map(|x| chart_lies(world, &chart_item(x.n)).map(|w| format!("the {} {w}", ord(x.n)))).collect()
    };
    if known.is_empty() && held.is_empty() && !knows_bane(c) {
        // The whole chart lay in the Brotherhood's store, and the Pact's raid line named its seven
        // pieces among the Stair's treasures but never what they open: the Pact, at war and winning
        // on any roll, made no raid in 20 sessions (w1, session 1316).
        if broken == seals.len() {
            if let (Some((place, lair, within)), Some(at)) = (lair_within(world), chart_lies(world, &chart_item(7))) {
                let one = (1..=7).all(|n| chart_lies(world, &chart_item(n)).as_deref() == Some(at.as_str()));
                let at = if one { format!("all seven lie {at}") } else { format!("they lie apart, the seventh {at}") };
                let _ = writeln!(s, "All seven seals are broken, and the Wardens' Chart is whole in the valley: {at}. Who carries all seven, or has stood in the lair before, knows the way into the Old Wyrm's lair, {place} [{lair}]; {within} A piece is had by trade, gift, theft or raid (name it in what you take). {SMELT}");
            }
            return s;
        }
        if let Some(x) = seals.iter().find(|x| x.opened.is_none() && x.read.is_none() && !x.riddle.is_empty() && (x.n == 1 || x.rumoured)) {
            let _ = writeln!(s, "The Old Wyrm's lair lies behind seven seals of the old kings' wardens ({broken} broken): the riddle of the {} is carved at {}, and none has read it yet.", ord(x.n), world.place_name(&x.source));
        }
        return s;
    }
    let _ = writeln!(s, "\n== THE OLD WYRM'S SEALS ({broken} of 7 broken) ==");
    if !known.is_empty() {
        let _ = writeln!(s, "A seal breaks by the wardens' rite: its things laid (rite, items) at its place, in its hour if it names one, by one of its skill if it names one, with others standing awake beside if it names them (of another people, if it asks two peoples' hands). What is laid is spent; a wrong rite bars you {RITE_BAR} days; at the right place the stones are warm. Name the hour you read (rite, hour) and a rite tried outside it is refused, nothing spent.");
    }
    for x in &known {
        let _ = writeln!(s, "{}", carving(world, x));
        for r in world.wyrm.rites.iter().filter(|r| r.who == c.id && r.seal == x.n).rev().take(5) {
            let _ = writeln!(s, "  your rite {}: {} at {}: held{}", clock(r.tick), r.items.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", "), world.place_name(&r.place), if r.warm { ", the stones warm" } else { "" });
        }
    }
    if !held.is_empty() && world.characters.values().any(|o| is(o) && o.alive) {
        let _ = writeln!(s, "{SMELT} Your people hold some: carry the whole chart into its lair, or let the pieces go by trade, gift or theft.");
    }
    for (x, holder) in held {
        let _ = writeln!(s, "The {} chart piece ({holder}): {}", ord(x.n), x.chart);
    }
    if !kin.is_empty() {
        let _ = writeln!(s, "Your pieces feel their kin, and you know where they lie now: {}. Only one carrying all seven, or who has stood in the lair before, passes the lair's door; a piece is had by trade, gift, theft or raid (name it in what you take).", kin.join("; "));
    }
    // The Brotherhood held all seven in its store 48 days and talked of "entrants" and "consent"
    // every night, as no line said what the whole chart opens, and the bearer's read "its door to you
    // alone" though a company passes with its guide (no band or raid in 20 sessions, session 1274).
    if let Some((place, lair, within)) = lair_within(world) {
        if whole_chart(world, &c.id) {
            let _ = writeln!(s, "You carry the whole Wardens' Chart: the way into the Old Wyrm's lair, {place} [{lair}], is open to you; {within}");
        } else if knows_lair(world, &c.id) {
            let _ = writeln!(s, "You have stood in the Old Wyrm's lair and keep its way by heart: the Old Wyrm's lair, {place} [{lair}], is open to you and your company; {within}");
        } else if (1..=7).all(|n| ours.get(&chart_item(n)).is_some_and(|k| *k > 0)) {
            let _ = writeln!(s, "Your people hold all seven pieces: whoever takes them all into one pack knows the way into the Old Wyrm's lair, {place} [{lair}]; {within}");
        }
    }
    if let Some(i) = c.intel.iter().find(|i| i.about == BANE_KEY) {
        let alive = world.characters.values().find(|o| is(o) && o.alive);
        let text = i.text.find(MENDING).map_or_else(|| i.text.clone(), |k| format!("{}{}", &i.text[..k], mending()));
        let _ = writeln!(s, "{text}{}", if alive.is_some() { format!(" It has borne {:.0} of {LIFE:.0} now.", world.wyrm.wounds) } else { String::new() });
        // Roadman read this and went in alone, 24 harm of 3000, while nine of the Pact bore fourteen
        // greataxes at Bloodbriar (session 1542): who of one's people bear it, and how they come in.
        if let (Some(w), Some(b)) = (alive, world.wyrm.bane.as_ref()) {
            let mut bear: Vec<String> = world.characters.values().filter(|o| o.alive && o.faction == c.faction && o.id != c.id && o.inventory.get(b).is_some_and(|n| *n > 0)).map(|o| o.id.clone()).collect();
            if c.inventory.get(b).is_some_and(|n| *n > 0) {
                bear.insert(0, "you".into());
            }
            let band = world.bands.iter().find(|x| x.target == w.id).map_or_else(|| format!("raise a band against it [{}] and rally them", w.id), |x| format!("join band #{} against it", x.id));
            if !bear.is_empty() {
                let _ = writeln!(s, "Of your people {} bear it: {band}; gathered, they set off with the band's leader, and through the lair's door with the chart's bearer, and when one assails it there all who bear it strike.", bear.join(", "));
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{load_world_def, Content};

    fn world() -> (World, Content) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let w = World::from_def(&load_world_def(&dir, &content).unwrap(), &content);
        (w, content)
    }

    // Rule: the wyrm kills no one and takes less the more harm is dealt; a home with none at it loses a tenth.
    #[test]
    fn a_strike_takes_a_tenth_from_an_empty_home_and_kills_no_one() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let id = w.characters.values().find(|c| is(c)).unwrap().id.clone();
        let fid = "ashford".to_string();
        w.factions.get_mut(&fid).unwrap().treasury = 10_000;
        let home = w.factions[&fid].home.clone();
        for c in w.characters.values_mut().filter(|c| !is(c) && c.place == home) {
            c.place = "greenwood".into();
        }
        strike(&mut w, &content, &id, &Strike { people: fid.clone(), at: 0, paid: 0, goods: 0 }, &mut log);
        assert_eq!(w.factions[&fid].treasury, 9_000);
        assert_eq!(w.factions[&w.characters[&id].faction].treasury, 1_000);
        // Now with fighters at home: some harm, less taken, all alive. Four fighters all miss
        // its AC 17 in about one strike of 200 (the gate failed on 9000 on Dec 1 2026), so the
        // harm is asked of the best of five strikes, never of one.
        for c in w.characters.values_mut().filter(|c| !is(c) && c.faction == fid) {
            c.place = home.clone();
            c.skills.insert("blades".into(), 2500.0);
        }
        let mut kept = 0;
        for _ in 0..5 {
            w.factions.get_mut(&fid).unwrap().treasury = 10_000;
            strike(&mut w, &content, &id, &Strike { people: fid.clone(), at: 0, paid: 0, goods: 0 }, &mut log);
            kept = kept.max(w.factions[&fid].treasury);
        }
        assert!(kept > 9_000, "{kept}");
        assert!(w.characters.values().all(|c| c.alive));
    }

    // Rule: a people's scorpions at home shoot their store's bolts at the swooping wyrm, the
    // strongest quivers first, and the harm keeps coins from it.
    #[test]
    fn scorpions_shoot_the_stores_bolts_and_save_coins() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let id = w.characters.values().find(|c| is(c)).unwrap().id.clone();
        let fid = "ashford".to_string();
        let home = w.factions[&fid].home.clone();
        for c in w.characters.values_mut().filter(|c| !is(c) && c.place == home) {
            c.place = "greenwood".into();
        }
        let b: Building = serde_json::from_value(json!({"id": 9_999_999, "kind": "scorpion", "faction": fid, "level": 3})).unwrap();
        w.places.get_mut(&home).unwrap().buildings.push(b);
        let f = w.factions.get_mut(&fid).unwrap();
        f.treasury = 10_000;
        f.stockpile.insert("bolts".into(), 20);
        f.stockpile.insert("wyrm_quarrels".into(), 5);
        strike(&mut w, &content, &id, &Strike { people: fid.clone(), at: 0, paid: 0, goods: 0 }, &mut log);
        let f = &w.factions[&fid];
        assert_eq!(f.stockpile.get("wyrm_quarrels"), None);
        assert_eq!(f.stockpile.get("bolts"), Some(&13));
        assert!(f.treasury > 9_000, "{}", f.treasury);
    }

    // Bug: Vharrun named "the_brotherhood_of_thieves" 6 times, was told it might fall only on the
    // Brotherhood among others, and fell on the Pact instead (session 1578).
    #[test]
    fn the_wyrm_circles_a_people_named_with_the() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let id = w.characters.values().find(|c| is(c)).unwrap().id.clone();
        for f in w.factions.values_mut() {
            f.treasury = 10_000;
        }
        let fid = targets(&w, &content, &w.characters[&id]).remove(0);
        actions::begin(&mut w, &content, &id, Action::Circle { people: format!("the_{fid}") }, "", &mut log).unwrap();
        assert_eq!(w.wyrm.strike.as_ref().map(|s| s.people.clone()), Some(fid));
    }

    // Rule: the wyrm is someone to talk with, never to attack, rob or bind.
    #[test]
    fn the_wyrm_may_be_talked_with_but_not_attacked() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let id = w.characters.values().find(|c| is(c)).unwrap().id.clone();
        (w.wyrm.awake_until, w.wyrm.sleeps_until) = (w.tick + 50, 0);
        let here = w.characters["edda"].place.clone();
        w.characters.get_mut(&id).unwrap().place = here;
        assert!(actions::begin(&mut w, &content, "edda", Action::Attack { target: id.clone(), stance: String::new(), mercy: String::new(), spell: String::new() }, "", &mut log).is_err());
        assert!(actions::begin(&mut w, &content, "edda", Action::Steal { from: id.clone(), items: Bag::from([("coins".to_string(), 5)]) }, "", &mut log).is_err());
        assert!(actions::choices(&w, &content, "edda").iter().any(|o| o.template["verb"] == "talk" && o.label.contains(&id)));
        actions::begin(&mut w, &content, "edda", Action::Talk { to: id.clone(), about: "tribute".into() }, "", &mut log).unwrap();
    }

    // Rule: a promise buys no peace: it relents only with half its tenth in its claws (lab wyrm2).
    #[test]
    fn it_relents_only_for_half_its_tenth_paid() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let id = w.characters.values().find(|c| is(c)).unwrap().id.clone();
        w.factions.get_mut("ashford").unwrap().treasury = 10_000;
        w.wyrm.strike = Some(Strike { people: "ashford".into(), at: w.tick + 5, paid: 0, goods: 0 });
        w.wyrm.strike.as_mut().unwrap().paid = 100;
        assert!(begin(&mut w, &content, &id, Action::Relent, &mut log).is_err());
        w.wyrm.strike.as_mut().unwrap().paid = 500;
        begin(&mut w, &content, &id, Action::Relent, &mut log).unwrap();
        assert!(w.wyrm.strike.is_none());
    }

    // Rule: the turn comes round: the people last fallen on is not offered again next.
    #[test]
    fn the_last_people_fallen_on_is_not_offered_next() {
        let (mut w, content) = world();
        for f in w.factions.values_mut() {
            f.treasury = 1_000;
        }
        let c = w.characters.values().find(|c| is(c)).unwrap().clone();
        let first = targets(&w, &content, &c);
        assert!(!first.is_empty());
        w.wyrm.raided.insert(first[0].clone(), 50);
        assert!(!targets(&w, &content, &c).contains(&first[0]));
        // Rule: who holds a chart piece comes first, even fallen on last (session 1457).
        w.factions.get_mut(&first[0]).unwrap().stockpile.insert(chart_item(3), 1);
        assert_eq!(targets(&w, &content, &c)[0], first[0]);
    }

    // Bug: every treasury but one stood near 0 while stores were full (session 1508), so the woken
    // wyrm had no one to fall on; an empty treasury with dear goods draws it, and it tears a tenth
    // of their worth, dearest first, into its lair's store.
    #[test]
    fn a_poor_people_with_dear_goods_draws_the_wyrm() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let c = w.characters.values().find(|c| is(c)).unwrap().clone();
        for f in w.factions.values_mut() {
            (f.treasury, f.stockpile) = (0, Bag::new());
        }
        assert!(targets(&w, &content, &c).is_empty());
        let fid = "ashford".to_string();
        w.factions.get_mut(&fid).unwrap().stockpile.insert("sword".into(), 100);
        assert_eq!(targets(&w, &content, &c), vec![fid.clone()]);
        let home = w.factions[&fid].home.clone();
        for o in w.characters.values_mut().filter(|o| !is(o) && o.place == home) {
            o.place = "greenwood".into();
        }
        strike(&mut w, &content, &c.id, &Strike { people: fid.clone(), at: 0, paid: 0, goods: 0 }, &mut log);
        assert_eq!(w.factions[&fid].stockpile.get("sword").copied(), Some(90));
        assert_eq!(w.factions[&c.faction].stockpile.get("sword").copied(), Some(10));
    }

    // Bug: woken, it chose sleep or waited out its waking at the lair in 7 of 10 wakings and fell
    // on no one (session 1460); it sleeps only once it has circled a people this waking.
    #[test]
    fn a_woken_wyrm_circles_before_it_sleeps() {
        let (mut w, content) = world();
        let mut log = Log::default();
        for f in w.factions.values_mut() {
            f.treasury = 1_000;
        }
        let id = w.characters.values().find(|c| is(c)).unwrap().id.clone();
        (w.wyrm.awake_until, w.wyrm.sleeps_until) = (w.tick + AWAKE, 0);
        let verbs: Vec<String> = choices(&w, &content, &id).iter().map(|o| o.template["verb"].as_str().unwrap().to_string()).collect();
        assert!(verbs.contains(&"circle".to_string()) && !verbs.contains(&"slumber".to_string()) && !verbs.contains(&"rest".to_string()), "{verbs:?}");
        assert!(begin(&mut w, &content, &id, Action::Slumber, &mut log).is_err());
        w.wyrm.raided.insert("ashford".into(), w.tick);
        assert!(choices(&w, &content, &id).iter().any(|o| o.template["verb"] == "slumber"));
        begin(&mut w, &content, &id, Action::Slumber, &mut log).unwrap();
    }

    // Bug: the seep left the hoard at exactly SATED and the wyrm slept on it for good (session 1627).
    #[test]
    fn a_hoard_seeped_down_to_sated_wakes_the_wyrm() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let id = w.characters.values().find(|c| is(c)).unwrap().id.clone();
        w.factions.get_mut(&w.characters[&id].faction.clone()).unwrap().treasury = SATED;
        w.wyrm.sleeps_until = w.tick;
        step(&mut w, &content, &mut log);
        assert_eq!((w.wyrm.sleeps_until, w.wyrm.awake_until), (0, w.tick + AWAKE));
    }

    // Rule: the lair's door opens only to the whole chart of seven pieces.
    #[test]
    fn the_lair_door_holds_without_the_whole_chart() {
        let (mut w, _) = world();
        let lair = w.places.iter().find(|(_, p)| p.kind == "lair").map(|(id, _)| id.clone()).unwrap();
        let from = w.roads_from(&lair)[0].clone();
        let c = w.characters.get_mut("edda").unwrap();
        c.place = from.clone();
        w.places.get_mut(&lair).unwrap().known.push("edda".into());
        assert!(w.route(&from, &lair, "edda").is_none(), "the way found, the door holds");
        for n in 1..=6 {
            w.characters.get_mut("edda").unwrap().inventory.insert(chart_item(n), 1);
        }
        assert!(w.route(&from, &lair, "edda").is_none(), "six pieces");
        w.characters.get_mut("edda").unwrap().inventory.insert(chart_item(7), 1);
        assert!(w.route(&from, &lair, "edda").is_some(), "all seven");
    }

    // Bug (session 1598): Roadman gave the wyrm all seven pieces; they sat in its pack and the
    // door shut on everyone. Pieces it is given lie on its hoard, and one who has stood in the lair
    // passes its door without them.
    #[test]
    fn a_given_chart_lies_on_the_hoard_and_the_way_is_remembered() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let id = w.characters.values().find(|c| is(c)).unwrap().id.clone();
        let lair = w.factions[&w.characters[&id].faction].home.clone();
        let from = w.roads_from(&lair)[0].clone();
        for n in 1..=7 {
            w.characters.get_mut(&id).unwrap().inventory.insert(chart_item(n), 1);
        }
        step(&mut w, &content, &mut log);
        let hoard = &w.factions[&w.characters[&id].faction].stockpile;
        assert!((1..=7).all(|n| hoard.get(&chart_item(n)) == Some(&1) && !w.characters[&id].inventory.contains_key(&chart_item(n))));
        let c = w.characters.get_mut("edda").unwrap();
        c.place = from.clone();
        assert!(w.route(&from, &lair, "edda").is_none(), "never there");
        let seen: Seen = serde_json::from_value(json!({"tick": 0, "ground": {}, "stock": {}})).unwrap();
        w.characters.get_mut("edda").unwrap().seen.insert(lair.clone(), seen);
        assert!(w.route(&from, &lair, "edda").is_some(), "stood there before");
    }

    // Rule: the circled people may pay its tribute from the treasury or pens, living beasts at
    // twice their worth, and no more than half its tenth (Nov 3 2026: none could pay at all).
    #[test]
    fn tribute_is_paid_from_the_treasury_and_pens() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let id = w.characters.values().find(|c| is(c)).unwrap().id.clone();
        let fid = w.characters["edda"].faction.clone();
        let home = w.factions[&fid].home.clone();
        w.characters.get_mut("edda").unwrap().place = home.clone();
        let f = w.factions.get_mut(&fid).unwrap();
        (f.treasury, f.stockpile) = (10_000, Bag::from([("cow".to_string(), 3)]));
        w.wyrm.strike = Some(Strike { people: fid.clone(), at: w.tick + 20, paid: 0, goods: 0 });
        let cows = Bag::from([("cow".to_string(), 3)]);
        pay(&mut w, &content, "edda", 0, &cows, &mut log).unwrap();
        let worth = 3 * content.items["cow"].value * FLESH;
        assert_eq!(tribute(&w, w.wyrm.strike.as_ref().unwrap()).0, worth);
        assert!(pay(&mut w, &content, "edda", 600, &Bag::new(), &mut log).is_err(), "more than half its tenth");
        let need = 500 - worth;
        // The option's {"coins": n, "items": {}} reaches pay with the coins in the bag (sessions 1127-1128).
        pay(&mut w, &content, "edda", 0, &Bag::from([("coins".to_string(), need)]), &mut log).unwrap();
        assert_eq!((w.factions[&fid].treasury, w.characters[&id].coins), (10_000 - need, need));
        // Bug (chat 138.1, session 1188): coins it gave away, the tribute itself back to the payers, came off what they had paid it.
        w.characters.get_mut(&id).unwrap().coins += 1000;
        w.characters.get_mut("edda").unwrap().place = w.characters[&id].place.clone();
        crate::actions::hand_over(&mut w, &content, &id, "edda", &Bag::from([("coins".to_string(), 1000 + need)]), &mut log).unwrap();
        assert_eq!(tribute(&w, w.wyrm.strike.as_ref().unwrap()).0, 500);
    }

    // Rule: the wyrm's price comes from its hoard, at most PRICE, one standing at a time (session 1553).
    #[test]
    fn the_wyrms_price_comes_from_its_hoard_one_at_a_time() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let id = w.characters.values().find(|c| is(c)).unwrap().id.clone();
        let own = w.characters[&id].faction.clone();
        w.factions.get_mut(&own).unwrap().treasury = 50_000;
        let bounty = |coins| crate::actions::Action::Bounty { target: "edda".into(), coins };
        assert!(crate::actions::begin(&mut w, &content, &id, bounty(PRICE + 1), "", &mut log).is_err());
        crate::actions::begin(&mut w, &content, &id, bounty(PRICE), "", &mut log).unwrap();
        assert_eq!((w.factions[&own].treasury, crate::actions::bounty_on(&w, "edda")), (50_000 - PRICE, PRICE));
        w.characters.get_mut(&id).unwrap().activity = None;
        assert!(crate::actions::begin(&mut w, &content, &id, bounty(500), "", &mut log).is_err(), "one at a time");
    }

    // Rule: a seal breaks only by its whole rite (place, things, hour, skill); a wrong rite spends
    // what was laid, warms the stones only at the right place, and bars its worker 3 days; the
    // breaker gets the chart piece and learns where the next riddle is carved.
    #[test]
    fn a_seal_breaks_only_by_its_whole_rite() {
        let (mut w, content) = world();
        let mut log = Log::default();
        birth(&mut w, &content, 1);
        birth(&mut w, &content, 2);
        w.wyrm.seals.truncate(1);
        let s = &mut w.wyrm.seals[0];
        (s.riddle, s.hour, s.items) = ("riddle".into(), Some(8), Bag::from([("bread".to_string(), 2)]));
        let (source, place) = (s.source.clone(), s.place.clone());
        let c = w.characters.get_mut("edda").unwrap();
        c.place = source;
        c.inventory.insert("bread".into(), 10);
        assert!(rite(&mut w, &content, "edda", &Bag::from([("bread".to_string(), 2)]), "", None, &mut log).is_err(), "unread");
        read_seal(&mut w, &content, "edda", &mut log).unwrap();
        // Right things and hour, wrong place: spent, cold, barred.
        w.tick = 24 * 10 + 9;
        rite(&mut w, &content, "edda", &Bag::from([("bread".to_string(), 2)]), "", None, &mut log).unwrap();
        assert_eq!(w.characters["edda"].inventory["bread"], 8);
        assert!(!w.wyrm.rites[0].warm && w.wyrm.seals[0].opened.is_none());
        w.characters.get_mut("edda").unwrap().place = place.clone();
        assert!(rite(&mut w, &content, "edda", &Bag::from([("bread".to_string(), 2)]), "", None, &mut log).is_err(), "barred");
        // Right place, wrong hour: warm, still held.
        w.tick += 3 * 24 + 6;
        // The hour one read is kept before anything is spent (the Pact's proposal, session 1161).
        assert!(rite(&mut w, &content, "edda", &Bag::from([("bread".to_string(), 2)]), "", Some(8), &mut log).is_err(), "outside the hour read");
        assert_eq!(w.characters["edda"].inventory["bread"], 8);
        rite(&mut w, &content, "edda", &Bag::from([("bread".to_string(), 2)]), "", None, &mut log).unwrap();
        assert!(w.wyrm.rites[1].warm && w.wyrm.seals[0].opened.is_none());
        // The whole rite breaks it.
        w.tick = 24 * 20 + 11;
        rite(&mut w, &content, "edda", &Bag::from([("bread".to_string(), 2)]), "words", Some(8), &mut log).unwrap();
        assert!(w.wyrm.seals[0].opened.is_some());
        assert_eq!(w.characters["edda"].inventory.get("wyrm_chart_1"), Some(&1));
        assert!(!knows(&w.characters["edda"], 1));
        assert!(w.characters["edda"].intel.iter().any(|i| i.about == "sealway:2"));
        assert_eq!(w.wyrm.seals.len(), 2);
    }

    // Rule: the seventh seal breaks only with one of another people awake beside its worker; the
    // whole chart shows the lair, its last carving names the bane, and a band bearing it may slay the
    // wyrm there for its hoard, renown and egg (the user, Nov 6 2026).
    #[test]
    fn the_seventh_seal_wants_two_peoples_and_the_wyrm_falls_in_its_lair() {
        let (mut w, content) = world();
        let mut log = Log::default();
        for n in 1..=7 {
            birth(&mut w, &content, n);
        }
        let mut s = w.wyrm.seals.pop().unwrap();
        assert_eq!((s.n, s.peoples), (7, 2));
        (s.riddle, s.items, s.hour, s.skill, s.witnesses) = ("riddle".into(), Bag::from([("bread".to_string(), 1)]), None, None, 1);
        let (source, place) = (s.source.clone(), s.place.clone());
        w.wyrm.seals = vec![s];
        let mine = w.characters["edda"].faction.clone();
        let kin = w.characters.values().find(|o| o.id != "edda" && o.faction == mine && !is(o)).unwrap().id.clone();
        let other = w.characters.values().find(|o| o.faction != mine && !is(o) && o.alive).unwrap().id.clone();
        let c = w.characters.get_mut("edda").unwrap();
        (c.place, c.asleep) = (source, false);
        c.inventory.insert("bread".into(), 5);
        read_seal(&mut w, &content, "edda", &mut log).unwrap();
        for o in w.characters.values_mut().filter(|o| o.place == place) {
            o.place = "greenwood".into();
        }
        for id in ["edda", &kin] {
            let o = w.characters.get_mut(id).unwrap();
            (o.place, o.asleep, o.activity) = (place.clone(), false, None);
        }
        w.tick = 24 * 10;
        rite(&mut w, &content, "edda", &Bag::from([("bread".to_string(), 1)]), "", None, &mut log).unwrap();
        assert!(w.wyrm.seals[0].opened.is_none(), "one people's hands");
        w.characters.get_mut(&kin).unwrap().place = "greenwood".into();
        let o = w.characters.get_mut(&other).unwrap();
        (o.place, o.asleep, o.activity) = (place.clone(), false, None);
        w.tick += 4 * 24;
        rite(&mut w, &content, "edda", &Bag::from([("bread".to_string(), 1)]), "", None, &mut log).unwrap();
        assert!(w.wyrm.seals[0].opened.is_some());
        // The whole chart: the way, the door, the carving.
        let id = w.characters.values().find(|c| is(c)).unwrap().id.clone();
        let lair = lair_of(&w).unwrap();
        assert!(!w.knows_way("edda", &lair));
        // The whole chart in a people's store said nothing of what it opens (session 1274).
        w.factions.get_mut(&mine).unwrap().stockpile = (1..=7).map(|n| (chart_item(n), 1)).collect();
        assert!(seals_line(&w, &w.characters["edda"]).contains("Your people hold all seven pieces"));
        // Another people's night never said what the pieces in that store open (session 1316).
        w.characters.get_mut("edda").unwrap().inventory.remove(&chart_item(7));
        assert!(seals_line(&w, &w.characters[&other]).contains("all seven lie in the store of"));
        // The Brotherhood held the whole chart in its store while its player bid it rob the wyrm
        // (sessions 1297-1299): setting off for the lair from home takes the chart up.
        let home = w.factions[&mine].home.clone();
        w.characters.get_mut("edda").unwrap().place = home;
        actions::begin(&mut w, &content, "edda", Action::Move { to: lair.clone(), carry: Bag::new() }, "", &mut log).unwrap();
        assert!(whole_chart(&w, "edda") && !w.factions[&mine].stockpile.contains_key(&chart_item(1)), "taken from the store");
        w.characters.get_mut("edda").unwrap().activity = None;
        w.factions.get_mut(&mine).unwrap().stockpile.clear();
        for n in 1..=7 {
            w.characters.get_mut("edda").unwrap().inventory.insert(chart_item(n), 1);
        }
        // Bob led the Pact's gathering on to the lair while Archeon, met with him, carried the chart
        // and the door turned them back (session 1562): the company's chart passes to its leader.
        chart_from_company(&mut w, &kin, &[kin.clone(), "edda".into(), other.clone()]);
        assert!(whole_chart(&w, &kin) && !whole_chart(&w, "edda"));
        chart_from_company(&mut w, "edda", &["edda".into(), kin.clone()]);
        assert!(whole_chart(&w, "edda"));
        assert!(seals_line(&w, &w.characters["edda"]).contains("the company that sets off with them"));
        assert!(w.knows_way("edda", &lair) && !sealed(&w, "edda", &lair));
        w.characters.get_mut("edda").unwrap().place = lair.clone();
        w.characters.get_mut(&id).unwrap().place = lair.clone();
        assert!(assail(&mut w, &content, "edda", &mut log).is_err(), "no bane known");
        read_bane(&mut w, &content, "edda", &mut log).unwrap();
        let b = w.wyrm.bane.clone().unwrap();
        // Session 1542: Roadman went in alone (24 of 3000) while nine of the Pact bore the bane at
        // home: the night names who bears it, and a band may be raised on the wyrm and joined.
        let k = w.characters.get_mut(&kin).unwrap();
        (k.asleep, k.activity, k.alive) = (false, None, true);
        k.inventory.insert(b.clone(), 1);
        assert!(seals_line(&w, &w.characters["edda"]).contains(&format!("Of your people {kin} bear it")));
        actions::begin(&mut w, &content, "edda", Action::Band { target: id.clone(), join: 0, rally: false, leave: false }, "", &mut log).unwrap();
        let bid = w.bands.last().unwrap().id;
        actions::begin(&mut w, &content, &kin, Action::Band { target: String::new(), join: bid, rally: false, leave: false }, "", &mut log).unwrap();
        assert!(crate::view::day_prompt(&w, &content, &w.characters["edda"], &[]).contains(&format!("of you {kin} bear it")));
        w.bands.clear();
        let hoard = 50_000;
        let wf = w.characters[&id].faction.clone();
        w.factions.get_mut(&wf).unwrap().treasury = hoard;
        let before = w.factions[&mine].treasury;
        let band: Vec<String> = w.characters.values().filter(|o| o.faction == mine && !is(o)).map(|o| o.id.clone()).collect();
        for _ in 0..200 {
            for d in &band {
                let o = w.characters.get_mut(d).unwrap();
                (o.place, o.asleep, o.activity, o.health, o.alive) = (lair.clone(), false, None, 100.0, true);
                o.inventory.insert(b.clone(), 1);
                o.skills.insert("blades".into(), 6400.0);
            }
            if !w.characters[&id].alive {
                break;
            }
            assail(&mut w, &content, "edda", &mut log).unwrap();
        }
        assert!(!w.characters[&id].alive);
        assert_eq!(w.factions[&mine].treasury, before + hoard);
        assert!(w.factions[&mine].glory.values().any(|g| *g == SLAYER_GLORY));
        assert!(band.iter().any(|d| w.characters[d].inventory.get(EGG).is_some()));
    }

    // Rule: with all seven seals broken it never wakes for raids (woken by a blow it flew off to
    // Isola Ardente and mended abroad, session 1630).
    #[test]
    fn all_seals_broken_it_sleeps_in_its_lair_for_good() {
        let (mut w, content) = world();
        let mut log = Log::default();
        for n in 1..=7 {
            birth(&mut w, &content, n);
        }
        for s in w.wyrm.seals.iter_mut() {
            s.opened = Some(("edda".into(), 0));
        }
        let id = w.characters.values().find(|c| is(c)).unwrap().id.clone();
        w.factions.get_mut(&w.characters[&id].faction.clone()).unwrap().treasury = 1000;
        w.wyrm.sleeps_until = w.tick;
        w.characters.get_mut(&id).unwrap().activity = None;
        assert!(step(&mut w, &content, &mut log).is_none());
        assert!(w.wyrm.sleeps_until > w.tick && w.wyrm.awake_until == 0 && w.wyrm.strike.is_none());
    }

    // Rule: a seal's riddle among one's findings is not pushed out by newer ones.
    #[test]
    fn a_riddle_is_not_pushed_out_of_findings() {
        let (mut w, content) = world();
        w.note("edda", Intel { tick: 0, about: "seal:1".into(), text: "riddle".into(), pacts: vec![], from: None, guard: None }, false, &content);
        for i in 0..20 {
            w.note("edda", Intel { tick: i, about: "x".into(), text: format!("news {i}"), pacts: vec![], from: None, guard: None }, false, &content);
        }
        assert!(knows(&w.characters["edda"], 1));
    }

    // Rule: the egg hatches only warm at its people's fire, burning charcoal each dawn; carried
    // about it stays an egg (Archeon carried it from the lair, session 1637).
    #[test]
    fn the_egg_hatches_after_warm_dawns_at_a_peoples_fire() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let fid = w.characters["edda"].faction.clone();
        let home = w.factions[&fid].home.clone();
        w.characters.get_mut("edda").unwrap().place = "nowhere".into();
        w.characters.get_mut("edda").unwrap().inventory.insert(EGG.into(), 1);
        w.factions.get_mut(&fid).unwrap().stockpile.insert("charcoal".into(), 100);
        let id = w.new_id();
        w.places.get_mut(&home).unwrap().buildings.push(Building { id, kind: "forge".into(), faction: Some(fid.clone()), ..Default::default() });
        warm_egg(&mut w, &content, &mut log);
        assert_eq!(w.wyrm.egg_warmth, 0, "carried away from home it stays cold");
        w.characters.get_mut("edda").unwrap().place = home.clone();
        assert!(egg_line(&w, &content, &w.characters["edda"]).contains("fire and charcoal are ready"));
        for _ in 0..HATCH {
            warm_egg(&mut w, &content, &mut log);
        }
        assert!(!w.characters["edda"].inventory.contains_key(EGG));
        assert_eq!(w.factions[&fid].stockpile["charcoal"], 100 - FIRE * HATCH);
        assert!(w.creatures.iter().any(|m| m.kind.contains("wyrmling") && m.place == home));
    }
}
