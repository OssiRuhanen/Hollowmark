//! The authoritative world state. One JSON file, saved atomically.

use crate::content::{Bag, ResourceDef, WorldDef};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

/// Every retired good (and its broken form) anywhere in the state becomes the kind kept in its
/// place, as a key or a value (a held weapon, an order's ware). Where both stand in one map the
/// larger number is kept: it may be a count, but also a price or the tick a ware was last cried.
/// A broken good whose kept kind never lies broken is gone, as that kind is when it breaks: the
/// swarm pot folded into the wax firepot (made two at a time) left "broken_firepot" in the stores,
/// an item no content knows, and every session after panicked (Nov 6, 2026).
/// So is any broken good whose kind is kept but no longer made: only made gear lies broken, and
/// folding the riveted coat's one recipe into the jerkin left 61 "broken_riveted_coat" in stores
/// and the caravan's wagons, and the caravan panicked on arriving (Nov 8, 2026).
fn retire(v: &mut serde_json::Value, to: &BTreeMap<String, String>, known: &dyn Fn(&str) -> bool) {
    let new = |s: &str| to.get(s).cloned().or_else(|| s.strip_prefix("broken_").and_then(|b| to.get(b)).map(|n| {
        let b = format!("broken_{n}");
        if known(&b) { b } else { n.clone() }
    }));
    let gone = |s: &str| s.strip_prefix("broken_").is_some_and(|b| match to.get(b) {
        Some(n) => !known(&format!("broken_{n}")),
        None => known(b) && !known(s),
    });
    match v {
        serde_json::Value::Object(m) => {
            for (k, mut x) in std::mem::take(m) {
                retire(&mut x, to, known);
                if gone(&k) {
                    continue;
                }
                let k = new(&k).unwrap_or(k);
                if !matches!((m.get(&k), &x), (Some(a), b) if a.as_f64() >= b.as_f64() && b.is_number()) {
                    m.insert(k, x);
                }
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| retire(x, to, known)),
        serde_json::Value::String(s) => {
            if let Some(n) = new(s) {
                *s = n;
            }
        }
        _ => {}
    }
}

/// Name each work in `to` by its plain good, adding counts that meet under one key.
fn unwork(v: &mut serde_json::Value, to: &BTreeMap<String, String>) {
    match v {
        serde_json::Value::Object(m) => {
            for (k, mut x) in std::mem::take(m) {
                unwork(&mut x, to);
                let k = to.get(&k).cloned().unwrap_or(k);
                match (m.get_mut(&k), x.as_u64()) {
                    (Some(a), Some(n)) if a.is_u64() => *a = (a.as_u64().unwrap() + n).into(),
                    (Some(_), _) => {}
                    (None, _) => {
                        m.insert(k, x);
                    }
                }
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| unwork(x, to)),
        serde_json::Value::String(s) => {
            if let Some(n) = to.get(s.as_str()) {
                *s = n.clone();
            }
        }
        _ => {}
    }
}

pub const COINS: &str = "coins";

/// A character's prompt genes (variants of content/variants.json held for good) and how its
/// days went since the last choosing (genes.rs).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Genome {
    pub genes: Vec<String>,
    /// The session these genes were taken up, and whose they were copied from ("" if one's own).
    #[serde(default)]
    pub since: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
    /// Asked day decisions since the last choosing: n, failed, idle, deeds, with others.
    #[serde(default)]
    pub tally: [u32; 5],
    /// The last window's score, against which the next is weighed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<f32>,
}

impl Genome {
    pub fn is_empty(&self) -> bool {
        self.genes.is_empty() && self.since == 0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct World {
    pub name: String,
    pub tick: u64,
    pub session: u64,
    pub next_id: u64,
    /// How many of the lineage folk held each gene at each choosing (genes.rs), the newest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gene_counts: Vec<(u64, BTreeMap<String, u32>)>,
    /// The tick each recipe was last carried out, for the report of crafts nobody takes up.
    #[serde(default)]
    pub made: BTreeMap<String, u64>,
    /// The tick `made` began to be kept.
    #[serde(default)]
    pub made_since: u64,
    pub places: BTreeMap<String, Place>,
    pub routes: Vec<(String, String)>,
    pub factions: BTreeMap<String, Faction>,
    pub characters: BTreeMap<String, Character>,
    pub creatures: Vec<Creature>,
    /// Offers made this hour; each is answered at once and never saved (old saves' waiting offers are dropped).
    #[serde(skip)]
    pub offers: Vec<Offer>,
    /// Holds that fell on someone this hour; each victim answers at once (fight, flee or yield).
    #[serde(skip)]
    pub ambushes: Vec<Ambush>,
    pub contracts: Vec<Contract>,
    #[serde(default)]
    pub orders: Vec<WorkOrder>,
    /// Prices set on someone's head: whoever kills them in a fight takes them.
    #[serde(default)]
    pub bounties: Vec<Bounty>,
    /// Thefts proven against another people's folk: claims before their council, then grievances.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wrongs: Vec<Wrong>,
    pub species_needs: BTreeMap<String, bool>,
    /// Kinds of place where only one species' buildings rise, by species (read afresh from the world file).
    #[serde(default)]
    pub species_grounds: BTreeMap<String, Vec<String>>,
    /// What calling back a fallen one's spirit costs, by species (read afresh from the world file).
    #[serde(default)]
    pub spirit_cost: BTreeMap<String, Bag>,
    /// What calling back a player's character costs once their player asks (read afresh from the world file).
    #[serde(default)]
    pub resurrect_cost: Bag,
    /// What winter slows (read afresh from the world file).
    #[serde(default)]
    pub winter: crate::content::Winter,
    /// Storms (read afresh from the world file).
    #[serde(skip)]
    pub weather: crate::content::Weather,
    /// Fires burning at peoples' homes.
    #[serde(default)]
    pub fires: Vec<Blaze>,
    /// Where those asked back wait and rise (read afresh from the world file).
    #[serde(default)]
    pub altar: String,
    /// From this tick a pack over its weight sends the rest home; until then people are warned.
    #[serde(default)]
    pub pack_from: u64,
    #[serde(default)]
    pub news: Vec<News>,
    /// Player groups waiting for Logos to shape the region they described.
    #[serde(default)]
    pub region_requests: Vec<RegionRequest>,
    /// Ids of those who left the valley; never given to a newcomer, so the
    /// archive keeps one person per id.
    #[serde(default)]
    pub departed: Vec<String>,
    /// Players' characters their players sent away; they leave between sessions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leaving: Vec<String>,
    /// Thefts nobody saw, kept a week for whoever investigates them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clues: Vec<Clue>,
    /// Oaths people swore to each other in talk: shared terms only their members see.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub oaths: Vec<Oath>,
    /// Meetings people agreed in talk: a place and an hour, seen only by those meeting.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub meetings: Vec<Meeting>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bands: Vec<Band>,
    /// Faiths people founded, by name (the Crimson Pact asked for a belief system, session 626).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub faiths: BTreeMap<String, Faith>,
    /// Relics already found: each is found once.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub relics_found: BTreeSet<String>,
    /// The Old Wyrm's sleep, strikes and hoard (wyrm.rs).
    #[serde(default)]
    pub wyrm: crate::wyrm::Wyrm,
    /// Caches treasure maps opened, each its people's to dig up once its guards are slain (loot.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub treasures: Vec<crate::loot::Treasure>,
    /// What characters buried out in the land, each with its map (actions::bury).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hoards: Vec<Hoard>,
    /// Merchant fleets lying at a harbour home, buying at wild prices (loot.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fleets: Vec<crate::loot::Fleet>,
    /// A far lord's tourney proclaimed, its lists at a people's home (loot.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tourneys: Vec<crate::loot::Tourney>,
    /// Wounded of a far skirmish lying in the valley or borne on litters (loot.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallen: Vec<crate::loot::Fallen>,
    pub creature_kinds: BTreeMap<String, crate::content::CreatureDef>,
    /// Answers for the mailbox about submitted groups (invite code -> verdict),
    /// kept until the mailbox has them: saved with the admission itself, so a
    /// failed send is retried and a group is never taken in twice.
    #[serde(default)]
    pub verdicts: BTreeMap<String, serde_json::Value>,
    /// The last player message taken in, so none is lost or taken twice.
    #[serde(default)]
    pub mailbox_seen: u64,
    /// What a newcomer carries on arrival (from the world file).
    #[serde(default)]
    pub provisions: Bag,
    /// The caravan's goods and purse, kept from visit to visit.
    #[serde(default)]
    pub caravan: Caravan,
    /// Each person's one stall, by owner id.
    #[serde(default)]
    pub stalls: BTreeMap<String, Stall>,
    /// Treaties in force between two peoples, with terms that run day by day.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub treaties: Vec<Treaty>,
    /// Peoples' passes: on the giver's land neither side lays hands on the other (actions::spared).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passes: Vec<Pass>,
    /// Grandmasters' works, by the id they are held by ("<item>@<n>"): actions::masterworks.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub works: BTreeMap<String, crate::content::Work>,
    /// Building kinds that hide their people and store from outsiders (read afresh from content).
    #[serde(skip)]
    pub hiding: BTreeSet<String>,
    /// Building kinds that watch their place and the roads out of it, and count twice in taking land.
    #[serde(skip)]
    pub sights: BTreeSet<String>,
    /// Ships (items that sail): their pace on a sea lane, the level of their skill that sails them, and that skill.
    #[serde(skip)]
    pub ships: BTreeMap<String, (f32, u32, String)>,
    /// Sea lanes: roads between harbours, crossed at a ship's pace by one who sails it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<(String, String)>,
    /// Finds spent in the sea beyond each harbour.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sea: BTreeMap<String, u32>,
    /// Land was set back to homes, outposts and works when outposts came to claim it (regions).
    #[serde(default)]
    pub lands_reset: bool,
    /// Each people's home market (regions).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub markets: BTreeMap<String, Market>,
    /// How two peoples stand with each other, -100 to 100, by their pair ("a|b", in order): see `relate`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub relations: BTreeMap<String, i32>,
    /// The day each pair last warmed by trade or a gift: once a day at most (`warm`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub warmed: BTreeMap<String, u64>,
    /// A people's spies among another ("by>on"): the web's strength and whether it is paid; places a web
    /// forged a claim to (place -> claimant); peoples whose labourers are stirred, and until when (spy.rs).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub spies: BTreeMap<String, (u32, bool)>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub claims: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub unrest: BTreeMap<String, u64>,
    /// Each war's tally, by its two peoples ("a|b", in order): see war.rs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wars: BTreeMap<String, War>,
    /// Building kinds whose people see other councils' motions (the mirror reads it with no content).
    #[serde(skip)]
    pub watching: BTreeSet<String>,
    /// Building kinds by the court or shadow power they give (BuildingDef powers; the mirror reads it with no content).
    #[serde(skip)]
    pub powers: BTreeMap<String, BTreeSet<String>>,
    /// A people's ask that another trade no more with a third ("asker>asked" -> the third), from a hall of guarantees.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub embargoes: BTreeMap<String, String>,
}

/// Goods left at a place for anyone to buy at the owner's prices.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Stall {
    pub place: String,
    pub name: String,
    pub goods: Bag,
    /// Coins asked for one of each item.
    pub prices: Bag,
    /// What buyers paid; the owner takes it up when standing here.
    pub till: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Caravan {
    /// The tick this visit began.
    pub arrived: u64,
    pub purse: u32,
    /// What it still has for sale.
    pub stock: Bag,
    /// What it has bought this visit; its prices fall with it.
    pub bought: Bag,
    /// Its purse and wares go on from visit to visit; false before its first visit (and in a
    /// world from before Oct 29 2026, when it came afresh each time).
    #[serde(default)]
    pub kept: bool,
    /// What its boats at the port still have for sale.
    #[serde(default)]
    pub port_stock: Bag,
    /// What the sailors ashore have left of their shore pay this visit.
    #[serde(default)]
    pub ashore: u32,
}

impl Caravan {
    /// The wares for sale at this place: the boats' at the port, else the caravan's.
    pub fn stock_at(&self, port: bool) -> &Bag {
        if port { &self.port_stock } else { &self.stock }
    }

    pub fn stock_at_mut(&mut self, port: bool) -> &mut Bag {
        if port { &mut self.port_stock } else { &mut self.stock }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub kind: String,
    pub description: String,
    pub resources: Vec<Resource>,
    pub buildings: Vec<Building>,
    pub sites: Vec<Site>,
    pub notices: Vec<Notice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rumors: Vec<Rumor>,
    #[serde(default)]
    pub ground: Bag,
    /// Building plots before walls; walls add more.
    #[serde(default = "crate::content::default_plots")]
    pub plots: u32,
    /// Roads into a hidden place are unknown until someone explores them.
    #[serde(default)]
    pub hidden: bool,
    /// The people whose land this is: its home's people, or the first to stand 2 buildings here and
    /// more than any other; after that it changes hands only by treaty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// An enemy who took this land in war: it holds it till peace, when only a treaty gives it
    /// away (docs/factions.md, the user, Oct 31 2026: the real game of lands begins).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occupier: Option<String>,
    /// Scorched by an enemy who burnt its holder's building here: nothing grows back until this tick.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub scorched: u64,
    /// Who is taking it (or taking it back), and for how many days they have held it alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taking: Option<(String, u32)>,
    /// Who know the way to a hidden place though they are not its people: each who found it or
    /// was told, alone (one guest must not hand a people's hideout to their whole village).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known: Vec<String>,
    /// Finds still hidden in the country around (None: its kind's share, none spent yet).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finds: Option<u32>,
    /// Exploring here has already found a shorter road.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub found_road: bool,
    /// Until this tick no wild dead rise here: a requiem sung over them laid them.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub hallowed: u64,
    /// Until this tick no blight takes in the fields here: field-lamps burn.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub lamplit: u64,
    /// Until this tick winter slows nothing here: fire-baskets burn in the fields.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub thawed: u64,
    /// Until this tick a sickening lord's breath passes over this place: a fever broth was ladled.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub cleansed: u64,
    /// Follows the world file's `lawless`: thefts and poisonings here leave no clue.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lawless: bool,
    /// A dusk bell's vigil: whose store and sleepers here keep watch, and until which tick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vigil: Option<(String, u64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resource {
    #[serde(flatten)]
    pub def: ResourceDef,
    /// Set when the resource comes from a building (a farm, a well).
    #[serde(default)]
    pub building: Option<u64>,
    /// Found by exploring: it does not grow back and is gone once dug out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub found: bool,
    /// When it was last gathered from; 0 until it was first kept (set at load).
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub used: u64,
    /// When it was last sown: a field takes one sowing a day (Aki sowed Ashford's hives
    /// 24 times in session 479 and carried 136 honey).
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub sown: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Building {
    pub id: u64,
    pub kind: String,
    pub faction: Option<String>,
    /// Upgrades multiply what the building gives (1-3).
    #[serde(default = "first_level")]
    pub level: u32,
    /// One of its people who owns it; none, it is theirs in common. Its people defend it either way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Who may use it: "" anyone, "people" its people, "owner" its owner alone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rule: String,
    /// Coins each use, paid to its owner, or to its people's treasury when it is theirs in common.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fee: u32,
    /// 100 new; it wears a little each day and works at half below 50, until a builder repairs it.
    #[serde(default = "sound")]
    pub condition: f32,
    /// Coins an hour its keeper pays whoever repairs it.
    #[serde(default = "repair_wage")]
    pub wage: u32,
    /// Asked for it: anyone of its people may buy it for this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<u32>,
    /// What its owner keeps in it, coins too (a home's stash).
    #[serde(default, skip_serializing_if = "Bag::is_empty")]
    pub stash: Bag,
    /// The last hour someone worked at it or mended it (a source counts its gathering too).
    #[serde(default)]
    pub used: u64,
    /// A church consecrated to a faith by an offering of its people: only that faith's sermons win
    /// souls in it, and its offering box (coins) feeds the hungry its preachers preach to.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub faith: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offerings: u32,
}

fn first_level() -> u32 {
    1
}

fn sound() -> f32 {
    100.0
}

fn repair_wage() -> u32 {
    REPAIR_WAGE
}

/// What a keeper pays a repairer an hour, until they set otherwise.
pub const REPAIR_WAGE: u32 = 10;

impl Default for Building {
    fn default() -> Self {
        Building { id: 0, kind: String::new(), faction: None, level: 1, owner: None, rule: String::new(), fee: 0, condition: sound(), wage: REPAIR_WAGE, price: None, stash: Bag::new(), used: 0, faith: String::new(), offerings: 0 }
    }
}

impl Building {
    pub fn open_to(&self, c: &Character) -> bool {
        match self.rule.as_str() {
            "people" => self.faction.as_deref() == Some(c.faction.as_str()),
            "owner" => self.owner.as_deref() == Some(c.id.as_str()) || self.owner.is_none() && self.faction.as_deref() == Some(c.faction.as_str()),
            _ => true,
        }
    }

    /// What `c` pays to use it: nothing to one's own.
    pub fn fee_for(&self, c: &Character) -> u32 {
        if self.owner.as_deref() == Some(c.id.as_str()) { 0 } else { self.fee }
    }

    pub fn worn(&self) -> bool {
        self.condition < 50.0
    }

    /// What mending it pays an hour: a common building's treasury pays at least REPAIR_WAGE, as
    /// those laid when it was 3 still say 3 (offered 200 times to builders in a lab, taken once).
    pub fn repair_wage(&self) -> u32 {
        if self.owner.is_none() { self.wage.max(REPAIR_WAGE) } else { self.wage }
    }

    /// What it gives: its level, halved while worn.
    pub fn power(&self) -> f32 {
        self.level as f32 * if self.worn() { 0.5 } else { 1.0 }
    }
}

/// Highest level a building can be upgraded to.
pub const MAX_LEVEL: u32 = 3;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Site {
    pub id: u64,
    pub kind: String,
    pub faction: Option<String>,
    pub started_by: String,
    pub work_done: f32,
    pub work_needed: f32,
    /// The building this work upgrades, if it is not a new one.
    #[serde(default)]
    pub upgrade: Option<u64>,
    /// Whose it will be when it stands; none, its people's in common.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Materials it still wants; anyone may bring them, and the work goes only as far as they allow.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub needed: Bag,
    /// How many pieces of material it takes in all (0: all were there when it was laid).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub materials: u32,
    /// Who put work or materials in, so all of them hear when it stands.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hands: Vec<String>,
    /// Coins put in to pay who works on it and brings what it wants.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub purse: u32,
    /// What it cost when laid (off a people's paths a cost doubles): what was put in is this less
    /// `needed`. Counted from today's base cost, a 200-stone site given up with 80 put in gave back 0.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cost: Bag,
}

impl Site {
    /// The work its materials so far allow: half of them brought, half the work.
    pub fn work_allowed(&self) -> f32 {
        if self.materials == 0 { return self.work_needed }
        self.work_needed * (1.0 - self.needed.values().sum::<u32>() as f32 / self.materials as f32)
    }

    /// What was put into it so far. A site laid before `cost` was kept guesses its cost from `base`
    /// (today's), scaled to the pieces it took in all.
    pub fn put_in(&self, base: &Bag) -> Bag {
        let cost = if !self.cost.is_empty() {
            self.cost.clone()
        } else {
            let sum: u32 = base.values().sum();
            if self.materials == 0 || sum == 0 { base.clone() } else { base.iter().map(|(k, v)| (k.clone(), (*v as u64 * self.materials as u64 / sum as u64) as u32)).collect() }
        };
        cost.iter().map(|(k, v)| (k.clone(), v.saturating_sub(self.needed.get(k).copied().unwrap_or(0)))).filter(|(_, v)| *v > 0).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notice {
    pub id: u64,
    pub by: String,
    /// Who really wrote it, when it went up under another's counterfeit seal.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hand: String,
    pub tick: u64,
    pub text: String,
}

impl Notice {
    pub fn hand(&self) -> &str {
        if self.hand.is_empty() { &self.by } else { &self.hand }
    }
}

/// A fire at a people's home: `hands` hours of dousing so far, `helpers` the other peoples that
/// lent theirs, `lost` what the store has burnt.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Blaze {
    pub place: String,
    pub faction: String,
    pub until: u64,
    #[serde(default)]
    pub hands: u32,
    #[serde(default)]
    pub helpers: Vec<String>,
    #[serde(default)]
    pub lost: Bag,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Faction {
    pub name: String,
    pub home: String,
    pub governance: String,
    pub governance_note: String,
    /// Peoples it is at war with; a war is always both ways (`World::war`).
    pub hostile: Vec<String>,
    /// Peoples sworn to it, both ways: an ally is called to its wars.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allies: Vec<String>,
    /// Its last thefts unseen (store, folk, homes): when, and whether the goods were got back by
    /// seizing the thief. Thieves hear it at night (the Brotherhood's proposal, session 1659).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<(u64, bool)>,
    /// When thieves last slipped into its store unseen: its folk bolt the doors a few days after
    /// (`actions::bolted`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bolted: Vec<u64>,
    /// Allies sworn in secret, both ways: no other people hears of it, and only those who spy
    /// or pry it out, or are told, know of it (Black Library's player, Oct 29 2026).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secret: Vec<String>,
    /// How it holds each other people, set by its leader at night: friend, rival or enemy; neutral
    /// when not named. It changes what its people see, never what they may do.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stance: BTreeMap<String, String>,
    /// How its voice beyond would have it hold the others: a wish its leader weighs at night, so a
    /// player's lever does not override those who sway its people (the user, Oct 29 2026).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wish: BTreeMap<String, String>,
    /// How its voice beyond would have its people deal with each other: trade (shun, wary, seek;
    /// open is no word) and a note in the voice's words. Every member reads it at night: the
    /// Factions tab had too many fields to play by (players, Nov 2 2026).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub toward: BTreeMap<String, Toward>,
    /// What the voice would have its works make more (1) or less (-1) of, by item: the engine
    /// sets its labourers to work by it (regions, Nov 8 2026).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub produce: BTreeMap<String, i8>,
    /// What the voice would have its store hold at about this many and no more, by item: its labourers
    /// gather it only while the store holds fewer (the user, Nov 18 2026: more, hold, less, as skills have).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hold: BTreeMap<String, u32>,
    /// What the voice would have its builders raise next (building kinds, at most BUILD_WISHES): its
    /// builders read it at night (the user, Nov 16 2026: a buildings window with recommended ones).
    /// "kind@place" wants it at that place of its land, drawing builders there by day, and is
    /// done once it stands (Dec 2 2026); a bare kind is wanted wherever it best goes, and stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub build: Vec<String>,
    /// Its wagons, and what the voice would have them sell (negative: keep that many at home, sell
    /// the rest) or buy (positive: up to that many at home).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wagons: Vec<Wagon>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub trade: BTreeMap<String, i32>,
    /// What its folk asked its store for and it had none of: its wagons buy that at markets when its
    /// voice has set them no trade.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub asked: Bag,
    /// The free place its land grows toward, a road at a time (the "expand" lever; the user, Nov 10 2026:
    /// the player picks the direction and the place to make for).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expand: Option<String>,
    /// How all its folk fight a war, set before one or in it (the "war_plan" lever; the Brotherhood's
    /// players, Nov 15 2026: set the patrol before the war, and attack or defend by themselves once
    /// it comes): "attack" puts all on patrol, "defend" has all fall on enemies on their own land.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub war_plan: String,
    /// Where its seat moves, and the tick it gets there (the "seat" lever; a player, Nov 12 2026:
    /// sail out, take an island and move the capital there).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seat: Option<(String, u64)>,
    /// Its first wagon has been given it (each people with a market begins with one).
    #[serde(default)]
    pub wagon_given: bool,
    /// The day's book: what came into and went out of its treasury and store (for the map's Economy).
    #[serde(default)]
    pub ledger: Ledger,
    /// The day each good in the store last fell (used, taken, sold) or first came in (economy::selling).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub drawn: BTreeMap<String, u64>,
    /// Treaties it broke: every people sees its word by them (diplomacy went unused after peace
    /// was made in Oct 2026, nothing it agreed to running on or able to be broken).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub broken: u32,
    /// Peoples it made peace with, and the tick until which neither may declare war on the other.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub truces: BTreeMap<String, u64>,
    /// Its home is besieged: an enemy holds most roads to it (set at dawn). The caravan does not
    /// trade there, its tax brings half and every minion's keep is doubled (the user, Nov 8 2026).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub besieged: bool,
    /// In a hundred off its minions' keep and onto their strength, and whether it besieges at half
    /// the roads, from its war works (BuildingDef keep_cut, drills, besieges; set at dawn).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub keep_cut: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub drills: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub besieges: bool,
    /// Its home fell and its folk live in exile (path-ladders §6b, Ossi Nov 30 2026: a people whose home is
    /// destroyed is not out of the game): its seat may move to any free place till a roof of theirs stands
    /// at home; and the tick till which its home is not to be harmed (SHELTER_DAYS).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exiled: bool,
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub shelter: u64,
    /// Peoples it has sworn before the valley to defend (a hall of guarantees): one who makes war on them
    /// is at war with it too. It binds only the guarantor (Ossi, Nov 30 2026: court never forces another).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guarantees: Vec<String>,
    /// When it took other peoples' homes, within INFAMY_DAYS.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub takings: Vec<u64>,
    pub treasury: u32,
    /// The share in a hundred of every sale at their home that goes to the treasury; their council sets it.
    #[serde(default = "default_tax")]
    pub tax: u32,
    /// Coins each outsider pays its treasury on coming into their home: the Brotherhood made it
    /// law that outsiders pay five to enter the Stair (tick 63164), and none ever did (chat note 61.1).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub toll: u32,
    pub stockpile: Bag,
    /// While a tally-slate lies in the stockpile: each member's worth taken out less put in.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tally: BTreeMap<String, i64>,
    /// Renown won by deeds, kept for good: "slew Nagash" -> 200.
    #[serde(default)]
    pub glory: BTreeMap<String, u32>,
    /// Newcomers who have settled in the faction's housing so far.
    #[serde(default)]
    pub newcomers: u32,
    /// Motions waiting for the council's evening meeting.
    #[serde(default)]
    pub proposals: Vec<Proposal>,
    /// The laws its people made for themselves and their land, newest last (at most LAWS).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub laws: Vec<Law>,
    /// What its people work toward together, set by council or ruler, oldest first (at most AIMS):
    /// a people's council met but only voted on single motions, and nobody worked as one (Oct 25).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aims: Vec<Law>,
    /// The course its players (the voice beyond) set it: a long way to go, which its own aims carry
    /// a step at a time. Set as one of its aims, players sent it single deeds ("raise the forge to
    /// level two") that whispers already carry (Oct 27 2026).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<Law>,
    /// The creed its people wrote for themselves (the user's wish: peoples write and rewrite their
    /// own by how they live); it stands in place of content's creed text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub creed: String,
    /// Its sign beside its people's names (an emoji), from content/sigils.json or its founders.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sigil: String,
    /// Treasures taken out of the store, newest last: who took one, if another of the people saw it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub taken: Vec<Taken>,
    /// Our folk whose thefts our council paid another people for: what it cost us and what they owe back.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub thief_debts: BTreeMap<String, ThiefDebt>,
}

/// What one thief's proven thefts cost their own people's treasury in claims paid (`cost` in
/// `claims`, the last at `tick`), and what of it they still owe (taken from their coins at dawn).
/// Archeon and Mara Quill robbed Ashford again after their peoples had paid for them: the thief
/// bore nothing (sessions 1668-1717).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThiefDebt {
    pub cost: u32,
    pub claims: u32,
    pub owes: u32,
    pub tick: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Taken {
    pub item: String,
    pub tick: u64,
    /// Who took it out, and who saw it; empty when nobody did.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub seen_by: String,
}

/// What a council votes on; everything else needs nobody's leave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "motion", rename_all = "snake_case")]
pub enum Motion {
    Demolish { building: u64 },
    /// Who may use a common building, what a use costs, what its repairers are paid.
    Terms { building: u64, rule: String, fee: u32, wage: u32 },
    /// A common building goes to one of its people for coins into the treasury.
    Sell { building: u64, to: String, coins: u32 },
    Pay { to: String, coins: u32 },
    /// Coins from the treasury on an outsider's head, for whoever kills them in a fight.
    Bounty { target: String, coins: u32 },
    /// Another people's claim for a theft one of ours was proven to have done: pay them back from
    /// the treasury, or (`give_up`) hand the thief to their gaol.
    Redress { from: String, thief: String, coins: u32, #[serde(default, skip_serializing_if = "is_false")] give_up: bool },
    /// Another people's blood for `victim`, slain by `killer` of ours: pay them `coins` from the
    /// treasury and the blood ends; unpaid, it is a feud (actions::feud).
    Wergild { from: String, killer: String, victim: String, coins: u32 },
    War { faction: String },
    /// Offer peace: passed, it goes to the other people to answer; `give` coins from the
    /// treasury to them, `ask` coins from theirs.
    Peace { faction: String, #[serde(default)] give: u32, #[serde(default)] ask: u32, #[serde(default, skip_serializing_if = "is_plain")] clauses: Clauses },
    /// Offer an alliance, answered likewise; `secret`, sworn so no other people hears of it.
    Ally { faction: String, #[serde(default)] give: u32, #[serde(default)] ask: u32, #[serde(default, skip_serializing_if = "is_false")] secret: bool, #[serde(default, skip_serializing_if = "is_plain")] clauses: Clauses },
    /// Offer a treaty in peace (trade, tribute, land, promises), answered likewise.
    Treaty { faction: String, #[serde(default)] give: u32, #[serde(default)] ask: u32, #[serde(default)] clauses: Clauses },
    /// Break an alliance or a treaty: one side's word is enough, and a treaty broken stains it.
    Break { faction: String },
    /// Another people's offer to answer (`give` and `ask` as they offered them); `treaty`, one
    /// in peace with neither peace nor alliance in it.
    Accept { from: String, ally: bool, give: u32, ask: u32, #[serde(default, skip_serializing_if = "is_false")] secret: bool, #[serde(default, skip_serializing_if = "is_plain")] clauses: Clauses, #[serde(default, skip_serializing_if = "std::ops::Not::not")] treaty: bool },
    /// An ally's call to its war. Made war on, its allies must come or the alliance is broken; to a
    /// war it made itself (`free`), each chooses and saying no keeps the alliance (the user, Nov 16 2026).
    JoinWar { ally: String, against: String, #[serde(default, skip_serializing_if = "is_false")] free: bool },
    /// A law in their own words, for their people and their land; the engine enforces none.
    /// With `replaces` (from 1) it rewrites that law in place.
    Law { text: String, #[serde(default)] replaces: Option<usize> },
    /// Strike law number `law` (from 1) off the book.
    Repeal { law: usize },
    /// An aim the people works toward together; with `replaces` (from 1) it rewrites that aim.
    Aim { text: String, #[serde(default)] replaces: Option<usize> },
    /// Write or rewrite their people's creed.
    Creed { text: String },
    /// The share in a hundred of each sale at home that goes to the treasury.
    Tax { rate: u32 },
    /// The share in a hundred of each sale its members make away from home.
    Tithe { rate: u32 },
    /// The share in a hundred of each sale to the caravan at home.
    Duty { rate: u32 },
    /// The coins each outsider pays on coming into their home.
    Toll { coins: u32 },
    /// A lever of the realm (economy::lever: what the works make, what the wagons trade and their rounds,
    /// spies, a war's aim), `said` what it sets in words.
    Lever { kind: String, text: String, said: String },
    /// Give a pass to one outsider or a whole people (`to`, empty: work posted to anyone), and with
    /// `build` commission them to raise that for us, or with `craft` to make it `count` times, with our
    /// stores, `coins` from the treasury for its purse.
    Pass { to: String, #[serde(default, skip_serializing_if = "String::is_empty")] build: String, #[serde(default, skip_serializing_if = "is_zero")] coins: u32, #[serde(default, skip_serializing_if = "String::is_empty")] craft: String, #[serde(default, skip_serializing_if = "is_zero")] count: u32 },
    /// Take back the passes held by `to` (one person or a people).
    Revoke { to: String },
    /// Hire sellswords for home, or muster troops of a kind at the barracks (from the treasury and
    /// stores), to guard home or patrol.
    Guards {
        count: u32,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        kind: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        patrol: bool,
    },
}

/// What each of `n` minions of a kind takes a day: its base, and a fifth more for each other one
/// kept. At base times n, ten sellswords cost 500 coins a day and Ashford's treasury kept five
/// against Nagash, who beats twelve (Oct 26 2026).
pub fn keep_each(base: u32, n: u32) -> u32 {
    base * (n + 4) / 5
}

/// The most a people's war works cut its minions' keep, and add to their strength, in a hundred.
pub const KEEP_CUT_MAX: u32 = 50;
pub const DRILLS_MAX: u32 = 50;

/// How many laws a people keeps.
pub const LAWS: usize = 6;
/// How many aims a people keeps; a new one past them drops the oldest.
pub const AIMS: usize = 3;
/// How many days an aim stands before it is set down. Aims never went: the night puts one only into
/// a free slot, and w1's were up to 980 days old in session 1349, the Pact's three barring the raids
/// its course asks for ("stop the chart raid now", 58 days after it), raids 1 in 20 sessions.
/// Ten was too few for a new people: the Marevanti League's harbour, watch post, well and saw pit
/// all lapsed unbuilt, the well's council vote alone taking 7 of its days (session 1430).
pub const AIM_DAYS: u64 = 20;
/// Renown a people wins for each aim kept, the worth of a treasure.
pub const AIM_GLORY: u32 = 40;
/// Path ranks an aim of a path asks, and trades one of trade.
pub const AIM_RANKS: u32 = 5;
pub const AIM_TRADES: u32 = 6;

fn default_tax() -> u32 {
    10
}
/// Days a truce holds after peace: neither side may declare war on the other till then.
pub const TRUCE_DAYS: u64 = 180;
/// Days a people at war must hold an enemy's land, with none of its masters' side there, to occupy it.
pub const OCCUPY_DAYS: u32 = 10;
/// A fallen people's new home is not to be harmed for these days: about three of ours at w1's pace (some 183
/// game days a real day, Nov 30 2026), so a player's town is not razed again the hour it rises (path-ladders §6b).
pub const SHELTER_DAYS: u64 = 540;
/// Each home a people took in these last days (about ten of ours) deepens what every other people
/// holds against it by INFAMY more, and keeps the grudges against it from fading: a coalition's brake.
pub const INFAMY_DAYS: u64 = 1800;
pub const INFAMY: i32 = 20;
/// Two peoples' standing below which each one's market is shut to the other, and from which they ask each other no toll.
pub const SHUT: i32 = -40;
pub const WARM: i32 = 50;
/// How far trade and gifts warm two peoples without a treaty or alliance between them: they rose
/// freely to 100 and no treaty was offered (the user, Nov 29 2026: give diplomacy something to offer).
pub const WARM_CAP: i32 = 60;

/// How a people may hold another, and what its night is told each means.
pub const STANCES: [&str; 4] = ["friend", "neutral", "rival", "enemy"];

/// The voice's word on dealing with one other people (Faction::toward).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Toward {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub trade: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// How the voice would have its people trade with another, as its members read it.
pub const TRADE_WISHES: [(&str, &str); 3] = [("shun", "trade nothing with them"), ("wary", "trade with them only at a good price, and nothing that arms them"), ("seek", "seek their trade and markets")];

/// What a treaty binds two peoples to beside peace or an alliance, as its offerer put it.
/// A people's book of a day. `coins` and `goods` are the treasury and store at the last dawn, `today`
/// the coin named by cause since then (tax, toll, keep, wagons, troops, spies); `day` and `stock` are
/// the day before: its coin by cause, what was not named as "other", and the store's change by good.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Ledger {
    #[serde(default)]
    pub coins: u32,
    #[serde(default)]
    pub goods: Bag,
    #[serde(default)]
    pub today: BTreeMap<String, i64>,
    #[serde(default)]
    pub day: BTreeMap<String, i64>,
    #[serde(default)]
    pub stock: BTreeMap<String, i64>,
}

impl Faction {
    /// Coin into (or out of) the treasury, named by its cause in the day's book.
    pub fn flow(&mut self, what: &str, n: i64) {
        if n != 0 {
            *self.ledger.today.entry(what.to_string()).or_default() += n;
        }
    }
    /// At dawn the day's book is closed and a new one begun.
    pub fn close_day(&mut self, today: u64) {
        let l = &mut self.ledger;
        // The first dawn has no day before it to tell of.
        if l.coins == 0 && l.goods.is_empty() && l.today.is_empty() {
            (l.coins, l.goods) = (self.treasury, self.stockpile.clone());
            self.mark_drawn(today);
            return;
        }
        let mut day = std::mem::take(&mut l.today);
        let other = self.treasury as i64 - l.coins as i64 - day.values().sum::<i64>();
        if other != 0 {
            day.insert("other".into(), other);
        }
        let kinds: std::collections::BTreeSet<&String> = self.stockpile.keys().chain(l.goods.keys()).collect();
        l.stock = kinds.into_iter().map(|k| (k.clone(), self.stockpile.get(k).copied().unwrap_or(0) as i64 - l.goods.get(k).copied().unwrap_or(0) as i64)).filter(|(_, n)| *n != 0).collect();
        (l.day, l.coins, l.goods) = (day, self.treasury, self.stockpile.clone());
        self.mark_drawn(today);
    }

    /// The day each good last fell in the store (the day's book just closed), or first came in.
    fn mark_drawn(&mut self, today: u64) {
        for (k, n) in &self.ledger.stock {
            if *n < 0 {
                self.drawn.insert(k.clone(), today);
            }
        }
        for k in self.stockpile.keys() {
            self.drawn.entry(k.clone()).or_insert(today);
        }
        let held = &self.stockpile;
        self.drawn.retain(|k, _| held.contains_key(k));
    }
}

/// A people's home market: goods and coins of its own, its prices from what it holds (regions).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Market {
    #[serde(default)]
    pub stock: Bag,
    #[serde(default)]
    pub purse: u32,
}

/// A war's tally: when it began, the score (above 0 the first side leads), how weary each side is
/// and what each would have at its end ("land", "tribute", or either).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct War {
    pub since: u64,
    #[serde(default)]
    pub score: i32,
    #[serde(default)]
    pub weary: [u32; 2],
    #[serde(default)]
    pub aim: [String; 2],
    /// The last 20 blows counted: the hour and the points, above 0 the first side's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blows: Vec<(u64, i32)>,
}

/// A people's wagon: driven by the engine round its people's works, home and markets (regions).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Wagon {
    pub id: u64,
    pub place: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    #[serde(default)]
    pub busy_until: u64,
    /// The places it passes on the way to where it heads, and when it set out: the map shows it on the roads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub way: Vec<String>,
    #[serde(default)]
    pub set_out: u64,
    /// Stops the voice set, in turn; empty, the engine's own way.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub route: Vec<String>,
    #[serde(default)]
    pub next: usize,
    /// Goods bound home, and wares to sell.
    #[serde(default, skip_serializing_if = "Bag::is_empty")]
    pub cargo: Bag,
    #[serde(default, skip_serializing_if = "Bag::is_empty")]
    pub wares: Bag,
    /// Goods another people (`sent_to`) wants, sold into its store at their worth.
    #[serde(default, skip_serializing_if = "Bag::is_empty")]
    pub sent: Bag,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_to: Option<String>,
    /// The far site of its own people it hauls `sent` to from their store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haul: Option<u64>,
    #[serde(default)]
    pub purse: u32,
    #[serde(default)]
    pub capacity: u32,
    #[serde(default)]
    pub speed: u32,
    #[serde(default)]
    pub guards: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Clauses {
    /// Coins a day the offerer pays from its treasury into theirs, and (`tribute`) asks of theirs.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub daily: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tribute: u32,
    /// Days the treaty runs; 0, until one breaks it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub days: u32,
    /// Neither people's tax or toll falls on the other's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trade: bool,
    /// Lands the offerer gives up to them, and those it asks of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cede: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claim: Vec<String>,
    /// Other promises, in their own words; the engine keeps none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub terms: String,
    /// The people whose seal it bears, a notary (BuildingDef::notary), or none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub seal: String,
    /// Goods the offerer hands from its store into theirs at signing (a treasure carries its renown
    /// over), and goods it asks of theirs.
    #[serde(default, skip_serializing_if = "Bag::is_empty")]
    pub goods: Bag,
    #[serde(default, skip_serializing_if = "Bag::is_empty")]
    pub wants: Bag,
    /// The two peoples become one, the smaller folding into the larger (`World::unite`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub union: bool,
}

impl Clauses {
    pub fn is_empty(&self) -> bool {
        *self == Clauses::default()
    }

    /// Terms that run on after signing, so a treaty is kept for them.
    pub fn standing(&self) -> bool {
        self.daily > 0 || self.tribute > 0 || self.trade || !self.terms.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Treaty {
    pub id: u64,
    /// The people that offered it (`clauses` are from its side) and the one that accepted.
    pub a: String,
    pub b: String,
    pub clauses: Clauses,
    pub since: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
}

/// A people's pass, given by its council to one outsider or a whole people (the user and a friend,
/// Nov 15 2026: no builder would come to the Brotherhood's village, sure to be robbed): on the
/// giver's land none of it lays hands on the holder, nor the holder on it, its store or homes.
/// `build`, a building kind or "#id" of one of theirs to raise, is a commission: the holder lays
/// that alone, with the giver's stores, and `purse` goes into its purse; the pass ends a while after it stands.
/// `craft` a recipe made `count` times at the giver's stations from its store, into it, `purse`
/// paid out piece by piece. With `to` empty it is posted to anyone not at war with the giver, and
/// whoever first takes up the work holds it (the user, Nov 15 2026: work that travels, every trade).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Pass {
    pub id: u64,
    pub by: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub build: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub craft: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub count: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub done: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub purse: u32,
    /// The construction laid under it.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub site: u64,
    /// When it lapses (0: until taken back): taken back, at war or its work done, a while to leave in.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub ends: u64,
}

/// Hours a pass still holds once taken back, at war or its work done: time to leave the land unharmed.
pub const PASS_LEAVE: u64 = 12;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Law {
    pub text: String,
    pub since: u64,
    /// An aim's deed (actions::aim_deed): "path:forge", "hall:forge", "trade:<people>", "take:<place>",
    /// "treasure". A free aim was never checked, and councils set chores no verb does ("one voluntary
    /// casualty-recovery circuit", the Pact for 20 days, session 1833).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub deed: String,
    /// Where the deed's measure stood when it was set (rank, hall level, treasures).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub base: u32,
    /// Trades, deliveries and filled orders with the named people since it was set.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub done: u32,
    /// Who set it: the shame is theirs if it lapses unmet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
}


/// A faith someone founded: what it teaches and who first preached it. Anyone may take it up.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Faith {
    pub teaching: String,
    pub prophet: String,
    pub since: u64,
    /// Its canon: sermons' words that won a soul or came from its elder, newest last. What its
    /// believers hold grows from who preached and what moved people, not from the founding line alone
    /// (its "common work" was "their common work" in all three faiths of w1, Nov 25 2026).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub canon: Vec<String>,
    /// Its legends: what befell its believers, told by the engine (a believer slain, a sanctuary broken).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub legends: Vec<String>,
    /// What its sermons give the believers who hear them (boon kinds), chosen at its founding.
    #[serde(default = "first_gift")]
    pub gift: String,
    /// When something last befell it (a legend, its elder's new belief): its believers weigh their
    /// own belief the night after.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub stirred: u64,
    /// The people that founded it (empty in older worlds: its prophet's then): its faith works
    /// open beliefs, and believers of other peoples pay its pilgrims' road.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub people: String,
    /// Beliefs its founding people's player picked for the slots their faith works opened (content beliefs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beliefs: Vec<String>,
    /// Its sign, set by its founding people's player.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
}

fn half() -> f32 {
    50.0
}

fn first_gift() -> String {
    "vigour".into()
}

/// How many canon lines and legends a faith keeps.
pub const CANON: usize = 4;
pub const LEGENDS: usize = 3;

/// One keeps one's faith while conviction holds at this or more; below it one may leave it.
pub const DOUBT: f32 = 40.0;

/// How many lines of one's own belief one keeps, and how long it lies unweighed if nothing stirs it.
pub const BELIEF: usize = 3;
pub const BELIEF_DAYS: u64 = 7;

/// What stirs one's belief tonight, if anything: the night may then reword a line of it.
pub fn belief_stir(world: &World, c: &Character) -> Option<String> {
    let since = c.mind.believed;
    if c.mind.belief.is_empty() {
        return Some("you have never put into words what you believe".into());
    }
    if let Some(w) = c.whisper.as_ref().filter(|w| w.tick > since) {
        return Some(format!("the voice whispered to you again ({})", crate::view::clip(&w.text, 80)));
    }
    if let Some(h) = c.sermon.as_ref().filter(|h| h.tick > since && h.by != c.id && h.faith != c.faith) {
        return Some(format!("you heard {} preach {}", world.char_name(&h.by), h.faith));
    }
    if world.faiths.get(&c.faith).is_some_and(|f| f.stirred > since) {
        return Some(format!("something befell {} (its legends or its elder's word)", c.faith));
    }
    (world.tick >= since + BELIEF_DAYS * 24).then(|| "days have passed since you last weighed it".into())
}

/// A legend of a faith: what befell its believers, the oldest forgotten.
pub fn legend(world: &mut World, faith: &str, text: String) {
    let tick = world.tick;
    if let Some(f) = world.faiths.get_mut(faith) {
        f.stirred = tick;
        f.legends.push(text);
        let n = f.legends.len().saturating_sub(LEGENDS);
        f.legends.drain(..n);
    }
}

/// The last sermon one heard, kept a day in mind.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Sermon {
    pub by: String,
    pub faith: String,
    pub words: String,
    pub tick: u64,
}

/// The believer with the most devotion leads a faith.
/// A faith's name as compared: case, "the", "'s", underscores and curly quotes aside.
/// A faith's name as its words, sorted, without "the", "of" or "'s": "The Quiet of the Silent One"
/// and "The Silent One's Quiet" kept 10 and 12 believers in two flocks (w1, chat note 231.1).
pub fn faith_key(s: &str) -> String {
    let s = s.to_lowercase().replace(['_', '-'], " ").replace('’', "'").replace("'s", "");
    let mut words: Vec<&str> = s.split_whitespace().filter(|w| !matches!(*w, "the" | "of" | "a" | "an")).collect();
    words.sort();
    words.dedup();
    words.join(" ")
}

/// What a faith's sermons give its believers: the gift chosen at its founding, and those
/// content/faiths.json adds as the faith grows (Logos, by where its canon and legends lead).
pub fn faith_gifts(world: &World, content: &crate::content::Content, faith: &str) -> Vec<String> {
    let mut v: Vec<String> = world.faiths.get(faith).map(|f| f.gift.clone()).into_iter().collect();
    let key = faith_key(faith);
    for d in content.faiths.iter().filter(|(k, _)| faith_key(k) == key).map(|(_, d)| d) {
        v.extend(d.gifts.iter().filter(|g| crate::content::BOONS.contains(&g.as_str())).cloned());
    }
    v.sort();
    v.dedup();
    v
}

/// The people that founded a faith: set at its founding, else its prophet's.
pub fn faith_people(world: &World, faith: &str) -> String {
    world.faiths.get(faith).map_or(String::new(), |f| if f.people.is_empty() { world.characters.get(&f.prophet).map_or(String::new(), |p| p.faction.clone()) } else { f.people.clone() })
}

/// What a people's standing works give by `per` (its def and level), the best of each kind counting once.
/// How much of a court or shadow power `fid`'s works give, summed by level (one of each kind).
pub fn power(world: &World, content: &crate::content::Content, fid: &str, name: &str) -> u32 {
    works_sum(world, content, fid, |d, l| d.powers.get(name).copied().unwrap_or(0) * l)
}

pub fn works_sum(world: &World, content: &crate::content::Content, fid: &str, per: impl Fn(&crate::content::BuildingDef, u32) -> u32) -> u32 {
    let mut best: BTreeMap<&str, u32> = BTreeMap::new();
    for b in world.places.values().flat_map(|p| p.buildings.iter()).filter(|b| b.faction.as_deref() == Some(fid)) {
        let n = content.buildings.get(&b.kind).map_or(0, |d| per(d, b.level));
        let e = best.entry(b.kind.as_str()).or_default();
        *e = (*e).max(n);
    }
    best.values().sum()
}

/// The belief slots a faith holds, by kind: one for each kind of its founding people's faith works
/// that opens one (Ossi, Nov 30 2026: belief slots open from faith buildings, not followers).
pub fn belief_room(world: &World, content: &crate::content::Content, faith: &str) -> BTreeMap<String, usize> {
    let fid = faith_people(world, faith);
    let mut kinds: BTreeMap<&str, &str> = BTreeMap::new();
    for b in world.places.values().flat_map(|p| p.buildings.iter()).filter(|b| b.faction.as_deref() == Some(fid.as_str())) {
        if let Some(d) = content.buildings.get(&b.kind).filter(|d| !d.belief.is_empty()) {
            kinds.insert(b.kind.as_str(), d.belief.as_str());
        }
    }
    let mut room = BTreeMap::new();
    for slot in kinds.values() {
        *room.entry(slot.to_string()).or_default() += 1;
    }
    room
}

/// Whether a faith holds a belief.
pub fn holds(world: &World, faith: &str, belief: &str) -> bool {
    world.faiths.get(faith).is_some_and(|f| f.beliefs.iter().any(|b| b == belief))
}

/// The faiths a people founded that hold a belief.
pub fn founded_with(world: &World, fid: &str, belief: &str) -> Vec<String> {
    world.faiths.keys().filter(|n| holds(world, n, belief) && faith_people(world, n) == fid).cloned().collect()
}

/// A belief picked for a faith by its founding people's player, if a slot of its kind is free.
pub fn pick_belief(world: &mut World, content: &crate::content::Content, faith: &str, belief: &str) -> Result<String, String> {
    let d = content.beliefs.get(belief).ok_or_else(|| format!("no belief '{belief}'"))?;
    if holds(world, faith, belief) {
        return Err(format!("{faith} holds {} already", d.name));
    }
    let room = belief_room(world, content, faith).get(&d.slot).copied().unwrap_or(0);
    let used = world.faiths[faith].beliefs.iter().filter(|b| content.beliefs.get(*b).is_some_and(|x| x.slot == d.slot)).count();
    if used >= room {
        return Err(format!("{faith} has no free {} slot ({used} of {room}; its founding people's faith works open them)", d.slot));
    }
    world.faiths.get_mut(faith).unwrap().beliefs.push(belief.to_string());
    Ok(d.name.clone())
}

/// Fellow believers who trust `cid` more than their faith's elder, and that elder, when they are most
/// of the flock (two at least): then `cid` may found a branch of it, and they follow (Ossi, Nov 29 2026).
pub fn branch_followers(world: &World, content: &crate::content::Content, cid: &str) -> Option<(String, Vec<String>)> {
    let c = world.characters.get(cid)?;
    let elder = faith_elder(world, content, &c.faith).filter(|e| e != cid)?;
    let trust = |o: &Character, x: &str| o.mind.relations.get(x).map_or(0, |r| r.trust);
    let others: Vec<&Character> = world.characters.values().filter(|o| o.alive && o.faith == c.faith && o.id != cid && o.id != elder).collect();
    let more: Vec<String> = others.iter().filter(|o| trust(o, cid) > trust(o, &elder)).map(|o| o.id.clone()).collect();
    (more.len() >= 2 && more.len() * 2 > others.len()).then_some((elder, more))
}

/// A believer carrying a voice relic (the Tongueless Bell) leads it before any devotion.
pub fn faith_elder(world: &World, content: &crate::content::Content, faith: &str) -> Option<String> {
    let dev = |c: &Character| c.skills.get("devotion").copied().unwrap_or(0.0);
    let voice = |c: &Character| c.inventory.iter().any(|(i, n)| *n > 0 && content.items.get(i).is_some_and(|d| d.voice));
    world.characters.values().filter(|c| c.alive && c.faith == faith).max_by(|a, b| voice(a).cmp(&voice(b)).then(dev(a).total_cmp(&dev(b)))).map(|c| c.id.clone())
}

/// An oath sworn in talk: terms its members keep, or break, as they will. The engine
/// holds the words so every member reads the same ones; nothing enforces them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Oath {
    pub id: u64,
    pub name: String,
    pub terms: String,
    pub members: Vec<String>,
    pub since: u64,
    /// Kept its full term (OATH_KEPT): its members were honoured for it, and letting go of it is no breach.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
}

/// Hours an oath must be kept before its members are honoured for it and may let it go freely:
/// 2 oath events in 500 days, as forsaking one cost nothing and keeping one gave nothing (Nov 25 2026).
pub const OATH_KEPT: u64 = 14 * 24;

/// A meeting agreed in talk. Sherlock waited hours at the Crossroads yard for a drill Malachias had
/// agreed to in talk, and Malachias, his own plan elsewhere, never came (Day 2614): nothing held the hour.
/// A band raised against one enemy or an enemy people's store: anyone at war with them may join, from any people. Its
/// leader alone decides: a rally calls every member to them, and with them a member is their company.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Band {
    pub id: u64,
    pub leader: String,
    pub target: String,
    #[serde(default)]
    pub members: Vec<String>,
    #[serde(default)]
    pub rally: bool,
    /// Where a rally calls its members: the place the leader called it from (Raivo rallied at the
    /// Stair and went on alone to the Necropolis, where Aki came to him fallen); leaving it calls it off.
    #[serde(default)]
    pub at: String,
    pub since: u64,
    /// Gathered by a rally, its members go with the leader as company until this tick.
    #[serde(default)]
    pub march: u64,
}

/// How many days a band holds together.
pub const BAND_DAYS: u64 = 10;
/// How many hours a gathered band marches with its leader.
pub const MARCH_HOURS: u64 = 24;

/// A meeting at a place: its members set out as soon as they are free, who comes first waits there
/// working, and when all have come the rest go with its first as company (or set off together to
/// `then`). Agreed in talk, it is kept or broken, and trust follows. It had a clock hour: of 48 met in
/// sessions 1195-1204 most were the same daily search, partners rested up to 13h for the hour, and a
/// "meet now" between two already together made no meeting at all (25 of 72 agreed).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Meeting {
    pub id: u64,
    pub place: String,
    pub at: u64,
    pub what: String,
    pub members: Vec<String>,
    /// Those who have been there in its hours.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub came: Vec<String>,
    /// Where those who came set off together at its hour, the one who put it forward leading.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub then: String,
    /// A gathering the voice called (hours of company after): who comes waits there, working, and
    /// when all have come the rest go with its first as company for these hours. Two players' men
    /// never met: the first there found something of his own to do and left (Oct 31 2026).
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub gather: u64,
    /// Agreed in talk (not called by the voice): kept or broken moves trust, and it whispers nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub agreed: bool,
}

/// The hours of company after a meeting agreed in talk.
pub const COMPANY_HOURS: u64 = 4;
/// The hours past its hour a meeting holds those who came, and the voice's company by default.
pub const GATHER_HOURS: u64 = 12;

/// How many oaths one may be sworn to, and how many may swear one.
pub const OATHS: usize = 3;
pub const THREADS: usize = 3;

/// Whispers that may wait behind the one carried, each taken up when the last is set down: a
/// great work wants steps (a guard wants a bed first), and Brotherhood whispers were pushed out
/// unanswered, two of three, when a new one came (Oct 29 2026). Players sent there to build long
/// chains without an agent; a whisper sent plainly still replaces them all.
pub const WHISPER_QUEUE: usize = 4;

/// The hours a whisper may keep one waiting, whole, before it is set down ("idle").
pub const WHISPER_IDLE: u32 = 2;

pub const OATH_MEMBERS: usize = 8;

/// A scheme or tie one carries over days, in one's own words.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Thread {
    pub with: Vec<String>,
    pub aim: String,
    pub next: String,
    pub since: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Proposal {
    pub id: u64,
    pub by: String,
    #[serde(flatten)]
    pub motion: Motion,
    pub why: String,
    pub tick: u64,
    /// Votes cast the night before by members who will not be at the meeting (true: yes).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ballots: BTreeMap<String, bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Relation {
    /// -5..5. Engine nudges once ran unclamped, to -99 in w1; loading clamps them.
    #[serde(deserialize_with = "trust_scale")]
    pub trust: i32,
    pub feeling: String,
    pub note: String,
}

impl Relation {
    /// Move trust by `by`, kept within -5..5.
    pub fn shift(&mut self, by: i32) {
        self.trust = (self.trust + by).clamp(-5, 5);
    }
}

fn trust_scale<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    Ok(<i32 as Deserialize>::deserialize(d)?.clamp(-5, 5))
}

/// A concrete thing a goal needs. The engine turns targets into "what is
/// missing and where to get it" hints in the character's view.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Target {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub craft: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub have: Option<Bag>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Goal {
    pub text: String,
    #[serde(default)]
    pub targets: Vec<Target>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Memory {
    pub tick: u64,
    pub text: String,
}

/// The one feeling that rules a character now (mood.rs): raised by what befalls them, fading by itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mood {
    /// By id in `moods.json`.
    pub kind: String,
    /// 0-100, halving every two days.
    pub strength: f32,
    /// What brought it on, in a few words.
    pub cause: String,
    /// At whom: a character or a people (empty: no one).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub target: String,
    pub tick: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Coat {
    pub item: String,
    pub hits: u32,
}

/// A theft nobody saw: its traces stay at the place a week.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Clue {
    pub tick: u64,
    pub place: String,
    pub thief: String,
    pub victim: String,
    pub items: Bag,
    /// Dregs of a dose slipped into the victim's food, not a theft: only a tracing glass reads them.
    #[serde(default)]
    pub poison: bool,
    /// Those who have worked out who did it.
    #[serde(default)]
    pub solved_by: Vec<String>,
    /// The robbed people, whose folk may answer the alarm.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub people: String,
    /// Of `solved_by`, those who saw only a mask: they know the deed, not whose people did it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub masked: Vec<String>,
    /// Its robbed people has laid a claim for it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub claimed: bool,
    /// The trail to an inside hand: `thief` is one of the robbed people in the pay of `let_in`, who stole.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub let_in: String,
    /// Of `items`, goods its victim had themselves stolen this week: they carry no claim (Archeon
    /// took from Mara Quill what she had taken from Ashford, and the Library was paid for it).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hot: Bag,
    /// It took named works or relics, which their owners know on sight: it stands a month, not a week.
    #[serde(default, skip_serializing_if = "is_false")]
    pub marked: bool,
    /// Of the robbed, those who saw its marked goods on another than the thief: they know where they are, not who took them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub eyed: Vec<String>,
    /// Studies of it by the robbed people's folk that named no one: the case file each later study builds on.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub studies: u32,
}

impl Clue {
    /// The tick its trail goes cold.
    pub fn until(&self) -> u64 {
        self.tick + if self.marked { 30 } else { crate::actions::CLUE_DAYS } * 24
    }
}

/// A theft the robbed people (`from`) proved against one of another people's folk (`against`): a
/// claim their council answers by paying `coins` or giving the thief up; refused or left
/// unanswered at its next meeting, a grievance (`until` set): a cause of war, the thief known to all as one,
/// and the robbed people's folk may raid the thief's people's store for it, war or none, till
/// `taken` reaches `by_force()` (the Brotherhood refused 1,355, 6,750 and 1,323, sessions 1855-1859). Ashford
/// named Ted, Mikey, Jaquki, Velora and Bennet for 80,815 coins stolen, and nothing followed
/// (sessions 1648-1649).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Wrong {
    pub from: String,
    pub against: String,
    pub thief: String,
    pub coins: u32,
    pub tick: u64,
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub until: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub taken: u32,
}

impl Wrong {
    /// What a grievance lets the robbed take by force: the claim and half again for the raid's
    /// costs, so refusing costs more than paying (sessions 1880-1892: some 45 claims refused, 4 paid).
    pub fn by_force(&self) -> u32 {
        self.coins + self.coins / 2
    }
}

/// Goods moved between pack and stockpile lately: when, which way (true: in), how many, and
/// whether it was taken goods put back. Reads the old `[tick, in]` pairs, as holding back none.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Moved(pub u64, pub bool, #[serde(default)] pub u32, #[serde(default)] pub bool);

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Mind {
    pub memories: Vec<Memory>,
    /// One's own story: what still matters from memories older than a few days.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub story: String,
    /// The night prompt variant that made today's plan ("" for the plain one), for health.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub night_variant: String,
    /// A skill whose recipes the night shows in full, as for one's trades.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub study: String,
    pub relations: BTreeMap<String, Relation>,
    pub knowledge: Vec<String>,
    pub lessons: Vec<String>,
    /// Schemes and ties carried over days (at most THREADS), rewritten each night.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub threads: Vec<Thread>,
    pub goals: Vec<Goal>,
    pub plan: String,
    /// The crew word: what one asked of one's people last night (a `kin_known` creed), seen by them
    /// till the next night (the Brotherhood's proposal, session 1559).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ask: String,
    /// What one believes, in one's own words (at most BELIEF lines): of the voice, the gods, one's
    /// faith, death. A living memory the night rewords a line at a time, only when something stirs
    /// it (Ossi, Nov 30 2026: wonder at whence the whispers come; changing, but not all at once).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub belief: Vec<String>,
    /// When the night last weighed it.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub believed: u64,
    /// What last night asked to look up (lore.rs), answered in tonight's view.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub look: Vec<String>,
    /// What happened to or around the character since the last night.
    pub today: VecDeque<String>,
    /// When the character last talked with each person.
    #[serde(default)]
    pub last_talk: BTreeMap<String, u64>,
    /// When each person last turned down this character's offer.
    #[serde(default)]
    pub turned_down: BTreeMap<String, u64>,
    /// When each good last went into the home (true) or out of it (false).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stashed: BTreeMap<String, (u64, bool)>,
    /// The same for the people's stockpile, with how many went that way.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stocked: BTreeMap<String, Moved>,
    /// When each ware was last cried at a price (`hawk`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cried: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity {
    pub action: crate::actions::Action,
    pub label: String,
    pub started: u64,
    pub ends: u64,
    pub why: String,
    /// Items delivered when the activity completes (gathered or crafted goods).
    #[serde(default)]
    pub pending: Bag,
    /// What the work already used up (a craft's inputs), returned in part if it is cut short.
    #[serde(default, skip_serializing_if = "Bag::is_empty")]
    pub spent: Bag,
    /// Skill practised at completion; absent for legacy activities already credited at their start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub practice: Option<String>,
    /// Beside others at the same skill: a quarter more done (if one joined them) and learnt.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub crew: bool,
    /// How many others work at it beside one, the most seen while at it: each teaches a quarter more, up to three.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub crew_size: u32,
    /// Beside a far better hand at the same skill: twice the learning.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mentor: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Character {
    pub id: String,
    /// Made by a person through the site; the others make room for them.
    #[serde(default)]
    pub player: bool,
    pub name: String,
    pub faction: String,
    pub species: String,
    pub place: String,
    pub persona: String,
    pub seed_goal: String,
    pub leader: bool,
    pub skills: BTreeMap<String, f32>,
    /// The tick each skill was last practised; past the skill cap the oldest fades.
    #[serde(default)]
    pub skill_used: BTreeMap<String, u64>,
    pub inventory: Bag,
    /// Prices cried on goods in one's pack: anyone where one stands buys them at once (`hawk`).
    #[serde(default, skip_serializing_if = "Bag::is_empty")]
    pub wares: Bag,
    pub coins: u32,
    pub hunger: f32,
    pub thirst: f32,
    pub health: f32,
    pub alive: bool,
    pub asleep: bool,
    pub reputation: i32,
    pub activity: Option<Activity>,
    pub last_failure: Option<String>,
    pub mind: Mind,
    /// Prompt genes this one thinks with, kept for good (genes.rs); empty for folk dealt anew each day.
    #[serde(default, skip_serializing_if = "Genome::is_empty")]
    pub genome: Genome,
    /// Every decision's reasoning, newest last (trimmed).
    pub thoughts: VecDeque<Thought>,
    /// Steady work the engine repeats without asking until something calls for a choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steady: Option<Steady>,
    /// Something happened to or beside them since they last chose: the engine asks them next.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stirred: bool,
    /// A dose of poison hurt them since they last chose: no second dose until they have had a choice.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dosed: bool,
    /// Hours awake, less what sleep has given back: tiredness slows one and at last drops one asleep.
    #[serde(default)]
    pub tired: f32,
    /// The tick of one's last night's reflection: the next comes with the next sleep after half a day.
    #[serde(default)]
    pub reflected: u64,
    /// Poison on one's weapon: it rides the next blows that land.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coated: Option<Coat>,
    /// A minstrel's battle hymn: until the tick, this much on one's hit and blows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heartened: Option<(u64, i32)>,
    /// Footwork drilled at a training yard: until the tick, this much harder to hit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guarded: Option<(u64, i32)>,
    /// The player's last whisper; heard for a day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whisper: Option<Whisper>,
    /// Whispers waiting their turn behind it, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queued: Vec<Whisper>,
    /// Earlier whispers with what came of them, newest last (the last four).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub whispers: Vec<Whisper>,
    /// The last thing they asked their voice, open until it answers (a friend of the user's, Nov 19 2026:
    /// a character that asks its player is a new way to play). The next is due by `asking`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<Asked>,
    /// How their player would be asked: "" (by night, about every two real days), "off", or who and how
    /// often as "night:150", "day:6", "both:1" (game days between questions; ASK_EVERY).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub asking: String,
    /// When their people's player last did anything on the site (whispered, answered, marked, set a
    /// lever...): a question left unanswered puts asking to sleep until then (Character::may_ask).
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub voice_seen: u64,
    /// Their player asked for a question (🔔 on the card, `asking` "now"): they ask at their next
    /// prompt, by night or day, whatever `asking` says.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub called: bool,
    /// When one of their people last fell to another's hand: their next question to the voice is
    /// how the people should answer it (ask kind "stir"), and asking it clears this for all their kin.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub struck: u64,
    /// What they told their voice of their own accord by night, newest last (at most TIPS): a find, a
    /// secret, a weakness or a chance, and what could be done with it (a friend of the user's, Dec 2
    /// 2026: "I never knew of the maps, or that some weakness was to be found").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tips: Vec<Tip>,
    /// The people whose players whisper them, once a player character has gone over to another
    /// (empty: their own). The new people's players see no whispers on their card; the old see them still.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub voice_of: String,
    /// The voice's long way for them (a path), held until their night says it is walked or let go,
    /// and the last ones set down, newest last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<Whisper>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<Whisper>,
    /// A private aim nobody else is told; it can set the character against
    /// friends. Shown only in their own prompts.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub secret: String,
    /// How they take a bidding, by id in natures.json or in their player's own words: picked once
    /// by their night while empty (or set by their player, once a week) and told beside every whisper; told only "as who you are", a murderous thief bid
    /// help gave it like anyone (Nov 7 2026).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub nature: String,
    /// Skills their player marked, as in Ultima Online: "down" learns nothing, gives way first past the cap
    /// and leaves the day's menu; "lock" neither grows nor fades. Unmarked skills grow (players,
    /// Nov 7 2026: a thief who performs for tips all day should be told to stop).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub marks: BTreeMap<String, String>,
    /// On patrol at war: the engine has them fall on an enemy here they would beat, burn what of
    /// the enemy's stands unguarded here, or set off for the nearest such, without asking.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub patrol: bool,
    /// Held to defence by their player: they strike no one off their people's land, raid, waylay,
    /// burn, or raise or join a band (a Brotherhood player, Nov 15 2026: defending they won, and each
    /// time their folk went alone they died; they would choose when to strike).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hold: bool,
    /// Where what one brings home goes when the engine unpacks one's pack there: "" one's own home
    /// or chest, "people" one's people's store, "half" half of each. The night's choice, or a player's.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub share: String,
    /// The feeling that rules them now, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mood: Option<Mood>,
    /// A weakness by id in `flaws.json`, held to by the engine.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub flaw: String,
    /// Hours since a flaw's craving was last met.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub craving: u32,
    /// Hours left drunk.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub drunk: u32,
    /// Drunk and not yet blurted one's secret this time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub blurt: bool,
    /// The purse last hour, to tell whether it grew.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub purse: u32,
    /// A flaw weakened by a vow kept (its worst gone, its hunger slower); a relapse makes it strong again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub eased: bool,
    /// Sworn at night to master one's flaw.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vowed: bool,
    /// Hours of the vow kept toward the flaw's next weakening.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub kept: u32,
    /// Whom one wed in talk, kept past death: if one's people ends, the spouse's people inherits it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub spouse: String,
    /// Wed in secret: only the two peoples, and those who pry it out or are told, know.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wed_secret: bool,
    /// Strong drink taken lately, halved each day: enough of it makes a drunkard.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tipple: u32,
    /// A strength by id in `virtues.json`, held to by the engine.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub virtue: String,
    /// The virtue fades for want of its deed: as long again and it is gone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fading: bool,
    /// Hours since the virtue's deed was last done.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub idle: u32,
    /// Debts repaid and orders delivered in a row, no debt broken: enough of them make a good word.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub word: u32,
    /// The tick a fever breaks by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fever: Option<u64>,
    /// Hours left of each kind of good a cook's dish did (`content::BOONS`).
    #[serde(default, skip_serializing_if = "Bag::is_empty")]
    pub boons: Bag,
    /// The tick a hold last fell on them: once a day at most.
    #[serde(default)]
    pub held_up: u64,
    /// Until this tick a loose-tongue drink has them babbling: prying into them hardly fails.
    #[serde(default)]
    pub loose_until: u64,
    /// Until this tick a drilled bearer (a drill rite eaten at): 2 wounded a litter, guards fought together.
    #[serde(default)]
    pub drilled: u64,
    /// The tick of one's last try at stealing, caught or not.
    #[serde(default)]
    pub stole: u64,
    /// The tick one was last caught stealing: known as a thief for a week.
    #[serde(default)]
    pub caught: u64,
    /// Caught robbing one's own people's store: barred from it until this tick.
    #[serde(default)]
    pub barred: u64,
    /// The day one's reckoning tool (a harbor abacus) last bettered a caravan sale: once a day.
    #[serde(default)]
    pub haggled: u64,
    /// Dead, but their spirit waits to be called back: the undead's at their people's home,
    /// those asked back at the altar.
    #[serde(default)]
    pub spirit: bool,
    /// A lich (Nagash, the player's own): slain, it is gone for good, and every minion of its people
    /// crumbles with it; the valley's quest is to destroy it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lich: bool,
    /// Coins offered at the altar toward raising this one.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offered: u32,
    /// When and of what they died ("hunger and thirst at Tidewood"); unknown for the long dead.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub died_of: String,
    #[serde(default)]
    pub died: u64,
    /// The dead character whose kin this one came as (kin came until Oct 31 2026).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kin_of: String,
    /// The two trades taken up at night; until the first choice every skill grows in full.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub professions: Vec<String>,
    /// Their skills, as content named them that night.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profession_skills: Vec<String>,
    /// When the trades were last changed: a few days must pass before the next change.
    #[serde(default)]
    pub professed: u64,
    /// Held in a gaol here until this tick, unless someone pays this bail.
    #[serde(default)]
    pub gaoled: u64,
    #[serde(default)]
    pub bail: u32,
    /// In fetters until this tick, put on by this one: no travelling till then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fettered: Option<(u64, String)>,
    /// The worth of the theft one was seized for where no gaol stood: bound, they are held for it
    /// when handed over at a gaol.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub theft_worth: u32,
    /// Whom one goes with as their company: one sets off when they do, the same road, and stands
    /// with them in their fights, until one sets off alone or parts.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub follows: String,
    /// Held by the voice's gathering until this tick: waiting at it, or in its company; one does
    /// not set off alone or part (save for food or water).
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub held: u64,
    /// One's own chest at one's people's home, for those without a home of their own there:
    /// coins put into the people's store went to its treasury, where only a council could spend
    /// them (Ashford held 26,577 coins and its people 120, Oct 25).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub chest: Bag,
    /// What the armoury lent one from one's people's store: still theirs, so no market buys it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lent: Bag,
    /// Goods one took out of one's people's store and has not put back: put back, the treasury
    /// does not buy them (it buys only what the store lacks and one brings in).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub drawn: Bag,
    /// What one paid one's people's treasury today for goods taken from a store short of them:
    /// item -> (pieces, coins). Put back or into one's people's building, the coins come back; cleared at midnight.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub paid: BTreeMap<String, (u32, u32)>,
    /// Gear one put back that the armoury lent: it lends one none of it again until one takes it out
    /// oneself. Beard and Ted stored their lent greataxes for the Pact's reserve and dawn handed them
    /// back, seven times in session 1557 (chat notes 348.1, 350.1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declined: Vec<String>,
    /// Gear their player set them (the user, Nov 30 2026): slot (near, far, armor, shield, ammo,
    /// ward, tool) -> item. They fight with it once carried, no market takes it, and at home the
    /// engine takes it up from their own home or their people's store (lent, the people's still).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub kit: BTreeMap<String, String>,
    /// Masked as someone else until a tick: others here see this name, people and alias.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guise: Option<Guise>,
    /// The faith one holds, by name; empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub faith: String,
    /// How firmly one keeps one's faith (0-100): sermons of it raise it, other faiths' sermons and
    /// days without hearing one's own wear it down; below DOUBT one may leave it. Ted took up three
    /// faiths in an hour, free and at once (4,199 of w1's 12,706 faith events, Nov 25 2026).
    #[serde(default = "half")]
    pub conviction: f32,
    /// The last sermon one heard, whoever's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sermon: Option<Sermon>,
    /// What one last saw at each place, or was told of, and when: the ground, what was left to
    /// gather and the stalls are known by going there, not seen from afar.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub seen: BTreeMap<String, Seen>,
    /// Whom one last saw awake beside one, where and when, by the id they go by (a mask's alias):
    /// for the mirror, what one's people know of someone (the user, Oct 29 2026).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sighted: BTreeMap<String, Sighting>,
    /// Where one has lately stood, the last hour at each, newest last (at most TRAIL): the tracks a
    /// tracker reads where they stand (the user, Nov 17 2026: a tracking skill).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trail: Vec<Sighting>,
    /// What one found out by spying and prying, or was told of it, true when learnt; kept by the
    /// engine, not the night, which rewrote pried finds away (at most INTEL, oldest first).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub intel: Vec<Intel>,
    /// A people's agents offered them a place among it, till the tick (a shadow council's poach): they may
    /// forswear their own at its home with no one vouching.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lured: Option<(String, u64)>,
    /// One's standing among other peoples, by people (0-100): dealings with their folk and time
    /// among them unseen raise it, being caught spying or stealing on them burns it. A spy learns
    /// only what it earns (the user, Nov 17 2026: a spy in a people's home saw everything at once).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub trust: BTreeMap<String, f32>,
    /// When one last dealt with each other people (a trade, gift, order, debt paid, site work, letter by
    /// bird, an hour at their home unmasked): standing above KNOWN fades without it (World::fade_standing).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dealt: BTreeMap<String, u64>,
    /// Who has bought them as their eyes among their own people, and until when (actions::Bribe).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_pay: Option<(String, u64)>,
    /// Blood one holds against someone, kept by the engine, as the night rewrote trust: Corvin
    /// trusted Rufus 5 after Rufus slew him, and Handyman Pete -2 (w1, Nov 2 2026).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grudges: Vec<Grudge>,
}

pub const INTEL: usize = 8;
/// Places one's tracks remember.
pub const TRAIL: usize = 6;
/// Hours tracks can be read after one has gone.
pub const TRACKS_KEEP: u64 = 24;
/// What a blood price is, in coins given to one who holds the blood.
pub const BLOOD_PRICE: u32 = 500;
/// Days blood is held before it fades unavenged.
pub const BLOOD_DAYS: u64 = 30;

/// A death one holds against its doer: one's own, a spouse's, one of one's people's or a dear
/// one's. It ends when the doer dies, pays a blood price or is forgiven, or after BLOOD_DAYS.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Grudge {
    pub against: String,
    pub victim: String,
    pub tick: u64,
    pub place: String,
    /// A poisoning whose doer the holder has not worked out.
    #[serde(default, skip_serializing_if = "is_false")]
    pub unknown: bool,
    /// Coins' worth the holder's people took from the doer's in feud raids for this death (actions::feud).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub taken: u32,
    /// When the doer's people's council was last asked the wergild for it.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub asked: u64,
}
/// What one breaking a sealed treaty forfeits to its notary, in times the sealing fee.
pub const NOTARY_FORFEIT: u32 = 10;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Intel {
    pub tick: u64,
    /// The character or people it is about.
    pub about: String,
    pub text: String,
    /// Secret alliances it lays bare, as `pact_key`s, and secret marriages, as `wed_key`s.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pacts: Vec<String>,
    /// Who told it; None when one found it out oneself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// A spy's count of a people's home as it stood: what a raid there was up against. The night
    /// weighs a raid by this, never by the truth it cannot see (the user, Nov 3 2026).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<Guard>,
}

/// A people's home as a spy counted it: guards and minions, its walls' defense, and all it
/// would stand against a raid (its folk at home, guards, walls three times, its banner).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Guard {
    pub minions: u32,
    pub walls: i32,
    pub defense: i32,
    /// Of `defense`, what its folk at home stood, awake or asleep: who sleeps does not stand.
    #[serde(default)]
    pub folk: i32,
    /// Its treasury as the counting guessed it, by the coin seen going in and out: what a thief
    /// knows of an enemy hoard (the user, Nov 20 2026: not the treasury as it stands tonight).
    #[serde(default)]
    pub treasury: u32,
}

/// A secret marriage, as intel names it.
pub fn wed_key(a: &str, b: &str) -> String {
    format!("wed:{}", pact_key(a, b))
}

/// Two peoples' secret alliance, named the same from either side.
pub fn pact_key(a: &str, b: &str) -> String {
    if a < b { format!("{a}+{b}") } else { format!("{b}+{a}") }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sighting {
    pub tick: u64,
    pub place: String,
    /// The coins they carried, seen up close (beside one): what a thief knows of a purse is
    /// what one of theirs saw (the user, Nov 20 2026: told of purses never seen was teleported).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub purse: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Seen {
    pub tick: u64,
    pub ground: Bag,
    /// What was left to gather, by item; None when only the ground is known (a ruin heard of).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock: Option<Bag>,
    /// Others' stalls there with goods, by owner.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stalls: BTreeMap<String, Stall>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Guise {
    pub name: String,
    /// The id others use for them while masked ("stranger22931"); it leads to the wearer.
    pub alias: String,
    #[serde(default)]
    pub faction: String,
    pub until: u64,
}

/// Goods someone buried, and the map (a work's id) drawn of the spot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hoard {
    pub map: String,
    pub place: String,
    pub by: String,
    pub goods: Bag,
}

/// A rumour spread at an inn or crossroads, told there without its source.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rumor {
    pub by: String,
    pub tick: u64,
    pub text: String,
}

/// Coins set on someone's head, taken from the setter's purse; the one who kills them in a
/// fight takes them, and they go back to the setter if the target dies some other way.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bounty {
    pub target: String,
    pub by: String,
    pub coins: u32,
}

impl Character {
    /// Someone new to the valley: fed, whole, awake, with nothing yet but their first goal.
    pub fn new(id: &str, name: &str, faction: &str, species: &str, place: &str, persona: &str, seed_goal: &str) -> Character {
        Character {
            id: id.into(),
            player: false,
            name: name.into(),
            faction: faction.into(),
            species: species.into(),
            place: place.into(),
            persona: persona.into(),
            seed_goal: seed_goal.into(),
            leader: false,
            skills: BTreeMap::new(),
            skill_used: BTreeMap::new(),
            inventory: Bag::new(),
            wares: Bag::new(),
            coins: 0,
            hunger: 20.0,
            thirst: 20.0,
            health: 100.0,
            alive: true,
            asleep: false,
            reputation: 0,
            activity: None,
            last_failure: None,
            mind: Mind { goals: vec![Goal { text: seed_goal.into(), targets: vec![] }], ..Default::default() },
            genome: Genome::default(),
            thoughts: VecDeque::new(),
            whisper: None,
            queued: vec![],
            voice_of: String::new(),
            path: None,
            paths: vec![],
            coated: None,
            heartened: None,
            guarded: None,
            steady: None,
            gaoled: 0,
            bail: 0,
            stirred: false,
            dosed: false,
            tired: 0.0,
            reflected: 0,
            whispers: vec![],
            asked: None,
            tips: vec![],
            asking: String::new(),
            voice_seen: 0,
            called: false,
            struck: 0,
            secret: String::new(),
            nature: String::new(),
            marks: BTreeMap::new(),
            patrol: false,
            hold: false,
            share: String::new(),
            mood: None,
            flaw: String::new(),
            craving: 0,
            drunk: 0,
            blurt: false,
            purse: 0,
            eased: false,
            vowed: false,
            kept: 0,
            spouse: String::new(),
            wed_secret: false,
            tipple: 0,
            virtue: String::new(),
            fading: false,
            idle: 0,
            word: 0,
            fever: None,
            boons: Bag::new(),
            held_up: 0,
            loose_until: 0,
            drilled: 0,
            stole: 0,
            caught: 0,
            barred: 0,
            haggled: 0,
            spirit: false,
            lich: false,
            offered: 0,
            died: 0,
            died_of: String::new(),
            kin_of: String::new(),
            professions: vec![],
            profession_skills: vec![],
            professed: 0,
            fettered: None,
            theft_worth: 0,
            follows: String::new(),
            held: 0,
            chest: Bag::new(),
            lent: Bag::new(),
            drawn: Bag::new(),
            paid: BTreeMap::new(),
            declined: Vec::new(),
            kit: BTreeMap::new(),
            guise: None,
            faith: String::new(),
            conviction: 50.0,
            sermon: None,
            seen: BTreeMap::new(),
            sighted: BTreeMap::new(),
            trail: vec![],
            intel: vec![],
            lured: None,
            trust: BTreeMap::new(),
            dealt: BTreeMap::new(),
            in_pay: None,
            grudges: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Whisper {
    pub tick: u64,
    pub text: String,
    /// What came of it, kept with it because thoughts are trimmed within days: the
    /// decisions of the day it was heard, and that night their own word on it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub did: Vec<Thought>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub answer: String,
    /// The next deed toward it, set by the night.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub step: String,
    /// When the character's night set it down: it then leaves their mind.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub done: u64,
    /// How they set it down: "done", "mine" (made their own, in their goals and story), "let go",
    /// "idle" (it kept them waiting, whole, and the engine set it down), or "replaced" (the voice
    /// sent another in its place).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub how: String,
    /// The question of theirs it answers, when it is the voice's answer.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub asked: String,
}

/// A question one of the voice's own puts to it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asked {
    pub tick: u64,
    pub text: String,
    /// What it asks of (ASK_KINDS, or "mark": a skill of their trade, or one they would study, marked ▼), and who wrote it: the night or the day.
    pub kind: String,
    pub from: String,
    /// When the voice answered (0: open).
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub answered: u64,
    /// The player's 👍 (1) or 👎 (-1) on the question.
    #[serde(default, skip_serializing_if = "is_zero_i8")]
    pub rated: i8,
}

/// What one of the voice's own told it unasked, and the player's 👍 (1) or 👎 (-1) on it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tip {
    pub tick: u64,
    pub text: String,
    #[serde(default, skip_serializing_if = "is_zero_i8")]
    pub rated: i8,
}

/// Tips a character keeps for their player, who may be away for days.
pub const TIPS: usize = 4;

fn is_zero_i8(n: &i8) -> bool {
    *n == 0
}

/// Game days between a character's questions to their voice unless their player sets otherwise:
/// about two real days, w1 playing ~146 game days a real day (Nov 2026), a game day ~10 minutes.
/// Rare to begin with, more if the questions are liked (the user, Nov 19 2026).
pub const ASK_EVERY: u64 = 300;

/// What a question to the voice is about, dealt in turn so that every kind is tried (the user,
/// Nov 19 2026: "I want to test all kinds of questions"): kind, and how the prompt asks for it.
pub const ASK_KINDS: &[(&str, &str)] = &[
    ("choice", "a crossroads for you and your people in the valley (a rival, an ally, a war, a great work, a market to win), not the day's next step nor your own doubts or what the voice is: name the two or three ways it could go and ask which"),
    ("open", "what you most need of it now to get on in the valley (a deed to do, a foe to face, an ally to win, a prize to seek), not about yourself or what the voice is"),
];

/// What a question asks when one of their people fell to another's hand (Character::struck). The
/// kind that asked what the voice is, why it chose them and whether to trust it got 7 of a player's
/// 15 👎 and no 👍: "it only questioned, never a smart question that moves the game, like planning
/// revenge or war or a defensive pact when someone has killed your people" (a Brotherhood player,
/// Dec 2 2026, while the Pact's defenders slew Rufus 13 times and his questions asked what the voice wanted).
pub const STIR: &str = "about the blow your people took (kin of yours slain lately: by whose hand, and why): name two or three ways your people could answer it (a blood price, a war motion in council, a defensive pact with another people, a raid back, a truce) and ask which, and against whom";

/// Game days between one's questions however often their people are struck.
pub const STIR_GAP: u64 = 30;

impl Whisper {
    pub fn new(tick: u64, text: String) -> Whisper {
        Whisper { tick, text, did: vec![], answer: String::new(), step: String::new(), done: 0, how: String::new(), asked: String::new() }
    }
}

impl Character {
    /// The kind of question this one may put to the voice now, by night or by day ("night", "day"):
    /// only a player's own, as often as the player set (`asking`).
    pub fn may_ask(&self, tick: u64, by: &str) -> Option<(&'static str, String)> {
        let set = match self.asking.as_str() {
            "" => Some(("night", ASK_EVERY)),
            "off" => None,
            a => a.split_once(':').and_then(|(f, d)| Some((f, d.parse::<u64>().ok()?.max(1)))),
        };
        let (from, days) = match set {
            Some(s) => s,
            None if self.called => ("both", ASK_EVERY),
            None => return None,
        };
        let n = tick / 24 + self.id.bytes().map(u64::from).sum::<u64>();
        // A skill of their own trade their player marked ▼ is asked of first, then every other
        // question: Beard the Blacksmith, smithing 0 under his player's ▼ and whispered to forge a
        // greataxe, begged 31 times in night asides (which no player reads) to have it lifted (Nov 2026).
        // So is one their night wants to learn ("study"): Alban, a commission asking beekeeping 10 under
        // his ▼, and Velora, whispered that glazing was hers again while its ▼ stood, asked only in asides (Nov 30 2026).
        let mut faded: Vec<&str> = self.profession_skills.iter().filter(|k| self.marks.get(*k).is_some_and(|m| m == "down")).map(String::as_str).collect();
        if !self.mind.study.is_empty() && !faded.contains(&self.mind.study.as_str()) && self.marks.get(&self.mind.study).is_some_and(|m| m == "down") {
            faded.push(&self.mind.study);
        }
        let mark = !faded.is_empty() && self.asked.as_ref().is_none_or(|q| q.kind != "mark");
        // The first questions are spread over the days between, not all asked the first night.
        // One left unanswered when the next falls due puts asking to sleep until their people's player
        // is back on the site, and then the next is asked at once: three peoples' players never answered,
        // and their 13 questions stood 2 to 288 game days old on their cards (the user, Nov 22 2026).
        let awake = self.asked.as_ref().is_none_or(|q| q.answered > 0 || self.voice_seen > q.tick);
        let stir = awake && self.struck > 0 && self.asked.as_ref().is_none_or(|q| self.struck > q.tick && tick >= q.tick + STIR_GAP * 24);
        let due = self.called
            || stir
            || match &self.asked {
                Some(q) => tick >= q.tick + days * 24 && awake,
                None => mark || n % days == 0,
            };
        // By day only what cannot wait for the night: the day's questions asked where to sell fish and
        // which way to the candles, and got 👎 (Dec 2026); the rest wait for the night, whatever the setting.
        let by_ok = match by {
            "day" => self.called || ((stir || mark) && (from == "day" || from == "both")),
            _ => true,
        };
        if !self.player || !self.alive || !by_ok || !due {
            return None;
        }
        if stir {
            return Some(("stir", STIR.to_string()));
        }
        if mark {
            return Some(("mark", format!("about your {}, which it lets fade (▼) so no work or lesson teaches it: if you want it to grow, ask it to lift the mark and say why; if you are content to let it fade, ask what you most need of it instead", faded.join(" and "))));
        }
        let (kind, what) = ASK_KINDS[(n % ASK_KINDS.len() as u64) as usize];
        Some((kind, what.to_string()))
    }

    /// Set the carried whisper down as `how`, and take up the next one waiting, heard from now.
    /// The path set down: walked ("done"), let go, or replaced by the voice; empty text only sets it down.
    pub fn set_path(&mut self, tick: u64, text: String, how: &str) {
        if let Some(mut p) = self.path.take() {
            (p.done, p.how) = (tick, how.to_string());
            self.paths.push(p);
            if self.paths.len() > 3 {
                self.paths.remove(0);
            }
        }
        if !text.is_empty() {
            self.path = Some(Whisper::new(tick, text));
        }
    }

    pub fn set_down_whisper(&mut self, tick: u64, how: &str) {
        let Some(mut w) = self.whisper.take() else { return };
        (w.done, w.how) = (tick, how.to_string());
        self.whispers.push(w);
        if self.whispers.len() > 4 {
            self.whispers.remove(0);
        }
        if !self.queued.is_empty() {
            let mut next = self.queued.remove(0);
            next.tick = tick;
            self.whisper = Some(next);
        }
    }

    /// The dead carry no whisper: Beard's of tick 148549 stood as carried some 570 hours after he
    /// died (chat note 372.1). It and the line behind it are set down "died".
    pub fn whispers_die(&mut self, tick: u64) {
        while self.whisper.is_some() {
            self.set_down_whisper(tick, "died");
        }
    }

    /// A skill marked ▼ that the voice's own words (a whisper, an answer, a path) name is lifted: it would
    /// not ask what it forbids (Velora, whispered that glazing was released, kept its ▼ and asked in night
    /// asides to have it applied; the user, Nov 30 2026). One who meant "stop" marks it ▼ again.
    /// The skills lifted.
    pub fn lift_named_marks(&mut self, text: &str) -> Vec<String> {
        // As the site's downNamed: "investigate" names investigation, a skill's own name never another's.
        let lower = text.to_lowercase();
        let words: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| !w.is_empty()).collect();
        let stem = |k: &str| if k.len() <= 5 { k.to_string() } else { k[..(k.len() - 3).max(5)].to_string() };
        let named: Vec<String> = self.marks.iter().filter(|(k, m)| *m == "down" && words.iter().any(|w| w == k || (!self.skills.contains_key(*w) && !self.marks.contains_key(*w) && w.starts_with(&stem(k))))).map(|(k, _)| k.clone()).collect();
        for k in &named {
            self.marks.remove(k);
        }
        if !named.is_empty() {
            if let Some(q) = self.asked.as_mut().filter(|q| q.kind == "mark" && q.answered == 0) {
                q.answered = q.tick.max(1);
            }
        }
        named
    }

    /// A player's whisper joins the line behind the one carried; the line full, it takes the last place.
    pub fn hear_whisper(&mut self, tick: u64, text: String) {
        let w = Whisper::new(tick, text);
        if self.whisper.is_none() {
            self.whisper = Some(w);
            return;
        }
        if self.queued.len() >= WHISPER_QUEUE {
            let mut old = self.queued.pop().unwrap();
            (old.done, old.how) = (tick, "replaced".into());
            self.whispers.push(old);
            if self.whispers.len() > 4 {
                self.whispers.remove(0);
            }
        }
        self.queued.push(w);
    }

    /// A whisper carried at once, the one carried before waiting first in line behind it.
    pub fn whisper_now(&mut self, tick: u64, text: String) {
        let carried = self.whisper.is_some();
        self.hear_whisper(tick, text);
        if let (true, Some(new)) = (carried, self.queued.pop()) {
            let old = self.whisper.replace(new).unwrap();
            self.queued.insert(0, old);
        }
    }

    /// The player takes one whisper back, carried (the next is taken up) or waiting.
    pub fn drop_whisper(&mut self, tick: u64, text: &str) -> bool {
        if self.whisper.as_ref().is_some_and(|w| w.text == text) {
            self.set_down_whisper(tick, "replaced");
            return true;
        }
        let Some(i) = self.queued.iter().position(|w| w.text == text) else { return false };
        let mut w = self.queued.remove(i);
        (w.done, w.how) = (tick, "replaced".into());
        self.whispers.push(w);
        if self.whispers.len() > 4 {
            self.whispers.remove(0);
        }
        true
    }

    /// The player hushes the voice: the whisper carried and all waiting are set down unfinished.
    pub fn hush(&mut self, tick: u64) {
        while self.whisper.is_some() {
            self.set_down_whisper(tick, "replaced");
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionRequest {
    pub code: String,
    pub group: serde_json::Value,
    pub text: String,
    pub tick: u64,
}

/// A region as Logos reads a player's description: four places, the first
/// is the group's home. Amounts and the map come from the engine.
#[derive(Debug, Deserialize)]
pub struct RegionSpec {
    pub places: Vec<RegionPlace>,
}

#[derive(Debug, Deserialize)]
pub struct RegionPlace {
    pub name: String,
    pub kind: String,
    pub description: String,
    #[serde(default)]
    pub resources: Vec<RegionResource>,
}

#[derive(Debug, Deserialize)]
pub struct RegionResource {
    pub item: String,
    pub source: String,
}

/// A world event's news: heard for a day by everyone who can reach the place.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct News {
    pub tick: u64,
    #[serde(default)]
    pub place: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Thought {
    pub tick: u64,
    pub action: String,
    pub why: String,
    #[serde(default)]
    pub failed: Option<String>,
}

/// A craft, gather or rest the character chose, kept up hour after hour while nothing changes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Steady {
    pub action: crate::actions::Action,
    pub label: String,
    pub why: String,
    /// When they chose it, and their health and goal targets met then.
    pub since: u64,
    /// When the deed it was chosen with ends: a next deed waits up to 12 hours after it.
    #[serde(default)]
    pub ends: u64,
    pub health: f32,
    pub met: usize,
    /// A deed named as the next ("then"), done once when the one before ends.
    #[serde(default)]
    pub once: bool,
    /// Where the next deed was to begin: one who fled elsewhere meanwhile is asked again.
    #[serde(default)]
    pub at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "order", rename_all = "snake_case")]
pub enum Order {
    Idle,
    Guard,
    /// `mend`: sent by mending for what it lacked, they go back to mending once the store has it.
    Gather {
        place: String,
        item: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mend: bool,
    },
    Raid { place: String },
    /// Stand at a place away from home and fall on enemies who come there.
    Hold { place: String },
    /// Mend their people's worn buildings at home with what the stockpile holds.
    Mend,
    /// At war, burn the enemy's unguarded buildings near by and fall on its weaker folk there
    /// (the user, Nov 8 2026: troops should fight while their people work).
    Patrol,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Creature {
    pub id: u64,
    pub kind: String,
    pub faction: Option<String>,
    pub place: String,
    pub order: Order,
    pub carrying: Bag,
    pub health: f32,
    /// Travelling until this tick (to `heading`).
    pub busy_until: u64,
    pub heading: Option<String>,
    /// Who raised or hired it: they command it even without leading the faction.
    #[serde(default)]
    pub owner: Option<String>,
    /// The enemy building a patrol set alight: it burns down when the fire has taken (4h), if
    /// none of its people have come to put it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub burning: Option<u64>,
    /// A rite of dread makes it this many percent stronger until `empowered_until`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub empower: u32,
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub empowered_until: u64,
    /// A lord's bane eaten: until then a wild one fights at half its health and half its blows' weight.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub sickened_until: u64,
    /// The treasure (loot.rs) it guards: it keeps to its place.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub guards: u64,
    /// Come from outside (a raid of loot.json): it goes back at this tick with what it carries.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub leaves: u64,
    /// The people whose wagons a raid of the roads (loot.json `roads`) lies in wait for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preys: Option<String>,
    /// The building whose garrison it is (`garrison`): kept free and not counted with the hired.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub post: u64,
}

impl Creature {
    /// A new one, idle and unhurt as creatures start.
    pub fn new(id: u64, kind: &str, faction: Option<&str>, place: &str) -> Creature {
        Creature { id, kind: kind.into(), faction: faction.map(str::to_string), place: place.into(), order: Order::Idle, carrying: Bag::new(), health: 30.0, busy_until: 0, heading: None, owner: None, burning: None, empower: 0, empowered_until: 0, sickened_until: 0, guards: 0, leaves: 0, preys: None, post: 0 }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Ambush {
    /// The faction whose minions are fought: a hold that falls on someone, or the one attacked.
    pub faction: String,
    pub place: String,
    /// A character's id, or "creature:<id>".
    pub victim: String,
    /// The character who strikes; empty when a hold falls on someone.
    pub attacker: String,
    pub stance: String,
    pub mercy: String,
    /// A blow struck unseen: extra d6 on the first blow, before the one attacked can act.
    pub sneak: u32,
    /// The one attacked was asleep: the first blow cannot miss.
    pub sure: bool,
    /// The power of the small blade the blow from hiding is struck with.
    pub blade: u32,
    /// A spell the one who strikes casts as the fight opens.
    pub spell: String,
}

#[derive(Debug, Clone)]
pub struct Offer {
    pub from: String,
    pub to: String,
    pub give: Bag,
    pub want: Bag,
    /// If > 0, `from` receives `want` now but pays `give` within this many hours (a debt).
    pub pay_later_hours: u32,
    /// Sent sealed by messenger bird to one away: struck from afar, and only the two hear of it.
    pub bird: bool,
    /// A loan: `from` hands `give` now and `to` owes `want` within `pay_later_hours`.
    pub loan: bool,
    /// A bribe: `from` hands `give` and `to` becomes their eyes among their own people (actions::Bribe).
    pub bribe: bool,
}

/// Hours after its due hour a broken debt may still be made good by paying it.
pub const LATE_HOURS: u64 = 72;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deal {
    Open,
    Broken,
    Fulfilled,
    /// A broken debt's tally sold to a people's counting house (Bob's idea, session 2194): owed
    /// them in coins, taken from the debtor's purse and chest each dawn till paid.
    Sold,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Contract {
    pub id: u64,
    pub debtor: String,
    pub creditor: String,
    pub owed: Bag,
    pub due: u64,
    pub status: Deal,
}

/// Goods wanted for pay held until they come: from a named maker, or from anyone who reads
/// the board where it was posted. Delivered goods wait there if the one who ordered is away.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkOrder {
    pub id: u64,
    pub by: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub maker: String,
    pub place: String,
    pub item: String,
    pub count: u32,
    pub pay: u32,
    pub tick: u64,
    #[serde(default)]
    pub ready: bool,
    /// Sent by a people's runner from their home: it reaches the order's place at this tick.
    #[serde(default, skip_serializing_if = "is_zero64")]
    pub due: u64,
    /// Ordered for this people's store at home, paid from its treasury: delivered goods go into the
    /// stockpile, and pay called off or lapsed goes back to the treasury.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub store: String,
    /// A store order paid from its poster's own purse, not the treasury: pay called off or lapsed goes back to them.
    #[serde(default, skip_serializing_if = "is_false")]
    pub patron: bool,
    /// A store order's pay in its people's spare goods, set aside from the stockpile, and their worth:
    /// they go to the filler's people's store, or back to the stockpile if it lapses.
    #[serde(default, skip_serializing_if = "Bag::is_empty")]
    pub goods: Bag,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub worth: u32,
}

pub fn hour_of(tick: u64) -> u64 {
    tick % 24
}
pub fn day_of(tick: u64) -> u64 {
    tick / 24 + 1
}
/// The season by the viewer's calendar: a year of 365 days in four quarters from Day 1,
/// spring (0), summer, autumn, winter (3).
pub fn season(tick: u64) -> u64 {
    (tick / 24) % 365 * 4 / 365
}

/// Days until winter begins (0 while it lasts) and until it ends.
pub fn winter_days(tick: u64) -> (u64, u64) {
    let d = (tick / 24) % 365;
    let start = (3u64 * 365).div_ceil(4);
    if d >= start { (0, 365 - d) } else { (start - d, 365 - d) }
}

pub fn clock(tick: u64) -> String {
    format!("Day {} {:02}:00", day_of(tick), hour_of(tick))
}

/// Skill level from accumulated practice hours: 1h→1, 4h→2, 9h→3, 16h→4 …
/// Standing a spy needs among a people: KNOWN tells whose homes hold coin; TRUSTED their aims and
/// each one's plan today; INNER their secret allies and the offers before their council. A gift
/// raises it 2, a trade 1, a delivered order 2, an hour at their home unmasked COVER.
pub const STRANGER: &str = "a masked stranger";
pub const KNOWN: f32 = 10.0;
pub const TRUSTED: f32 = 30.0;
pub const INNER: f32 = 60.0;
/// How long a bribe buys one's eyes among another people.
pub const PAID_HOURS: u64 = 336;
pub const COVER: f32 = 0.02;
/// What standing above KNOWN loses a dawn without dealings (World::fade_standing).
pub const FADE: f32 = 2.0;
/// How long a dealing keeps one's standing from fading.
pub const TENDED: u64 = 72;
/// Below this health one is truly hurt: a litter bears and mends only them. The Pact carried whole
/// comrades in circles as "rescues" ("Jaquki ... borne on Jack's casualty litter (health 98 to 100)",
/// session 1786) while Garrick lay at 64 and Stellari at 68 unhelped.
pub const HURT: f32 = 70.0;

pub fn trust_name(t: f32) -> &'static str {
    if t >= INNER { "one of their inner circle" } else if t >= TRUSTED { "trusted" } else if t >= KNOWN { "known" } else { "a stranger" }
}

pub fn level(xp: f32) -> u32 {
    xp.max(0.0).sqrt().floor() as u32
}

fn new_place(p: &crate::content::PlaceDef, owner: Option<String>, content: &crate::content::Content, id: &mut dyn FnMut() -> u64) -> Place {
    let mut place = Place {
        name: p.name.clone(),
        x: p.x,
        y: p.y,
        kind: p.kind.clone(),
        description: p.description.clone(),
        resources: p.resources.iter().map(|r| Resource { def: r.clone(), building: None, found: false, used: 0, sown: 0 }).collect(),
        buildings: vec![],
        sites: vec![],
        notices: vec![],
        rumors: vec![],
        ground: Bag::new(),
        plots: p.plots,
        hidden: p.hidden,
        finds: None,
        vigil: None,
        found_road: false,
        hallowed: 0,
        lamplit: 0,
        thawed: 0,
        cleansed: 0,
        known: vec![],
        owner: None,
        occupier: None,
        scorched: 0,
        taking: None,
        lawless: p.lawless,
    };
    for b in &p.buildings {
        let bid = id();
        place.buildings.push(Building { id: bid, kind: b.clone(), faction: owner.clone(), ..Default::default() });
        if let Some(r) = content.buildings.get(b).and_then(|d| d.resource.clone()) {
            let mut r = r;
            r.stock = r.max;
            place.resources.push(Resource { def: r, building: Some(bid), found: false, used: 0, sown: 0 });
        }
    }
    place
}

/// The items that sail, by id: (pace, level to sail, skill).
fn ships(content: &crate::content::Content) -> BTreeMap<String, (f32, u32, String)> {
    content.items.iter().filter(|(_, d)| d.sails).map(|(k, d)| (k.clone(), (d.work.max(1.0), d.handles, d.skills.first().cloned().unwrap_or_default()))).collect()
}

impl World {
    pub fn from_def(def: &WorldDef, content: &crate::content::Content) -> World {
        let mut next_id = 1;
        let mut id = || {
            next_id += 1;
            next_id - 1
        };
        let mut places = BTreeMap::new();
        for (pid, p) in &def.places {
            let owner = def.factions.iter().find(|(_, f)| &f.home == pid).map(|(k, _)| k.clone());
            places.insert(pid.clone(), new_place(p, owner, content, &mut id));
        }
        let factions = def
            .factions
            .iter()
            .map(|(k, f)| {
                (
                    k.clone(),
                    Faction {
                        name: f.name.clone(),
                        home: f.home.clone(),
                        governance: f.governance.clone(),
                        governance_note: f.governance_note.clone(),
                        hostile: f.hostile.clone(),
                        allies: vec![],
                        kept: vec![],
                        bolted: vec![],
                        secret: vec![],
                        stance: BTreeMap::new(),
                        wish: BTreeMap::new(),
                        toward: BTreeMap::new(),
                    produce: BTreeMap::new(),
                    hold: BTreeMap::new(),
                    build: vec![],
                    wagons: vec![],
                    trade: BTreeMap::new(),
                    wagon_given: false,
                    expand: None,
                    war_plan: String::new(),
                    seat: None,
                    asked: Bag::new(),
                    ledger: Default::default(),
                    drawn: Default::default(),
                        broken: 0,
                        truces: BTreeMap::new(),
                        besieged: false,
                        keep_cut: 0,
                        drills: 0,
                        besieges: false,
                        exiled: false,
                        shelter: 0,
                        takings: vec![],
                        guarantees: vec![],
                        tax: default_tax(),
                        toll: 0,
                        treasury: f.treasury,
                        stockpile: f.stockpile.clone(),
                        tally: BTreeMap::new(),
                        glory: BTreeMap::new(),
                        newcomers: 0,
                        proposals: vec![],
                        laws: vec![],
                        aims: vec![],
                        course: None,
                        creed: String::new(),
                        sigil: String::new(),
                        taken: vec![],
                        thief_debts: BTreeMap::new(),
                    },
                )
            })
            .collect();
        let characters = def
            .characters
            .iter()
            .map(|(cid, c)| {
                (
                    cid.clone(),
                    Character {
                        leader: c.leader,
                        // Starting skill level L means L*L practice hours.
                        skills: c.skills.iter().map(|(k, v)| (k.clone(), (*v * *v) as f32)).collect(),
                        inventory: c.inventory.clone(),
                        wares: Bag::new(),
                        coins: c.coins,
                        flaw: c.flaw.clone(),
                        ..Character::new(cid, &c.name, &c.faction, &c.species, &c.place, &c.persona, &c.seed_goal)
                    },
                )
            })
            .collect();
        let creatures = def
            .start_creatures
            .iter()
            .map(|s| Creature::new(id(), &s.kind, Some(&s.faction), &s.place))
            .collect();
        World {
            name: def.name.clone(),
            tick: def.start_hour,
            session: 0,
            gene_counts: vec![],
            next_id,
            made: BTreeMap::new(),
            made_since: def.start_hour,
            places,
            routes: def.routes.clone(),
            factions,
            characters,
            creatures,
            offers: vec![],
            ambushes: vec![],
            contracts: vec![],
            orders: vec![],
            bounties: vec![],
            wrongs: vec![],
            species_needs: def.species.iter().map(|(k, v)| (k.clone(), v.needs)).collect(),
            species_grounds: def.species.iter().map(|(k, v)| (k.clone(), v.grounds.clone())).collect(),
            spirit_cost: def.species.iter().map(|(k, v)| (k.clone(), v.returns.clone())).collect(),
            resurrect_cost: def.resurrection.clone(),
            winter: def.winter.clone(),
            weather: def.weather.clone(),
            fires: vec![],
            altar: def.altar.clone(),
            pack_from: 0,
            news: vec![],
            region_requests: vec![],
            departed: vec![],
            relics_found: BTreeSet::new(),
            treasures: vec![],
            hoards: vec![],
            fleets: vec![],
            tourneys: vec![],
            fallen: vec![],
            wyrm: Default::default(),
            oaths: vec![],
            meetings: vec![],
            bands: vec![],
            faiths: BTreeMap::new(),
            clues: vec![],
            creature_kinds: def.creatures.clone(),
            provisions: def.provisions.clone(),
            verdicts: BTreeMap::new(),
            mailbox_seen: 0,
            leaving: vec![],
            caravan: Caravan::default(),
            stalls: BTreeMap::new(),
            treaties: vec![],
            passes: vec![],
            works: BTreeMap::new(),
            hiding: content.buildings.iter().filter(|(_, d)| d.hides).map(|(k, _)| k.clone()).collect(),
            watching: content.buildings.iter().filter(|(_, d)| d.councils).map(|(k, _)| k.clone()).collect(),
            powers: BTreeMap::new(),
            embargoes: BTreeMap::new(),
            lands_reset: true,
            markets: BTreeMap::new(),
            wars: BTreeMap::new(),
            spies: BTreeMap::new(),
            warmed: BTreeMap::new(),
            claims: BTreeMap::new(),
            unrest: BTreeMap::new(),
            relations: BTreeMap::new(),
            sights: content.buildings.iter().filter(|(_, d)| d.sight).map(|(k, _)| k.clone()).collect(),
            ships: ships(content),
            lanes: vec![],
            sea: BTreeMap::new(),
        }
    }

    /// Bring a running world up to the content files: places and roads added
    /// to the world file join it unowned, and every rule copied into state
    /// (resource rates and caps, species needs, minion kinds) is read afresh.
    /// Only amounts (stock) are the world's own. Without this a changed farm
    /// yield reached new farms only.
    /// The building kinds that hide their people: not saved, so every load that shows or plays the world reads them
    /// (`prompt`, `lab` and the fog listed hidden brothers by name, Oct 29 2026).
    pub fn read_hiding(&mut self, content: &crate::content::Content) {
        self.hiding = content.buildings.iter().filter(|(_, d)| d.hides).map(|(k, _)| k.clone()).collect();
        self.watching = content.buildings.iter().filter(|(_, d)| d.councils).map(|(k, _)| k.clone()).collect();
        self.powers.clear();
        for (k, d) in &content.buildings {
            for p in d.powers.keys() {
                self.powers.entry(p.clone()).or_default().insert(k.clone());
            }
        }
        self.sights = content.buildings.iter().filter(|(_, d)| d.sight).map(|(k, _)| k.clone()).collect();
        self.ships = ships(content);
    }

    /// An island found by `who` at sea beyond the harbour `from`: a hidden place a sea lane out,
    /// away from the valley's middle, known to its finder. Returns its id.
    pub fn add_isle(&mut self, from: &str, def: &crate::content::IsleDef, who: &str) -> String {
        use rand::Rng;
        let n = self.places.len() as f32;
        let (cx, cy) = self.places.values().fold((0.0, 0.0), |(x, y), p| (x + p.x / n, y + p.y / n));
        let (fx, fy) = (self.places[from].x, self.places[from].y);
        let mut rng = rand::thread_rng();
        let out = (fy - cy).atan2(fx - cx) + rng.gen_range(-1.0..1.0);
        let far = rng.gen_range(7.0..11.0);
        let mut id: String = crate::actions::norm(&def.name).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>().trim_matches('_').to_string();
        while self.places.contains_key(&id) {
            id.push('_');
        }
        let resources = def.resources.iter().map(|r| Resource { def: ResourceDef { stock: r.max, ..r.clone() }, building: None, found: true, used: 0, sown: 0 }).collect();
        self.places.insert(id.clone(), Place {
            name: def.name.clone(), x: fx + far * out.cos(), y: fy + far * out.sin(), kind: def.kind.clone(), description: def.description.clone(), resources, buildings: vec![], sites: vec![], notices: vec![], rumors: vec![], ground: Bag::new(), plots: def.plots, hidden: true, finds: None, vigil: None, found_road: false, hallowed: 0, lamplit: 0, thawed: 0, cleansed: 0, known: vec![who.to_string()], owner: None, occupier: None, scorched: 0, taking: None, lawless: false,
        });
        self.routes.push((from.to_string(), id.clone()));
        self.lanes.push((from.to_string(), id.clone()));
        id
    }

    /// Whether the road between two places is a sea lane.
    pub fn is_lane(&self, a: &str, b: &str) -> bool {
        self.lanes.iter().any(|(x, y)| (x == a && y == b) || (x == b && y == a))
    }

    /// The pace of the best ship `who` carries and can sail (1: none, or not a character).
    pub fn sail_pace(&self, who: &str) -> f32 {
        let Some(c) = self.characters.get(who) else { return 1.0 };
        c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| self.ships.get(k)).filter(|(_, h, sk)| crate::actions::skill_level(c, sk) >= *h).map(|s| s.0).fold(1.0, f32::max)
    }

    /// `who` stands where only sea lanes lead and carries no ship to sail them: only one who sails
    /// takes them off. Adanneon left Alban on Black Rock Isle, and he died there of thirst (session 1608).
    pub fn marooned(&self, who: &str) -> bool {
        let Some(c) = self.characters.get(who) else { return false };
        let roads = self.roads_from(&c.place);
        self.sail_pace(who) <= 1.0 && !roads.is_empty() && roads.iter().all(|n| self.is_lane(&c.place, n))
    }

    /// The best ship `who` carries and can sail.
    pub fn ship_of(&self, who: &str) -> Option<String> {
        let c = self.characters.get(who)?;
        c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| self.ships.get(k).map(|s| (k, s))).filter(|(_, (_, h, sk))| crate::actions::skill_level(c, sk) >= *h).max_by(|a, b| a.1 .0.total_cmp(&b.1 .0)).map(|(k, _)| k.clone())
    }

    /// The pace of the best ship in a people's store at home that one of its living folk can sail:
    /// its wagons cross the sea lanes at it.
    pub fn fleet_pace(&self, fid: &str) -> f32 {
        let Some(f) = self.factions.get(fid) else { return 1.0 };
        let folk: Vec<&Character> = self.characters.values().filter(|c| c.alive && c.faction == fid).collect();
        f.stockpile.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| self.ships.get(k)).filter(|(_, h, sk)| folk.iter().any(|c| crate::actions::skill_level(c, sk) >= *h)).map(|s| s.0).fold(1.0, f32::max)
    }

    /// Hours of one road at a ship's `pace` (only a sea lane goes faster).
    pub fn leg_hours(&self, a: &str, b: &str, pace: f32) -> u64 {
        let h = self.road_hours(a, b);
        if pace > 1.0 && self.is_lane(a, b) { ((h as f32 / pace).ceil() as u64).max(1) } else { h }
    }

    /// The places a people's watch posts see: where one stands and every road's end from there.
    pub fn watched(&self, fid: &str) -> BTreeSet<String> {
        let posts = self.places.iter().filter(|(_, p)| p.buildings.iter().any(|b| b.faction.as_deref() == Some(fid) && self.sights.contains(&b.kind)));
        posts.flat_map(|(pid, _)| std::iter::once(pid.clone()).chain(self.roads_from(pid))).collect()
    }

    /// What a people sees: its watch posts' places and roads, and where its troops stand away from
    /// home (the user, Nov 8 2026: troops should share what they see).
    pub fn sees(&self, fid: &str) -> BTreeSet<String> {
        let mut seen = self.watched(fid);
        let home = self.factions.get(fid).map(|f| f.home.as_str());
        seen.extend(self.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid) && m.heading.is_none() && Some(m.place.as_str()) != home).map(|m| m.place.clone()));
        seen
    }

    /// Does this people see every other council's motions?
    /// Whether a standing work of `fid`'s gives the power (BuildingDef powers).
    pub fn holds_power(&self, fid: &str, power: &str) -> bool {
        let Some(kinds) = self.powers.get(power) else { return false };
        self.places.values().flat_map(|p| &p.buildings).any(|b| b.faction.as_deref() == Some(fid) && b.condition > 0.0 && kinds.contains(&b.kind))
    }

    pub fn watches(&self, fid: &str) -> bool {
        self.places.values().flat_map(|p| &p.buildings).any(|b| b.faction.as_deref() == Some(fid) && self.watching.contains(&b.kind))
    }

    pub fn sync_rules(&mut self, def: &WorldDef, content: &crate::content::Content) {
        // On every load, not only when retired.json grows: a recipe that came to make two harpoons
        // took away the broken harpoon, and the caravan's "broken_harpoon" panicked it (Nov 13, 2026).
        // Works of goods that are spent are the plain good again: Nick's 25 edge_wax@N (the bug hunt, Nov 20 2026).
        let spent: BTreeMap<String, String> = self.works.iter().filter(|(_, w)| content.items.get(&w.item).is_some_and(|d| !crate::actions::durable(d))).map(|(k, w)| (k.clone(), w.item.clone())).collect();
        self.works.retain(|k, _| !spent.contains_key(k));
        let mut v = serde_json::to_value(&*self).expect("world serialises");
        if !spent.is_empty() {
            unwork(&mut v, &spent);
        }
        retire(&mut v, &content.retired, &|i| content.items.contains_key(i));
        *self = serde_json::from_value(v).expect("retired goods keep the world's shape");
        // A site asks only what its building still costs: both League market courts stood at 99%
        // for 5 and 1 casks of ale the court had stopped asking, Fuocanti ordering them at 824 coins
        // from a maker with no inn (uptake wake 1971).
        // Nor more of it than it now costs: the Library's five granary sites went on asking 6,750
        // wheat at the old 1,000 a level, where 65% of the valley's wheat went (world wake 1990).
        let tops: BTreeMap<String, Vec<String>> = self.factions.keys().map(|f| (f.clone(), self.top_paths(content, f))).collect();
        for p in self.places.values_mut() {
            let levels: BTreeMap<u64, u32> = p.buildings.iter().map(|b| (b.id, b.level)).collect();
            for s in &mut p.sites {
                let Some(def) = content.buildings.get(&s.kind) else { continue };
                s.needed.retain(|k, _| def.cost.contains_key(k));
                let top = s.faction.as_ref().and_then(|f| tops.get(f)).cloned().unwrap_or_default();
                let cost = World::priced(content, def, s.upgrade.and_then(|b| levels.get(&b).copied()).unwrap_or(0), &top);
                for (k, n) in s.needed.iter_mut() {
                    *n = (*n).min(cost[k]);
                }
                s.materials = s.materials.min(cost.values().sum());
            }
        }
        if self.made_since == 0 {
            self.made_since = self.tick;
        }
        // A trade's skills follow content at once, not after the next night: the smiths' goldsmithing
        // (session 1528) would else have waited a day unseen in every night's recipes.
        for c in self.characters.values_mut() {
            c.profession_skills = c.professions.iter().filter_map(|k| content.professions.get(k)).filter(|d| d.open_to(&c.faction)).flat_map(|d| d.skills.clone()).collect();
        }
        // A source counts as worked when it was first kept, so none is idle on the day it is.
        let tick = self.tick;
        // A war was once one side's alone ("their war: only they can end it"); now it is both sides'.
        let wars: Vec<(String, String)> = self.factions.iter().flat_map(|(a, f)| f.hostile.iter().map(move |b| (a.clone(), b.clone()))).collect();
        for (a, b) in wars {
            self.war(&a, &b);
        }
        if !self.lands_reset {
            self.reset_lands(content);
            self.lands_reset = true;
        }
        self.claim_lands();
        for r in self.places.values_mut().flat_map(|p| p.resources.iter_mut()).filter(|r| r.used == 0) {
            r.used = tick;
        }
        // Likewise a building: none falls to ruin for want of use it had before use was kept.
        for b in self.places.values_mut().flat_map(|p| p.buildings.iter_mut()).filter(|b| b.used == 0) {
            b.used = tick;
        }
        let places: Vec<String> = self.places.keys().cloned().collect();
        for pid in &places {
            self.orphaned_upgrades(pid, content);
        }
        for (pid, p) in &def.places {
            if !self.places.contains_key(pid) {
                let place = new_place(p, None, content, &mut || {
                    self.next_id += 1;
                    self.next_id - 1
                });
                self.places.insert(pid.clone(), place);
            }
        }
        for r in &def.routes {
            if !self.routes.contains(r) {
                self.routes.push(r.clone());
            }
        }
        self.species_needs = def.species.iter().map(|(k, v)| (k.clone(), v.needs)).collect();
        self.species_grounds = def.species.iter().map(|(k, v)| (k.clone(), v.grounds.clone())).collect();
        self.spirit_cost = def.species.iter().map(|(k, v)| (k.clone(), v.returns.clone())).collect();
        self.resurrect_cost = def.resurrection.clone();
        self.winter = def.winter.clone();
        self.weather = def.weather.clone();
        self.altar = def.altar.clone();
        self.creature_kinds = def.creatures.clone();
        self.read_hiding(content);
        crate::wyrm::come(self, def);
        for (fid, f) in &mut self.factions {
            if let Some(s) = content.sigils.get(fid) {
                f.sigil = s.clone();
            }
        }
        self.provisions = def.provisions.clone();
        // A region's resources follow the first world-file place that yields the same item.
        let template = |item: &str| def.region_yield(item);
        for (pid, place) in &mut self.places {
            // A building whose kind has since come to yield something starts yielding (ossuaries and bones).
            for b in &place.buildings {
                if let Some(mut r) = content.buildings.get(&b.kind).and_then(|d| d.resource.clone()).filter(|_| !place.resources.iter().any(|r| r.building == Some(b.id))) {
                    r.stock = 0.0;
                    place.resources.push(Resource { def: r, building: Some(b.id), found: false, used: 0, sown: 0 });
                }
            }
            let levels: BTreeMap<u64, (String, u32)> = place.buildings.iter().map(|b| (b.id, (b.kind.clone(), b.level))).collect();
            // A building gone takes its yield with it: in w1 eight apiaries removed by hand still
            // gave Ashford 207 honeycomb a day at their old rates, never updated.
            place.resources.retain(|r| r.building.is_none_or(|b| levels.contains_key(&b)));
            for r in &mut place.resources {
                let rule = if r.found { None } else { match r.building {
                    Some(bid) => levels.get(&bid).and_then(|(kind, lvl)| {
                        let mut d = content.buildings.get(kind)?.resource.clone()?;
                        d.max *= *lvl as f32;
                        d.regen_per_day *= *lvl as f32;
                        Some(d)
                    }),
                    None => def.places.get(pid).and_then(|p| p.resources.iter().find(|x| x.item == r.def.item)).or_else(|| template(&r.def.item)).cloned(),
                } };
                if let Some(d) = rule {
                    r.def.max = d.max;
                    r.def.regen_per_day = d.regen_per_day;
                    r.def.hours_per_unit = d.hours_per_unit;
                    r.def.skill = d.skill;
                    // The source's words follow the file too: the Raft-Jam's planks would still
                    // say "never refill" after its weir began to catch drift (wake 1631).
                    r.def.source = d.source;
                    r.def.held = r.building.is_none() && def.places.get(pid).is_some_and(|p| p.resources.iter().any(|x| x.item == r.def.item && x.held));
                    // Stock above max stays until gathered: an event's windfall is not cut back
                    // to the cap on load (Grey Quarry's +300 stone shrank to 100, session 398).
                }
            }
            // A resource the world file has since given a place appears there, and its
            // description follows the file: six of Logos's, the Howe-Thane's among them,
            // never reached w1 (session 281). Plots stay the world's own, set by hand.
            if let Some(p) = def.places.get(pid) {
                place.description = p.description.clone();
                place.lawless = p.lawless;
                // And one it has since taken away goes: star iron left the Downs when rare goods
                // were kept to two places each (the user, Nov 8 2026). Finds and buildings' yields stay.
                place.resources.retain(|r| r.building.is_some() || r.found || p.resources.iter().any(|d| d.item == r.def.item));
                let new: Vec<ResourceDef> = p.resources.iter().filter(|d| !place.resources.iter().any(|r| r.building.is_none() && r.def.item == d.item)).cloned().collect();
                for mut d in new {
                    d.stock = d.max;
                    place.resources.push(Resource { def: d, building: None, found: false, used: 0, sown: 0 });
                }
            }
            // A sighted isle takes up what explore.json has since given it: the Brotherhood
            // moved its seat to Spice Isle, palm fruit and pepper alone, and starved (session 1511).
            if let Some(d) = content.explore.sea.isles.iter().find(|d| d.name == place.name && place.kind == d.kind) {
                place.description = d.description.clone();
                let new: Vec<&ResourceDef> = d.resources.iter().filter(|r| !place.resources.iter().any(|x| x.building.is_none() && x.def.item == r.item)).collect();
                for r in new {
                    place.resources.push(Resource { def: ResourceDef { stock: r.max, ..r.clone() }, building: None, found: true, used: tick, sown: 0 });
                }
            }
        }
    }

    /// Build a player's region off the edge of the map, joined to a random
    /// edge place by four hidden places. Resource amounts copy the world
    /// file's for the same item. Returns the home place id.
    pub fn add_region(&mut self, spec: &RegionSpec, def: &WorldDef) -> anyhow::Result<String> {
        use rand::seq::SliceRandom;
        if spec.places.len() != 4 {
            anyhow::bail!("a region has exactly 4 places");
        }
        let template = |item: &str| def.region_yield(item).cloned();
        for p in &spec.places {
            let name = p.name.trim();
            if name.is_empty() || name.len() > 40 || p.kind.trim().is_empty() || p.kind.len() > 20 || p.description.len() > 300 || p.resources.len() > 3 {
                anyhow::bail!("{name}: a place needs a name (40), a kind (20), a description (300) and at most 3 resources");
            }
            if self.places.values().any(|q| q.name.eq_ignore_ascii_case(name)) {
                anyhow::bail!("a place called {name} already exists");
            }
            if let Some(r) = p.resources.iter().find(|r| template(&r.item).is_none()) {
                anyhow::bail!("{name}: no resource {} in this world", r.item);
            }
        }
        // Outward from the centre, past a randomly chosen edge place.
        let n = self.places.len() as f32;
        let (cx, cy) = self.places.values().fold((0.0, 0.0), |(x, y), p| (x + p.x / n, y + p.y / n));
        let dist = |p: &Place| ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt();
        let mut edge: Vec<&String> = self.places.keys().collect();
        edge.sort_by(|a, b| dist(&self.places[*b]).total_cmp(&dist(&self.places[*a])));
        let anchor = (*edge[..3.min(edge.len())].choose(&mut rand::thread_rng()).unwrap()).clone();
        let (ax, ay) = (self.places[&anchor].x, self.places[&anchor].y);
        let len = ((ax - cx).powi(2) + (ay - cy).powi(2)).sqrt().max(0.01);
        let (dx, dy) = if len < 0.1 { (0.0, -1.0) } else { ((ax - cx) / len, (ay - cy) / len) };
        let (px, py) = (-dy, dx);
        let fresh_id = |w: &World, name: &str| {
            let mut id: String = crate::actions::norm(name).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>().trim_matches('_').to_string();
            if id.is_empty() {
                id = "place".into();
            }
            while w.places.contains_key(&id) {
                id.push('_');
            }
            id
        };
        let blank = |name: String, x: f32, y: f32, kind: &str, description: String, plots: u32, hidden: bool| Place {
            name, x, y, kind: kind.into(), description, resources: vec![], buildings: vec![], sites: vec![], notices: vec![], rumors: vec![], ground: Bag::new(), plots, hidden, finds: None, vigil: None, found_road: false, hallowed: 0, lamplit: 0, thawed: 0, cleansed: 0, known: vec![], owner: None, occupier: None, scorched: 0, taking: None, lawless: false,
        };
        // The hidden road: four wild places named from a word list.
        const FIRST: [&str; 10] = ["Mist", "Briar", "Raven", "Hollow", "Ash", "Fern", "Wolf", "Cinder", "Thorn", "Grey"];
        const SECOND: [&str; 10] = ["Gully", "Moor", "Ridge", "Stair", "Ford", "Fen", "Pass", "Brake", "Hollow", "Scar"];
        let mut rng = rand::thread_rng();
        let mut prev = anchor.clone();
        for k in 1..=4 {
            let name = loop {
                let n = format!("{} {}", FIRST.choose(&mut rng).unwrap(), SECOND.choose(&mut rng).unwrap());
                if !self.places.values().any(|q| q.name == n) {
                    break n;
                }
            };
            let side = if k % 2 == 1 { 1.0 } else { -1.0 };
            let (x, y) = (ax + dx * 2.6 * k as f32 + px * side, ay + dy * 2.6 * k as f32 + py * side);
            let id = fresh_id(self, &name);
            self.places.insert(id.clone(), blank(name, x, y, "wilds", "Overgrown country few have ever walked.".into(), 1, true));
            self.routes.push((prev, id.clone()));
            prev = id;
        }
        // The region itself: home in the middle, three places around it.
        let (hx, hy) = (ax + dx * 14.0, ay + dy * 14.0);
        let spots = [(hx, hy), (hx + px * 3.5, hy + py * 3.5), (hx - px * 3.5, hy - py * 3.5), (hx + dx * 3.5, hy + dy * 3.5)];
        let mut ids = vec![];
        for (p, (x, y)) in spec.places.iter().zip(spots) {
            let id = fresh_id(self, &p.name);
            let mut place = blank(p.name.trim().into(), x, y, p.kind.trim(), p.description.trim().into(), if ids.is_empty() { 8 } else { 3 }, false);
            for r in &p.resources {
                let mut def = template(&r.item).unwrap();
                def.stock = def.max;
                def.source = r.source.chars().take(60).collect();
                place.resources.push(Resource { def, building: None, found: false, used: 0, sown: 0 });
            }
            self.places.insert(id.clone(), place);
            ids.push(id);
        }
        for (a, b) in [(0, 1), (0, 2), (0, 3), (1, 3)] {
            self.routes.push((ids[a].clone(), ids[b].clone()));
        }
        self.routes.push((prev, ids[0].clone()));
        Ok(ids[0].clone())
    }

    /// The band one leads or marches in.
    /// A lich at his people's home: he neither runs nor yields there.
    pub fn holds_seat(&self, c: &Character) -> bool {
        c.lich && self.factions.get(&c.faction).is_some_and(|f| f.home == c.place)
    }

    pub fn band_of(&self, cid: &str) -> Option<&Band> {
        self.bands.iter().find(|b| b.leader == cid || b.members.iter().any(|m| m == cid))
    }

    /// A band's foe is one enemy or an enemy people's store (its id): the Pact's aim was to "raid
    /// Brotherhood treasury coins" with a band, and a band could only hunt one man (0 bands, sessions 1194-1213).
    pub fn foe_name(&self, target: &str) -> String {
        if target.starts_with("creature:") {
            return self.foe_beast(target).map_or("the beast".into(), |m| format!("the {}", m.kind.replace('_', " ")));
        }
        self.factions.get(target).map_or_else(|| self.char_name(target), |f| format!("{}'s store", f.name))
    }

    /// A wild beast a band hunts ("creature:<id>"), while it lives.
    pub fn foe_beast(&self, target: &str) -> Option<&Creature> {
        let id: u64 = target.strip_prefix("creature:")?.parse().ok()?;
        self.creatures.iter().find(|m| m.id == id)
    }

    /// The people a band's foe stands for, while it stands (a living enemy, or a people with a home;
    /// a beast stands for none).
    pub fn foe_people<'a>(&'a self, target: &'a str) -> Option<&'a str> {
        if self.factions.contains_key(target) {
            return Some(target);
        }
        if self.foe_beast(target).is_some() {
            return Some("");
        }
        self.characters.get(target).filter(|o| o.alive).map(|o| o.faction.as_str())
    }

    /// Where a band's foe is: the enemy where they stand, a people's store at its home.
    pub fn foe_place(&self, target: &str) -> String {
        if let Some(m) = self.foe_beast(target) {
            return m.place.clone();
        }
        self.factions.get(target).map_or_else(|| self.characters[target].place.clone(), |f| f.home.clone())
    }

    pub fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id - 1
    }

    pub fn load(dir: &Path) -> anyhow::Result<World> {
        World::load_file(&dir.join("state.json"))
    }

    pub fn load_file(path: &Path) -> anyhow::Result<World> {
        let text = std::fs::read_to_string(path)?;
        let mut world: World = serde_json::from_str(&text)?;
        crate::content::know_works(&world.works);
        // Debts bind only across peoples now: those between kin are let go.
        let chars = &world.characters;
        world.contracts.retain(|k| !matches!((chars.get(&k.debtor), chars.get(&k.creditor)), (Some(x), Some(y)) if x.faction == y.faction));
        // Meetings held an hour once; one still waiting is a meeting agreed in talk like any other.
        for m in world.meetings.iter_mut().filter(|m| m.gather == 0) {
            (m.gather, m.agreed) = (COMPANY_HOURS, true);
        }
        // Clues from before they named the robbed people: read it from the victim's name.
        for i in 0..world.clues.len() {
            if !world.clues[i].people.is_empty() || world.clues[i].poison {
                continue;
            }
            let v = &world.clues[i].victim;
            let people = world.factions.iter().find(|(_, f)| v.ends_with(&format!("{} stockpile", f.name))).map(|(fid, _)| fid.clone())
                .or_else(|| world.characters.values().find(|o| o.name == *v).map(|o| o.faction.clone())).unwrap_or_default();
            if let Some(f) = world.factions.get_mut(&people).filter(|f| f.kept.is_empty()) {
                f.kept = world.clues.iter().filter(|k| k.victim.ends_with(&format!("{} stockpile", f.name)) || world.characters.values().any(|o| o.name == k.victim && o.faction == people)).map(|k| (k.tick, false)).collect();
                let over = f.kept.len().saturating_sub(crate::actions::KEPT);
                f.kept.drain(..over);
            }
            world.clues[i].people = people;
        }
        // One faith written three ways ("The Silent One's Quiet", "...One’s Quiet", "the_silent_one's_quiet")
        // kept 13 believers in three flocks, deaf to each other's sermons (w1, Oct 29): the eldest name keeps them.
        let mut faiths: Vec<(u64, String)> = world.faiths.iter().map(|(k, f)| (f.since, k.clone())).collect();
        faiths.sort();
        for (i, (_, late)) in faiths.iter().enumerate() {
            if let Some((_, first)) = faiths[..i].iter().find(|(_, k)| faith_key(k) == faith_key(late)) {
                world.faiths.remove(late);
                for c in world.characters.values_mut().filter(|c| c.faith == *late) {
                    c.faith = first.clone();
                }
            }
        }
        for c in world.characters.values_mut().filter(|c| !c.alive && c.whisper.is_some()) {
            c.whispers_die(c.died);
        }
        for c in world.characters.values_mut().filter(|c| c.alive) {
            c.died_of.clear();
        }
        // A purse wrapped below nothing is empty: Corvin's read 4294966145 (session 743).
        for c in world.characters.values_mut().filter(|c| c.coins > u32::MAX / 2) {
            c.coins = 0;
        }
        Ok(world)
    }

    pub fn save(&self, dir: &Path) -> anyhow::Result<()> {
        let tmp = dir.join("state.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, dir.join("state.json"))?;
        Ok(())
    }

    pub fn place_name(&self, id: &str) -> String {
        self.places.get(id).map(|p| p.name.clone()).unwrap_or_else(|| id.to_string())
    }

    pub fn people_name(&self, id: &str) -> String {
        self.factions.get(id).map_or(id.to_string(), |f| f.name.clone())
    }

    /// The name the valley knows them by now: a masked one's guise, in every telling.
    pub fn char_name(&self, id: &str) -> String {
        // An order may name a people as its maker.
        self.characters.get(id).map(|c| self.guise(c).map_or(c.name.clone(), |g| g.name.clone()))
            .or_else(|| self.factions.get(id).map(|f| f.name.clone())).unwrap_or_else(|| id.to_string())
    }

    /// The name behind any mask, where one is named by their real id anyway.
    pub fn true_name(&self, id: &str) -> String {
        self.characters.get(id).map(|c| c.name.clone()).or_else(|| self.factions.get(id).map(|f| f.name.clone())).unwrap_or_else(|| id.to_string())
    }

    /// A guise still worn.
    pub fn guise<'a>(&self, c: &'a Character) -> Option<&'a Guise> {
        c.guise.as_ref().filter(|g| self.tick < g.until && c.alive)
    }

    /// How `o` appears to `viewer`: their guise, unless the viewer's eye (investigation) is
    /// sharper by 5 than the wearer's craft (the better of performing and stealth).
    /// A mask in the name of one of the viewer's own people is not their face: their kin see a masked
    /// stranger (the user, Nov 17 2026: Bob went among the Brotherhood as their own Rufus).
    pub fn masked<'a>(&self, viewer: &Character, o: &'a Character) -> Option<std::borrow::Cow<'a, Guise>> {
        let craft = ["performing", "stealth"].iter().map(|k| level(o.skills.get(*k).copied().unwrap_or(0.0))).max().unwrap_or(0);
        let g = self.guise(o).filter(|_| viewer.id != o.id && level(viewer.skills.get("investigation").copied().unwrap_or(0.0)) <= craft + 5)?;
        Some(if self.kin_of(&viewer.faction, &g.name, &o.id) { std::borrow::Cow::Owned(Guise { name: STRANGER.into(), faction: String::new(), ..g.clone() }) } else { std::borrow::Cow::Borrowed(g) })
    }

    /// Whether `name` is a living member of people `fid` other than `wearer`.
    pub fn kin_of(&self, fid: &str, name: &str, wearer: &str) -> bool {
        self.characters.values().any(|c| c.alive && c.id != wearer && c.faction == fid && c.name.eq_ignore_ascii_case(name.trim()))
    }

    /// What calling an undead spirit back at home costs.
    pub fn recall_cost(&self, d: &Character) -> Bag {
        self.spirit_cost.get(&d.species).cloned().unwrap_or_default()
    }

    /// Land taken by building: each home is its people's, and an unowned place goes to the people
    /// whose watch stands there a road from its land (the user, Oct 29 2026: a tower marks the land
    /// as its people's). Returns the places newly taken.
    pub fn claim_lands(&mut self) -> Vec<(String, String)> {
        // Land grows by outposts, a road at a time (regions, Nov 8 2026): an unowned place becomes a
        // people's when a watch post of theirs stands there and a road joins it to their land or home.
        let land: BTreeMap<String, String> = self.places.iter().filter_map(|(k, p)| Some((k.clone(), p.owner.clone()?))).collect();
        let next_to = |pid: &str, f: &str| self.factions.get(f).is_some_and(|x| x.home == pid) || self.routes.iter().any(|(a, b)| (a == pid && land.get(b).map(String::as_str) == Some(f)) || (b == pid && land.get(a).map(String::as_str) == Some(f)) || (a == pid && self.factions.get(f).is_some_and(|x| &x.home == b)) || (b == pid && self.factions.get(f).is_some_and(|x| &x.home == a)));
        let mut new: Vec<(String, String)> = vec![];
        for (pid, p) in &self.places {
            let home = self.factions.iter().find(|(_, f)| &f.home == pid).map(|(k, _)| k.clone());
            let claim = match (&home, &p.owner) {
                (Some(h), o) if o.as_ref() != Some(h) => Some(h.clone()),
                (None, None) => {
                    let mut n: BTreeMap<&String, u32> = BTreeMap::new();
                    for b in p.buildings.iter().filter(|b| b.condition > 0.0 && self.sights.contains(&b.kind)) {
                        if let Some(f) = b.faction.as_ref().filter(|f| self.factions.contains_key(*f) && next_to(pid, f)) {
                            *n.entry(f).or_default() += 1;
                        }
                    }
                    let mut v: Vec<(&String, u32)> = n.into_iter().collect();
                    v.sort_by_key(|(_, k)| std::cmp::Reverse(*k));
                    match v.as_slice() {
                        [(f, a), rest @ ..] if rest.first().is_none_or(|(_, b)| b < a) => Some(f.to_string()),
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(f) = claim {
                new.push((pid.clone(), f));
            }
        }
        for (pid, f) in &new {
            self.places.get_mut(pid).unwrap().owner = Some(f.clone());
        }
        // A place a people grew toward, once anyone's land, is no longer made for.
        for f in self.factions.values_mut() {
            if f.expand.as_ref().is_some_and(|t| self.places.get(t).is_none_or(|p| p.owner.is_some())) {
                f.expand = None;
            }
        }
        new
    }

    /// Where a people's land grows next toward the place it makes for (`Faction.expand`): the first
    /// free place on the shortest way there by roads over its own and free land, a road from its
    /// land. (the place made for, the next step); no step when other peoples' land shuts the way.
    pub fn expand_step(&self, fid: &str) -> Option<(String, Option<String>)> {
        let to = self.factions.get(fid)?.expand.clone()?;
        let ours = |pid: &str| self.places.get(pid).is_some_and(|p| p.owner.as_deref() == Some(fid)) || self.factions[fid].home == pid;
        // From the place made for back to one's land: each place's next stop toward it.
        let mut toward: BTreeMap<String, String> = BTreeMap::new();
        let mut open = std::collections::VecDeque::from([to.clone()]);
        while let Some(cur) = open.pop_front() {
            for n in self.roads_from(&cur) {
                if ours(&n) {
                    return Some((to, Some(cur)));
                }
                if n != to && !toward.contains_key(&n) && self.places.get(&n).is_some_and(|p| p.owner.is_none()) && !self.factions.values().any(|f| f.home == n) {
                    toward.insert(n.clone(), cur.clone());
                    open.push_back(n);
                }
            }
        }
        Some((to, None))
    }

    /// Once, when outposts came to claim land (regions, Nov 8 2026, the user's choice a): a people
    /// keeps its home and the places where it has a watch post or a work; the rest is free again.
    /// The Brotherhood held 49 of w1's 74 places with five folk.
    pub fn reset_lands(&mut self, content: &crate::content::Content) -> Vec<(String, String)> {
        let mut freed = vec![];
        for (pid, p) in self.places.iter_mut() {
            let Some(f) = p.owner.clone() else { continue };
            let home = self.factions.get(&f).is_some_and(|x| &x.home == pid);
            let holds = p.buildings.iter().any(|b| b.faction.as_deref() == Some(f.as_str()) && (self.sights.contains(&b.kind) || content.buildings.get(&b.kind).is_some_and(|d| d.resource.is_some())));
            if !home && !holds {
                p.owner = None;
                freed.push((pid.clone(), f));
            }
        }
        freed
    }

    /// Each dawn, a people at war takes an enemy's land (not a home while it has other land left or in its shelter) by holding it OCCUPY_DAYS
    /// with nobody of its masters' side (the occupier's or else the owner's, and their allies)
    /// there; one of them coming starts it over, and a day with nobody there counts for nothing.
    /// Their folk, their minions and a standing watch post of theirs hold it: a tower keeps a
    /// garrison's eye where the folk will not stand ten days. The owner, or an ally, takes it back
    /// the same way. Returns (place, people, freed) for each place that changed hands.
    pub fn occupy(&mut self) -> Vec<(String, String, bool)> {
        // A home with none of its folk alive and no other land left it (all lost, or held by another) is land
        // like any other: taking it ends them (`conquer`). While it has land elsewhere its home is the last to fall
        // (the user, Nov 10 2026: a capital should not be taken while other lands remain).
        let landed: BTreeSet<&String> = self.places.iter().filter(|(_, p)| p.occupier.as_ref().is_none_or(|o| Some(o) == p.owner.as_ref())).filter_map(|(pid, p)| p.owner.as_ref().filter(|o| self.factions.get(*o).is_some_and(|f| &f.home != pid))).collect();
        // Its folk alive or not (path-ladders §6b: a home falls, and its folk go into exile, `take_home`); not in its days of shelter.
        let homes: BTreeSet<String> = self.factions.iter().filter(|(fid, f)| landed.contains(fid) || f.shelter > self.tick).map(|(_, f)| f.home.clone()).collect();
        let mut held: BTreeMap<String, BTreeMap<String, u32>> = BTreeMap::new();
        for c in self.characters.values().filter(|c| c.alive && c.gaoled <= self.tick) {
            *held.entry(c.place.clone()).or_default().entry(c.faction.clone()).or_default() += 1;
        }
        for m in &self.creatures {
            if let Some(f) = &m.faction {
                *held.entry(m.place.clone()).or_default().entry(f.clone()).or_default() += 1;
            }
        }
        for (pid, p) in &self.places {
            for b in p.buildings.iter().filter(|b| b.condition > 0.0 && self.sights.contains(&b.kind)) {
                if let Some(f) = &b.faction {
                    *held.entry(pid.clone()).or_default().entry(f.clone()).or_default() += 1;
                }
            }
        }
        let mut changed = vec![];
        for (pid, p) in self.places.iter_mut() {
            // No one's land is neither held nor being taken (the regions reset left both standing on freed land).
            if p.owner.is_none() {
                (p.taking, p.occupier) = (None, None);
            }
            let Some(owner) = p.owner.clone().filter(|_| !homes.contains(pid)) else { continue };
            let master = p.occupier.clone().unwrap_or(owner.clone());
            let side = |f: &str| f == master || self.factions.get(&master).is_some_and(|m| m.allies.iter().any(|a| a == f));
            let at_war = |f: &str| self.factions.get(&master).is_some_and(|m| m.hostile.iter().any(|h| h == f)) || self.factions.get(f).is_some_and(|o| o.hostile.contains(&master));
            let here = held.get(pid.as_str()).cloned().unwrap_or_default();
            if here.keys().any(|f| side(f)) {
                p.taking = None;
                continue;
            }
            let Some((f, _)) = here.into_iter().filter(|(f, _)| at_war(f)).max_by_key(|(_, n)| *n) else { continue };
            let days = match &p.taking {
                Some((t, d)) if *t == f => d + 1,
                _ => 1,
            };
            p.taking = Some((f.clone(), days));
            if days >= OCCUPY_DAYS {
                p.taking = None;
                let freed = f == owner || self.factions.get(&owner).is_some_and(|o| o.allies.contains(&f));
                p.occupier = (!freed).then(|| f.clone());
                changed.push((pid.clone(), f, freed));
            }
        }
        changed
    }

    /// The peoples whose land a place is: its occupier, else its owner, or where their minions hold.
    pub fn rulers(&self, place: &str) -> Vec<&String> {
        let p = &self.places[place];
        self.factions.iter().filter(|(fid, _)| p.occupier.as_ref().or(p.owner.as_ref()) == Some(*fid) || self.creatures.iter().any(|m| m.faction.as_deref() == Some(fid.as_str()) && m.place == place && matches!(&m.order, Order::Hold { place: p } if p == place))).map(|(fid, _)| fid).collect()
    }

    /// A slain player's character's spirit waits at the altar; an undead one at home.
    pub fn at_altar(&self, d: &Character) -> bool {
        d.spirit && self.recall_cost(d).is_empty()
    }

    /// Hours a slain player's character waits before their people's treasury pays the altar
    /// (coins brought there raise them at once; a people sworn to raise its own pays the first midnight).
    pub const ALTAR_WAIT: u64 = 7 * 24;

    /// The coins the gods want at the altar to raise one asked back.
    pub fn altar_price(&self) -> u32 {
        self.resurrect_cost.get(COINS).copied().unwrap_or(0)
    }

    pub fn has_needs(&self, c: &Character) -> bool {
        *self.species_needs.get(&c.species).unwrap_or(&true)
    }

    /// Whether `who` (a character, or a people for minions without a master) knows the way to
    /// `place`: an open place anyone does, a hidden one its own people and those who found or were told it.
    pub fn knows_way(&self, who: &str, place: &str) -> bool {
        // The caravan's route names homes Logos raised in w1 that a fresh world lacks.
        let Some(p) = self.places.get(place) else { return false };
        if !p.hidden || p.known.iter().any(|k| k == who) {
            return true;
        }
        // The whole Wardens' Chart shows the way to the lair.
        if p.kind == "lair" && crate::wyrm::knows_lair(self, who) {
            return true;
        }
        let people = self.characters.get(who).map_or(who, |c| c.faction.as_str());
        self.factions.get(people).is_some_and(|f| f.home == place)
    }

    /// The hidden places `who` knows the way to.
    pub fn secret_ways(&self, who: &str) -> Vec<String> {
        self.places.iter().filter(|(pid, p)| p.hidden && self.knows_way(who, pid)).map(|(pid, _)| pid.clone()).collect()
    }

    /// Roads `who` knows: a hidden place is not a neighbour until found or told.
    pub fn neighbors(&self, place: &str, who: &str) -> Vec<String> {
        self.roads_from(place).into_iter().filter(|p| self.knows_way(who, p) && !crate::wyrm::sealed(self, who, p)).collect()
    }

    pub fn roads_from(&self, place: &str) -> Vec<String> {
        self.routes
            .iter()
            .filter_map(|(a, b)| {
                if a == place {
                    Some(b.clone())
                } else if b == place {
                    Some(a.clone())
                } else {
                    None
                }
            })
            .collect()
    }

    /// Travel hours along one road: half an hour per map unit, at least one.
    pub fn road_hours(&self, a: &str, b: &str) -> u64 {
        let (pa, pb) = (&self.places[a], &self.places[b]);
        let d = ((pa.x - pb.x).powi(2) + (pa.y - pb.y).powi(2)).sqrt();
        ((d * 0.5).ceil() as u64).max(1)
    }

    /// Hours by known roads from one place to every place it reaches (Dijkstra over
    /// the small road graph), with the stop before each on the way.
    fn shortest(&self, from: &str, who: &str) -> (BTreeMap<String, u64>, BTreeMap<String, String>) {
        self.shortest_at(from, who, self.sail_pace(who))
    }

    fn shortest_at(&self, from: &str, who: &str, pace: f32) -> (BTreeMap<String, u64>, BTreeMap<String, String>) {
        let mut dist: BTreeMap<String, u64> = BTreeMap::new();
        let mut prev: BTreeMap<String, String> = BTreeMap::new();
        let mut open: Vec<String> = vec![from.to_string()];
        dist.insert(from.to_string(), 0);
        while !open.is_empty() {
            open.sort_by_key(|p| std::cmp::Reverse(dist[p]));
            let cur = open.pop().unwrap();
            // A sea lane is crossed only by ship (the user, Nov 12 2026: ships to sail and explore, wanted
            // over walking the sea at a road's pace).
            for n in self.neighbors(&cur, who).into_iter().filter(|n| pace > 1.0 || !self.is_lane(&cur, n)) {
                let nd = dist[&cur] + self.leg_hours(&cur, &n, pace);
                if dist.get(&n).map_or(true, |d| nd < *d) {
                    dist.insert(n.clone(), nd);
                    prev.insert(n.clone(), cur.clone());
                    if !open.contains(&n) {
                        open.push(n);
                    }
                }
            }
        }
        (dist, prev)
    }

    /// Travel hours from one place to every place it reaches: one search for a view
    /// that weighs every place, where `route` to each made 200-300 searches a decision.
    pub fn distances(&self, from: &str, who: &str) -> BTreeMap<String, u64> {
        self.shortest(from, who).0
    }

    /// Travel hours crossing sea lanes at `pace` (a people's wagons sail at `fleet_pace`).
    pub fn distances_at(&self, from: &str, who: &str, pace: f32) -> BTreeMap<String, u64> {
        self.shortest_at(from, who, pace).0
    }

    /// Shortest path. Returns (hours, path without start).
    pub fn route(&self, from: &str, to: &str, who: &str) -> Option<(u64, Vec<String>)> {
        self.route_at(from, to, who, self.sail_pace(who))
    }

    /// Shortest path by `who`'s knowledge of the ways, crossing sea lanes at `pace`.
    pub fn route_at(&self, from: &str, to: &str, who: &str, pace: f32) -> Option<(u64, Vec<String>)> {
        if from == to {
            return Some((0, vec![]));
        }
        let (dist, prev) = self.shortest_at(from, who, pace);
        let total = *dist.get(to)?;
        let mut path = vec![to.to_string()];
        let mut cur = to.to_string();
        while let Some(p) = prev.get(&cur) {
            if p == from {
                break;
            }
            path.push(p.clone());
            cur = p.clone();
        }
        path.reverse();
        Some((total, path))
    }

    /// Coins in `c`'s home where they stand: spent there as if carried (`actions::home_purse`).
    pub fn home_coins(&self, c: &Character) -> u32 {
        let home: u32 = self.places[&c.place].buildings.iter().filter(|b| b.owner.as_deref() == Some(c.id.as_str())).filter_map(|b| b.stash.get(COINS)).sum();
        let chest = if home == 0 && self.factions.get(&c.faction).is_some_and(|f| f.home == c.place) { c.chest.get(COINS).copied().unwrap_or(0) } else { 0 };
        home + chest
    }

    /// The best station of this kind here that `c` may use and pay for.
    pub fn station_for(&self, c: &Character, station: &str, content: &crate::content::Content) -> Option<&Building> {
        self.places[&c.place]
            .buildings
            .iter()
            .filter(|b| content.buildings.get(&b.kind).and_then(|d| d.station.as_deref()) == Some(station) && b.open_to(c) && b.fee_for(c) <= c.coins)
            .max_by(|a, b| a.power().total_cmp(&b.power()))
    }

    /// The level of the best station of this kind here; 0 when there is none.
    pub fn station_level(&self, place: &str, station: &str, content: &crate::content::Content) -> u32 {
        self.places[place]
            .buildings
            .iter()
            .filter(|b| content.buildings.get(&b.kind).and_then(|d| d.station.as_deref()) == Some(station))
            .map(|b| b.level)
            .max()
            .unwrap_or(0)
    }

    /// What a faction's buildings house: their room for minions, a level at a time. Each living one
    /// once kept at most 3 too (more for necromancers), so a people of six could not stand against one
    /// of twelve however rich (the user, Nov 8 2026: an economy should build the army).
    pub fn minion_capacity(&self, faction: &str, content: &crate::content::Content) -> u32 {
        self.places
            .values()
            .flat_map(|p| p.buildings.iter())
            .filter(|b| b.faction.as_deref() == Some(faction))
            .map(|b| content.buildings.get(&b.kind).map_or(0, |d| d.minion_capacity) * b.level)
            .sum()
    }

    /// What a minion of a kind takes each dawn: its kind's keep, a fifth more for each other one
    /// of the kind its people keep (`keep_each`).
    pub fn upkeep_of(&self, faction: &str, kind: &str) -> Bag {
        let n = self.creatures.iter().filter(|m| m.faction.as_deref() == Some(faction) && m.kind == kind && m.post == 0).count().max(1) as u32;
        self.creature_kinds.get(kind).map_or(Bag::new(), |d| d.upkeep.iter().map(|(k, v)| (k.clone(), self.keep_for(faction, *v, n))).collect())
    }

    /// What each of `n` minions of a base keep takes of a people: doubled besieged, its war works' cut off.
    pub fn keep_for(&self, faction: &str, base: u32, n: u32) -> u32 {
        let cut = self.factions.get(faction).map_or(0, |f| f.keep_cut.min(KEEP_CUT_MAX));
        (keep_each(base, n) * self.siege_keep(faction) * (100 - cut)).div_ceil(100)
    }

    /// A besieged people's minions eat twice: what they need is carried in past the enemy.
    fn siege_keep(&self, faction: &str) -> u32 {
        if self.factions.get(faction).is_some_and(|f| f.besieged) { 2 } else { 1 }
    }

    /// Every keep a minion of a kind takes, its own first: a tamed wolf eats raw meat, or jerky.
    pub fn upkeeps_of(&self, faction: &str, kind: &str) -> Vec<Bag> {
        let n = self.creatures.iter().filter(|m| m.faction.as_deref() == Some(faction) && m.kind == kind).count().max(1) as u32;
        let alts = self.creature_kinds.get(kind).map_or(vec![], |d| d.upkeep_or.iter().map(|b| b.iter().map(|(k, v)| (k.clone(), self.keep_for(faction, *v, n))).collect()).collect());
        [vec![self.upkeep_of(faction, kind)], alts].concat()
    }

    /// A minion's strength in a fight, a dread rite's boost included.
    pub fn minion_strength(&self, m: &Creature) -> i32 {
        let drills = m.faction.as_deref().and_then(|f| self.factions.get(f)).map_or(0, |f| f.drills.min(DRILLS_MAX)) as i32;
        let base = self.creature_kinds.get(&m.kind).map_or(3, |k| k.strength) * (100 + drills) / 100;
        if self.tick < m.empowered_until { base * (100 + m.empower as i32) / 100 } else { base }
    }

    /// A minion kind as told: "hired hand", not "hired_hand" (the bug hunt, Nov 20 2026).
    pub fn kind_name<'a>(&'a self, kind: &'a str) -> &'a str {
        self.creature_kinds.get(kind).map_or(kind, |k| k.name.as_str())
    }

    pub fn minion_count(&self, faction: &str) -> u32 {
        self.creatures.iter().filter(|c| c.faction.as_deref() == Some(faction) && c.post == 0).count() as u32
    }

    /// Minions the faction may still raise, counting those being raised now.
    pub fn minion_room(&self, faction: &str, content: &crate::content::Content) -> u32 {
        let raising: u32 = self.characters.values().filter(|c| c.faction == faction).filter_map(|c| match c.activity.as_ref().map(|a| &a.action) {
            Some(crate::actions::Action::Craft { recipe, times }) if content.recipes.get(recipe).is_some_and(|r| r.creature.is_some()) => Some(*times),
            _ => None,
        }).sum();
        self.minion_capacity(faction, content).saturating_sub(self.minion_count(faction) + raising)
    }

    /// Everyone awake where they stand sees what lies on the ground there now, what is left to
    /// gather and what the stalls sell.
    pub fn look(&mut self) {
        let tick = self.tick;
        for c in self.characters.values_mut().filter(|c| c.alive && !c.asleep && !crate::actions::travelling(c)) {
            let Some(p) = self.places.get(&c.place) else { continue };
            let mut stock = Bag::new();
            for r in p.resources.iter().filter(|r| r.def.stock >= 1.0) {
                *stock.entry(r.def.item.clone()).or_default() += r.def.stock.floor() as u32;
            }
            let stalls = self.stalls.iter().filter(|(o, st)| **o != c.id && st.place == c.place && !st.goods.is_empty()).map(|(o, st)| (o.clone(), Stall { till: 0, ..st.clone() })).collect();
            c.seen.insert(c.place.clone(), Seen { tick, ground: p.ground.clone(), stock: Some(stock), stalls });
        }
    }

    /// `cid` learns what someone saw on the ground at a place, if it is newer than what they knew.
    pub fn learn(&mut self, cid: &str, place: &str, s: &Seen) {
        if let Some(c) = self.characters.get_mut(cid).filter(|c| c.seen.get(place).is_none_or(|o| o.tick < s.tick)) {
            c.seen.insert(place.to_string(), s.clone());
        }
    }

    /// Does `c` decide alone for their people: a despot's leader, or a council's only living
    /// member (Jaquki, alone in the Crimson Pact while Archeon lay dead, still had to put the
    /// treasury to a council of one and wait for its meeting).
    pub fn rules(&self, c: &Character) -> bool {
        match self.factions.get(&c.faction) {
            Some(f) if f.governance == "despot" => c.leader,
            Some(_) => c.alive && !self.characters.values().any(|o| o.alive && o.faction == c.faction && o.id != c.id),
            None => false,
        }
    }

    /// How two peoples stand with each other (grand strategy, Nov 10 2026): one number the engine
    /// keeps from what they do to each other. Below SHUT each one's market is shut to the other;
    /// from WARM they ask each other no toll.
    pub fn relation(&self, a: &str, b: &str) -> i32 {
        self.relations.get(&if a < b { format!("{a}|{b}") } else { format!("{b}|{a}") }).copied().unwrap_or(0)
    }

    /// A deed moves it: only between peoples that each keep a market (the Old Wyrm keeps none).
    pub fn relate(&mut self, a: &str, b: &str, by: i32) {
        let market = |f: &str| self.factions.get(f).is_some_and(|f| self.markets.contains_key(&f.home));
        if a == b || !market(a) || !market(b) {
            return;
        }
        let r = self.relations.entry(if a < b { format!("{a}|{b}") } else { format!("{b}|{a}") }).or_default();
        *r = (*r + by).clamp(-100, 100);
    }

    /// Each one's tracks: the place they stand marked for this hour.
    pub fn mark_trails(&mut self) {
        let tick = self.tick;
        for c in self.characters.values_mut().filter(|c| c.alive) {
            match c.trail.last_mut() {
                Some(s) if s.place == c.place => s.tick = tick,
                _ => {
                    c.trail.push(Sighting { tick, place: c.place.clone(), purse: 0 });
                    if c.trail.len() > TRAIL {
                        c.trail.remove(0);
                    }
                }
            }
        }
    }

    /// Trade and gifts warm two peoples by one, once a day at most: three wagons calling at Ashford's
    /// market brought the Brotherhood and Ashford to 100 in ten days (lab, Nov 10 2026).
    pub fn warm(&mut self, a: &str, b: &str) {
        let (k, day) = (if a < b { format!("{a}|{b}") } else { format!("{b}|{a}") }, self.tick / 24);
        let pact = self.treaty(a, b).is_some() || self.factions.get(a).is_some_and(|f| f.allies.iter().any(|x| x == b));
        if a != b && self.warmed.get(&k) != Some(&day) && (pact || self.relation(a, b) < WARM_CAP) {
            self.warmed.insert(k, day);
            self.relate(a, b, 1);
        }
    }

    /// Two peoples at war, both ways (a truce or an alliance between them ends).
    pub fn war(&mut self, a: &str, b: &str) {
        if !self.factions.contains_key(a) || !self.factions.contains_key(b) {
            return;
        }
        // A war with a cause (a claim to the other's land, forged or not) is held less against its makers.
        if !self.is_hostile(a, b) {
            let cause = !self.claimed(a, b).is_empty() || !self.claimed(b, a).is_empty();
            self.relate(a, b, if cause { -10 } else { -30 });
        }
        for (x, y) in [(a, b), (b, a)] {
            if let Some(f) = self.factions.get_mut(x) {
                if !f.hostile.iter().any(|h| h == y) {
                    f.hostile.push(y.to_string());
                }
                f.allies.retain(|h| h != y);
                f.secret.retain(|h| h != y);
                f.truces.remove(y);
            }
        }
        // War ends each one's passes to the other, with a while to leave in.
        let leave = self.tick + PASS_LEAVE;
        for i in 0..self.passes.len() {
            let p = &self.passes[i];
            let of = self.characters.get(&p.to).map_or(p.to.as_str(), |c| c.faction.as_str());
            if (p.by == a && of == b) || (p.by == b && of == a) {
                let e = &mut self.passes[i].ends;
                *e = if *e == 0 { leave } else { (*e).min(leave) };
            }
        }
    }

    /// Peace between two peoples, with a truce until `until`: what each occupied of the other's
    /// goes back, and only a treaty's clauses give land away.
    pub fn peace(&mut self, a: &str, b: &str, until: u64) {
        self.relate(a, b, 10);
        for (x, y) in [(a, b), (b, a)] {
            if let Some(f) = self.factions.get_mut(x) {
                f.hostile.retain(|h| h != y);
                f.truces.insert(y.to_string(), until);
            }
        }
        for p in self.places.values_mut() {
            let pair = |f: &str| f == a || f == b;
            if p.occupier.as_deref().is_some_and(pair) && p.owner.as_deref().is_some_and(pair) {
                p.occupier = None;
            }
            if p.taking.as_ref().is_some_and(|(t, _)| pair(t)) && p.occupier.as_ref().or(p.owner.as_ref()).is_some_and(|m| pair(m)) {
                p.taking = None;
            }
        }
    }

    /// Two peoples sworn allies (in secret, or not), or (false) the alliance broken.
    pub fn ally(&mut self, a: &str, b: &str, sworn: bool, secret: bool) {
        if sworn {
            self.relate(a, b, 20);
        }
        for (x, y) in [(a, b), (b, a)] {
            if let Some(f) = self.factions.get_mut(x) {
                f.allies.retain(|h| h != y);
                f.secret.retain(|h| h != y);
                if sworn {
                    f.allies.push(y.to_string());
                }
                if sworn && secret {
                    f.secret.push(y.to_string());
                }
            }
        }
    }

    /// The treaty in force between two peoples, if any.
    pub fn treaty(&self, a: &str, b: &str) -> Option<&Treaty> {
        self.treaties.iter().find(|t| (t.a == a && t.b == b) || (t.a == b && t.b == a))
    }

    /// Does a treaty free the two peoples of each other's tax and toll?
    pub fn free_trade(&self, a: &str, b: &str) -> bool {
        self.treaty(a, b).is_some_and(|t| t.clauses.trade)
    }

    /// `by` breaks its treaty with `other`: it ends, and `by`'s word bears it, twice under a seal,
    /// whose people take the forfeit from `by`'s treasury. The treaty broken, if there was one.
    pub fn break_treaty(&mut self, by: &str, other: &str, content: &crate::content::Content) -> Option<Treaty> {
        let i = self.treaties.iter().position(|t| (t.a == by && t.b == other) || (t.a == other && t.b == by))?;
        let t = self.treaties.remove(i);
        let forfeit = (self.notary(&t.clauses.seal, content) * NOTARY_FORFEIT).min(self.factions.get(by).map_or(0, |f| f.treasury));
        if let Some(f) = self.factions.get_mut(by) {
            f.broken += if t.clauses.seal.is_empty() { 1 } else { 2 };
            f.treasury -= forfeit;
        }
        if let Some(n) = self.factions.get_mut(&t.clauses.seal) {
            n.treasury += forfeit;
        }
        Some(t)
    }

    /// What a people's own buildings, standing anywhere, are.
    pub fn works<'a>(&'a self, fid: &'a str, content: &'a crate::content::Content) -> impl Iterator<Item = &'a crate::content::BuildingDef> + 'a {
        self.places.values().flat_map(|p| &p.buildings).filter(move |b| b.faction.as_deref() == Some(fid)).filter_map(|b| content.buildings.get(&b.kind))
    }

    /// Findings each of a people keeps: an archive holds more.
    pub fn intel_cap(&self, fid: &str, content: &crate::content::Content) -> usize {
        self.works(fid, content).map(|d| d.archive).max().unwrap_or(0).max(INTEL)
    }

    /// The fee each side pays a people to seal a treaty; 0, they keep no notary's house.
    pub fn notary(&self, fid: &str, content: &crate::content::Content) -> u32 {
        self.works(fid, content).map(|d| d.notary).max().unwrap_or(0)
    }

    /// Does a counting house collect what is owed to `cid`: their own, or their people's in common?
    pub fn collects(&self, cid: &str, content: &crate::content::Content) -> bool {
        let f = self.characters.get(cid).map(|c| c.faction.as_str());
        self.places.values().flat_map(|p| &p.buildings).any(|b| {
            // A notary's house is its people's office, whoever laid it: Fuocanti's Cancellaria (session
            // 1632) took bonds for him alone, while its text binds every debt owed one of the League.
            content.buildings.get(&b.kind).is_some_and(|d| d.collects && (b.owner.as_deref() == Some(cid) || ((b.owner.is_none() || d.notary > 0) && b.faction.as_deref() == f)))
        })
    }

    /// `a` comes to hold `b` so; false for a stance that is none of the four.
    pub fn set_stance(&mut self, a: &str, b: &str, stance: &str) -> bool {
        let stance = stance.trim().to_lowercase();
        if !STANCES.contains(&stance.as_str()) || a == b || !self.factions.contains_key(b) {
            return false;
        }
        let Some(f) = self.factions.get_mut(a) else { return false };
        if stance == "neutral" {
            f.stance.remove(b);
        } else {
            f.stance.insert(b.to_string(), stance);
        }
        true
    }

    /// How `a` holds `b`: friend, rival, enemy or neutral.
    pub fn stance(&self, a: &str, b: &str) -> &str {
        self.factions.get(a).and_then(|f| f.stance.get(b)).map_or("neutral", |s| s.as_str())
    }

    /// Does `people` know of the alliance of `a` and `b`: an open one everyone does, a secret one
    /// its two peoples and whoever of `people` found it out or was told.
    pub fn knows_pact(&self, people: Option<&str>, a: &str, b: &str) -> bool {
        if !self.factions.get(a).is_some_and(|f| f.secret.iter().any(|x| x == b)) || people == Some(a) || people == Some(b) {
            return true;
        }
        let key = pact_key(a, b);
        people.is_some_and(|p| self.characters.values().any(|c| c.alive && c.faction == p && c.intel.iter().any(|i| i.pacts.contains(&key))))
    }

    /// Whether `people` (None: a visitor) knows whom `cid` is wed to.
    pub fn knows_wed(&self, people: Option<&str>, cid: &str) -> bool {
        let Some(c) = self.characters.get(cid).filter(|c| !c.spouse.is_empty()) else { return false };
        let theirs = |id: &str| self.characters.get(id).is_some_and(|c| Some(c.faction.as_str()) == people);
        if !c.wed_secret || theirs(cid) || theirs(&c.spouse) {
            return true;
        }
        let key = wed_key(cid, &c.spouse);
        people.is_some_and(|p| self.characters.values().any(|c| c.alive && c.faction == p && c.intel.iter().any(|i| i.pacts.contains(&key))))
    }

    /// Two peoples become one: the smaller (by folk alive or waiting to rise; the first named on a
    /// tie) folds into the larger with its folk, store, treasury, lands, buildings and minions.
    /// Returns the people that is no more and the one it joined.
    pub fn unite(&mut self, a: &str, b: &str) -> (String, String) {
        let folk = |w: &World, f: &str| w.characters.values().filter(|c| c.faction == f && (c.alive || c.spirit)).count();
        let (from, into) = if folk(self, a) > folk(self, b) { (b.to_string(), a.to_string()) } else { (a.to_string(), b.to_string()) };
        let Some(f) = self.factions.remove(&from) else { return (from, into) };
        let to = self.factions.get_mut(&into).unwrap();
        to.treasury += f.treasury;
        for (k, v) in f.stockpile.clone() {
            bag_add(&mut to.stockpile, &k, v);
        }
        for c in self.characters.values_mut().filter(|c| c.faction == from) {
            (c.faction, c.leader) = (into.clone(), false);
        }
        for (pid, p) in self.places.iter_mut() {
            if p.owner.as_ref() == Some(&from) || *pid == f.home {
                p.owner = Some(into.clone());
            }
            // What either occupied of the other is simply theirs now; what the gone one held of others, the joined holds.
            if p.occupier.as_ref() == Some(&from) {
                p.occupier = Some(into.clone());
            }
            if p.occupier == p.owner {
                p.occupier = None;
            }
            if p.taking.as_ref().is_some_and(|(t, _)| *t == from || p.owner.as_ref() == Some(t)) {
                p.taking = None;
            }
            for b in p.buildings.iter_mut().filter(|b| b.faction.as_deref() == Some(&from)) {
                b.faction = Some(into.clone());
            }
            for s in p.sites.iter_mut().filter(|s| s.faction.as_deref() == Some(&from)) {
                s.faction = Some(into.clone());
            }
        }
        for m in self.creatures.iter_mut().filter(|m| m.faction.as_deref() == Some(&from)) {
            m.faction = Some(into.clone());
        }
        self.treaties.retain(|t| t.a != from && t.b != from);
        self.forget_people(&from);
        (from, into)
    }

    /// Keep what one learnt: the same words once, a spy's report on a people in place of the last.
    pub fn note(&mut self, cid: &str, intel: Intel, replace: bool, content: &crate::content::Content) {
        let Some(cap) = self.characters.get(cid).map(|c| self.intel_cap(&c.faction, content)) else { return };
        let c = self.characters.get_mut(cid).unwrap();
        c.intel.retain(|x| x.text != intel.text && !(replace && x.about == intel.about && x.from.is_none()));
        c.intel.push(intel);
        // A seal's riddle is not pushed out by newer findings: it is the quest's thread.
        while c.intel.len() > cap {
            let Some(i) = c.intel.iter().position(|x| !x.about.starts_with("seal")) else { break };
            c.intel.remove(i);
        }
    }

    /// The tick a truce between two peoples lasts until, if it still holds.
    pub fn truce(&self, a: &str, b: &str) -> Option<u64> {
        self.factions.get(a)?.truces.get(b).copied().filter(|t| *t > self.tick)
    }

    /// `cid`'s standing among people `fid`; a mask is a stranger's face, known to no one.
    pub fn trust(&self, cid: &str, fid: &str) -> f32 {
        if self.characters.get(cid).is_none_or(|c| self.guise(c).is_some()) {
            return 0.0;
        }
        let t = self.characters[cid].trust.get(fid).copied().unwrap_or(0.0);
        if self.bought(cid, fid).is_some() { t.max(INNER) } else { t }
    }

    /// One of people `fid` in `cid`'s pay now: through them `cid` knows what the inner circle knows,
    /// and comes at their store by dark or by hand with an inside hand (actions::slip_chance, pilfer).
    pub fn bought(&self, cid: &str, fid: &str) -> Option<&Character> {
        self.characters.values().find(|o| o.alive && o.faction == fid && o.in_pay.as_ref().is_some_and(|(by, until)| by == cid && self.tick < *until))
    }

    /// Where one stands among each other people, best first, as their own people's card and night tell it.
    pub fn standing(&self, cid: &str) -> Vec<(String, f32, Option<String>)> {
        let Some(c) = self.characters.get(cid) else { return vec![] };
        let mut st: Vec<(String, f32, Option<String>)> = self.factions.keys().filter(|f| **f != c.faction).filter_map(|f| {
            let t = c.trust.get(f).copied().unwrap_or(0.0);
            let via = self.bought(cid, f).map(|o| o.name.clone());
            (t >= 0.5 || via.is_some()).then(|| (f.clone(), if via.is_some() { t.max(INNER) } else { t }, via))
        }).collect();
        st.sort_by(|a, b| b.1.total_cmp(&a.1));
        st
    }

    /// Two of different peoples dealt with each other unmasked: each stands a little better among the other's.
    pub fn befriend(&mut self, a: &str, b: &str, by: f32) {
        let (Some(x), Some(y)) = (self.characters.get(a), self.characters.get(b)) else { return };
        if x.faction == y.faction || self.guise(x).is_some() || self.guise(y).is_some() {
            return;
        }
        let (fa, fb) = (x.faction.clone(), y.faction.clone());
        for (id, f) in [(a, fb), (b, fa)] {
            self.keep_standing(id, &f, by);
        }
    }

    /// `cid` dealt with people `fid` unmasked: standing rises `by` and does not fade this dawn.
    pub fn keep_standing(&mut self, cid: &str, fid: &str, by: f32) {
        let tick = self.tick;
        let Some(c) = self.characters.get_mut(cid) else { return };
        let t = c.trust.entry(fid.to_string()).or_default();
        *t = (*t + by).min(100.0);
        c.dealt.insert(fid.to_string(), tick);
    }

    /// Each dawn standing above KNOWN falls FADE among each people one had no dealings with in TENDED
    /// hours (a trade, gift, filled order, debt paid, site work, letter by bird, an hour at their home): standing only rose, and in 50 sessions every people's inner circle filled with those who
    /// once traded there (the Pact's top six from 35-57 to 99-100, sessions 1740-1790), so the spy's
    /// gate stood open and no one bought a bribe. Returns the points faded and the standings kept.
    pub fn fade_standing(&mut self) -> (f32, u32) {
        let tick = self.tick;
        let (mut faded, mut kept) = (0.0, 0);
        // A living spouse's people are kin by marriage: standing among them never fades (uptake wake 2143).
        let kin: BTreeMap<String, String> = self.characters.values().filter(|c| c.alive)
            .filter_map(|c| self.characters.get(&c.spouse).filter(|s| s.alive).map(|s| (c.id.clone(), s.faction.clone()))).collect();
        for c in self.characters.values_mut().filter(|c| c.alive) {
            for (f, t) in c.trust.iter_mut().filter(|(_, t)| **t > KNOWN) {
                if c.dealt.get(f).is_some_and(|d| tick < d + TENDED) || kin.get(&c.id) == Some(f) {
                    kept += 1;
                } else {
                    let to = (*t - FADE).max(KNOWN);
                    faded += *t - to;
                    *t = to;
                }
            }
        }
        (faded, kept)
    }

    /// Days since `cid` last dealt with people `fid`, if they ever did since standing began to fade.
    pub fn since_dealt(&self, cid: &str, fid: &str) -> Option<u64> {
        self.characters.get(cid)?.dealt.get(fid).map(|d| self.tick.saturating_sub(*d) / 24)
    }

    /// Caught at work against people `fid` with one's own face: their trust is gone.
    pub fn burn(&mut self, cid: &str, fid: &str) {
        if let Some(c) = self.characters.get_mut(cid).filter(|c| c.guise.as_ref().is_none_or(|g| self.tick >= g.until)) {
            c.trust.remove(fid);
        }
        // Whom they bought among them lies low: the bargain is over.
        let tick = self.tick;
        for o in self.characters.values_mut().filter(|o| o.faction == fid && o.in_pay.as_ref().is_some_and(|(by, until)| by == cid && tick < *until)) {
            o.in_pay = None;
        }
    }

    /// May `a`'s folk strike at `b` as at a foe (raid unmasked, steal in, burn): at war, or holding
    /// them enemy. Raids followed wealth, not enmity, while "enemy" was only a word (the user, Nov 29 2026).
    pub fn at_odds(&self, a: &str, b: &str) -> bool {
        self.is_hostile(a, b) || self.stance(a, b) == "enemy"
    }

    pub fn is_hostile(&self, a: &str, b: &str) -> bool {
        self.factions.get(a).is_some_and(|f| f.hostile.iter().any(|h| h == b))
            || self.factions.get(b).is_some_and(|f| f.hostile.iter().any(|h| h == a))
    }

    /// Whether `robber`'s folk let `owner`'s wagons pass: an ally's, or a people paying theirs coins
    /// a day under a treaty, protection bought (world wake 2118: some 45 wagons robbed in 20
    /// sessions, 22 of them the League's, while the Brotherhood's course asked "paid protection").
    pub fn spares_wagons(&self, owner: &str, robber: &str) -> bool {
        self.factions.get(owner).is_some_and(|f| f.allies.iter().any(|a| a == robber))
            || self.treaties.iter().any(|t| (t.a == owner && t.b == robber && t.clauses.daily > 0) || (t.b == owner && t.a == robber && t.clauses.tribute > 0))
    }

    /// Items a faction's home has a flowing source of and so need not store (water by a well).
    /// A dry one does not count: Mikey carried water home to Bloodbriar's dry springs and
    /// it was poured out 346 times in ~20 sessions (to 669).
    pub fn drawn_at_home(&self, fid: &str, item: &str, content: &crate::content::Content) -> bool {
        content.items.get(item).is_some_and(|d| d.drawn)
            && self.factions.get(fid).is_some_and(|f| self.places[&f.home].resources.iter().any(|r| r.def.item == item && r.def.stock >= 1.0))
    }

    /// Does a hideout of this people stand here? Its people and their store go
    /// unseen by outsiders (the Brotherhood's proposal, session 273).
    pub fn hideout(&self, fid: &str, place: &str) -> bool {
        self.places.get(place).is_some_and(|p| p.buildings.iter().any(|b| b.faction.as_deref() == Some(fid) && self.hiding.contains(&b.kind)))
    }

    /// What fills a stockpile's room; drawn items kept from before take none where home has a
    /// source of them, even one drunk dry for the hour: Spice Isle's spring (12) ran dry by day and
    /// the Brotherhood's 3,160 water filled its store again (session 1523).
    pub fn stock_held(&self, fid: &str, content: &crate::content::Content) -> u32 {
        let Some(f) = self.factions.get(fid) else { return 0 };
        let sourced = |k: &str| content.items.get(k).is_some_and(|d| d.drawn) && self.places[&f.home].resources.iter().any(|r| r.def.item == k);
        f.stockpile.iter().filter(|(k, _)| !sourced(k)).map(|(_, v)| v).sum()
    }

    /// How many items a faction's stockpile can hold: a base plus its storehouses, wherever they
    /// stand. Those at home only stranded the Brotherhood when it moved its seat to Spice Isle:
    /// its storehouse and den stayed at the Stair, its store read 6,914 of 560, and every deposit
    /// failed (session 1523).
    pub fn stock_capacity(&self, fid: &str, content: &crate::content::Content) -> u32 {
        if !self.factions.contains_key(fid) {
            return 0;
        }
        BASE_STOCK
            + self.places.values()
                .flat_map(|p| &p.buildings)
                .filter(|b| b.faction.as_deref() == Some(fid))
                .map(|b| content.buildings.get(&b.kind).map_or(0, |d| d.storage) * b.level)
                .sum::<u32>()
    }

    /// A people's renown: the worth of the treasures in its store and of its treasury. It lends its
    /// folk's words weight and makes a treasure a gift that wins trust, so masterworks have a use.
    /// Each more treasure of a kind counts half the one before and coins count by their square root,
    /// so neither one recipe made over and over nor a hoard alone buys fame (the user, Oct 29 2026).
    pub fn renown(&self, fid: &str, content: &crate::content::Content) -> u32 {
        self.renown_parts(fid, content).iter().map(|x| x.1).sum()
    }

    /// What a people's renown is made of, each with its worth: treasures by kind, relics, great
    /// works, and its treasury (the site's Factions tab shows it when renown is clicked).
    pub fn renown_parts(&self, fid: &str, content: &crate::content::Content) -> Vec<(String, u32)> {
        let Some(f) = self.factions.get(fid) else { return vec![] };
        let mut parts: Vec<(String, u32)> = f.stockpile.iter().filter_map(|(k, n)| content.items.get(k).filter(|d| d.treasure && *n > 0).map(|d| (format!("{n} {}", d.name), (0..(*n).min(32)).map(|i| d.value >> i).sum::<u32>()))).collect();
        parts.extend(self.holdings(fid).iter().filter_map(|(k, n)| content.items.get(k).filter(|d| d.renown > 0 && *n > 0).map(|d| (format!("{} (relic)", d.name), d.renown * n))));
        let works = self.places.values().flat_map(|p| &p.buildings).filter(|b| b.faction.as_deref() == Some(fid));
        parts.extend(works.filter_map(|b| content.buildings.get(&b.kind).filter(|d| d.renown > 0).map(|d| (d.name.clone(), d.renown * b.level))));
        for name in founded_with(self, fid, "church_property") {
            let n = self.places.values().flat_map(|p| p.buildings.iter()).filter(|b| b.faith == name).count() as u32;
            parts.push((format!("{name}'s churches"), 15 * n));
        }
        for name in founded_with(self, fid, "world_church") {
            let n = self.characters.values().filter(|c| c.alive && c.faith == name && c.faction != fid).count() as u32;
            parts.push((format!("{name}'s believers abroad"), n));
        }
        parts.extend(f.glory.iter().map(|(k, n)| (k.clone(), *n)));
        parts.push(("treasury".into(), RENOWN_WEALTH * f.treasury.isqrt()));
        parts.retain(|x| x.1 > 0);
        parts.sort_by_key(|x| std::cmp::Reverse(x.1));
        parts
    }

    /// All a people holds: its store, its folk's packs and stalls, and the stashes of its
    /// buildings. A relic on a stall or in a home's stash counted for no one (chat note 121.2).
    pub fn holdings(&self, fid: &str) -> Bag {
        let mut bag = self.factions.get(fid).map(|f| f.stockpile.clone()).unwrap_or_default();
        let folk = self.characters.iter().filter(|(_, c)| c.alive && c.faction == fid);
        // A private chest counts too: Bob's plague-beak and Father Cain's bell sat in theirs, out of renown and the relic line (chat note 128.1).
        let packs = folk.flat_map(|(id, c)| c.inventory.iter().chain(&c.chest).chain(self.stalls.get(id).into_iter().flat_map(|s| &s.goods)));
        let stashes = self.places.values().flat_map(|p| &p.buildings).filter(|b| b.faction.as_deref() == Some(fid)).flat_map(|b| &b.stash);
        for (k, n) in packs.chain(stashes) {
            bag_add(&mut bag, k, *n);
        }
        bag
    }

    /// A trade, delivery or filled order between two peoples counts toward an aim of trade with the other.
    pub fn aim_trade(&mut self, a: &str, b: &str) {
        if a == b {
            return;
        }
        for (x, y) in [(a, b), (b, a)] {
            if let Some(f) = self.factions.get_mut(x) {
                f.aims.iter_mut().filter(|l| l.deed.strip_prefix("trade:") == Some(y)).for_each(|l| l.done += 1);
            }
        }
    }

    /// A people's banner at its home: its renown, and half its allies', stiffen its defenders.
    pub fn banner(&self, fid: &str, place: &str, content: &crate::content::Content) -> i32 {
        let Some(f) = self.factions.get(fid).filter(|f| f.home == place) else { return 0 };
        let allied: u32 = f.allies.iter().map(|a| self.renown(a, content) / 2).sum();
        ((self.renown(fid, content) + allied) / RENOWN_BANNER) as i32
    }

    /// Plots still free at a place. Walls add plots (times their level) and
    /// take none; every other building or construction site takes one;
    /// upgrades take none. A path's great work stands on ground of its own and takes none: every home
    /// past a great work's rank was full, and none was ever laid but the lighthouse off a harbour
    /// (w1, craft wake 1829; the basilica's cost was eased in 1813 and still none rose).
    pub fn free_plots(&self, place: &str, content: &crate::content::Content) -> i32 {
        let p = &self.places[place];
        let wall = |kind: &str| content.buildings.get(kind).map_or(0, |d| d.plots) as i32;
        let great = |kind: &str| content.buildings.get(kind).is_some_and(|d| d.ranks > 0);
        let built: i32 = p.buildings.iter().map(|b| if wall(&b.kind) > 0 { wall(&b.kind) * b.level as i32 } else if great(&b.kind) { 0 } else { -1 }).sum();
        // An unfinished wall adds nothing yet.
        let sites = p.sites.iter().filter(|s| wall(&s.kind) == 0 && !great(&s.kind) && s.upgrade.is_none()).count() as i32;
        p.plots as i32 + built - sites
    }

    /// Does a building of this kind (or one that replaced it) stand here?
    pub fn has_building(&self, place: &str, kind: &str, content: &crate::content::Content) -> bool {
        self.places[place].buildings.iter().any(|b| b.kind == kind || content.buildings.get(&b.kind).and_then(|d| d.replaces.as_deref()) == Some(kind))
    }

    /// Whether what a building requires stands at a place: the building itself, or for one that only
    /// yields (a well), the land's own source of it (Bloodbriar's spring). Bloodbriar had to raise a
    /// well beside its spring to build at all, then drew from the spring, and the well fell (chat note 4.1).
    pub fn has_required(&self, place: &str, kind: &str, content: &crate::content::Content) -> bool {
        self.has_building(place, kind, content) || content.buildings.get(kind).filter(|d| d.station.is_none()).and_then(|d| d.resource.as_ref())
            .is_some_and(|r| self.places[place].resources.iter().any(|x| x.building.is_none() && !x.found && x.def.item == r.item))
    }

    /// A people's rank on a path: the highest level of each kind of its buildings on it, wherever
    /// they stand, so a path deepens by raising its many kinds and its hall, not by twenty shrines.
    pub fn path_rank(&self, content: &crate::content::Content, fid: &str, path: &str) -> u32 {
        let mut top: BTreeMap<&str, u32> = BTreeMap::new();
        for b in self.places.values().flat_map(|p| &p.buildings).filter(|b| b.faction.as_deref() == Some(fid) && content.buildings.get(&b.kind).and_then(|d| d.path.as_deref()) == Some(path)) {
            let l = top.entry(b.kind.as_str()).or_default();
            *l = (*l).max(b.level * content.buildings[&b.kind].ranks.max(1));
        }
        top.values().sum()
    }

    /// How much faster one works at a skill of a path on one's people's own ground: x1.33 at
    /// rank 10, x1.5 at 20, x1.75 at 60, so a path is worth deepening without end.
    pub fn path_pace(&self, content: &crate::content::Content, c: &Character, skill: &str) -> f32 {
        let Some(path) = content.path_of(skill) else { return 1.0 };
        let own = self.places.get(&c.place).is_some_and(|p| p.owner.as_deref() == Some(c.faction.as_str()))
            || self.factions.get(&c.faction).is_some_and(|f| f.home == c.place);
        if !own {
            return 1.0;
        }
        let r = self.path_rank(content, &c.faction, path) as f32;
        1.0 + r / (r + 20.0)
    }

    /// An upgrade costs the base times the building's current level; one that adds
    /// plots doubles each level, since room is what a full village is short of. A rare find in it
    /// (an item with `found`) stays at its base: the League's Great Lighthouse stood at 399.7 of 400
    /// work some 40 sessions on the 8 sturgeon isinglass its level 3 wanted, a 3% find of the
    /// valley's two fishers past 50 (fix wake 1816); at level 10 it would have wanted 40.
    pub fn upgrade_cost(content: &crate::content::Content, def: &crate::content::BuildingDef, level: u32) -> Bag {
        let mult = if def.plots > 0 { 1 << level.min(20) } else { level };
        def.cost.iter().map(|(k, v)| (k.clone(), if content.items.get(k).is_some_and(|i| i.found.is_some()) { *v } else { v.saturating_mul(mult) })).collect()
    }

    /// The paths a people stands highest on, ties counting: its top two by rank, empty while it
    /// has no rank. The Pact spread over faith 19, land 13, craft 13, war 12 and forge 12 while its
    /// crafts guildhall stood unraised and 260 buildings went unkept (w1, session 1867).
    /// The two paths its folk are made for are its own too, never priced double: the Library stood
    /// made for court at court 7 and Ashford for court and land at 0, the Brotherhood for shadow at
    /// 6, and their halls' kin (scriptorium, notary hall, players' stage, fence shop, smugglers'
    /// cache) cost them twice and stood nowhere 15 sessions after they were added (craft wake 1937).
    pub fn top_paths(&self, content: &crate::content::Content, fid: &str) -> Vec<String> {
        let mut ranks: Vec<(u32, &String)> = content.paths.keys().map(|p| (self.path_rank(content, fid, p), p)).collect();
        ranks.sort_by(|a, b| b.0.cmp(&a.0));
        let bar = ranks.get(1).map_or(0, |r| r.0);
        if bar == 0 { return vec![] }
        let mut top: Vec<String> = ranks.into_iter().filter(|r| r.0 >= bar).map(|r| r.1.clone()).collect();
        for p in self.made_for(content, fid) {
            if !top.contains(&p) { top.push(p) }
        }
        top
    }

    /// One's best skill on a path, a skill counting when it is of their trade or past 30 (all
    /// perform a little; minstrels are made for it).
    pub fn on_path(content: &crate::content::Content, c: &Character, path: &crate::content::PathDef) -> u32 {
        use crate::actions::skill_level;
        let theirs = |k: &String| skill_level(c, k) >= 30 || c.professions.iter().any(|p| content.professions.get(p).is_some_and(|t| t.skills.contains(k)));
        path.skills.iter().filter(|k| theirs(k)).map(|k| skill_level(c, k)).max().unwrap_or(0)
    }

    /// The two paths a people's folk are made for: their best skills on each, summed.
    pub fn made_for(&self, content: &crate::content::Content, fid: &str) -> Vec<String> {
        let folk: Vec<&Character> = self.characters.values().filter(|c| c.alive && c.faction == fid).collect();
        let fit = |path: &crate::content::PathDef| -> u32 { folk.iter().map(|c| Self::on_path(content, c, path)).sum() };
        let mut paths: Vec<(u32, &String)> = content.paths.iter().map(|(id, p)| (fit(p), id)).collect();
        paths.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        paths.into_iter().take(2).map(|p| p.1.clone()).collect()
    }

    /// What laying (level 0) or raising a building costs a people whose top paths are `top`: twice
    /// its price, rare finds aside, when its path is not among them, so a people deepens a path.
    pub fn priced(content: &crate::content::Content, def: &crate::content::BuildingDef, level: u32, top: &[String]) -> Bag {
        let cost = if level == 0 { def.cost.clone() } else { Self::upgrade_cost(content, def, level) };
        if !Self::off_path(def, top) { return cost }
        cost.into_iter().map(|(k, v)| { let n = if content.items.get(&k).is_some_and(|i| i.found.is_some()) { v } else { v.saturating_mul(2) }; (k, n) }).collect()
    }

    pub fn off_path(def: &crate::content::BuildingDef, top: &[String]) -> bool {
        !top.is_empty() && def.path.as_ref().is_some_and(|p| !top.contains(p))
    }

    /// The note an off-path price carries: " (x2: off your own paths, faith, land, court)".
    pub fn off_note(def: &crate::content::BuildingDef, top: &[String]) -> String {
        if Self::off_path(def, top) { format!(" (x2: off your own paths, {})", top.join(", ")) } else { String::new() }
    }

    /// What laying one costs a people, told as the build option asks it: the need's sources quoted
    /// the race saw mill at 40 wood, 2 hoops, 4 rope while the Pact, off the craft path, owed twice
    /// that, and Ted's goal named both (session 2020).
    pub fn price_text(content: &crate::content::Content, def: &crate::content::BuildingDef, top: &[String]) -> String {
        format!("{}{}", content.bag_text(&Self::priced(content, def, 0, top)), Self::off_note(def, top))
    }

    pub fn defense_at(&self, place: &str, content: &crate::content::Content) -> i32 {
        self.places[place]
            .buildings
            .iter()
            .map(|b| content.buildings.get(&b.kind).map_or(0, |d| d.defense) * b.level as i32)
            .sum()
    }

    /// The wall standing strongest here, and what one level of it adds.
    pub fn strongest_wall(&self, place: &str, content: &crate::content::Content) -> Option<(usize, i32)> {
        let def = |b: &Building| content.buildings.get(&b.kind).map_or(0, |d| d.defense);
        self.places[place].buildings.iter().enumerate().filter(|(_, b)| def(b) > 0).max_by_key(|(_, b)| def(b) * b.level as i32).map(|(i, b)| (i, def(b)))
    }

    /// Batter the strongest wall here down a level (a level-1 wall falls); its name.
    pub fn batter_wall(&mut self, place: &str, content: &crate::content::Content) -> Option<String> {
        let (i, _) = self.strongest_wall(place, content)?;
        let p = self.places.get_mut(place).unwrap();
        let name = content.buildings[&p.buildings[i].kind].name.clone();
        if p.buildings[i].level > 1 {
            p.buildings[i].level -= 1;
        } else {
            p.buildings.remove(i);
            self.orphaned_upgrades(place, content);
        }
        Some(name)
    }

    /// A site upgrading a building that has since fallen builds it anew, what was brought
    /// counting toward it: a hill giant felled the Stair's palisade, and its upgrade went on
    /// asking 480 plank to raise a wall no longer there (session 352-410).
    pub fn orphaned_upgrades(&mut self, place: &str, content: &crate::content::Content) {
        let p = self.places.get_mut(place).unwrap();
        let standing: BTreeSet<u64> = p.buildings.iter().map(|b| b.id).collect();
        for s in p.sites.iter_mut().filter(|s| s.upgrade.is_some_and(|b| !standing.contains(&b))) {
            let Some(def) = content.buildings.get(&s.kind) else { continue };
            let base: u32 = def.cost.values().sum();
            let mult = (s.materials / base.max(1)).max(1);
            let brought = |k: &str, v: u32| v * mult - s.needed.get(k).copied().unwrap_or(0).min(v * mult);
            s.needed = def.cost.iter().map(|(k, v)| (k.clone(), v.saturating_sub(brought(k, *v)))).filter(|(_, v)| *v > 0).collect();
            (s.upgrade, s.materials, s.work_needed) = (None, base, def.work as f32);
            s.work_done = s.work_done.min(s.work_needed);
        }
    }
}

pub fn bag_add(bag: &mut Bag, item: &str, n: u32) {
    if n > 0 {
        *bag.entry(item.to_string()).or_insert(0) += n;
    }
}

pub fn bag_take(bag: &mut Bag, item: &str, n: u32) -> bool {
    match bag.get_mut(item) {
        Some(have) if *have >= n => {
            *have -= n;
            if *have == 0 {
                bag.remove(item);
            }
            true
        }
        _ => n == 0,
    }
}

pub fn bag_has(bag: &Bag, need: &Bag) -> bool {
    need.iter().all(|(k, v)| bag.get(k).copied().unwrap_or(0) >= *v)
}

pub fn bag_missing(bag: &Bag, need: &Bag) -> Bag {
    need.iter()
        .filter_map(|(k, v)| {
            let have = bag.get(k).copied().unwrap_or(0);
            (have < *v).then(|| (k.clone(), v - have))
        })
        .collect()
}

/// A group of new characters arriving together (e.g. created by a player).
#[derive(Debug, Clone, Deserialize)]
pub struct GroupDef {
    pub faction: String,
    pub name: String,
    pub home: String,
    #[serde(default = "default_governance")]
    pub governance: String,
    #[serde(default)]
    pub hostile: Vec<String>,
    pub characters: Vec<NewCharacter>,
    /// A player group: when the valley is full, non-player characters leave for it, and with none
    /// left to leave it comes anyway.
    #[serde(default)]
    pub player: bool,
    #[serde(default)]
    pub sigil: String,
}

fn default_governance() -> String {
    "council".into()
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewCharacter {
    pub name: String,
    pub persona: String,
    pub seed_goal: String,
    #[serde(default)]
    pub secret: String,
    #[serde(default = "default_species")]
    pub species: String,
}

fn default_species() -> String {
    "human".into()
}

pub const MAX_CHARACTERS: usize = 24;
/// Houses draw newcomers only while the valley is this empty; players fill it otherwise.
pub const NEWCOMER_LIMIT: usize = 10;
/// Stockpile room without any storehouse.
pub const BASE_STOCK: u32 = 60;
/// Renown a point of charisma, an extra settler, a point of trust won by a treasure given.
pub const RENOWN_CHARM: u32 = 100;
pub const RENOWN_CHARM_MAX: u32 = 20;
pub const TREASURE_TRUST: u32 = 100;
/// Renown a point of a home's defense (an ally's counts half), and a percent more from the caravan.
pub const RENOWN_BANNER: u32 = 100;
/// Renown for each square root of a treasury's coins: 10,000 coins are 100 renown, 40,000 are 200.
/// Halved (was 2): the Brotherhood's 125,000 coins, much of it the caravan's, outweighed every
/// people's treasures (the user, Oct 29 2026).
pub const RENOWN_WEALTH: u32 = 1;
/// Renown to each people with a hand in slaying a lich (the user, Oct 30 2026: Nagash, 200).
pub const LICH_GLORY: u32 = 200;
pub const RENOWN_TRADE: u32 = 100;
pub const RENOWN_TRADE_MAX: u32 = 25;

impl World {
    /// Add a group as a new faction (or into an existing one with the same id).
    /// Returns the new character ids and, for a player group in a full
    /// valley, the (id, name, place) of those who left to make room.
    pub fn add_group(&mut self, g: &GroupDef) -> anyhow::Result<(Vec<String>, Vec<(String, String, String)>)> {
        if !self.places.get(&g.home).is_some_and(|p| !p.hidden || self.factions.get(&g.faction).is_some_and(|f| f.home == g.home)) {
            anyhow::bail!("unknown home place '{}'", g.home);
        }
        // A friend founding a people wanted all six at once (Oct 29), not three and three more.
        if g.characters.is_empty() || g.characters.len() > 6 {
            anyhow::bail!("a group has 1-6 characters");
        }
        let alive = self.characters.values().filter(|c| c.alive).count();
        let needed = (alive + g.characters.len()).saturating_sub(MAX_CHARACTERS);
        if needed > 0 && !g.player {
            anyhow::bail!("the valley is full ({alive}/{MAX_CHARACTERS} living characters)");
        }
        // Players are never turned away: those of the valley's own folk who can leave make room,
        // and past them the valley holds more than its 24 (the user's wish, Oct 26 2026).
        let available = self.characters.values().filter(|c| c.alive && !c.player).count();
        let mut left = vec![];
        if g.player {
            for _ in 0..needed.min(available) {
                let id = self.least_busy_npc().unwrap();
                let (name, place) = self.depart(&id);
                left.push((id, name, place));
            }
        }
        let fid = crate::actions::norm(&g.faction);
        if !self.factions.contains_key(&fid) {
            for h in &g.hostile {
                if let Some(other) = self.factions.get_mut(h) {
                    other.hostile.push(fid.clone());
                }
            }
            self.factions.insert(
                fid.clone(),
                Faction {
                    name: g.name.clone(),
                    home: g.home.clone(),
                    governance: g.governance.clone(),
                    governance_note: if g.governance == "despot" { "The leader alone tears down your people's buildings, makes their laws, aims and creed and decides for them.".into() } else { "Members vote at the council on tearing down, paying out coins, the tax on sales at home, hiring guards, laws, aims, their creed, war and peace.".into() },
                    hostile: g.hostile.clone(),
                    allies: vec![],
                    kept: vec![],
                    bolted: vec![],
                    secret: vec![],
                    stance: BTreeMap::new(),
                    wish: BTreeMap::new(),
                    toward: BTreeMap::new(),
                    produce: BTreeMap::new(),
                    hold: BTreeMap::new(),
                    build: vec![],
                    wagons: vec![],
                    trade: BTreeMap::new(),
                    wagon_given: false,
                    expand: None,
                    war_plan: String::new(),
                    seat: None,
                    asked: Bag::new(),
                    ledger: Default::default(),
                    drawn: Default::default(),
                    broken: 0,
                    truces: BTreeMap::new(),
                    besieged: false,
                    keep_cut: 0,
                    drills: 0,
                    besieges: false,
                    exiled: false,
                    shelter: 0,
                    takings: vec![],
                    guarantees: vec![],
                    tax: default_tax(),
                    toll: 0,
                    treasury: 10,
                    stockpile: self.provisions.iter().map(|(k, v)| (k.clone(), v + 1)).collect(),
                    tally: BTreeMap::new(),
                    glory: BTreeMap::new(),
                    newcomers: 0,
                    proposals: vec![],
                    laws: vec![],
                    aims: vec![],
                    course: None,
                    creed: String::new(),
                    sigil: g.sigil.chars().take(4).collect(),
                    taken: vec![],
                    thief_debts: BTreeMap::new(),
                },
            );
        }
        // A despot's heir or a newcomer must not make a second leader (Vel had two in a test run).
        let led = self.characters.values().any(|c| c.alive && c.faction == fid && c.leader);
        let mut ids = vec![];
        for (i, nc) in g.characters.iter().enumerate() {
            const TITLES: [&str; 9] = ["old", "young", "sister", "brother", "lord", "lady", "sir", "the", "master"];
            let first = nc.name.split_whitespace().find(|w| !TITLES.contains(&w.to_lowercase().as_str())).unwrap_or("newcomer");
            let mut id: String = crate::actions::norm(first).chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if id.is_empty() {
                id = "newcomer".into();
            }
            while self.characters.contains_key(&id) || self.departed.contains(&id) {
                id.push('_');
            }
            let text = |s: &str, n: usize| s.chars().filter(|c| !c.is_control()).take(n).collect::<String>();
            let species = if self.species_needs.contains_key(&nc.species) { &nc.species } else { "human" };
            self.characters.insert(
                id.clone(),
                Character {
                    player: g.player,
                    leader: i == 0 && g.governance == "despot" && !led,
                    inventory: self.provisions.clone(),
                    wares: Bag::new(),
                    coins: 5,
                    secret: text(&nc.secret, 300),
                    ..Character::new(&id, &text(&nc.name, 60), &fid, species, &g.home, &text(&nc.persona, 500), &text(&nc.seed_goal, 300))
                },
            );
            ids.push(id);
        }
        Ok((ids, left))
    }

    /// The non-player character who got least done lately (talk, travel,
    /// notices and rest do not count); ties go to the largest faction.
    fn least_busy_npc(&self) -> Option<String> {
        const IDLE: [&str; 8] = ["talk", "travel", "post", "rest", "wait:", "sleep", "try to", "take"];
        let members = |f: &str| self.characters.values().filter(|c| c.alive && c.faction == f).count();
        self.characters
            .values()
            .filter(|c| c.alive && !c.player)
            .min_by_key(|c| {
                let done = c.thoughts.iter().filter(|t| t.failed.is_none() && !IDLE.iter().any(|w| t.action.starts_with(w))).count();
                (done, std::cmp::Reverse(members(&c.faction)))
            })
            .map(|c| c.id.clone())
    }

    /// A faction whose leader is gone follows its first living member.
    pub fn pass_leadership(&mut self, fid: &str) {
        if let Some(next) = self.characters.values_mut().find(|o| o.alive && o.faction == fid) {
            next.leader = true;
        }
    }

    /// A character leaves the valley for good. Their history stays in the
    /// log; the world forgets them. Returns (name, place).
    pub fn depart(&mut self, id: &str) -> (String, String) {
        let c = self.characters.remove(id).unwrap();
        self.departed.push(id.to_string());
        for o in self.characters.values_mut() {
            o.mind.relations.remove(id);
            o.mind.last_talk.remove(id);
        }
        for p in self.places.values_mut() {
            p.notices.retain(|n| n.by != id);
        }
        self.contracts.retain(|k| k.debtor != id && k.creditor != id);
        // A price on one who leaves goes back to whoever set it, as at a death not by a fight's hand.
        for b in std::mem::take(&mut self.bounties) {
            match self.characters.get_mut(&b.by).filter(|_| b.target == id) {
                Some(s) => s.coins += b.coins,
                None if b.target == id => if let Some(f) = self.factions.get_mut(&b.by) { f.treasury += b.coins },
                None => self.bounties.push(b),
            }
        }
        // Bands lose them too: `prompt` and `lab` indexed a departed leader, member or target (Oct 29 2026).
        self.bands.retain(|b| b.target != id);
        for b in self.bands.iter_mut() {
            b.members.retain(|m| m != id);
            if b.leader == id {
                b.leader = b.members.first().cloned().unwrap_or_default();
                b.members.retain(|m| *m != b.leader);
            }
        }
        self.bands.retain(|b| !b.leader.is_empty());
        // What they owned stays with their people, with what their home and stall held: the
        // stash stayed in the house for whoever took it next, and the stall's wares were lost.
        crate::actions::release(self, id);
        if let Some((st, f)) = self.stalls.remove(id).zip(self.factions.get_mut(&c.faction)) {
            for (k, v) in st.goods {
                crate::state::bag_add(&mut f.stockpile, &k, v);
            }
            f.treasury += st.till;
        }
        // Chat note 18.1: the pack and purse went with them, so a carried treasure (Mordekai's
        // Troll-Mother's Ember, ~Day 2414) left the valley; they stay with their people too.
        if let Some(f) = self.factions.get_mut(&c.faction) {
            f.treasury += c.coins;
            for (k, v) in c.chest.iter().chain(&c.inventory) {
                if k == COINS { f.treasury += v } else { crate::state::bag_add(&mut f.stockpile, k, *v) }
            }
        }
        self.news.push(News { tick: self.tick, place: Some(c.place.clone()), text: format!("{} has left the valley for good.", c.name) });
        let fid = c.faction.clone();
        if c.leader {
            self.pass_leadership(&fid);
        }
        self.end_if_none_left(&fid);
        (c.name, c.place)
    }

    /// Other peoples' ties to one that is no more.
    fn forget_people(&mut self, fid: &str) {
        for f in self.factions.values_mut() {
            f.hostile.retain(|h| h != fid);
            f.allies.retain(|h| h != fid);
            f.secret.retain(|h| h != fid);
            f.truces.remove(fid);
            f.stance.remove(fid);
            f.wish.remove(fid);
            f.toward.remove(fid);
        }
    }

    /// The last one out: the faction ends, its buildings stand unowned and its hoard lies at
    /// its home for whoever comes. House of Vel's 54,695 coins and the Troll-Mother's Ember
    /// vanished with it when Grist and Lady Severine left (session 627). The dead count only
    /// while their spirit waits to rise: the Grey Wardens' eight lay dead with no kin to come
    /// (kin come only to a people with someone living), and their 7,792 coins stood in a people of none.
    /// One of them wed to one of the living of another people passes it to that people at once, the
    /// spirits waiting with it (the user, Nov 1 2026: Vel, Ilyra waiting, should be Seraphine's
    /// Black Library's, and Ilyra rise as theirs; it had waited 300 days with its home, 9,348 coins
    /// and five lands while no one raised her).
    pub fn end_if_none_left(&mut self, fid: &str) {
        if self.characters.values().any(|o| o.faction == fid && o.alive) {
            return;
        }
        let heir = self.characters.values().filter(|o| o.faction == fid).filter_map(|o| self.characters.get(&o.spouse))
            .find(|s| s.alive && s.faction != fid && self.factions.contains_key(&s.faction)).map(|s| (s.faction.clone(), s.name.clone()));
        let Some((h, spouse)) = heir else {
            if !self.characters.values().any(|o| o.faction == fid && o.spirit) {
                self.end_people(fid, None, String::new());
            }
            return;
        };
        let mut waiting = vec![];
        for o in self.characters.values_mut().filter(|o| o.faction == fid && o.spirit) {
            (o.faction, o.leader) = (h.clone(), false);
            waiting.push(o.name.clone());
        }
        let also = if waiting.is_empty() { String::new() } else { format!("; {} waits to rise as theirs", waiting.join(" and ")) };
        self.end_people(fid, Some(h), format!("by {spouse}'s marriage {{to}} inherit their stores, {{coins}} coins, lands and buildings{also}"));
    }

    /// A people with none of its folk alive whose home an enemy took is no more: the taker has its
    /// stores, treasury and buildings, its lands go to whoever occupied them, else to the taker,
    /// and its spirits waiting to rise have nothing to rise to (the user, Nov 1 2026: if the
    /// Necropolis is taken, it is taken).
    pub fn conquer(&mut self, fid: &str, by: &str) -> String {
        for o in self.characters.values_mut().filter(|o| o.faction == fid && o.spirit) {
            o.spirit = false;
        }
        let home = self.factions.get(fid).map(|f| self.place_name(&f.home)).unwrap_or_default();
        self.end_people(fid, Some(by.to_string()), format!("{{to}} took {home}, and with it their stores, {{coins}} coins and buildings"))
    }

    /// Whether `place` is `fid`'s home in its days of shelter: none of another people lays hands on its folk,
    /// store or buildings there, as on a pass's land (`actions::pass_binds`), and no foe takes it.
    pub fn sheltered(&self, fid: &str, place: &str) -> bool {
        self.factions.get(fid).is_some_and(|f| f.home == place && f.shelter > self.tick)
    }

    /// `by` took `fid`'s home at war (path-ladders §6b, Ossi Nov 30 2026: an aggressive people must not end
    /// another's game in three days, and taking homes should cost it with every people). Every other
    /// people thinks INFAMY the worse of the taker for each home it took in INFAMY_DAYS, this one too,
    /// and the fallen the worst. With none of its folk alive the people ends (`conquer`); else its folk go
    /// into exile (`exile`). Returns what the valley hears.
    pub fn take_home(&mut self, content: &crate::content::Content, fid: &str, by: &str) -> String {
        let tick = self.tick;
        let Some(t) = self.factions.get_mut(by) else { return String::new() };
        t.takings.retain(|x| x + INFAMY_DAYS * 24 > tick);
        t.takings.push(tick);
        let n = t.takings.len() as i32;
        for o in self.factions.keys().filter(|o| *o != by).cloned().collect::<Vec<_>>() {
            self.relate(by, &o, if o == fid { -200 } else { -INFAMY * n });
        }
        let times = if n > 1 { format!(", {n} homes taken of late") } else { String::new() };
        let shame = format!(" Every people of the valley thinks the worse of {}{times}.", self.people_name(by));
        if self.characters.values().any(|c| c.alive && c.faction == fid) {
            self.exile(content, fid, by) + &shame
        } else {
            self.conquer(fid, by) + &shame
        }
    }

    /// A people whose home fell, its folk alive, lives on in exile: the taker has its home, buildings, store
    /// and treasury (what its folk carry is all they keep: no stores from nothing), and it a claim to the home
    /// that never lapses while it lives (a cause for war its allies may take up, `claimed`). Its new home is
    /// the free place nearest an ally's home (to lodge by friends), else nearest the old, sheltered
    /// SHELTER_DAYS; there, or at any free place its seat moves to while exiled, it raises its town anew.
    fn exile(&mut self, content: &crate::content::Content, fid: &str, by: &str) -> String {
        let tick = self.tick;
        let old = self.factions[fid].home.clone();
        let near = self.factions[fid].allies.iter().filter_map(|a| self.factions.get(a)).map(|a| a.home.clone()).next().unwrap_or(old.clone());
        let free = |w: &World, pid: &str, owned: bool| pid != old && (!owned || w.places[pid].owner.is_none()) && !w.factions.values().any(|f| f.home == pid) && w.free_plots(pid, content) > 0;
        let roads = self.distances(&near, fid);
        let pick = |owned: bool| roads.iter().filter(|(pid, _)| free(self, pid, owned)).min_by_key(|(pid, h)| (**h, (*pid).clone())).map(|(pid, _)| pid.clone());
        let Some(refuge) = pick(true).or_else(|| pick(false)) else { return self.conquer(fid, by) };
        let f = self.factions.get_mut(fid).unwrap();
        let (store, coins) = (std::mem::take(&mut f.stockpile), std::mem::take(&mut f.treasury));
        (f.home, f.exiled, f.shelter, f.seat, f.besieged) = (refuge.clone(), true, tick + SHELTER_DAYS * 24, None, false);
        let t = self.factions.get_mut(by).unwrap();
        for (k, v) in store {
            bag_add(&mut t.stockpile, &k, v);
        }
        t.treasury += coins;
        let p = self.places.get_mut(&old).unwrap();
        (p.owner, p.occupier, p.taking) = (Some(by.to_string()), None, None);
        for b in p.buildings.iter_mut().filter(|b| b.faction.as_deref() == Some(fid)) {
            (b.faction, b.owner) = (Some(by.to_string()), None);
        }
        for s in p.sites.iter_mut().filter(|s| s.faction.as_deref() == Some(fid)) {
            s.faction = Some(by.to_string());
        }
        self.claims.insert(old.clone(), fid.to_string());
        // Its minions scatter, and what they carried stays where they stood.
        for m in self.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid)) {
            if let Some(p) = self.places.get_mut(&m.place) {
                for (k, v) in &m.carrying {
                    bag_add(&mut p.ground, k, *v);
                }
            }
        }
        self.creatures.retain(|m| m.faction.as_deref() != Some(fid));
        let (them, taker, home, to) = (self.people_name(fid), self.people_name(by), self.place_name(&old), self.place_name(&refuge));
        let text = format!("{taker} take {home}, home of {them}, with its buildings, stores and {coins} coins; {them} go into exile at {to}, where none may harm them till Day {}, and keep a claim to {home}.", day_of(tick + SHELTER_DAYS * 24));
        self.news.push(News { tick, place: Some(old), text: text.clone() });
        text
    }

    /// The land of `foe` that `fid` or one of its allies holds a claim to: a cause for `fid`'s war, and
    /// at its end, led by `fid`, the claimant's (path-ladders §6b: allies fight for a fallen friend's home).
    pub fn claimed(&self, fid: &str, foe: &str) -> Vec<(String, String)> {
        let ours = |by: &str| by == fid || self.factions.get(fid).is_some_and(|f| f.allies.iter().any(|a| a == by));
        self.claims.iter().filter(|(pid, by)| ours(by) && self.places.get(*pid).is_some_and(|p| p.owner.as_deref() == Some(foe))).map(|(p, b)| (p.clone(), b.clone())).collect()
    }

    /// A people ends: to `to` (with `how`, `{to}` and `{coins}` filled in), or its hoard left at its home.
    fn end_people(&mut self, fid: &str, to: Option<String>, how: String) -> String {
        let fid = fid.to_string();
        let heir = to;
        let mut text = String::new();
        if let Some(f) = self.factions.remove(&fid) {
            let them = if f.name.starts_with("The ") { f.name.clone() } else { format!("The {}", f.name) };
            if let Some(to) = heir.as_ref().and_then(|h| self.factions.get_mut(h)) {
                for (k, v) in f.stockpile {
                    bag_add(&mut to.stockpile, &k, v);
                }
                to.treasury += f.treasury;
                text = format!("{them} are no more; {}.", how.replace("{to}", &if to.name.starts_with("The ") { to.name.clone() } else { format!("the {}", to.name) }).replace("{coins}", &f.treasury.to_string()));
            } else if let Some(p) = self.places.get_mut(&f.home) {
                for (k, v) in f.stockpile {
                    bag_add(&mut p.ground, &k, v);
                }
                bag_add(&mut p.ground, COINS, f.treasury);
                text = format!("{them} are no more; their stores and {} coins lie unguarded at {}.", f.treasury, p.name);
            }
            self.news.push(News { tick: self.tick, place: Some(f.home.clone()), text: text.clone() });
        }
        self.forget_people(&fid);
        for p in self.places.values_mut() {
            // A people gone leaves its land to whoever occupied it, else its heir, and its occupations end.
            if p.owner.as_ref() == Some(&fid) {
                p.owner = p.occupier.take().or(heir.clone());
            }
            if p.occupier.is_some() && (p.occupier.as_ref() == Some(&fid) || p.occupier == p.owner) {
                p.occupier = heir.clone().filter(|h| p.owner.as_ref() != Some(h));
            }
            if p.taking.as_ref().is_some_and(|(t, _)| *t == fid) {
                p.taking = None;
            }
            for b in p.buildings.iter_mut().filter(|b| b.faction.as_deref() == Some(&fid)) {
                b.faction = heir.clone();
            }
            for s in p.sites.iter_mut().filter(|s| s.faction.as_deref() == Some(&fid)) {
                s.faction = heir.clone();
            }
        }
        // Their minions go, and what they carried stays where they stood (Oct 29 2026: it went with them).
        for m in self.creatures.iter().filter(|m| m.faction.as_deref() == Some(&fid)) {
            if let Some(p) = self.places.get_mut(&m.place) {
                for (k, v) in &m.carrying {
                    bag_add(&mut p.ground, k, *v);
                }
            }
        }
        self.creatures.retain(|m| m.faction.as_deref() != Some(&fid));
        text
    }
}

