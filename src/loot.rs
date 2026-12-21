//! Rare finds and happenings: treasure maps foes drop open a guarded cache for a people to
//! dig up; raiders from outside (sea-wolves, risen cottars) fall on a home now and then; a
//! merchant fleet lies at a harbour for a few days paying wild prices. All of it in
//! content/loot.json (the user, Nov 17 2026: foes dropped nothing worth the fight, and the
//! valley wanted rare events that make stories worth reading after a night).

use crate::actions;
use crate::combat::capital;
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
    /// The people who read the map: they know where it lies, but whoever stands there first with
    /// its guards slain digs it up (a passer-by fought the guards and walked off with nothing).
    pub faction: String,
    pub loot: Bag,
    /// When the map was read: a cache left undug for RUMOUR hours is talked of in every people
    /// (0 for those read before, already long undug).
    #[serde(default)]
    pub read: u64,
}

/// 8 caches lay guarded and none was dug in 20 sessions (1870-1890): each was known only to the
/// people whose map it was, ~200 coins 5-10h off, and no rival raced them for it.
const RUMOUR: u64 = 240;

/// One knows of a cache by one's people's map, or once it has lain undug long enough to be talked of.
fn knows(world: &World, c: &Character, t: &Treasure) -> bool {
    t.faction == c.faction || world.tick >= t.read + RUMOUR
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Fleet {
    pub place: String,
    pub until: u64,
    /// What it still buys, and how many.
    pub wants: Bag,
    /// Coins it pays for one of each, or so many of `pays`.
    pub prices: Bag,
    /// The good it pays in instead of coin (FleetDef::pays).
    #[serde(default)]
    pub pays: String,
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
    #[serde(default)]
    pub name: String,
    /// What a pirate who beats its crew takes from its hold (coins among them), and how hard each
    /// sailor fights. Boarded once, won or not (the Brotherhood's pirate captain, Nov 19 2026:
    /// no sea wagon ever came by to take, so the path stood still).
    #[serde(default)]
    pub hold: Bag,
    #[serde(default)]
    pub guard: u32,
    #[serde(default)]
    pub boarded: bool,
    /// A fair come by road to an inn (FleetDef::road).
    #[serde(default)]
    pub road: bool,
    /// It buys what lies idle where it lies: from the store of the home it draws up at, through
    /// any of that people's folk standing there (FleetDef held).
    #[serde(default)]
    pub heap: bool,
}

impl Fleet {
    /// Its crew's strength against pirates.
    pub fn defence(&self) -> i32 {
        (self.crew * self.guard.max(1)) as i32
    }

    fn called(&self) -> &str {
        if self.name.is_empty() { "merchant fleet" } else { &self.name }
    }

    fn folk(&self) -> &str {
        if self.road { "fair-goers" } else { "sailors" }
    }

    /// "12 coins" or "12 fish": what it pays.
    fn paid(&self, content: &Content, n: u32) -> String {
        if self.pays.is_empty() { format!("{n} coins") } else { format!("{n} {}", content.item_name(&self.pays)) }
    }
}

/// A far lord's tourney: fought at `at` among all who stand at `place` awake and armed, with
/// blunted arms; the champion takes `purse` and `prize`. The valley lay at peace since the wyrm
/// fell (session 1637), the Pact trained a company for no fight, and folk of two peoples met at
/// one deal in 1,429 decisions (session 1700).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tourney {
    pub place: String,
    pub at: u64,
    pub purse: u32,
    pub prize: String,
    /// Who holds the field, and who has ridden in the lists (each enters once).
    #[serde(default)]
    pub champion: Option<String>,
    #[serde(default)]
    pub fought: Vec<String>,
    /// A masters' fair of this skill instead of lists of arms (entered at `floor`), called so.
    #[serde(default)]
    pub skill: String,
    #[serde(default)]
    pub floor: u32,
    #[serde(default)]
    pub called: String,
}

impl Tourney {
    /// Who may enter: the armed at lists, a hand of the skill at a fair. Only the armed rode
    /// the 7 tourneys of sessions 1890-1910 (5-13 a tourney), while the League's
    /// traders and the Library's scribes had no contest of their own to go to another's home for.
    fn enters(&self, c: &Character, content: &Content) -> bool {
        if self.skill.is_empty() { actions::wielded(c, content).0.is_some() } else { actions::skill_level(c, &self.skill) >= self.floor }
    }
    fn called(&self) -> String {
        if self.skill.is_empty() { "a far lord's lists".into() } else { format!("{} of {}", self.called, self.skill) }
    }
    fn come(&self) -> String {
        if self.skill.is_empty() { "awake with a weapon in hand".into() } else { format!("awake, {} {} or better", self.skill, self.floor) }
    }
}

/// The lists stand from noon so many hours, a champion holding the field against all who come: at
/// one noon hour they stood empty while Second-hand Mikey slept beside them, Nick passed 3h before
/// and Jack came 5h after (Eel-Garth, session 1720; 4 tourneys in 20 sessions, one walkover).
const LISTS_OPEN: u64 = 8;

/// Wounded of a far skirmish: `left` lie at `place` until `until`, when they die; one awake there
/// lifts one onto each litter they carry (`borne`), and at any infirmary each is tended and pays.
/// The Pact's course asked for a company practised at casualty recovery, and with no one to
/// recover, ten of its folk walked make-believe litter circuits round Bloodbriar (session 1712).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fallen {
    pub kind: String,
    pub place: String,
    pub left: u32,
    pub until: u64,
    pub pay: u32,
    #[serde(default)]
    pub borne: std::collections::BTreeMap<String, u32>,
    /// The foes holding the field guard this id (Creature.guards); 0: none.
    #[serde(default)]
    pub held: u64,
    /// How many died unborne, and who bore the others to which infirmary (place, bearers), told to
    /// those who still mean to come for them, till TOLD hours past their hour.
    #[serde(default)]
    pub died: u32,
    #[serde(default)]
    pub brought: std::collections::BTreeMap<String, Vec<String>>,
}

/// Two nights, to replan by.
const TOLD: u64 = 48;

/// Whether one's plan or a goal means to carry the wounded home from this place.
fn means_to_carry(world: &World, c: &Character, place: &str) -> bool {
    let name = world.place_name(place).to_lowercase();
    let words = |t: &str| t.to_lowercase().split(|x: char| !x.is_alphanumeric()).map(String::from).collect::<Vec<_>>();
    let named: Vec<String> = words(&name).into_iter().filter(|w| w.len() >= 5).collect();
    c.mind.goals.iter().map(|g| g.text.as_str()).chain([c.mind.plan.as_str()]).any(|t| {
        let t = words(t);
        t.iter().any(|w| named.contains(w)) && t.iter().any(|w| ["wounded", "litter", "litters", "infirmary", "carry", "rescue"].contains(&w.as_str()))
    })
}

/// A field with none left on it, to one who still means to go there and could know: standing there,
/// at the infirmary they were brought to, or past their hour. Jack Sparrow, sworn never to leave the
/// wounded, stood 16h at the Swarm-Elm with four litters after Iven had borne all three away, was told
/// nothing, and planned the next day to go back (session 2688).
fn emptied_line(world: &World, c: &Character, f: &Fallen, called: &str) -> String {
    let ward = f.brought.get(&c.place);
    if f.left > 0 || f.borne.contains_key(&c.id) || f.place != c.place && ward.is_none() && world.tick < f.until || !means_to_carry(world, c, &f.place) {
        return String::new();
    }
    let who = ward.map_or(String::new(), |v| format!(" {} bore them into the infirmary here.", v.iter().map(|b| if *b == c.id { "You".to_string() } else { world.char_name(b) }).collect::<Vec<_>>().join(" and ")));
    let fate = match f.died {
        n if n > 0 && f.place == c.place => format!("the last {n} died where they lay"),
        _ if f.place == c.place => "litters bore them off".to_string(),
        _ if world.tick >= f.until => format!("their hour passed on {}", clock(f.until)),
        _ => "none was left behind".to_string(),
    };
    format!("None of {called} lie at {} any more: {fate}.{who} There is no one there to carry: that part of your plan is over.\n", world.place_name(&f.place))
}

/// How many foes still hold the field over the wounded.
fn holding(world: &World, f: &Fallen) -> usize {
    if f.held == 0 { 0 } else { world.creatures.iter().filter(|m| m.guards == f.held).count() }
}

/// Litters one carries (each bears one of the wounded).
fn litters(c: &Character, content: &Content) -> u32 {
    c.inventory.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.bears > 0.0)).map(|(_, n)| *n).sum()
}

/// The wounded one lifts at once: one a litter, two for a drilled bearer.
fn lifts(world: &World, c: &Character, content: &Content) -> u32 {
    litters(c, content) * if c.drilled > world.tick { 2 } else { 1 }
}

/// Where the nearest of the far skirmish's wounded lie, for a drilled bearer.
pub fn wounded_near(world: &World, content: &Content, c: &Character) -> String {
    let near = world.fallen.iter().filter(|f| f.left > 0)
        .filter_map(|f| world.route(&c.place, &f.place, &c.id).map(|(h, _)| (h, f)))
        .min_by_key(|(h, _)| *h);
    let Some((h, f)) = near else { return "no wounded lie in the valley now: the next a far fight leaves are yours to carry".into() };
    let called = content.loot.fallen.iter().find(|d| d.id == f.kind).map_or("the wounded", |d| d.called.as_str());
    let far = if h == 0 { "here".to_string() } else { format!("{h}h from you") };
    let foes = match holding(world, f) {
        0 => String::new(),
        n => format!(", {n} foes holding the field"),
    };
    let take = if litters(c, content) > 0 { "carry your litters there" } else { "take litters there (none in your pack)" };
    format!("{} of {called} lie at {} ({far}) until {}{foes}: {take}", f.left, world.place_name(&f.place), clock(f.until))
}

/// A drilled bearer's own line: till when, and where the wounded lie.
pub fn drilled_line(world: &World, content: &Content, c: &Character) -> String {
    if c.drilled <= world.tick {
        return String::new();
    }
    format!("Drilled bearer till {}: each litter you carry lifts 2 of the wounded, and drilled folk at a wounded field fall on its guards together; {}.\n", clock(c.drilled), wounded_near(world, content, c))
}

