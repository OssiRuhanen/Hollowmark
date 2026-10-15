//! Data definitions loaded from `content/`. World-specific nouns live in the
//! JSON files; the engine only knows generic verbs.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub type Bag = BTreeMap<String, u32>;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ItemDef {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub hunger: i32,
    #[serde(default)]
    pub thirst: i32,
    #[serde(default)]
    pub heal: i32,
    #[serde(default)]
    pub value: u32,
    /// Share of a stack that rots each day (food).
    #[serde(default)]
    pub spoils: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RecipeDef {
    pub inputs: Bag,
    pub outputs: Bag,
    pub hours: u32,
    pub skill: String,
    #[serde(default)]
    pub station: Option<String>,
    #[serde(default)]
    pub min_skill: u32,
    #[serde(default)]
    pub creature: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ResourceDef {
    pub item: String,
    #[serde(default)]
    pub stock: f32,
    pub max: f32,
    pub regen_per_day: f32,
    pub hours_per_unit: f32,
    pub skill: String,
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BuildingDef {
    pub name: String,
    pub cost: Bag,
    pub work: u32,
    #[serde(default)]
    pub station: Option<String>,
    #[serde(default)]
    pub housing: u32,
    #[serde(default)]
    pub storage: u32,
    #[serde(default)]
    pub defense: i32,
    #[serde(default)]
    pub minion_capacity: u32,
    #[serde(default)]
    pub resource: Option<ResourceDef>,
    /// Buildings that must already stand at the place (a replacing building counts).
    #[serde(default)]
    pub requires: Vec<String>,
    /// Only where the land itself yields this item (a stone pit on a quarry).
    #[serde(default)]
    pub needs_land: Option<String>,
    /// Building skill level needed to lay the foundations; anyone may help after.
    #[serde(default)]
    pub min_skill: u32,
    /// Plots a wall adds to its place. Walls take no plot; every other building takes one.
    #[serde(default)]
    pub plots: u32,
    /// The building this one replaces when finished (stone wall -> palisade).
    #[serde(default)]
    pub replaces: Option<String>,
    #[serde(default)]
    pub note: String,
}

impl BuildingDef {
    /// Housing, minion space and storage add up; a second oven, well,
    /// palisade or watchtower at the same place adds nothing.
    pub fn stacks(&self) -> bool {
        self.housing > 0 || self.minion_capacity > 0 || self.storage > 0
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PlaceDef {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub kind: String,
    pub description: String,
    #[serde(default)]
    pub resources: Vec<ResourceDef>,
    #[serde(default)]
    pub buildings: Vec<String>,
    #[serde(default = "default_plots")]
    pub plots: u32,
    /// Unknown until someone explores into it from a neighbouring place.
    #[serde(default)]
    pub hidden: bool,
}

pub fn default_plots() -> u32 {
    6
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FactionDef {
    pub name: String,
    pub home: String,
    pub governance: String,
    pub governance_note: String,
    #[serde(default)]
    pub hostile: Vec<String>,
    #[serde(default)]
    pub treasury: u32,
    #[serde(default)]
    pub stockpile: Bag,
    #[serde(default)]
    pub goals: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CharacterDef {
    pub name: String,
    pub faction: String,
    pub species: String,
    pub place: String,
    pub persona: String,
    pub seed_goal: String,
    #[serde(default)]
    pub skills: BTreeMap<String, u32>,
    #[serde(default)]
    pub coins: u32,
    #[serde(default)]
    pub inventory: Bag,
    #[serde(default)]
    pub leader: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SpeciesDef {
    pub needs: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreatureDef {
    pub name: String,
    pub strength: i32,
    pub carry: u32,
    pub gather_rate: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct StartCreature {
    pub kind: String,
    pub faction: String,
    pub place: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WorldDef {
    pub name: String,
    pub start_hour: u64,
    pub places: BTreeMap<String, PlaceDef>,
    pub routes: Vec<(String, String)>,
    pub factions: BTreeMap<String, FactionDef>,
    pub species: BTreeMap<String, SpeciesDef>,
    pub characters: BTreeMap<String, CharacterDef>,
    pub creatures: BTreeMap<String, CreatureDef>,
    #[serde(default)]
    pub start_creatures: Vec<StartCreature>,
}

/// Static rules shared by every world: items, recipes, buildings.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Content {
    pub items: BTreeMap<String, ItemDef>,
    pub recipes: BTreeMap<String, RecipeDef>,
    pub buildings: BTreeMap<String, BuildingDef>,
}

fn read<T: for<'de> Deserialize<'de>>(path: &Path) -> anyhow::Result<T> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("reading {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("parsing {}: {e}", path.display()))
}

impl Content {
    pub fn load(dir: &Path) -> anyhow::Result<Content> {
        let content = Content {
            items: read(&dir.join("items.json"))?,
            recipes: read(&dir.join("recipes.json"))?,
            buildings: read(&dir.join("buildings.json"))?,
        };
        content.check()?;
        Ok(content)
    }

    /// Catch typos in content once at load time.
    fn check(&self) -> anyhow::Result<()> {
        let item = |id: &str, ctx: &str| {
            if self.items.contains_key(id) {
                Ok(())
            } else {
                Err(anyhow::anyhow!("{ctx}: unknown item '{id}'"))
            }
        };
        for (id, r) in &self.recipes {
            for k in r.inputs.keys().chain(r.outputs.keys()) {
                item(k, &format!("recipe {id}"))?;
            }
        }
        for (id, b) in &self.buildings {
            for k in b.cost.keys() {
                item(k, &format!("building {id}"))?;
            }
            if let Some(r) = &b.resource {
                item(&r.item, &format!("building {id}"))?;
            }
            for r in b.requires.iter().chain(&b.replaces) {
                if !self.buildings.contains_key(r) {
                    anyhow::bail!("building {id}: unknown building '{r}'");
                }
            }
        }
        Ok(())
    }

    pub fn item_name(&self, id: &str) -> String {
        self.items.get(id).map(|i| i.name.clone()).unwrap_or_else(|| id.to_string())
    }

    pub fn bag_text(&self, bag: &Bag) -> String {
        if bag.is_empty() {
            return "nothing".into();
        }
        bag.iter()
            .map(|(k, v)| format!("{} {}", v, self.item_name(k)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub fn load_world_def(dir: &Path) -> anyhow::Result<WorldDef> {
    read(&dir.join("world.json"))
}