fn is_zero64(n: &u64) -> bool {
    *n == 0
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_plain(p: &Clauses) -> bool {
    *p == Clauses::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_does_not_make_an_npc_busier_than_working() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let mut world = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        world.characters.retain(|id, _| id == "edda" || id == "brann");
        let thought = |s: &str| Thought { tick: 1, action: s.into(), why: String::new(), failed: None };
        world.characters.get_mut("brann").unwrap().thoughts.push_back(thought("gather iron"));
        world.characters.get_mut("edda").unwrap().thoughts.extend([thought("wait: does no work"), thought("wait: does no work")]);
        assert_eq!(world.least_busy_npc().as_deref(), Some("edda"));
    }

    // Bug: the swarm pot folded into the wax firepot, which never lies broken; "broken_firepot" in the
    // stores panicked every session (Nov 6, 2026).
    #[test]
    fn a_broken_good_folded_into_one_that_never_breaks_is_gone() {
        let to = BTreeMap::from([("swarm_pot".to_string(), "firepot".to_string()), ("old_sword".to_string(), "sword".to_string())]);
        let mut v = serde_json::json!({"store": {"broken_swarm_pot": 3, "swarm_pot": 1, "broken_old_sword": 2}});
        retire(&mut v, &to, &|i| i == "broken_sword");
        assert_eq!(v, serde_json::json!({"store": {"firepot": 1, "broken_sword": 2}}));
    }

    // Bug: the riveted coat's one recipe folded into the jerkin, so no broken coat is known any more;
    // 61 "broken_riveted_coat" were left in stores and the caravan, which panicked on arriving (Nov 8, 2026).
    #[test]
    fn a_broken_good_no_longer_made_is_gone() {
        let to = BTreeMap::from([("rivet_leather_coat".to_string(), "mould_jerkin".to_string())]);
        let mut v = serde_json::json!({"stock": {"broken_riveted_coat": 1, "riveted_coat": 14, "broken_sword": 2}});
        retire(&mut v, &to, &|i| ["riveted_coat", "sword", "broken_sword"].contains(&i));
        assert_eq!(v, serde_json::json!({"stock": {"riveted_coat": 14, "broken_sword": 2}}));
    }

    // Bug: forge_harpoon came to make two harpoons, so no broken harpoon is known, but retired.json
    // did not grow and the load skipped its sweep; "broken_harpoon" in the caravan's wagons panicked
    // it on arriving (session 1497, Nov 13, 2026).
    #[test]
    fn a_broken_good_no_longer_made_is_gone_on_load_without_a_new_fold() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let def = crate::content::load_world_def(&dir, &content).unwrap();
        let mut w = World::from_def(&def, &content);
        assert!(!content.items.contains_key("broken_harpoon"));
        w.caravan.stock.insert("broken_harpoon".into(), 3);
        w.sync_rules(&def, &content);
        assert!(!w.caravan.stock.contains_key("broken_harpoon"));
    }

    // Bug: a region's spring copied the abbey's cistern (8 water a day), and Velori of the
    // Marevanti League died of thirst with five others drinking from it (session 1430).
    // Rule: an isle sighted before explore.json gave it more takes it up on load (Spice Isle's
    // reef and spring, after the Brotherhood moved its seat there and starved, session 1511).
    #[test]
    fn a_sighted_isle_takes_up_what_its_content_has_since_given_it() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let def = crate::content::load_world_def(&dir, &content).unwrap();
        let mut w = World::from_def(&def, &content);
        let from = w.places.keys().next().unwrap().clone();
        let mut old = content.explore.sea.isles.iter().find(|d| d.name == "Spice Isle").unwrap().clone();
        old.resources.retain(|r| r.item != "fish");
        let id = w.add_isle(&from, &old, "someone");
        w.sync_rules(&def, &content);
        assert!(w.places[&id].resources.iter().any(|r| r.def.item == "fish" && r.found && r.def.stock > 0.0));
    }

    #[test]
    fn a_regions_spring_gives_as_a_peoples_home_does() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let def = crate::content::load_world_def(&dir, &content).unwrap();
        assert!(def.region_yield("water").unwrap().regen_per_day >= 15.0);
    }

    // Bug: House of Vel's 54,695 coins and the Troll-Mother's Ember vanished when its last two left (session 627).
    #[test]
    fn a_people_whose_last_one_leaves_leaves_its_hoard_at_home() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = crate::content::Content::load(&dir).unwrap();
        let mut world = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let home = world.factions["vel"].home.clone();
        let last: Vec<String> = world.characters.values().filter(|c| c.faction == "vel").map(|c| c.id.clone()).collect();
        let f = world.factions.get_mut("vel").unwrap();
        f.treasury = 500;
        bag_add(&mut f.stockpile, "troll_ember", 1);
        let carried: u32 = last.iter().map(|id| world.characters[id].coins).sum();
        bag_add(&mut world.characters.get_mut(&last[0]).unwrap().inventory, "crown_of_vel", 1);
        let before = world.places[&home].ground.get(COINS).copied().unwrap_or(0);
        for id in last {
            world.depart(&id);
        }
        assert!(!world.factions.contains_key("vel"));
        assert_eq!(world.places[&home].ground[COINS], before + 500 + carried);
        assert_eq!(world.places[&home].ground["troll_ember"], 1);
        // Chat note 18.1: what one carried as they left stays too.
        assert!(world.places[&home].ground.contains_key("crown_of_vel"));
    }
}