/// The nearest infirmary standing and the hours there.
fn infirmary(world: &World, content: &Content, c: &Character) -> String {
    world.places.keys().filter(|p| world.station_level(p, "infirmary", content) > 0)
        .filter_map(|p| world.route(&c.place, p, &c.id).map(|(h, _)| (h, p)))
        .min()
        .map_or("none stands yet; any people may raise one".into(), |(h, p)| if h == 0 { "one stands here".to_string() } else { format!("nearest at {}, {h}h", world.place_name(p)) })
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
        // Thief-takers pay the coin they took to the peoples whose claims the preyed council refused, alike.
        let mut paid = String::new();
        if let (true, Some(prey), Some(&coins)) = (r.wanted, first.preys.as_ref(), took.get(COINS)) {
            let mut sworn: Vec<String> = world.wrongs.iter().filter(|w| &w.against == prey && w.until > 0 && world.factions.contains_key(&w.from)).map(|w| w.from.clone()).collect();
            sworn.sort();
            sworn.dedup();
            let each = coins / sworn.len().max(1) as u32;
            if each > 0 {
                for f in &sworn {
                    world.factions.get_mut(f).expect("checked").treasury += each;
                }
                bag_take(&mut took, COINS, each * sworn.len() as u32);
                let names: Vec<&str> = sworn.iter().map(|f| world.factions[f].name.as_str()).collect();
                paid = format!("; {each} coins of it each go to the treasuries of {} for what was stolen from them", names.join(", "));
            }
        }
        let took = if took.is_empty() { String::new() } else { format!(", taking {} with them", actions::bag_text_coins(content, &took)) } + &paid;
        let text = r.gone.replace("{name}", &content.wild[&r.kind].name).replace("{took}", &took);
        log.push(tick, "world_event", Some(&first.place), &[], text);
    }
    world.fleets.retain(|f| f.until > tick && !f.wants.is_empty());
    for r in &content.loot.raids {
        // Only raiders still in the valley bar a second band: the three lances left guarding the Free
        // Company's buried pay-chest at the Grey Moor (they never leave) kept the company itself out of
        // the valley from session 1899 on, some 80 sessions.
        if !rng.gen_bool(r.chance.clamp(0.0, 1.0)) || world.creatures.iter().any(|m| m.kind == r.kind && m.leaves > 0) {
            continue;
        }
        let mut homes: Vec<(String, String)> = peopled_homes(world).into_iter().filter(|(_, h)| !r.coast || coast(world, h)).collect();
        // A free company smells gold: it rides on a fat treasury, never a poor one, and first on one
        // whose wagons go to far stops unguarded. It rode only on the richest, the Brotherhood, whose
        // wagons go with 2 guards each, 7 times in 20 sessions, and was beaten off, while the Pact
        // (7,359 coins) and the Library sent theirs out bare (session 1782).
        if r.richest {
            let key = |f: &String| (world.factions[f].wagons.iter().any(|w| w.guards == 0 && w.heading.as_ref().is_some_and(|h| *h != world.factions[f].home)), world.factions[f].treasury);
            homes.retain(|(f, _)| world.factions[f].treasury >= r.richest_floor);
            let top = homes.iter().map(|(f, _)| key(f)).max();
            homes.retain(|(f, _)| Some(key(f)) == top);
        }
        // Thief-takers come for the people owing most in claims its council refused: four peoples held
        // grievances of some 25,000 coins against the Brotherhood and none raided (session 2042).
        if r.wanted {
            let owed = |f: &String| world.wrongs.iter().filter(|w| &w.against == f && w.until > 0).map(|w| w.coins).sum::<u32>();
            let top = homes.iter().map(|(f, _)| owed(f)).max().unwrap_or(0);
            homes.retain(|(f, _)| top > 0 && owed(f) == top);
        }
        let Some((fid, home)) = homes.choose(&mut rng).cloned() else { continue };
        let n = between(&mut rng, r.count);
        // On the shore or in the fields below the home all day, falling on it at dusk. This runs at
        // the day's 00:00 (sim.rs daily), not at DAWN_HOUR: the Free Company fell on Spice Isle at
        // 14:00 "after dark" (session 1717).
        let dusk = 20;
        // A company of the roads rides out from below the home to where its wagons call.
        let (heading, preys) = if r.roads { (None, Some(fid.clone())) } else { (Some(home.clone()), None) };
        // A company of the roads sails no lanes: set down on an island home it sat its days there, no
        // wagon stop nor folk at work in reach; the duke's thief-takers came on Spice Isle three times
        // so and never struck (sessions 2042-2062). It lands on a shore across a lane that has roads.
        let ashore = |p: &String| world.roads_from(p).iter().any(|n| !world.is_lane(p, n));
        let shores: Vec<String> = world.roads_from(&home).into_iter().filter(|p| ashore(p) && !world.factions.values().any(|f| &f.home == p)).collect();
        let start = if r.roads && !ashore(&home) { shores.choose(&mut rng).cloned().unwrap_or(home.clone()) } else { home.clone() };
        for _ in 0..n {
            let id = world.new_id();
            world.creatures.push(Creature { busy_until: tick + if r.roads { 0 } else { dusk }, heading: heading.clone(), leaves: tick + r.stays_days * 24, preys: preys.clone(), ..Creature::new(id, &r.kind, None, &start) });
        }
        let text = r.news.replace("{n}", &n.to_string()).replace("{name}", &content.wild[&r.kind].name).replace("{home}", &world.place_name(&home)).replace("{shore}", &world.place_name(&start)).replace("{days}", &r.stays_days.to_string());
        log.push_data(tick, "world_event", Some(&home), &[], text, serde_json::json!({"news_for": fid}));
    }
    // Drawn in a new order each day: in list order the last, the far synod, came never in 17
    // sessions (2102-2119) while the five before it came 25 times, its censer held by nobody.
    let mut kinds: Vec<_> = content.loot.tourneys.iter().collect();
    kinds.shuffle(&mut rng);
    for d in kinds {
        if !world.tourneys.is_empty() || !rng.gen_bool(d.chance.clamp(0.0, 1.0)) {
            continue;
        }
        // At a home, by lot as many folk stand at each, its own armed folk riding and others coming as
        // guests: at the fairest ground between the homes the heralds waited by empty lists three times
        // running (Bee-Oaks twice, Split Crag; sessions 1803-1817) while the Pact's armed folk stood 2h
        // off at their crafts, and the tourneys that drew riders stood at or by a home.
        // A fair goes to a home by lot as many of its own people may enter it, of a skill someone holds:
        // drawn by folk standing at home alone, 5 of 9 contests in sessions 2058-2078 stood empty, a
        // smiths' and a sailors' fair at the Library's Athenaeum, weaving and forgery at the League's
        // Isola, hunting at Bloodbriar, while the Pact's smiths and the League's sailors were far off.
        let skills: Vec<&String> = d.skills.iter().filter(|s| world.characters.values().any(|c| c.alive && actions::skill_level(c, s) >= d.floor)).collect();
        let skill = if d.skills.is_empty() { String::new() } else { match skills.choose(&mut rng) { Some(s) => s.to_string(), None => continue } };
        // Noon two days on (the day's 00:00 now): at 06:00 the lists stood among sleepers, two of three empty.
        let at = tick + SIGHTED + 12;
        let purse = between(&mut rng, d.purse);
        let mut t = Tourney { place: String::new(), at, purse, prize: d.prize.clone(), champion: None, fought: vec![], skill, floor: d.floor, called: d.called.clone() };
        let homes: Vec<(String, usize)> = peopled_homes(world).into_iter()
            .map(|(f, h)| { let n = world.characters.values().filter(|c| c.alive && c.faction == f && t.enters(c, content)).count(); (h, n) }).collect();
        let Ok((place, _)) = homes.choose_weighted(&mut rng, |(_, n)| *n).cloned() else { continue };
        let text = d.news.replace("{place}", &world.place_name(&place)).replace("{when}", &lists_time(at)).replace("{purse}", &purse.to_string()).replace("{prize}", &content.item_name(&d.prize)).replace("{skill}", &t.skill).replace("{floor}", &d.floor.to_string());
        log.push(tick, "world_event", Some(&place), &[], text);
        t.place = place;
        world.tourneys.push(t);
    }
    // Drawn in a new order each day, as the fairs are: in list order the last two, the jeweller's
    // divers and the college's grave-readers, came once and never in sessions 2270-2282 while the
    // embassy, delvers and star-readers before them came some 50 times; no ear-horn was ever held.
    let mut kinds: Vec<_> = content.loot.fallen.iter().collect();
    kinds.shuffle(&mut rng);
    for d in kinds {
        if world.fallen.iter().any(|f| f.left > 0) || !rng.gen_bool(d.chance.clamp(0.0, 1.0)) {
            continue;
        }
        // Somewhere near fair to every home, wild things or not: the skirmish was not fought for the valley's sake.
        let Some(place) = fair_place(world, &mut rng, 12, &d.kinds) else { continue };
        let (n, pay, until) = (between(&mut rng, d.men), between(&mut rng, d.pay), tick + d.days * 24);
        // The reavers who cut them down hold the field: the Pact drilled "combat and casualty recovery"
        // with litters round its yard for 100 sessions while every real carry was a walk (session 1798).
        let (mut held, mut foes) = (0, 0);
        if let Some((kind, count)) = d.foes.as_ref().filter(|(k, _)| content.wild.contains_key(k)) {
            (held, foes) = (world.new_id(), between(&mut rng, *count));
            for _ in 0..foes {
                let id = world.new_id();
                world.creatures.push(Creature { guards: held, leaves: until, ..Creature::new(id, kind, None, &place) });
            }
        }
        let text = d.news.replace("{n}", &n.to_string()).replace("{place}", &world.place_name(&place)).replace("{when}", &clock(until)).replace("{pay}", &pay.to_string()).replace("{gives}", &content.item_name(&d.gives)).replace("{foes}", &foes.to_string());
        log.push(tick, "world_event", Some(&place), &[], text);
        world.fallen.push(Fallen { kind: d.id.clone(), place, left: n, until, pay, borne: Default::default(), held, died: 0, brought: Default::default() });
    }
    let ports: Vec<String> = peopled_homes(world).into_iter().map(|(_, h)| h).filter(|h| coast(world, h)).collect();
    let gates: u32 = ports.iter().map(|h| berths(world, content, h)).sum();
    let homes: Vec<&String> = world.factions.values().map(|f| &f.home).collect();
    let mut coves: Vec<String> = world.lanes.iter().flat_map(|(a, b)| [a, b]).filter(|p| !homes.contains(p) && world.places.get(*p).is_some_and(|x| !x.hidden)).cloned().collect();
    coves.sort();
    coves.dedup();
    // Rolled in a fresh order each dawn: in file order, with one fleet in the valley at a time and
    // a scour-gate's berths raising every chance, the first kinds took every free dawn, and the
    // physicians', pilgrims' and scholars' ships (the last three) never once came (sessions 1726-1750).
    let mut kinds: Vec<_> = content.loot.fleets.iter().collect();
    kinds.shuffle(&mut rng);
    // One at a time on each way in (the road, a cove, a harbour), not one in the whole valley: the
    // sea's kinds took nearly every free dawn, and in sessions 1882-1922 the wayfarers' fair came
    // once, the far lord's marshal (1906) and the fence's galley (1914) never.
    // By road, one at a time at each place: twelve fairs shared one road, near always taken, and the
    // ore-wains (wake 2122) never came in 20 sessions while 1,613 iron ore waited at Bloodbriar.
    // By sea, one at a time at each home port, not one for all: a harbour fleet lay 7 days at Isola,
    // the only port with berths, and the war, jewel, whaling, plague and settlers' fleets never came
    // in 20 sessions (2134-2154) while the Athenaeum's and Spice Isle's quays stood empty.
    for d in kinds {
        let lying = |p: &String| world.fleets.iter().any(|f| !f.road && &f.place == p);
        let busy = !d.road && d.cove && coves.iter().any(|p| lying(p));
        if busy || !rng.gen_bool((d.chance * (1 + gates) as f64).clamp(0.0, 1.0)) {
            continue;
        }
        let stands = |p: &String| world.places[p].buildings.iter().any(|b| b.level > 0 && d.seeks.contains(&b.kind));
        let free: Vec<&String> = ports.iter().filter(|h| !lying(h)).collect();
        let sought: Vec<&String> = free.iter().copied().filter(|h| stands(h)).collect();
        let most = free.iter().map(|h| berths(world, content, h)).max().unwrap_or(0);
        let harbours: Vec<&String> = free.iter().copied().filter(|h| berths(world, content, h) == most).collect();
        // A fair by road goes to any open place with an inn: the Brotherhood's revels at the Stair's
        // 13 inns drew 1-4 listeners, mostly brothers (chat note 61.1), and every fleet put in at Isola.
        // A people's home is open to the far road though its own roads are hidden: Bloodbriar's 9
        // barracks and 8 foundries and Spice Isle's 232 swords and 300 broken pieces drew no buyer
        // by road in 20 sessions, all of them going to Isola, the Athenaeum and Ashford (session 2094).
        let open = |p: &String| homes.contains(&p) || world.places.get(p).is_some_and(|x| !x.hidden);
        let inns: Vec<&String> = world.places.keys().filter(|p| open(p) && stands(p)).collect();
        // A buyer of what lies idle comes to the store it lies in, by its heap: the tinkers sought a
        // forge, drew up at Isola's and the Athenaeum's 3 times in 20 sessions and bought once, while
        // 336 broken pieces (69 swords, 22 longbows) lay in the Brotherhood's store at Spice Isle (2082).
        let heap = |f: &&crate::state::Faction| d.wants.iter().map(|k| f.stockpile.get(k).copied().unwrap_or(0)).sum::<u32>();
        // By sea too, at a free home port: the jewel carracks, war-galleys, settlers' cogs and herring
        // busses put in 2-3 times each in sessions 2138-2158 and bought nothing, while the
        // Brotherhood's store held 216 pearls, 183 garnets, 154 whalebone and 273 swords (wake 2158).
        let heaps: Vec<_> = world.factions.values().filter(|f| d.held && heap(f) > 0 && if d.road { open(&f.home) } else { !d.cove && free.contains(&&f.home) }).collect();
        let store = heaps.choose_weighted(&mut rng, heap).ok().copied();
        let Some(place) = (if let Some(f) = store { Some(&f.home) } else if d.road { inns.choose(&mut rng).copied() } else if d.cove { coves.choose(&mut rng) } else if !sought.is_empty() { sought.choose(&mut rng).copied() } else { harbours.choose(&mut rng).copied() }).cloned() else { continue };
        if d.road && world.fleets.iter().any(|f| f.road && f.place == place) {
            continue;
        }
        let best = if d.cove || d.road { 0 } else { berths(world, content, &place) };
        let mut pool: Vec<&String> = d.wants.iter().filter(|k| content.items.contains_key(*k)).collect();
        pool.shuffle(&mut rng);
        // One want at least is a good the valley holds (3 or more in packs and stores): the
        // book-galley drew an astrolabe, codices and a black grimoire while the valley held 1, 1 and
        // none, and its 30 cipher wheels inland, and bought nothing (session 1754).
        let held = |k: &String| world.characters.values().filter_map(|c| c.inventory.get(k)).chain(world.factions.values().filter_map(|f| f.stockpile.get(k))).sum::<u32>() >= if d.held { 1 } else { 3 };
        // A fence asks after treasures the valley holds: Adanneon cried 4 stolen ones at his Ashford
        // stall for 320-900 coins and carried 15 more, and no market or buyer took one (session 1914).
        // A buyer drawn by a store's heap asks for what that store holds.
        if d.held {
            pool.retain(|k| store.map_or(held(k), |f| f.stockpile.get(*k).is_some_and(|n| *n > 0)));
            if pool.is_empty() {
                continue;
            }
        }
        if let Some(i) = pool.iter().position(|k| held(k)) {
            pool.swap(0, i);
        }
        let (mut wants, mut prices) = (Bag::new(), Bag::new());
        let unit = content.items.get(&d.pays).map_or(1, |i| i.value.max(1));
        for k in pool.into_iter().take(d.pick) {
            wants.insert(k.clone(), between(&mut rng, d.most));
            prices.insert(k.clone(), (content.items[k].value.max(1) * between(&mut rng, d.times)).div_ceil(unit));
        }
        let comes = tick + SIGHTED;
        let until = comes + (d.stays_days + best as u64) * 24;
        let crew = between(&mut rng, d.crew);
        let ashore = crew * d.shore_pay;
        let pays = if content.items.contains_key(&d.pays) { d.pays.clone() } else { String::new() };
        let shown = Fleet { wants: wants.clone(), prices: prices.clone(), pays: pays.clone(), ..Default::default() };
        let mut text = d.news.replace("{place}", &world.place_name(&place)).replace("{comes}", &clock(comes)).replace("{until}", &clock(until)).replace("{wants}", &wants_text(content, &shown));
        if ashore > 0 {
            let _ = write!(text, " {crew} of its {} will come with {ashore} coins to spend on shows, dice and drink.", if d.road { "fair-goers" } else { "sailors" });
        }
        log.push(tick, "world_event", Some(&place), &[], text);
        let hold = d.hold.iter().map(|(k, r)| (k.clone(), between(&mut rng, *r))).filter(|(_, n)| *n > 0).collect();
        world.fleets.push(Fleet { place, until, wants, prices, pays, comes, crew, ashore, name: d.name.clone(), hold, guard: d.guard, boarded: false, road: d.road, heap: d.held });
    }
}

