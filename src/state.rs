//! The authoritative world state. One JSON file, saved atomically.

use crate::content::{Bag, ResourceDef, WorldDef};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;

pub const COINS: &str = "coins";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct World {
    pub name: String,
    pub tick: u64,
    pub session: u64,
    pub next_id: u64,
    pub places: BTreeMap<String, Place>,
    pub routes: Vec<(String, String)>,
    pub factions: BTreeMap<String, Faction>,
    pub characters: BTreeMap<String, Character>,
    pub creatures: Vec<Creature>,
    pub offers: Vec<Offer>,
    pub contracts: Vec<Contract>,
    pub inventions: Vec<Invention>,
    pub species_needs: BTreeMap<String, bool>,
    pub creature_kinds: BTreeMap<String, crate::content::CreatureDef>,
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
    #[serde(default)]
    pub ground: Bag,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resource {
    #[serde(flatten)]
    pub def: ResourceDef,
    /// Set when the resource comes from a building (a farm, a well).
    #[serde(default)]
    pub building: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Building {
    pub id: u64,
    pub kind: String,
    pub faction: Option<String>,
    pub built_tick: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Site {
    pub id: u64,
    pub kind: String,
    pub faction: Option<String>,
    pub started_by: String,
    pub work_done: f32,
    pub work_needed: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notice {
    pub id: u64,
    pub by: String,
    pub tick: u64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactionGoal {
    pub text: String,
    pub by: String,
    pub tick: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Faction {
    pub name: String,
    pub home: String,
    pub governance: String,
    pub governance_note: String,
    pub hostile: Vec<String>,
    pub treasury: u32,
    pub stockpile: Bag,
    pub goals: Vec<FactionGoal>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Relation {
    pub trust: i32,
    pub feeling: String,
    pub note: String,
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

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Mind {
    pub memories: Vec<Memory>,
    pub relations: BTreeMap<String, Relation>,
    pub knowledge: Vec<String>,
    pub lessons: Vec<String>,
    pub goals: Vec<Goal>,
    pub plan: String,
    /// What happened to or around the character since the last night.
    pub today: VecDeque<String>,
    /// When the character last talked with each person.
    #[serde(default)]
    pub last_talk: BTreeMap<String, u64>,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Character {
    pub id: String,
    pub name: String,
    pub faction: String,
    pub species: String,
    pub place: String,
    pub persona: String,
    pub seed_goal: String,
    pub leader: bool,
    pub skills: BTreeMap<String, f32>,
    pub inventory: Bag,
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
    /// Every decision's reasoning, newest last (trimmed).
    pub thoughts: VecDeque<Thought>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Thought {
    pub tick: u64,
    pub action: String,
    pub why: String,
    #[serde(default)]
    pub failed: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "order", rename_all = "snake_case")]
pub enum Order {
    Idle,
    Guard,
    Gather { place: String, item: String },
    Raid { place: String },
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Offer {
    pub id: u64,
    pub from: String,
    pub to: String,
    pub give: Bag,
    pub want: Bag,
    /// If > 0, `from` receives `want` now but pays `give` within this many hours (a debt).
    pub pay_later_hours: u32,
    pub created: u64,
    pub expires: u64,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Contract {
    pub id: u64,
    pub debtor: String,
    pub creditor: String,
    pub owed: Bag,
    pub due: u64,
    pub status: String,
    pub created: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Invention {
    pub id: u64,
    pub by: String,
    pub tick: u64,
    pub text: String,
}

pub fn hour_of(tick: u64) -> u64 {
    tick % 24
}
pub fn day_of(tick: u64) -> u64 {
    tick / 24 + 1
}
pub fn clock(tick: u64) -> String {
    format!("Day {} {:02}:00", day_of(tick), hour_of(tick))
}

/// Skill level from accumulated practice hours: 1h→1, 4h→2, 9h→3, 16h→4 …
pub fn level(xp: f32) -> u32 {
    xp.max(0.0).sqrt().floor() as u32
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
            let mut place = Place {
                name: p.name.clone(),
                x: p.x,
                y: p.y,
                kind: p.kind.clone(),
                description: p.description.clone(),
                resources: p.resources.iter().map(|r| Resource { def: r.clone(), building: None }).collect(),
                buildings: vec![],
                sites: vec![],
                notices: vec![],
                ground: Bag::new(),
            };
            let owner = def.factions.iter().find(|(_, f)| &f.home == pid).map(|(k, _)| k.clone());
            for b in &p.buildings {
                let bid = id();
                place.buildings.push(Building { id: bid, kind: b.clone(), faction: owner.clone(), built_tick: 0 });
                if let Some(r) = content.buildings.get(b).and_then(|d| d.resource.clone()) {
                    let mut r = r;
                    r.stock = r.max;
                    place.resources.push(Resource { def: r, building: Some(bid) });
                }
            }
            places.insert(pid.clone(), place);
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
                        treasury: f.treasury,
                        stockpile: f.stockpile.clone(),
                        goals: f.goals.iter().map(|g| FactionGoal { text: g.clone(), by: "founders".into(), tick: 0 }).collect(),
                    },
                )
            })
            .collect();
        let characters = def
            .characters
            .iter()
            .map(|(cid, c)| {
                let mind = Mind {
                    goals: vec![Goal { text: c.seed_goal.clone(), targets: vec![] }],
                    plan: String::new(),
                    ..Default::default()
                };
                (
                    cid.clone(),
                    Character {
                        id: cid.clone(),
                        name: c.name.clone(),
                        faction: c.faction.clone(),
                        species: c.species.clone(),
                        place: c.place.clone(),
                        persona: c.persona.clone(),
                        seed_goal: c.seed_goal.clone(),
                        leader: c.leader,
                        // Starting skill level L means L*L practice hours.
                        skills: c.skills.iter().map(|(k, v)| (k.clone(), (*v * *v) as f32)).collect(),
                        inventory: c.inventory.clone(),
                        coins: c.coins,
                        hunger: 20.0,
                        thirst: 20.0,
                        health: 100.0,
                        alive: true,
                        asleep: false,
                        reputation: 0,
                        activity: None,
                        last_failure: None,
                        mind,
                        thoughts: VecDeque::new(),
                    },
                )
            })
            .collect();
        let creatures = def
            .start_creatures
            .iter()
            .map(|s| Creature {
                id: id(),
                kind: s.kind.clone(),
                faction: Some(s.faction.clone()),
                place: s.place.clone(),
                order: Order::Idle,
                carrying: Bag::new(),
                health: 30.0,
                busy_until: 0,
                heading: None,
            })
            .collect();
        World {
            name: def.name.clone(),
            tick: def.start_hour,
            session: 0,
            next_id,
            places,
            routes: def.routes.clone(),
            factions,
            characters,
            creatures,
            offers: vec![],
            contracts: vec![],
            inventions: vec![],
            species_needs: def.species.iter().map(|(k, v)| (k.clone(), v.needs)).collect(),
            creature_kinds: def.creatures.clone(),
        }
    }

    pub fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id - 1
    }

    pub fn load(dir: &Path) -> anyhow::Result<World> {
        let text = std::fs::read_to_string(dir.join("state.json"))?;
        Ok(serde_json::from_str(&text)?)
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

    pub fn char_name(&self, id: &str) -> String {
        self.characters.get(id).map(|c| c.name.clone()).unwrap_or_else(|| id.to_string())
    }

    pub fn has_needs(&self, c: &Character) -> bool {
        *self.species_needs.get(&c.species).unwrap_or(&true)
    }

    pub fn neighbors(&self, place: &str) -> Vec<String> {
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

    /// Shortest path (Dijkstra over the small road graph). Returns (hours, path without start).
    pub fn route(&self, from: &str, to: &str) -> Option<(u64, Vec<String>)> {
        if from == to {
            return Some((0, vec![]));
        }
        let mut dist: BTreeMap<String, u64> = BTreeMap::new();
        let mut prev: BTreeMap<String, String> = BTreeMap::new();
        let mut open: Vec<String> = vec![from.to_string()];
        dist.insert(from.to_string(), 0);
        while !open.is_empty() {
            open.sort_by_key(|p| std::cmp::Reverse(dist[p]));
            let cur = open.pop().unwrap();
            if cur == to {
                break;
            }
            for n in self.neighbors(&cur) {
                let nd = dist[&cur] + self.road_hours(&cur, &n);
                if dist.get(&n).map_or(true, |d| nd < *d) {
                    dist.insert(n.clone(), nd);
                    prev.insert(n.clone(), cur.clone());
                    if !open.contains(&n) {
                        open.push(n);
                    }
                }
            }
        }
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

    pub fn faction_buildings(&self, place: &str, station: &str, content: &crate::content::Content) -> bool {
        self.places[place]
            .buildings
            .iter()
            .any(|b| content.buildings.get(&b.kind).and_then(|d| d.station.as_deref()) == Some(station))
    }

    pub fn minion_capacity(&self, faction: &str, content: &crate::content::Content) -> u32 {
        self.places
            .values()
            .flat_map(|p| p.buildings.iter())
            .filter(|b| b.faction.as_deref() == Some(faction))
            .map(|b| content.buildings.get(&b.kind).map_or(0, |d| d.minion_capacity))
            .sum()
    }

    pub fn minion_count(&self, faction: &str) -> u32 {
        self.creatures.iter().filter(|c| c.faction.as_deref() == Some(faction)).count() as u32
    }

    pub fn is_hostile(&self, a: &str, b: &str) -> bool {
        self.factions.get(a).is_some_and(|f| f.hostile.iter().any(|h| h == b))
            || self.factions.get(b).is_some_and(|f| f.hostile.iter().any(|h| h == a))
    }

    pub fn defense_at(&self, place: &str, content: &crate::content::Content) -> i32 {
        self.places[place]
            .buildings
            .iter()
            .map(|b| content.buildings.get(&b.kind).map_or(0, |d| d.defense))
            .sum()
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