/// A place where the farthest home is nearest, or within `slack` hours of it: at no home, no
/// hidden place (the far skirmish's wounded).
fn fair_place(world: &World, rng: &mut impl Rng, slack: u64, kinds: &[String]) -> Option<String> {
    let homes = peopled_homes(world);
    let ways: Vec<_> = homes.iter().map(|(f, h)| world.distances(h, f)).collect();
    let free = |p: &String| !homes.iter().any(|(_, h)| h == p) && !world.places[p].hidden
        && (kinds.is_empty() || kinds.contains(&world.places[p].kind));
    let far = |p: &String| ways.iter().map(|w| w.get(p).copied().unwrap_or(u64::MAX)).max().unwrap_or(u64::MAX);
    let best = world.places.keys().filter(|p| free(p)).map(far).min().filter(|h| *h < u64::MAX)?;
    let fair: Vec<&String> = world.places.keys().filter(|p| free(p) && far(p) <= best + slack).collect();
    fair.choose(rng).map(|p| (*p).clone())
}

/// A bout with blunted arms, blows struck as in a fight, until one has taken half their health;
/// none of it stays. True if `a` wins.
fn bout(world: &World, content: &Content, a: &str, b: &str, rng: &mut impl Rng) -> bool {
    let mut f = [crate::combat::person(&world.characters[a], content, 0, "", "spare"), crate::combat::person(&world.characters[b], content, 1, "", "spare")];
    let start = [f[0].hp.max(1.0), f[1].hp.max(1.0)];
    let first = rng.gen_range(0..2);
    for _ in 0..30 {
        for s in [first, 1 - first] {
            let (atk, def) = (&f[s], &f[1 - s]);
            if rng.gen_range(1..=20) + atk.hit < def.ac {
                continue;
            }
            let harm = (0..atk.dice.0).map(|_| rng.gen_range(1..=atk.dice.1.max(1)) as i32).sum::<i32>() + atk.bonus;
            f[1 - s].hp -= harm.max(1) as f32;
            if f[1 - s].hp < start[1 - s] / 2.0 {
                return s == 0;
            }
        }
    }
    f[0].hp / start[0] >= f[1].hp / start[1]
}

fn lists_time(at: u64) -> String {
    format!("{} till {:02}:00", clock(at), (at + LISTS_OPEN) % 24)
}

/// An hour of open lists: who has come, awake with a weapon in hand, fights pair by pair with the
/// champion if he is there (one away yields the field), winners on; every bout teaches the weapon's
/// skill. At the close the champion takes the purse.
fn joust(world: &mut World, content: &Content, t: &mut Tourney, log: &mut Log) {
    let mut rng = rand::thread_rng();
    let tick = world.tick;
    let place = world.place_name(&t.place);
    let come: Vec<String> = world.characters.values().filter(|c| awake_here(c, &t.place) && !crate::wyrm::is(c) && !t.fought.contains(&c.id) && t.enters(c, content)).map(|c| c.id.clone()).collect();
    let lists = format!("The {} at {place}", t.called()).replace("The a ", "The ");
    if !come.is_empty() {
        let mut left = come.clone();
        left.shuffle(&mut rng);
        if let Some(ch) = t.champion.clone().filter(|ch| awake_here(&world.characters[ch], &t.place)) {
            left.insert(0, ch);
        }
        let all = left.clone();
        let mut bouts = vec![];
        while left.len() > 1 {
            let mut next = vec![];
            for pair in left.chunks(2) {
                let [a, b] = pair else { next.push(pair[0].clone()); continue };
                let first = if t.skill.is_empty() { bout(world, content, a, b, &mut rng) } else {
                    let roll = |cid: &str, rng: &mut rand::rngs::ThreadRng| actions::skill_level(&world.characters[cid], &t.skill) + rng.gen_range(1..=20);
                    roll(a, &mut rng) >= roll(b, &mut rng)
                };
                let (win, lose) = if first { (a, b) } else { (b, a) };
                bouts.push(format!("{} beats {}", world.char_name(win), world.char_name(lose)));
                next.push(win.clone());
            }
            left = next;
        }
        for cid in &all {
            let c = world.characters.get_mut(cid).unwrap();
            let arm = if t.skill.is_empty() { actions::wielded(c, content).0.map(|k| content.items[k].arm.clone()) } else { Some(t.skill.clone()) };
            if let Some(arm) = arm.filter(|a| !a.is_empty()) {
                actions::practice(tick, c, &arm, 2.0);
            }
        }
        t.fought.extend(come);
        t.champion = Some(left[0].clone());
        let fights = if bouts.is_empty() { "the only one come to it".to_string() } else { bouts.join(", ") };
        let text = format!("{lists}: {fights}. {} holds the field till {:02}:00 against all who come.", world.char_name(&left[0]), (t.at + LISTS_OPEN) % 24);
        log.push(tick, "world_event", Some(&t.place), &all.iter().map(|s| s.as_str()).collect::<Vec<_>>(), text);
    }
    if tick + 1 < t.at + LISTS_OPEN {
        return;
    }
    let Some(c) = t.champion.as_ref().and_then(|ch| world.characters.get_mut(ch)).filter(|c| c.alive) else {
        log.push(tick, "world_event", Some(&t.place), &[], format!("{lists} stands empty till dusk: no one has come {}, and its purse goes home.", t.come()));
        return;
    };
    c.coins += t.purse;
    bag_add(&mut c.inventory, &t.prize, 1);
    let people = world.factions.get(&c.faction).map_or(String::new(), |f| format!(" of {}", f.name));
    let text = format!("{lists} closes, {} having come to it: {}{people} is champion and takes the purse of {} coins and {}.", t.fought.len(), c.name, t.purse, content.item_name(&t.prize));
    let actors: Vec<&str> = t.fought.iter().map(|s| s.as_str()).collect();
    log.push(tick, "world_event", Some(&t.place), &actors, text);
}

/// Scour-gate berths standing at a harbour, a level each counting.
fn berths(world: &World, content: &Content, place: &str) -> u32 {
    world.places.get(place).map_or(0, |p| p.buildings.iter().map(|b| content.buildings.get(&b.kind).map_or(0, |d| d.berths) * b.level).sum())
}

/// The people whose scour-gate stands at a harbour, who take its dues.
fn gate_people(world: &World, content: &Content, place: &str) -> Option<String> {
    world.places.get(place)?.buildings.iter().find(|b| content.buildings.get(&b.kind).is_some_and(|d| d.berths > 0)).and_then(|b| b.faction.clone())
}

fn wants_text(content: &Content, f: &Fleet) -> String {
    let unit = if f.pays.is_empty() { "c".to_string() } else { format!(" {}", content.item_name(&f.pays)) };
    f.wants.iter().map(|(k, n)| format!("{}{unit} a {} (up to {n})", f.prices[k], content.item_name(k))).collect::<Vec<_>>().join(", ")
}

/// A map held at dawn, in a pack or a people's store, is read: its cache is laid down with its
/// guards about it, for the first who stands there with its guards slain to dig up.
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
        let text = format!("A {} in {who} is read at dawn: it shows {} at {}, {} standing over it. The first who stands there with its guards slain digs it up, of whatever people.", content.item_name(&k), def.name, world.place_name(&place), guards_text(&kinds));
        let actors: Vec<&str> = reader.iter().map(|s| s.as_str()).collect();
        log.push_data(world.tick, "treasure", Some(&place), &actors, text, serde_json::json!({"news_for": fid, "chart_item": k}));
        world.treasures.push(Treasure { id, cache, place, faction: fid, loot, read: world.tick });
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
    seen.into_iter().map(|(k, n)| if n == 1 { crate::combat::a(&k) } else { format!("{n} {}", crate::combat::many(&k)) }).collect::<Vec<_>>().join(" and ")
}

/// A guard holds its cache only while it stands there: one led off elsewhere was still counted, and
/// the day told folk at Hartsfell Downs to slay a reaver that stood at St. Aud's Tithe Barn (session 1867).
fn guarding(m: &Creature, t: &Treasure) -> bool {
    m.guards == t.id && m.place == t.place
}

fn guards_of(world: &World, content: &Content, t: &Treasure) -> Vec<String> {
    world.creatures.iter().filter(|m| guarding(m, t)).map(|m| content.wild.get(&m.kind).map_or(m.kind.clone(), |d| d.name.clone())).collect()
}

/// Each hour: a cache whose guards are slain is dug up by whoever stands there awake, the map's
/// people first,
/// and a fleet buys what it wants from the packs of those at its harbour.
pub fn hour(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    let mut dug = vec![];
    for (i, t) in world.treasures.iter().enumerate() {
        if world.creatures.iter().any(|m| guarding(m, t)) {
            continue;
        }
        let here = || world.characters.values().filter(|c| awake_here(c, &t.place));
        if let Some(c) = here().find(|c| c.faction == t.faction).or_else(|| here().next()) {
            dug.push((i, c.id.clone()));
        }
    }
    for (i, cid) in dug.into_iter().rev() {
        let t = world.treasures.remove(i);
        // Guards that strayed from it guard nothing now, and roam again.
        for m in world.creatures.iter_mut().filter(|m| m.guards == t.id) {
            m.guards = 0;
        }
        let c = world.characters.get_mut(&cid).unwrap();
        for (k, v) in &t.loot {
            if k == COINS { c.coins += v } else { bag_add(&mut c.inventory, k, *v) }
        }
        let (rival, faction, cname) = (c.faction != t.faction, c.faction.clone(), c.name.clone());
        let name = content.loot.caches.get(&t.cache).map_or("a cache", |d| d.name.as_str());
        let mut text = format!("{} digs up {name} at {}, the map's guards slain: {}.", world.char_name(&cid), world.place_name(&t.place), actions::bag_text_coins(content, &t.loot));
        if rival {
            let of = world.factions.get(&faction).map_or("no people".into(), |f| f.name.clone());
            text = format!("{text} It was {}'s map; {} of {of} got there first.", world.factions[&t.faction].name, cname);
        }
        log.push_data(tick, "dug", Some(&t.place), &[&cid], text, serde_json::json!({"news_for": t.faction, "rival": rival}));
    }
    for fi in 0..world.fleets.len() {
        if world.fleets[fi].comes > tick {
            continue;
        }
        let place = world.fleets[fi].place.clone();
        if board(world, content, fi, log) {
            continue;
        }
        let gate = gate_people(world, content, &place);
        // A master's work sells as its kind, at its worth over the kind's: Adanneon carried three
        // masterwork builder's treatises (treatise_building@...) that the book-galley never bought.
        let kind = |i: &String| i.split('@').next().unwrap_or(i).to_string();
        let sellers: Vec<String> = world.characters.values().filter(|c| awake_here(c, &place) && c.inventory.iter().any(|(i, n)| *n > 0 && world.fleets[fi].wants.contains_key(&kind(i)))).map(|c| c.id.clone()).collect();
        for cid in sellers {
            let f = &mut world.fleets[fi];
            let c = world.characters.get_mut(&cid).unwrap();
            let mut sold = Bag::new();
            let mut paid = 0;
            let held: Vec<(String, u32)> = c.inventory.iter().filter(|(i, n)| **n > 0 && f.wants.contains_key(&kind(i))).map(|(i, n)| (i.clone(), *n)).collect();
            for (i, have) in held {
                let k = kind(&i);
                let left = f.wants.get_mut(&k).unwrap();
                let n = have.min(*left);
                if n == 0 {
                    continue;
                }
                let worth = |id: &str| content.items.get(id).map_or(1, |d| d.value.max(1));
                bag_take(&mut c.inventory, &i, n);
                *left -= n;
                paid += n * f.prices[&k] * (worth(&i) / worth(&k)).max(1);
                bag_add(&mut sold, &i, n);
            }
            f.wants.retain(|_, n| *n > 0);
            // Those who came for goods an earlier seller this hour already filled sell nothing.
            if sold.is_empty() {
                continue;
            }
            let due = match &gate { Some(g) if *g != c.faction => paid / 10, _ => 0 };
            // The herring fleet pays in the catch it cannot cure (the League's lighthouse ate every
            // fish and the busses, paying coin, bought nothing in 30 sessions).
            if f.pays.is_empty() { c.coins += paid - due } else { bag_add(&mut c.inventory, &f.pays, paid - due) }
            let mut text = format!("{} sells the {} at {} {} for {}.", c.name, f.called(), world.places[&place].name, content.bag_text(&sold), f.paid(content, paid));
            let worth = if f.pays.is_empty() { paid } else { paid * content.items.get(&f.pays).map_or(1, |i| i.value) };
            if let Some(g) = gate.as_ref().filter(|_| due > 0) {
                let p = world.factions.get_mut(g).unwrap();
                if f.pays.is_empty() { p.treasury += due } else { bag_add(&mut p.stockpile, &f.pays, due) }
                text = format!("{text} {due} of it are the scour-gate's dues to {}.", world.factions[g].name);
            }
            log.push_data(tick, "fleet", Some(&place), &[&cid], text, serde_json::json!({"coins": worth, "sold": sold}));
        }
        // The tinkers buy the heap where it lies: they drew up before the Brotherhood's store at
        // Spice Isle while Adanneon stood there, and bought nothing in 20 sessions, as no one carried
        // its 300 broken pieces out to them in a pack (session 2098).
        let home = world.factions.iter().find(|(_, p)| p.home == place).map(|(k, _)| k.clone());
        let by = home.as_ref().and_then(|h| world.characters.values().find(|c| awake_here(c, &place) && c.faction == *h)).map(|c| c.id.clone());
        if let (true, Some(h), Some(cid)) = (world.fleets[fi].heap, home, by) {
            let (who, at) = (world.char_name(&cid), world.place_name(&place));
            let (f, p) = (&mut world.fleets[fi], world.factions.get_mut(&h).unwrap());
            let (mut sold, mut paid) = (Bag::new(), 0);
            for (k, left) in f.wants.iter_mut() {
                let n = p.stockpile.get(k).copied().unwrap_or(0).min(*left);
                if n > 0 {
                    bag_take(&mut p.stockpile, k, n);
                    bag_add(&mut sold, k, n);
                    *left -= n;
                    paid += n * f.prices[k];
                }
            }
            f.wants.retain(|_, n| *n > 0);
            if !sold.is_empty() {
                if f.pays.is_empty() { p.treasury += paid } else { bag_add(&mut p.stockpile, &f.pays, paid) }
                let text = format!("{who} sells the {} at {at} {} out of {}'s store for {}, to its treasury.", f.called(), content.bag_text(&sold), p.name, f.paid(content, paid));
                let worth = if f.pays.is_empty() { paid } else { paid * content.items.get(&f.pays).map_or(1, |i| i.value) };
                log.push_data(tick, "fleet", Some(&place), &[&cid], text, serde_json::json!({"coins": worth}));
            }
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
            let text = format!("{} sells the {}'s {} at {} {} for {paid} coins.", c.name, f.called(), f.folk(), world.places[&place].name, content.bag_text(&sold));
            log.push_data(tick, "fleet", Some(&place), &[&cid], text, serde_json::json!({"coins": paid}));
        }
    }
    world.fleets.retain(|f| !f.wants.is_empty());
    for i in 0..world.tourneys.len() {
        if world.tourneys[i].at <= tick {
            let mut t = world.tourneys[i].clone();
            joust(world, content, &mut t, log);
            world.tourneys[i] = t;
        }
    }
    world.tourneys.retain(|t| tick + 1 < t.at + LISTS_OPEN);
    for fi in 0..world.fallen.len() {
        rescue(world, content, fi, log);
    }
    world.fallen.retain(|f| f.left > 0 || !f.borne.is_empty() || tick < f.until + TOLD);
}

/// An hour of the far skirmish's wounded: lifted onto litters where they lie, tended and paid
/// for at an infirmary, dead if unborne at their hour or if their bearer falls.
fn rescue(world: &mut World, content: &Content, fi: usize, log: &mut Log) {
    let tick = world.tick;
    let Some(d) = content.loot.fallen.iter().find(|d| d.id == world.fallen[fi].kind) else { return };
    let place = world.fallen[fi].place.clone();
    if world.fallen[fi].left > 0 && holding(world, &world.fallen[fi]) > 0 {
        drilled_charge(world, content, fi, log);
    }
    let here: Vec<String> = world.characters.values().filter(|c| awake_here(c, &place) && !crate::wyrm::is(c)).map(|c| c.id.clone()).collect();
    let here = if holding(world, &world.fallen[fi]) > 0 { vec![] } else { here };
    for cid in here {
        let can = lifts(world, &world.characters[&cid], content);
        let f = &mut world.fallen[fi];
        let n = can.saturating_sub(f.borne.get(&cid).copied().unwrap_or(0)).min(f.left);
        if n == 0 {
            continue;
        }
        f.left -= n;
        *f.borne.entry(cid.clone()).or_default() += n;
        let left = if f.left == 0 { "none is left lying there".to_string() } else { format!("{} still lie there", f.left) };
        log.push(tick, "rescue", Some(&place), &[&cid], format!("{} lifts {n} of {} onto a litter at {}; {left}.", world.char_name(&cid), d.called, world.place_name(&place)));
    }
    if world.fallen[fi].left > 0 && world.fallen[fi].until <= tick {
        world.fallen[fi].died = std::mem::take(&mut world.fallen[fi].left);
        log.push(tick, "world_event", Some(&place), &[], d.gone.replace("{place}", &world.place_name(&place)));
    }
    let borne: Vec<(String, u32)> = world.fallen[fi].borne.iter().map(|(k, v)| (k.clone(), *v)).collect();
    for (cid, n) in borne {
        let c = &world.characters[&cid];
        if c.alive && (actions::travelling(c) || world.station_level(&c.place, "infirmary", content) == 0) {
            continue;
        }
        world.fallen[fi].borne.remove(&cid);
        if !c.alive {
            continue;
        }
        let bearers = world.fallen[fi].brought.entry(c.place.clone()).or_default();
        if !bearers.contains(&cid) {
            bearers.push(cid.clone());
        }
        let pay = world.fallen[fi].pay * n;
        let at = world.place_name(&c.place);
        let c = world.characters.get_mut(&cid).unwrap();
        c.coins += pay;
        bag_add(&mut c.inventory, &d.gives, n);
        let text = format!("{} bears {n} of {} into the infirmary at {at}; tended, they pay {pay} coins and give {n} {}.", c.name, d.called, content.item_name(&d.gives));
        log.push_data(tick, "rescue", Some(&c.place.clone()), &[&cid], text, serde_json::json!({"coins": pay}));
    }
}

/// Drilled bearers standing at a held field fall on all its guards together, with their people
/// there, when the band's odds are even or better: the Pact drilled the withdrawal for 20 sessions
/// and never once went to the field (session 1980).
fn drilled_charge(world: &mut World, content: &Content, fi: usize, log: &mut Log) {
    let (place, held, tick) = (world.fallen[fi].place.clone(), world.fallen[fi].held, world.tick);
    let mut peoples: Vec<String> = world.characters.values().filter(|c| awake_here(c, &place) && c.drilled > tick && actions::able(world, c)).map(|c| c.faction.clone()).collect();
    peoples.sort();
    peoples.dedup();
    for fid in peoples {
        let guards: Vec<Creature> = world.creatures.iter().filter(|m| m.guards == held && m.place == place).cloned().collect();
        if guards.is_empty() {
            return;
        }
        let ids = crate::creatures::band(world, &fid, &place);
        let mut fighters: Vec<crate::combat::Fighter> = ids.iter().map(|b| crate::combat::person(&world.characters[b], content, 0, "steady", "rob")).collect();
        fighters.extend(guards.iter().map(|m| crate::combat::creature(world, content, m, 1)));
        if crate::combat::chance(&fighters) < actions::BAND_ODDS {
            continue;
        }
        crate::combat::hold_seats(world, &mut fighters);
        crate::mood::steel(world, content, &mut fighters);
        let mut fight = crate::combat::Fight::new(fighters);
        fight.run(&mut rand::thread_rng());
        let names = ids.iter().map(|b| world.char_name(b)).collect::<Vec<_>>().join(", ");
        let foe = content.wild.get(&guards[0].kind).map_or("foes".to_string(), |w| crate::combat::many(&w.name));
        let opening = format!("Drilled bearers of {}, {names}, fall together on the {} {foe} holding the wounded at {}", world.people_name(&fid), guards.len(), world.place_name(&place));
        crate::combat::settle(world, content, &fight, &place, &opening, log);
    }
}

/// Who would fall on a fleet lying at `place`: those on patrol there, awake, with a ship they can
/// sail; on a fair come by road, any on patrol there but the place's own people, who keep it.
pub fn pirates_at(world: &World, place: &str) -> Vec<String> {
    let road = world.fleets.iter().any(|f| f.road && f.place == place);
    let owner = world.places.get(place).and_then(|p| p.owner.as_ref());
    world.characters.values().filter(|c| awake_here(c, place) && c.patrol && if road { owner != Some(&c.faction) } else { world.sail_pace(&c.id) > 1.0 }).map(|c| c.id.clone()).collect()
}

/// Pirates on patrol at a fleet's harbour fall on it once: beaten off, each is torn as by a wagon's
/// guards; winning, its hold and coins lie on the quay for the taking and it sails away, and the
/// harbour's people think less of theirs. True when it sailed.
fn board(world: &mut World, content: &Content, fi: usize, log: &mut Log) -> bool {
    let place = world.fleets[fi].place.clone();
    let mut folk = pirates_at(world, &place);
    // One with goods it buys sells them first: Corvin Thorne brought the chancery a chronicle it
    // paid 1800 for, scattered it on the quay and sold the book for 450 (session 2476).
    let wants = &world.fleets[fi].wants;
    folk.retain(|id| !world.characters[id].inventory.iter().any(|(i, n)| *n > 0 && wants.contains_key(i.split('@').next().unwrap_or(i))));
    if world.fleets[fi].boarded || folk.is_empty() {
        return false;
    }
    world.fleets[fi].boarded = true;
    let attack: i32 = folk.iter().map(|id| actions::strength(&world.characters[id], content)).sum();
    let roll: f32 = rand::random::<f32>() * 0.5 + 0.75;
    let (tick, called, tars) = (world.tick, world.fleets[fi].called().to_string(), world.fleets[fi].folk().to_string());
    let names = folk.iter().map(|id| world.characters[id].name.clone()).collect::<Vec<_>>().join(", ");
    if attack as f32 * roll <= world.fleets[fi].defence() as f32 {
        for id in &folk {
            actions::hurt(world, content, id, actions::RAID_LOSS as f32, &format!("the {called}'s {tars}"), log);
        }
        log.push(tick, "fleet", Some(&place), &folk.iter().map(String::as_str).collect::<Vec<_>>(), format!("{names} fall on the {called} at {} and are beaten off by its {} {tars}.", world.place_name(&place), world.fleets[fi].crew));
        return false;
    }
    let f = &mut world.fleets[fi];
    f.wants.clear();
    let mut loot = std::mem::take(&mut f.hold);
    bag_add(&mut loot, COINS, std::mem::take(&mut f.ashore));
    let g = &mut world.places.get_mut(&place).unwrap().ground;
    for (k, n) in &loot {
        bag_add(g, k, *n);
    }
    let pirates = world.characters[&folk[0]].faction.clone();
    if let Some(owner) = world.places[&place].owner.clone().filter(|o| *o != pirates) {
        world.relate(&pirates, &owner, -10);
    }
    log.push_data(tick, "fleet_robbed", Some(&place), &folk.iter().map(String::as_str).collect::<Vec<_>>(), format!("{names} fall on the {called} at {} and beat its {tars}: {} left on the ground for the taking, and it is gone.", world.place_name(&place), actions::bag_text_coins(content, &loot)), serde_json::json!({}));
    // Its hosts claim it of the robbers' people, as a wagon robbed: 16 were robbed in 16 days, by
    // four folk, and nobody answered for one (session 2476).
    let host = world.places[&place].owner.clone();
    if let Some((host, by)) = host.and_then(|h| folk.iter().find(|id| world.characters[*id].faction != h && world.guise(&world.characters[*id]).is_none()).map(|id| (h, id))) {
        let deed = format!("fell on the {called}, their guests, at {} and robbed it of {}", world.place_name(&place), actions::bag_text_coins(content, &loot));
        actions::claim_robbery(world, content, &host, by, actions::theft_worth(content, &loot), &deed, log);
    }
    true
}

/// Fleets a pirate reaches before they sail, not yet boarded: where, when, their crew and hold.
/// One with no ship is reckoned at a skiff's pace (the ship they would sail out in).
pub fn fleets_due(world: &World, content: &Content, c: &Character) -> Vec<String> {
    let pace = world.sail_pace(&c.id);
    let pace = if pace > 1.0 { pace } else { 1.5 };
    world.fleets.iter().filter(|f| !f.boarded && !f.road).filter_map(|f| {
        let (h, _) = world.route_at(&c.place, &f.place, &c.id, pace)?;
        (world.tick + h < f.until).then(|| {
            let mut hold = f.hold.clone();
            bag_add(&mut hold, COINS, f.ashore);
            format!("the {} at {} until {} ({h}h from you; {} sailors fight as {}; its hold {})", f.called(), world.place_name(&f.place), clock(f.until), f.crew, f.defence(), actions::bag_text_coins(content, &hold))
        })
    }).collect()
}

/// The night's wide view: one's people's caches and where a fleet lies.
pub fn night_lines(world: &World, content: &Content, c: &Character) -> String {
    let mut s = String::new();
    for t in world.treasures.iter().filter(|t| t.faction == c.faction) {
        let name = content.loot.caches.get(&t.cache).map_or("a cache", |d| d.name.as_str());
        let far = world.route(&c.place, &t.place, &c.id).map_or(String::new(), |(h, _)| if h == 0 { " (here)".into() } else { format!(" ({h}h)") });
        let guards = guards_of(world, content, t);
        let guards = if guards.is_empty() { "its guards slain: the first to stand there digs it up, so others passing may take it first".to_string() } else { format!("guarded by {}: slay them there and the first standing there digs it up, yours or a passer-by", guards_text(&guards)) };
        let _ = writeln!(s, "Your people's treasure map: {name} at {}{far}, marked to hold {}; {guards}.", world.place_name(&t.place), actions::bag_text_coins(content, &t.loot));
    }
    let mut talk: Vec<(u64, &Treasure)> = world.treasures.iter().filter(|t| t.faction != c.faction && knows(world, c, t))
        .filter_map(|t| world.route(&c.place, &t.place, &c.id).filter(|(h, _)| *h <= 24).map(|(h, _)| (h, t))).collect();
    talk.sort_by_key(|(h, _)| *h);
    for (h, t) in talk.into_iter().take(3) {
        let name = content.loot.caches.get(&t.cache).map_or("a cache", |d| d.name.as_str());
        let guards = guards_of(world, content, t);
        let guards = if guards.is_empty() { "its guards slain".to_string() } else { format!("guarded by {}", guards_text(&guards)) };
        let owner = world.factions.get(&t.faction).map_or("another people", |f| f.name.as_str());
        let _ = writeln!(s, "Talk runs of {name} at {} ({h}h): {owner}'s map, left undug, marked it to hold {}; {guards}. Whoever stands there first with its guards slain digs it up, of any people.", world.place_name(&t.place), actions::bag_text_coins(content, &t.loot));
    }
    for f in &world.fleets {
        let far = world.route(&c.place, &f.place, &c.id).map_or(String::new(), |(h, _)| if h == 0 { " (here)".into() } else { format!(" ({h}h from you)") });
        let comes = if f.road { "its banners are on the road: it comes to" } else { "its sails are sighted: it puts in at" };
        let when = if f.comes > world.tick { format!("{comes} {}{far} on {} and lies until {}", world.place_name(&f.place), clock(f.comes), clock(f.until)) } else { format!("it lies at {}{far} until {}", world.place_name(&f.place), clock(f.until)) };
        let mut tars = if f.ashore > 0 { format!(" Its {} {} come with {} coins for shows, dice and drink.", f.crew, f.folk(), f.ashore) } else { String::new() };
        if f.road && !f.boarded {
            let mut hold = f.hold.clone();
            bag_add(&mut hold, COINS, f.ashore);
            // One's own strength beside it: the pay-train (150) was told "too many for any one blade"
            // and never fallen on in 96 sessions, while Roadman George (233) robbed lesser fairs alone.
            let _ = write!(tars, " Its strongbox holds {}, kept by its folk (strength {}; yours {}, those on patrol there together added): any on patrol there, not of the place's own people, fall on it.", actions::bag_text_coins(content, &hold), f.defence(), actions::strength(c, content));
        }
        // What of it one's own pack and store hold, at its prices: war-galleys, jewel carracks and
        // herring busses came 7 times in 20 sessions and bought nothing, while the Pact's store held
        // 15 of the iron-bossed shields one asked 112c for (sessions 1806-1826).
        let store = world.factions.get(&c.faction);
        let (mut pack, mut kept, mut worth) = (Bag::new(), Bag::new(), 0);
        for (k, want) in &f.wants {
            let (a, b) = (c.inventory.get(k).copied().unwrap_or(0).min(*want), store.and_then(|p| p.stockpile.get(k)).copied().unwrap_or(0));
            let b = b.min(want - a);
            worth += (a + b) * f.prices[k];
            if a > 0 { pack.insert(k.clone(), a); }
            if b > 0 { kept.insert(k.clone(), b); }
        }
        let mut have = Vec::new();
        if !pack.is_empty() { have.push(format!("you carry {}", content.bag_text(&pack))); }
        if let Some(p) = store.filter(|_| !kept.is_empty()) { have.push(format!("your people's store at {} holds {}", world.place_name(&p.home), content.bag_text(&kept))); }
        let have = if have.is_empty() { String::new() } else { format!(" Of these, {}: {} there.", have.join(" and "), f.paid(content, worth)) };
        let buys = if f.heap { "it buys from the pack of whoever stands there with them, and from the store of the home it stands at while one of its folk is there" } else { "it buys from the pack of whoever stands there with them, so carry them there in time" };
        let _ = writeln!(s, "A {}: {when}, paying {}: {buys}.{have}{tars}", f.called(), wants_text(content, f));
    }
    for t in &world.tourneys {
        let far = world.route(&c.place, &t.place, &c.id).map_or(String::new(), |(h, _)| if h == 0 { " (here)".into() } else { format!(" ({h}h from you)") });
        if t.skill.is_empty() {
            let _ = writeln!(s, "A tourney: a far lord's lists stand at {}{far} {}: all who come there in those hours, awake with a weapon in hand, of any people, fight bouts with blunted arms, no one hurt, and learn their weapon's skill; who holds the field at the close takes {} coins and {} (renown for their people).", world.place_name(&t.place), lists_time(t.at), t.purse, content.item_name(&t.prize));
        } else if t.enters(c, content) {
            let _ = writeln!(s, "A contest: {} stands at {}{far} {}: all who come there in those hours, {}, of any people, are matched hand against hand, the better {} most often winning, and learn by it; who holds the field at the close takes {} coins and {} (renown for their people).", t.called(), world.place_name(&t.place), lists_time(t.at), t.come(), t.skill, t.purse, content.item_name(&t.prize));
        }
    }
    s + &fallen_lines(world, content, c, true)
}

/// The far skirmish's wounded: where they lie (at night, or for those standing there by day) and
/// what one bears.
fn fallen_lines(world: &World, content: &Content, c: &Character, night: bool) -> String {
    let mut s = String::new();
    for f in &world.fallen {
        let Some(d) = content.loot.fallen.iter().find(|d| d.id == f.kind) else { continue };
        s += &emptied_line(world, c, f, &d.called);
        let foes = holding(world, f);
        let foes = d.foes.as_ref().filter(|_| foes > 0).and_then(|(k, _)| content.wild.get(k)).map_or(String::new(), |w| format!("; {foes} {} hold the field over them: none is lifted while one stands, so slay them there first", crate::combat::many(&w.name)));
        let pays = format!("at an infirmary ({}) each is tended and pays {} coins and {}{foes}", infirmary(world, content, c), f.pay, content.item_name(&d.gives));
        if f.left > 0 && (night || f.place == c.place) {
            let far = world.route(&c.place, &f.place, &c.id).map_or(String::new(), |(h, _)| if h == 0 { " (here)".into() } else { format!(" ({h}h from you)") });
            // Every coastal wounded in the west died unborne for 20 sessions (1858-1878) while the League,
            // an infirmary 2h from the Saltglass Shallows, held 192 plank and not one litter: the night
            // never said how a litter is had.
            let stored = world.factions.get(&c.faction).is_some_and(|p| p.stockpile.get("litter").is_some_and(|n| *n > 0));
            let lash = if litters(c, content) > 0 || stored { String::new() } else {
                content.recipes.iter().find(|(_, r)| r.outputs.keys().any(|k| content.items.get(k).is_some_and(|d| d.bears > 0.0)))
                    .map_or(String::new(), |(id, r)| format!(" (you have none: {id} lashes one of {}, {} {}, {}h)", content.bag_text(&r.inputs), r.skill, r.min_skill, r.hours))
            };
            let _ = writeln!(s, "{} of {} lie at {}{far} until {}, when they die: one standing there awake, of any people, lifts one onto each casualty litter they carry{lash}; {pays}.", f.left, d.called, world.place_name(&f.place), clock(f.until));
        } else if f.left > 0 && !f.borne.contains_key(&c.id) {
            // By day, to who has a litter in pack or home store and can still reach them: the night named
            // them to all, and in 20 sessions only Iven Sable bore any; Aurelia, two litters in her pack
            // at Isola, slept while the wrecked sailors died at the Saltglass Shallows (session 1774).
            let stored = world.factions.get(&c.faction).is_some_and(|p| p.home == c.place && p.stockpile.get("litter").is_some_and(|n| *n > 0));
            let reach = world.route(&c.place, &f.place, &c.id).filter(|(h, _)| world.tick + h < f.until);
            if let Some((h, _)) = reach.filter(|_| stored || litters(c, content) > 0) {
                let take = if litters(c, content) > 0 { "with the litter you carry" } else { "with a litter from your store" };
                let _ = writeln!(s, "{} of {} lie at {} ({h}h from you) until {}, when they die: go there {take}; {pays}.", f.left, d.called, world.place_name(&f.place), clock(f.until));
            }
        }
        if let Some(n) = f.borne.get(&c.id) {
            let _ = writeln!(s, "You bear {n} of {} on your litter: {pays}.", d.called);
        }
    }
    s
}

/// The day's view: only what stands where one is; a guarded cache is seen by all there.
pub fn day_line(world: &World, content: &Content, c: &Character) -> String {
    let mut s = String::new();
    for t in world.treasures.iter().filter(|t| t.place == c.place) {
        let guards = guards_of(world, content, t);
        if !guards.is_empty() {
            let whose = if t.faction == c.faction { "Your people's map shows its cache".to_string() } else { "A cache lies".to_string() };
            let _ = writeln!(s, "{whose} buried here, guarded by {}: slay them and it is yours.", guards_text(&guards));
        }
    }
    // To the armed, their people's nearest cache within 12h, with what it holds: the night named
    // only "a brigands' buried strongbox", the day only one standing on it, and 10 caches stood
    // guarded by one to three bandits or wreckers (strength 11-17) for sessions while the Pact,
    // four maps to its name, walked recovery circuits (session 1775: 2 maps read, 0 dug).
    if actions::wielded(c, content).0.is_some() {
        let near = world.treasures.iter().filter(|t| knows(world, c, t) && t.place != c.place)
            .filter_map(|t| world.route(&c.place, &t.place, &c.id).filter(|(h, _)| *h <= 12).map(|(h, _)| (h, t))).min_by_key(|(h, _)| *h);
        if let Some((h, t)) = near {
            let name = content.loot.caches.get(&t.cache).map_or("a cache", |d| d.name.as_str());
            let guards = guards_of(world, content, t);
            let guards = if guards.is_empty() { "its guards slain: the first there digs it up".to_string() } else { format!("guarded by {}: slay them there, with your band if you have one", guards_text(&guards)) };
            let whose = if t.faction == c.faction { "Your people's map marks".to_string() } else { format!("Talk runs of {}'s undug map:", world.factions.get(&t.faction).map_or("another people", |f| f.name.as_str())) };
            let _ = writeln!(s, "{whose} {name} at {} ({h}h from you), holding {}; {guards}.", world.place_name(&t.place), actions::bag_text_coins(content, &t.loot));
        }
    }
    for f in world.fleets.iter().filter(|f| f.place == c.place && f.comes <= world.tick) {
        let tars = if f.ashore > 0 { format!(" {} of its {} are here with {} coins left to spend on shows, dice and drink (ale, mead, kilju from your pack).", f.crew, f.folk(), f.ashore) } else { String::new() };
        let _ = writeln!(s, "A {} lies here until {}, paying {}: it buys them from your pack within the hour.{tars}", f.called(), clock(f.until), wants_text(content, f));
    }
    for t in world.tourneys.iter().filter(|t| t.place == c.place) {
        let held = t.champion.as_ref().map_or(String::new(), |ch| format!(" ({} holds the field)", world.char_name(ch)));
        let _ = writeln!(s, "{} stands here {}{held}: stay, {}, to contend for {} coins and {}.", capital(&t.called()), lists_time(t.at), t.come(), t.purse, content.item_name(&t.prize));
    }
    // On its day, to the armed who can still reach it: the Pact stood 4h from Greenwood's lists,
    // planned it at night, and none came (session 1717); the day showed it only to those there.
    for t in world.tourneys.iter().filter(|t| t.place != c.place && t.at.saturating_sub(world.tick) <= 24 && t.enters(c, content) && !t.fought.contains(&c.id)) {
        if let Some((h, _)) = world.route(&c.place, &t.place, &c.id).filter(|(h, _)| world.tick + h < t.at + LISTS_OPEN) {
            let _ = writeln!(s, "{} is at {} ({h}h from you) {}: be there {} to contend for {} coins and {}.", capital(&t.called()), world.place_name(&t.place), lists_time(t.at), t.come(), t.purse, content.item_name(&t.prize));
        }
    }
    s + &fallen_lines(world, content, c, false) + &hurt_lines(world, content, c)
}

/// To one with a litter, the two nearest truly hurt (or starving away from home) within 8h, of any
/// people not at war with theirs, that they know of: their own, or one their people saw where they
/// lie in the last day. The Pact carried whole comrades in circles while Garrick lay at 64 and
/// Archeon thirsted on Pearl Atoll (session 1786).
fn hurt_lines(world: &World, content: &Content, c: &Character) -> String {
    if litters(c, content) == 0 {
        return String::new();
    }
    let kin: Vec<&Character> = world.characters.values().filter(|k| k.alive && k.faction == c.faction).collect();
    let known = |o: &Character| o.faction == c.faction || kin.iter().any(|k| k.sighted.get(&o.id).is_some_and(|s| s.place == o.place && s.tick + 24 >= world.tick));
    let home = |o: &Character| world.factions.get(&o.faction).is_some_and(|f| f.home == o.place);
    let mut near: Vec<(u64, &Character)> = world.characters.values()
        .filter(|o| o.id != c.id && o.alive && !actions::travelling(o) && !crate::wyrm::is(o) && world.guise(o).is_none() && !world.is_hostile(&o.faction, &c.faction))
        .filter(|o| o.health < crate::state::HURT || world.has_needs(o) && (o.hunger >= 80.0 || o.thirst >= 80.0) && !home(o))
        .filter(|o| known(o))
        .filter_map(|o| world.route(&c.place, &o.place, &c.id).filter(|(h, _)| *h <= 8).map(|(h, _)| (h, o)))
        .collect();
    near.sort_by_key(|(h, o)| (*h, o.id.clone()));
    let mut s = String::new();
    for (h, o) in near.into_iter().take(2) {
        let who = if o.faction == c.faction { world.char_name(&o.id) } else { format!("{} ({})", world.char_name(&o.id), world.people_name(&o.faction)) };
        let at = if h == 0 { "here".to_string() } else { format!("at {}, {h}h", world.place_name(&o.place)) };
        let pay = if o.faction == c.faction { String::new() } else { format!("; their people pays you {}", actions::RESCUE_PAY) };
        if o.health < crate::state::HURT {
            let _ = writeln!(s, "{who} lies hurt {at} (health {:.0}): with them resting, set off for an infirmary ({}) and bear them along{pay}.", o.health, infirmary(world, content, o));
        } else {
            let _ = writeln!(s, "{who} is {} {at}: bring food or water.", if o.thirst >= 80.0 { "parched" } else { "starving" });
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    // Rule: the lists stay open after noon; one who comes late still rides and may take the purse
    // (at one noon hour they stood empty while Jack came 5h after, session 1720).
    #[test]
    fn a_latecomer_rides_in_open_lists() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let ids: Vec<String> = w.characters.keys().take(2).cloned().collect();
        let place = w.characters[&ids[0]].place.clone();
        for id in &ids {
            let c = w.characters.get_mut(id).unwrap();
            (c.asleep, c.activity, c.health) = (false, None, 100.0);
            c.inventory = [("sword".to_string(), 1)].into();
            c.place = "nowhere".into();
        }
        w.tourneys.push(Tourney { place: place.clone(), at: w.tick, purse: 500, prize: "champions_chaplet".into(), champion: None, fought: vec![], skill: String::new(), floor: 0, called: String::new() });
        w.characters.get_mut(&ids[0]).unwrap().place = place.clone();
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.tourneys[0].champion.as_ref(), Some(&ids[0]));
        w.tick += 5;
        w.characters.get_mut(&ids[1]).unwrap().place = place.clone();
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.tourneys[0].fought.len(), 2, "the latecomer rides");
        let champ = w.tourneys[0].champion.clone().unwrap();
        let coins = w.characters[&champ].coins;
        w.tick += 2;
        hour(&mut w, &content, &mut Log::default());
        assert!(w.tourneys.is_empty() && w.characters[&champ].coins == coins + 500);
    }

    // Rule: a map read opens a guarded cache; it is dug up only once its guards are slain.
    #[test]
    fn a_map_opens_a_guarded_cache() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let cid = w.characters.keys().next().unwrap().clone();
        let fid = w.characters[&cid].faction.clone();
        bag_add(&mut w.characters.get_mut(&cid).unwrap().inventory, "brigand_map", 1);
        let mut log = Log::default();
        read_maps(&mut w, &content, &mut log, &mut rand::thread_rng());
        assert_eq!(w.treasures.len(), 1);
        assert!(log.events.iter().any(|e| e.kind == "treasure" && e.data["chart_item"] == "brigand_map"));
        assert!(!w.characters[&cid].inventory.contains_key("brigand_map"));
        let t = w.treasures[0].clone();
        assert_eq!(t.faction, fid);
        assert!(w.creatures.iter().any(|m| m.guards == t.id));
        let c = w.characters.get_mut(&cid).unwrap();
        (c.place, c.asleep, c.activity) = (t.place.clone(), false, None);
        let coins = c.coins;
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.treasures.len(), 1, "guarded, it is not dug up");
        // Bug (session 1867): guards led off by a roaming band held their cache from afar for good.
        for m in w.creatures.iter_mut().filter(|m| m.guards == t.id) {
            m.place = "nowhere".into();
        }
        hour(&mut w, &content, &mut Log::default());
        assert!(w.treasures.is_empty());
        assert!(w.creatures.iter().all(|m| m.guards != t.id), "strays guard nothing once it is dug");
        assert!(w.characters[&cid].coins > coins);
        // Rule: with its guards slain, a passer-by of another people digs it up.
        let other = w.characters.values().find(|o| o.faction != fid).unwrap().id.clone();
        w.treasures.push(t.clone());
        let o = w.characters.get_mut(&other).unwrap();
        (o.place, o.asleep, o.activity) = (t.place.clone(), false, None);
        let ocoins = o.coins;
        w.characters.get_mut(&cid).unwrap().place = "nowhere".into();
        hour(&mut w, &content, &mut Log::default());
        assert!(w.treasures.is_empty() && w.characters[&other].coins > ocoins, "anyone digs it");
        w.characters.get_mut(&cid).unwrap().place = t.place.clone();
        w.characters.get_mut(&other).unwrap().place = "nowhere".into();
        // A fleet buys from the pack of one standing at its harbour, no more than it wants.
        let coins = w.characters[&cid].coins;
        bag_add(&mut w.characters.get_mut(&cid).unwrap().inventory, "mead", 30);
        // Rule: a fleet only sighted buys nothing until it puts in.
        w.fleets.push(Fleet { place: t.place.clone(), until: w.tick + 96, wants: [("mead".to_string(), 20)].into(), prices: [("mead".to_string(), 100)].into(), comes: w.tick + 1, ..Default::default() });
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
        w.fleets.push(Fleet { place: t.place.clone(), until: w.tick + 48, wants: [("mead".to_string(), 10)].into(), prices: [("mead".to_string(), 100)].into(), ..Default::default() });
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.characters[&cid].coins, coins + 2900);
        assert_eq!(w.factions[&other].treasury, treasury + 100);
        // Rule: a fleet's sailors ashore buy drink from packs at its harbour, a fifth of the crew in
        // cups an hour at three times its worth, paid from their shore pay and no more.
        w.characters.get_mut(&cid).unwrap().inventory = [("kilju".to_string(), 20)].into();
        w.fleets.push(Fleet { place: t.place.clone(), until: w.tick + 48, wants: [("pearl".to_string(), 5)].into(), prices: [("pearl".to_string(), 100)].into(), crew: 10, ashore: 30, ..Default::default() });
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.characters[&cid].coins, coins + 2924);
        assert_eq!((w.characters[&cid].inventory["kilju"], w.fleets[0].ashore), (18, 6));
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.fleets[0].ashore, 6, "a cup they cannot pay for is not drunk");
        // Rule: one on patrol with a ship falls on a fleet at its harbour once: beating its sailors
        // leaves its hold and shore pay on the quay and it sails; beaten off, they are torn and it stays.
        w.fleets.clear();
        let c = w.characters.get_mut(&cid).unwrap();
        (c.patrol, c.health, c.inventory) = (true, 100.0, [("skiff".to_string(), 1), ("pearl".to_string(), 1)].into());
        let hold: Bag = [("silk".to_string(), 3), (COINS.to_string(), 200)].into();
        w.fleets.push(Fleet { place: t.place.clone(), until: w.tick + 48, wants: [("pearl".to_string(), 5)].into(), prices: [("pearl".to_string(), 100)].into(), crew: 1, ashore: 30, hold, ..Default::default() });
        // Bug (session 2476): a pirate scattered the fleet they came to sell to.
        hour(&mut w, &content, &mut Log::default());
        assert!(w.fleets.len() == 1 && !w.characters[&cid].inventory.contains_key("pearl"), "sold before the robbery");
        hour(&mut w, &content, &mut Log::default());
        let ground = &w.places[&t.place].ground;
        assert!(w.fleets.is_empty() && ground.get("silk") == Some(&3) && ground.get(COINS).is_some_and(|n| *n >= 230), "{ground:?}");
        w.fleets.push(Fleet { place: t.place.clone(), until: w.tick + 48, wants: [("pearl".to_string(), 5)].into(), crew: 1000, ..Default::default() });
        hour(&mut w, &content, &mut Log::default());
        hour(&mut w, &content, &mut Log::default());
        assert_eq!((w.fleets.len(), w.characters[&cid].health), (1, 85.0), "beaten off once");
        // Rule (world wake 1882): a fair come by road is fallen on by one on patrol there, ship or
        // none, but never by the place's own people, who keep it.
        w.fleets.clear();
        w.characters.get_mut(&cid).unwrap().inventory.clear();
        w.places.get_mut(&t.place).unwrap().owner = Some(fid.clone());
        w.fleets.push(Fleet { place: t.place.clone(), until: w.tick + 48, wants: [("pearl".to_string(), 5)].into(), crew: 1, road: true, ..Default::default() });
        hour(&mut w, &content, &mut Log::default());
        assert!(!w.fleets[0].boarded, "its own people keep it");
        w.places.get_mut(&t.place).unwrap().owner = None;
        hour(&mut w, &content, &mut Log::default());
        assert!(w.fleets.is_empty(), "robbed without a ship");
    }

    // Rule: the far skirmish's wounded are lifted only onto a litter, one a litter, and paid for
    // only at an infirmary (session 1712: the Pact walked make-believe litter circuits).
    #[test]
    fn the_wounded_are_borne_on_litters_to_an_infirmary() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let spot = w.places.keys().next().unwrap().clone();
        let ward = w.places.keys().nth(1).unwrap().clone();
        w.places.get_mut(&ward).unwrap().buildings.push(crate::state::Building { id: 995, kind: "infirmary".into(), level: 1, ..Default::default() });
        w.fallen.push(Fallen { kind: "march_wounded".into(), place: spot.clone(), left: 3, until: w.tick + 72, pay: 40, borne: Default::default(), held: 7, died: 0, brought: Default::default() });
        w.creatures.push(Creature { guards: 7, ..Creature::new(9999, "reaver", None, &spot) });
        let folk: Vec<String> = w.characters.keys().take(2).cloned().collect();
        for (i, id) in folk.iter().enumerate() {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.alive, c.activity, c.coins) = (spot.clone(), false, true, None, 0);
            c.inventory.clear();
            if i == 0 {
                c.inventory.insert("litter".into(), 1);
            }
        }
        // Rule: none is lifted while a reaver holding the field stands (world wake 1798).
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.fallen[0].left, 3, "the field is held");
        w.creatures.retain(|m| m.guards != 7);
        hour(&mut w, &content, &mut Log::default());
        assert_eq!(w.fallen[0].left, 2, "one litter lifts one, and none lift the empty-handed");
        assert_eq!(w.fallen[0].borne.get(&folk[0]), Some(&1));
        w.characters.get_mut(&folk[0]).unwrap().place = ward;
        hour(&mut w, &content, &mut Log::default());
        let c = &w.characters[&folk[0]];
        assert_eq!((c.coins, c.inventory.get("lance_bond").copied()), (40, Some(1)));
        assert!(w.fallen[0].borne.is_empty());
        // Bug (session 2688): Jack stood 16h with four litters on a field Iven had emptied, told nothing.
        // Rule: one learns it there, at the infirmary, or past their hour, not from afar.
        w.fallen[0].left = 0;
        hour(&mut w, &content, &mut Log::default());
        let goal = format!("Bring the wounded home from {}", w.place_name(&spot));
        let (ward, far) = (w.characters[&folk[0]].place.clone(), w.places.keys().nth(2).unwrap().clone());
        let until = w.fallen[0].until;
        let mut told = |place: &str, tick: u64| {
            let c = w.characters.get_mut(&folk[1]).unwrap();
            (c.place, c.mind.goals) = (place.to_string(), vec![crate::state::Goal { text: goal.clone(), targets: vec![] }]);
            w.tick = tick;
            fallen_lines(&w, &content, &w.characters[&folk[1]], false)
        };
        assert!(told(&spot, until - 9).contains("any more") && told(&ward, until - 9).contains("infirmary here"));
        assert!(told(&far, until - 9).is_empty() && told(&far, until + 9).contains("their hour passed"));
        w.fallen[0].borne.insert(folk[1].clone(), 1);
        assert!(!fallen_lines(&w, &content, &w.characters[&folk[1]], false).contains("any more"), "one still bearing the last is not done");
    }

    // Rule: a Free Company rides on the fattest treasury whose wagons go bare, and on none below its floor.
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
        // Bug: lances left guarding a pay-chest kept the company out for 80 sessions (session 1982).
        let id = w.new_id();
        w.creatures.push(Creature { guards: 9, ..Creature::new(id, "free_lance", None, &homes[0].1) });
        dawn(&mut w, &content, &mut Log::default());
        let lances: Vec<&Creature> = w.creatures.iter().filter(|m| m.kind == "free_lance" && m.guards == 0).collect();
        assert!(lances.len() >= 4 && lances.iter().all(|m| m.place == home && m.preys.as_deref() == Some(rich.as_str())));
        // Rule: it rides to where the richest's wagon calls and robs it there, not the walls (session 1758),
        // even at another people's market: kept off every home, it never found a stop (session 1802).
        // Bug: the pay-chest lance stormed that market each hour and swept the waiting company into its
        // assault, where the defenders slew it by lot before the wagon came (failed gate, Nov 28).
        let stop = homes[0].1.clone();
        w.factions.get_mut(&rich).unwrap().wagons = vec![crate::state::Wagon { id: 1, place: home.clone(), heading: Some(stop.clone()), busy_until: w.tick + 200, purse: 300, ..Default::default() }];
        for _ in 0..48 {
            crate::creatures::step(&mut w, &content, &mut Log::default());
            w.tick += 1;
        }
        w.factions.get_mut(&rich).unwrap().wagons[0].busy_until = w.tick;
        // Bug: the creatures' step runs in the same hour as the wagons', and its waiting company
        // never robbed a wagon in the live world (session 2046).
        crate::creatures::step(&mut w, &content, &mut Log::default());
        crate::economy::step(&mut w, &content, &mut Log::default());
        assert_eq!(w.factions[&rich].wagons[0].purse, 0);
        assert!(w.creatures.iter().any(|m| m.carrying.get(COINS) == Some(&300)));
        // Bug: lying in wait it was busy an hour on, so no one at its stop was offered to fight it, and
        // the slave-takers sailed off with 2059 of the League's coins from its own home (session 2086).
        crate::creatures::step(&mut w, &content, &mut Log::default());
        let cid = w.characters.keys().next().unwrap().clone();
        w.characters.get_mut(&cid).unwrap().place = stop.clone();
        assert!(crate::actions::choices(&w, &content, &cid).iter().any(|o| o.label.starts_with("fight the") && o.template["target"].as_str().is_some_and(|t| t.starts_with("creature:"))));
        // Rule: a poorer fat people whose wagon goes bare draws it before the richest who guards hers (session 1782).
        w.creatures.retain(|m| m.kind != "free_lance");
        w.factions.get_mut(&rich).unwrap().wagons[0].guards = 2;
        let bare = homes[0].0.clone();
        let f = w.factions.get_mut(&bare).unwrap();
        f.treasury = 4000;
        f.wagons = vec![crate::state::Wagon { id: 2, place: homes[0].1.clone(), heading: Some(home), purse: 300, ..Default::default() }];
        dawn(&mut w, &content, &mut Log::default());
        // Bug: the lances a dawn left guarding a buried pay-chest (by lot) no longer bar the company since
        // session 1982, so they stand beside it and must not be counted as riders (flaky gate, Nov 27).
        let lances: Vec<&Creature> = w.creatures.iter().filter(|m| m.kind == "free_lance" && m.guards == 0).collect();
        assert!(lances.len() >= 4 && lances.iter().all(|m| m.preys.as_deref() == Some(bare.as_str())));
    }
}
