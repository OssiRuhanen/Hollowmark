//! Fights: two sides of people and creatures trade blows round by round, all
//! within one hour. A model chooses how a character fights (stance, what to do
//! with the fallen, and once, below half health, whether to go on); the engine
//! rolls the dice. One d20 against strengths of 40-80 decided every fight before.

use crate::actions;
use crate::content::{Bag, Content};
use crate::events::Log;
use crate::field::{dist, Field, Pos};
use crate::state::*;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use serde_json::json;

/// A fight still going after this many rounds ends with both sides drawing off.
const ROUNDS: u32 = 30;
/// Hours someone beaten down lies senseless before waking, hurt.
const SENSELESS: u64 = 4;
pub const SENSELESS_LABEL: &str = "lying senseless";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Out {
    Standing,
    Down,
    Fled,
    Yielded,
}

#[derive(Clone, Debug)]
pub struct Fighter {
    /// A character's id, or "creature:<id>".
    pub id: String,
    pub name: String,
    pub side: usize,
    pub hp: f32,
    pub max: f32,
    /// Added to a d20 to land a blow.
    pub hit: i32,
    /// What the d20 plus `hit` must reach to land a blow on this one.
    pub ac: i32,
    /// Damage dice (count, sides), plus `bonus`.
    pub dice: (u32, u32),
    pub bonus: i32,
    /// How far below 20 a roll is a telling blow (the weapon skill's style).
    pub crit: u32,
    pub out: Out,
    /// People run at a quarter of their health; one with a say is asked once, below half.
    pub person: bool,
    pub say: bool,
    pub turned: bool,
    pub flee: f64,
    /// Holds to the end: neither runs nor yields (a lich at his people's home, the user's wish).
    pub stands: bool,
    /// What this one does with fallen foes when their side wins: spare, rob or kill.
    pub mercy: String,
    /// Poisoned blows left on one's weapon, and how strongly the poison bites (×).
    pub venom: u32,
    pub venom_power: f32,
    /// The coat is gravebane: it bites only the dead, 2d6.
    pub grave: bool,
    /// The share of the harm one's blows deal that heals one.
    pub drain: f32,
    /// One of the dead, and one of the living carrying hallowed salt against them.
    pub undead: bool,
    pub hallowed: bool,
    /// Carries a sanctus bell: hallows everyone of the living on this side.
    pub blesses: bool,
    /// A wild beast, and one of the living carrying ratsbane or a ratting dog against them.
    pub beast: bool,
    pub baned: bool,
    /// A troll, and one of the living carrying cold iron against them.
    pub troll: bool,
    pub steeled: bool,
    /// Bow or thrown pot: strikes in the opening round, and is reached only once no friend stands in front.
    pub ranged: bool,
    /// A spear: strikes in the opening round with the bows.
    pub reach: bool,
    /// How much of a guard's armor one's blows go through, and whether they hew through shields.
    pub pierce: i32,
    pub hews: bool,
    /// What of this one's guard is armor a pierce goes through, and what is shield.
    pub armor: i32,
    pub shield: i32,
    /// The other weapon carried: the far one loosed in the opening round, or the near one an
    /// archer draws once no friend stands in front.
    pub other: Option<Arm>,
    /// Carries a bola, thrown as a fight with people opens.
    pub bola: bool,
    /// What the site's replay shows one carrying, and how one came to fight (bold, careful).
    pub gear: Vec<String>,
    pub stance: String,
    /// Squares one moves in a round (5; armour too heavy for one's might slows).
    pub speed: u32,
    /// The main weapon's rolled powers (Arm.mods).
    pub weapon: Mods,
    /// Powers of rolled gear worn (armour, shield, ward) or a creature's own: resists, health,
    /// thorns, evade... (content/affixes.json); the weapon's go with its Arm.
    pub mods: Mods,
    /// What harms one each round as it begins: (bleed, poison or fire, harm, rounds left).
    pub dots: Vec<(&'static str, i32, u32)>,
    /// Numbed by a frost-hearted foe (-2 to hit), and whether one's shield has turned its one blow.
    pub numbed: bool,
    pub blocked: bool,
}

pub type Mods = std::collections::BTreeMap<String, i32>;

fn mod_of(m: &Mods, k: &str) -> i32 {
    m.get(k).copied().unwrap_or(0)
}

/// A weapon in hand, as it strikes.
#[derive(Clone, Debug)]
pub struct Arm {
    pub hit: i32,
    pub dice: (u32, u32),
    pub bonus: i32,
    pub crit: u32,
    pub pierce: i32,
    pub hews: bool,
    pub ranged: bool,
    /// The weapon's rolled powers that bite as it lands: fire, cold, lightning, holy, poison,
    /// bleed, slaying, telling-blow harm, a second blow.
    pub mods: Mods,
}

impl Fighter {
    /// What this one strikes with now: the far weapon in the opening round for one who fights
    /// near, the near one for an archer whose side has no one left in front.
    fn blow(&self, opening: bool, reached: bool) -> Arm {
        match &self.other {
            Some(o) if (opening && o.ranged && !self.ranged) || (reached && self.ranged && !o.ranged) => o.clone(),
            _ => Arm { hit: self.hit, dice: self.dice, bonus: self.bonus, crit: self.crit, pierce: self.pierce, hews: self.hews, ranged: self.ranged, mods: self.weapon.clone() },
        }
    }

    /// The weapon one strikes with near and the one one shoots or throws with, of those carried.
    fn arms(&self) -> (Option<Arm>, Option<Arm>) {
        let main = self.blow(false, false);
        let (near, far) = if main.ranged { (None, Some(main)) } else { (Some(main), None) };
        match &self.other {
            Some(o) if o.ranged => (near, far.or(Some(o.clone()))),
            Some(o) => (near.or(Some(o.clone())), far),
            None => (near, far),
        }
    }
}

/// What hallowed salt is worth against the dead: on what their blows must reach, and on each blow struck at them.
const HALLOW: i32 = 4;

/// A character as a fighter. Weapons deal `dice(power)`, armor, shields and wards
/// add half their power to what a blow must reach; the weapon's skill helps both.
pub fn person(c: &Character, content: &Content, side: usize, stance: &str, mercy: &str) -> Fighter {
    let gear = actions::gear(c, content);
    let of = |kind: &str| gear.iter().filter(|(id, _)| content.items[*id].kind == kind).map(|g| g.1).max().unwrap_or(0);
    let (sh, sa) = match stance {
        "bold" => (2, -2),
        "careful" => (-2, 2),
        _ => (0, 0),
    };
    // Fear slows the hands as tiredness does.
    let tired = ((1.0 - actions::vigour(content, c)) * 8.0) as i32 + actions::flaw_of(content, c).filter(|f| f.craven).map_or(0, |_| if c.eased { 2 } else { 4 })
        - actions::virtue_of(content, c).map_or(0, |v| v.hit);
    let burden = actions::burden(c, content).0 as i32;
    let heart = actions::heart(c);
    let arm = |k: Option<&str>| {
        let d = k.map(|k| &content.items[k]);
        let lvl = d.map_or(actions::arm_level(c, content), |d| actions::skill_level(c, &d.arm)) as i32;
        let ranged = d.is_some_and(|d| d.ranged);
        // Arrows for the bow, a whetstone for the blade: what fits this weapon.
        let ammo = k.map_or(0, |k| c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(a, _)| content.items.get(a))
            .filter(|a| a.kind == "ammo" && (a.with.is_empty() || a.with.iter().any(|w| w == k))).map(|a| a.power).max().unwrap_or(0));
        // Armor too heavy for one's might: a bow suffers most.
        // Skill tells with the root of the level, as work does: by level / 3 to hit and / 2 to harm,
        // w1's fighters at levels 50-77 struck for 37 and fights ended in 2 rounds (Nov 2026).
        let root = (lvl as f32).sqrt();
        let style = d.map(|d| content.style(&d.arm)).unwrap_or_default();
        let m = d.map(|d| d.mods.clone()).unwrap_or_default();
        Arm {
            hit: (root - 1.0).round() as i32 + style.aim + sh + heart - tired - burden * if ranged { 3 } else { 2 } + mod_of(&m, "hit"),
            dice: d.map_or((1, 8), |d| spread(dice(d.power as u32), style.dice)),
            crit: style.crit + mod_of(&m, "crit") as u32,
            bonus: (1.5 * root - 1.0).round().max(0.0) as i32 + ammo + heart + mod_of(&m, "dmg"),
            pierce: d.map_or(0, |d| d.pierce),
            hews: d.is_some_and(|d| d.hews),
            ranged,
            mods: m,
        }
    };
    let (main, other) = actions::wielded(c, content);
    let held = main.map(|k| &content.items[k]);
    let m = arm(main);
    // Poisoned shafts carry a coat of their own, from the bow they fit (Brotherhood, session 1898).
    let shafts = [main, other].into_iter().flatten().filter(|k| content.items[*k].ranged)
        .flat_map(|k| c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(a, _)| content.items.get(a)).filter(move |a| a.kind == "ammo" && a.with.iter().any(|w| w == k)))
        .map(|a| a.venom).max().unwrap_or(0);
    let (armor, shield) = (of("armor") / 2, if held.is_some_and(|d| d.two_hands) { 0 } else { of("shield") / 2 });
    // A bolt finds no gap in sea-silk: what of the guard a pierce may go through.
    let worn = gear.iter().filter(|(id, _)| content.items[*id].kind == "armor").max_by_key(|g| g.1);
    let piercable = if worn.is_some_and(|(id, _)| content.items[*id].tight) { 0 } else { armor };
    // Hardened by heavy work and arms, one takes more blows: health stays 0-100 outside a fight.
    let tough = toughness(c, content);
    let mut worn = Mods::new();
    for (k, _) in gear.iter().filter(|(k, _)| ["armor", "shield", "ward"].contains(&content.items[*k].kind.as_str())) {
        for (s, v) in &content.items[*k].mods {
            *worn.entry(s.clone()).or_insert(0) += v;
        }
    }
    let more = mod_of(&worn, "hp") as f32;
    Fighter {
        id: c.id.clone(),
        name: c.name.clone(),
        side,
        hp: c.health * tough + more,
        max: 100.0 * tough + more,
        hit: m.hit,
        ac: 10 + armor + shield + of("ward") / 2 + held.map_or(0, |d| d.parry) + sa + c.guarded.map_or(0, |g| g.1),
        dice: m.dice,
        bonus: m.bonus,
        crit: m.crit,
        out: if actions::senseless(c) { Out::Down } else { Out::Standing },
        person: true,
        say: false,
        turned: false,
        flee: crate::creatures::flee_chance(c, content),
        stands: false,
        mercy: if ["spare", "rob", "kill", "capture"].contains(&mercy) { mercy.into() } else { "rob".into() },
        venom: c.coated.as_ref().map_or(shafts, |k| k.hits),
        // Wyrm-gall bit no harder than grave-rot powder (session 793): harm 50 or more doubles it.
        venom_power: (1.0 + 0.05 * actions::skill_level(c, "poisoning") as f32) * c.coated.as_ref().and_then(|k| content.items.get(&k.item)).map_or(1.0, |d| 1.0 + (d.harm / 50) as f32),
        grave: c.coated.as_ref().is_some_and(|k| content.items.get(&k.item).is_some_and(|d| d.unbinds)),
        drain: held.map_or(0.0, |d| d.drains),
        undead: c.species == "undead",
        hallowed: c.species != "undead" && hallowed(c, content).is_some(),
        blesses: c.species != "undead" && gear.iter().any(|(id, _)| content.items[*id].blesses),
        beast: false,
        baned: c.species != "undead" && baned(c, content, false).is_some(),
        troll: false,
        steeled: c.species != "undead" && baned(c, content, true).is_some(),
        ranged: m.ranged,
        reach: held.is_some_and(|d| d.reach),
        pierce: m.pierce,
        hews: m.hews,
        armor: piercable,
        shield,
        other: other.map(|k| arm(Some(k))),
        bola: c.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.tangles)),
        gear: main.into_iter().chain(other).chain(gear.iter().map(|g| g.0).filter(|k| ["armor", "shield", "ward"].contains(&content.items[*k].kind.as_str()))).map(|k| content.item_name(k).to_string()).collect(),
        stance: if ["bold", "careful"].contains(&stance) { stance.into() } else { String::new() },
        speed: 5u32.saturating_sub(burden as u32).max(3),
        weapon: m.mods.clone(),
        mods: worn,
        dots: vec![],
        numbed: false,
        blocked: false,
    }
}

/// A weapon's damage dice: 2d(2 x power) up to a sword's 6, then 2d(power + 6). A longsword's 2d24
/// and a power-16 blade's 2d32 felled a veteran in three blows (Nov 2026).
pub fn dice(power: u32) -> (u32, u32) {
    (2, (2 * power).min(power + 6))
}

/// How far below 20 a blow from hiding strikes true, by its extra dice (1 + stealth / 10): none
/// to stealth 29, then one more for every 20 levels, at most 3 (one roll in ten for a novice, one
/// in four at stealth 50 with the better of two d20).
pub fn fatal(extra: u32) -> u32 {
    (extra.saturating_sub(2) / 2).min(3)
}

/// The same harm on average dealt in `n` dice (0 or 2 as they are): one die swings wild, three hold steady.
pub fn spread((n0, sides): (u32, u32), n: u32) -> (u32, u32) {
    match n {
        0 | 2 => (n0, sides),
        n => (n, ((n0 * (sides + 1)) as f32 / n as f32 - 1.0).round().max(1.0) as u32),
    }
}

/// How many times 100 health one has in a fight: 1 to might 16, then rising with its root
/// (might 50 1.4, 77 1.6). Blows grew with skill while health stayed 100, and fights between
/// w1's veterans ended in 2 rounds, before anyone could run or yield (Nov 2026).
pub fn toughness(c: &Character, content: &Content) -> f32 {
    1.0 + ((actions::might(c, content) as f32).sqrt() - 4.0).max(0.0) / 8.0
}

/// What one fights with and how well, steady as they stand now: one's own view and the
/// character card show it (Raivo carried seven axes, a headsman's axe and mail, none marked).
pub fn sheet<'a>(c: &Character, content: &'a Content) -> (Vec<&'a str>, String) {
    let f = person(c, content, 0, "steady", "rob");
    let bonus = if f.bonus > 0 { format!("+{}", f.bonus) } else { String::new() };
    let heavy = actions::burden(c, content).1.map_or(String::new(), |k| format!(" (your {} is heavy for you: you hit worse and run slower, and are caught stealing likelier)", content.item_name(k)));
    let gear = actions::gear(c, content);
    let (main, other) = actions::wielded(c, content);
    let name = |k: &str| content.item_name(k);
    let how = match (main, other) {
        (Some(m), Some(o)) if f.ranged => format!("your {} from the back, your {} once reached; ", name(m), name(o)),
        (Some(m), Some(o)) => format!("your {} in the line, your {} loosed first; ", name(m), name(o)),
        (Some(m), None) if f.ranged => format!("your {} from the back; ", name(m)),
        _ => String::new(),
    };
    let idle = gear.iter().find(|g| content.items[g.0].kind == "shield").filter(|_| main.is_some_and(|k| content.items[k].two_hands));
    let how = match idle {
        Some(s) => format!("{how}two hands on your {}, so your {} hangs unused; ", name(main.unwrap()), name(s.0)),
        None => how,
    };
    (gear.into_iter().map(|g| g.0).collect(), format!("{how}hit {:+} on a d20, blows {}d{}{bonus}, foes need {} to hit you{heavy}", f.hit, f.dice.0, f.dice.1, f.ac))
}

/// A people's guards at its home, and its minions holding the place, as fighters on `side`: they
/// stand with their people in any fight there. Corvin Shadeblade killed and robbed five at Ashford
/// in one session while guards stood by only for the store (lab captive2).
pub fn guards(world: &World, content: &Content, fid: &str, place: &str, side: usize) -> Vec<Fighter> {
    let home = world.factions.get(fid).is_some_and(|f| f.home == place);
    world.creatures.iter()
        .filter(|m| m.faction.as_deref() == Some(fid) && m.place == place && m.busy_until <= world.tick && ((home && m.order == Order::Guard) || m.order == Order::Hold { place: place.to_string() }))
        .map(|m| creature(world, content, m, side)).collect()
}

/// A creature as a fighter, from its strength (a skeleton 10, the Barrow King 80).
/// A lich at his people's home holds it to the end: Nagash got away from the Necropolis's foes
/// like any wanderer (the user, Oct 30 2026: at home he defends to the last).
/// One in fetters cannot run: Adanneon, Jaquki's captive, got away from Father Cain's attack and
/// so walked free (chat note 108.2).
/// One masked fights under the name they wear: "A wandering beggar goes after a Rat King. After 5
/// rounds, Bob wins" (session 2456).
pub fn hold_seats(world: &World, fighters: &mut [Fighter]) {
    for f in fighters.iter_mut() {
        let Some(c) = world.characters.get(&f.id) else { continue };
        f.name = world.char_name(&f.id);
        if world.holds_seat(c) {
            (f.stands, f.flee) = (true, 0.0);
        } else if actions::fettered_by(world, c).is_some() {
            f.flee = 0.0;
        }
    }
}

pub fn creature(world: &World, content: &Content, m: &Creature, side: usize) -> Fighter {
    let (name, s, undead, beast, troll) = match content.wild.get(&m.kind).filter(|_| m.faction.is_none()) {
        Some(d) => (d.name.clone(), d.strength, d.species == "undead", d.beast, d.troll),
        None => (m.kind.clone(), world.minion_strength(m), world.creature_kinds.get(&m.kind).is_some_and(|k| k.undead), false, false),
    };
    // Hares, goblins and wolves are easy pickings for anyone, to learn on; a bear is an even
    // fight for a beginner and a troll for a swordsman, a giant needs a veteran or a band.
    // A lord's bane eaten: half its health and half the weight of its blows.
    let sick = if m.sickened_until > world.tick { 2 } else { 1 };
    let hp = (5.0 + 1.5 * s as f32) / sick as f32;
    Fighter {
        id: format!("creature:{}", m.id),
        name: if sick > 1 { format!("{name}, sick with bane") } else { name },
        side,
        hp,
        max: hp,
        hit: (s / 2).min(10),
        ac: 10 + (s / 3).min(8),
        dice: (1, 8),
        bonus: (s / 2).min(16) / sick,
        crit: 0,
        out: Out::Standing,
        person: false,
        say: false,
        turned: false,
        flee: 0.0,
        stands: false,
        mercy: "rob".into(),
        venom: 0,
        venom_power: 1.0,
        grave: false,
        drain: 0.0,
        undead,
        hallowed: false,
        blesses: false,
        beast,
        baned: false,
        troll,
        steeled: false,
        ranged: false,
        reach: false,
        pierce: 0,
        hews: false,
        armor: 0,
        shield: 0,
        other: None,
        bola: false,
        gear: vec![],
        stance: String::new(),
        speed: if undead { 4 } else if beast { 6 } else { 5 },
        weapon: Mods::new(),
        mods: content.wild.get(&m.kind).map(|d| d.mods.clone()).unwrap_or_default(),
        dots: vec![],
        numbed: false,
        blocked: false,
    }
}

/// The hallowed salt someone carries, silver gear (worn, not spent) before salt.
pub fn hallowed(c: &Character, content: &Content) -> Option<String> {
    let hallows = |k: &String| content.items.get(k).is_some_and(|d| d.hallows);
    let mut held: Vec<&String> = c.inventory.iter().filter(|(k, n)| **n > 0 && hallows(k)).map(|(k, _)| k).collect();
    held.sort_by_key(|k| content.items[*k].kind == "material");
    held.first().map(|k| k.to_string())
}

/// What someone carries against beasts (or trolls, cold iron), a dog or ward before bait (a ward is not spent).
pub fn baned(c: &Character, content: &Content, troll: bool) -> Option<String> {
    let bane = |k: &String| content.items.get(k).is_some_and(|d| if troll { d.steels } else { d.bane });
    let mut held: Vec<&String> = c.inventory.iter().filter(|(k, n)| **n > 0 && bane(k)).map(|(k, _)| k).collect();
    held.sort_by_key(|k| content.items[*k].kind != "ward");
    held.first().map(|k| k.to_string())
}

pub struct Fight {
    pub fighters: Vec<Fighter>,
    pub round: u32,
    /// Every blow: [round, attacker, target, d20, damage], indexes into `fighters`.
    pub blows: Vec<serde_json::Value>,
    /// What happened besides blows: runs, yields, refused mercy.
    pub notes: Vec<String>,
    /// The same and more for the site's replay (see `mark`): who joined, spells,
    /// what was said and chosen at the turning point (only the end's sentence told it before).
    pub marks: Vec<serde_json::Value>,
    /// Bolas fly once, before the one attacked chooses to run.
    thrown: bool,
    /// Rounds before it ends unsettled: the Old Wyrm stays only for a rush at the treasury.
    pub rounds: u32,
    /// Each fighter's health as it began, for the site's replay of the blows.
    start: Vec<f32>,
    /// The ground, where each stands now and stood as it began, and every move for the replay:
    /// [blow, fighter, [[x, y]...]], made before that blow.
    pub field: Field,
    pub pos: Vec<Pos>,
    start_pos: Vec<Pos>,
    pub moves: Vec<serde_json::Value>,
    /// Who has struck a free blow this round at one leaving their side.
    reacted: Vec<bool>,
    /// Moves are kept for a replay; odds played out keep none.
    keep_moves: bool,
}

impl Fight {
    pub fn new(mut fighters: Vec<Fighter>) -> Self {
        // A sanctus bell rung on one's side hallows all of the living there (Vel's bone knights
        // beat Rowena and Sister Ysolde side by side at Ashford Fields, session 331).
        let blessed: Vec<usize> = fighters.iter().filter(|f| f.blesses).map(|f| f.side).collect();
        for f in fighters.iter_mut().filter(|f| f.person && !f.undead && blessed.contains(&f.side)) {
            f.hallowed = true;
        }
        let start = fighters.iter().map(|f| f.hp).collect();
        let per_side = (0..2).map(|k| fighters.iter().filter(|f| f.side == k).count()).max().unwrap_or(1);
        let mut fight = Fight { fighters, round: 0, blows: vec![], notes: vec![], marks: vec![], thrown: false, rounds: ROUNDS, start,
            field: Field::open(per_side), pos: vec![], start_pos: vec![], moves: vec![], reacted: vec![], keep_moves: true };
        fight.place_all();
        fight
    }

    /// The ground of the place fought at (the sides' edges stay open, so nobody moves).
    pub fn ground(&mut self, world: &World, place: &str) {
        if let Some(p) = world.places.get(place) {
            self.field.lay(&p.kind, &p.name, p.buildings.len());
        }
    }

    /// Each one not yet on the field takes a square at their side's edge: bows and pots in the
    /// back two columns, the rest in front, from the middle out.
    fn place_all(&mut self) {
        while self.pos.len() < self.fighters.len() {
            let i = self.pos.len();
            let f = &self.fighters[i];
            let w = self.field.w;
            let back = f.ranged && !f.reach;
            let cols = match (f.side, back) {
                (0, true) => [0, 1, 2, 3],
                (0, false) => [2, 3, 1, 0],
                (_, true) => [w - 1, w - 2, w - 3, w - 4],
                (_, false) => [w - 3, w - 4, w - 2, w - 1],
            };
            let mid = self.field.h / 2;
            let rows = (0..self.field.h).map(|k| mid + if k % 2 == 0 { k / 2 } else { -(k + 1) / 2 });
            let spot = cols.iter().flat_map(|x| rows.clone().map(move |y| (*x, y))).find(|p| !self.pos.contains(p)).unwrap_or((cols[0], mid));
            self.pos.push(spot);
            self.start_pos.push(spot);
        }
    }

    /// Whether a square is free to stand in for `i`: nobody standing holds it.
    fn free(&self, i: usize, p: Pos) -> bool {
        !self.pos.iter().enumerate().any(|(j, q)| j != i && *q == p && self.fighters[j].out == Out::Standing)
    }

    /// A line for the replay, placed before the next blow: [blow, fighter, text, then?], `then`
    /// holding what it changed besides ({"out": "fled"}, a spell's {"at": t, "harm": n}).
    pub fn mark(&mut self, who: usize, text: impl Into<String>) {
        self.mark_then(who, text, serde_json::Value::Null);
    }

    pub fn mark_then(&mut self, who: usize, text: impl Into<String>, then: serde_json::Value) {
        let mut m = json!([self.blows.len(), who, text.into()]);
        if !then.is_null() {
            m.as_array_mut().unwrap().push(then);
        }
        self.marks.push(m);
    }

    fn standing(&self, side: usize) -> Vec<usize> {
        (0..self.fighters.len()).filter(|i| self.fighters[*i].side == side && self.fighters[*i].out == Out::Standing).collect()
    }

    pub fn over(&self) -> bool {
        self.round >= self.rounds || self.standing(0).is_empty() || self.standing(1).is_empty()
    }

    pub fn winner(&self) -> Option<usize> {
        (0..2).find(|s| !self.standing(*s).is_empty() && self.standing(1 - s).is_empty())
    }

    /// Fight on until it is over, or until a character with a say has fallen below half
    /// health: then their index, to be asked whether they go on, run or yield.
    pub fn run(&mut self, rng: &mut impl Rng) -> Option<usize> {
        loop {
            for i in 0..self.fighters.len() {
                let f = &self.fighters[i];
                if !f.person || f.turned || f.stands || f.out != Out::Standing || self.over() {
                    continue;
                }
                if f.say && f.hp < f.max / 2.0 {
                    self.fighters[i].turned = true;
                    return Some(i);
                }
                if !f.say && f.hp < f.max / 4.0 {
                    self.fighters[i].turned = true;
                    self.choose(i, "flee", rng);
                }
            }
            if self.over() {
                return None;
            }
            self.round += 1;
            if self.round == 1 {
                self.bolas(rng);
            }
            self.place_all();
            self.tend(rng);
            if self.over() {
                return None;
            }
            self.reacted = vec![false; self.fighters.len()];
            let mut order = [self.standing(0), self.standing(1)].concat();
            order.shuffle(rng);
            for i in order {
                if self.fighters[i].out == Out::Standing && !self.over() {
                    self.turn(i, rng);
                }
            }
        }
    }

    /// One's turn: strike a foe within reach; else shoot; else move toward one's foe (losing a
    /// free blow to each foe one leaves the side of) and strike or throw if one can then. Stance
    /// steers it: the careful hold the line before their bows until a foe comes near, the bold
    /// go for the weakest foe, the rest for the nearest; beasts for the nearest.
    fn turn(&mut self, i: usize, rng: &mut impl Rng) {
        let foes = self.standing(1 - self.fighters[i].side);
        let (near, far) = self.fighters[i].arms();
        let reach = if self.fighters[i].reach { 2 } else { 1 };
        let bold = self.fighters[i].stance == "bold";
        let pick = |s: &Self, within: &[usize]| -> Option<usize> {
            within.iter().copied().min_by_key(|t| if bold { (s.fighters[*t].hp as i32, dist(s.pos[i], s.pos[*t])) } else { (dist(s.pos[i], s.pos[*t]), s.fighters[*t].hp as i32) })
        };
        let within = |s: &Self, r: i32| -> Vec<usize> { foes.iter().copied().filter(|t| dist(s.pos[i], s.pos[*t]) <= r).collect() };
        if let (Some(arm), Some(t)) = (&near, pick(self, &within(self, reach))) {
            return self.attack(i, t, arm.clone(), rng);
        }
        if let Some(arm) = &far {
            // A bow loosed at one at one's side goes wide (-4); one with no blade has no better.
            if let Some(t) = pick(self, &foes) {
                return self.attack(i, t, arm.clone(), rng);
            }
        }
        let Some(t) = pick(self, &foes) else { return };
        let holds = self.fighters[i].stance == "careful" && within(self, 3).is_empty()
            && self.standing(self.fighters[i].side).iter().any(|a| *a != i && self.fighters[*a].ranged);
        if !holds {
            let speed = self.fighters[i].speed;
            let w = self.field.w;
            let mut held = vec![false; (w * self.field.h) as usize];
            for (_, q) in self.pos.iter().enumerate().filter(|(j, _)| *j != i && self.fighters[*j].out == Out::Standing) {
                held[(q.1 * w + q.0) as usize] = true;
            }
            let way: Vec<Pos> = self.field.way(self.pos[i], self.pos[t], reach, |p| !held[(p.1 * w + p.0) as usize]).into_iter().take_while(|(_, c)| *c <= speed).map(|(p, _)| p).collect();
            self.walk(i, way, rng);
        }
        if self.fighters[i].out != Out::Standing || self.fighters[t].out != Out::Standing {
            return;
        }
        if let Some(arm) = near.filter(|_| dist(self.pos[i], self.pos[t]) <= reach) {
            self.attack(i, t, arm, rng);
        }
    }

    /// Steps along a way; a foe standing at one's side whom a step leaves strikes a free blow
    /// (once a round), which may fell one where one stands.
    fn walk(&mut self, i: usize, way: Vec<Pos>, rng: &mut impl Rng) {
        self.place_all();
        self.reacted.resize(self.fighters.len(), false);
        let mut went = vec![];
        for p in way {
            let from = self.pos[i];
            let foes = self.standing(1 - self.fighters[i].side);
            for f in foes {
                if self.reacted[f] || dist(self.pos[f], from) != 1 || dist(self.pos[f], p) <= 1 {
                    continue;
                }
                let Some(arm) = self.fighters[f].arms().0 else { continue };
                self.reacted[f] = true;
                if !went.is_empty() && self.keep_moves {
                    self.moves.push(json!([self.blows.len(), i, std::mem::take(&mut went)]));
                }
                self.strike(f, i, arm, true, rng);
                if self.fighters[i].out != Out::Standing {
                    return;
                }
            }
            self.pos[i] = p;
            if self.keep_moves {
                went.push(json!([p.0, p.1]));
            }
        }
        if !went.is_empty() {
            self.moves.push(json!([self.blows.len(), i, went]));
        }
    }

    /// A blow: a d20 and the arm's to-hit against the foe's guard, the dice on a hit. A friend at
    /// the foe's other side flanks them (+2), trees cover from shots (+2 guard), and a shot at
    /// one at one's side goes wide (-4). `free`: struck at one leaving one's side.
    fn strike(&mut self, i: usize, t: usize, a: Arm, free: bool, rng: &mut impl Rng) {
        let (pi, pt) = (self.pos[i], self.pos[t]);
        let side = self.fighters[i].side;
        let up = |o: usize, s: usize| self.fighters[o].side == s && self.fighters[o].out == Out::Standing;
        let flank = !a.ranged && (0..self.fighters.len()).any(|o| o != i && up(o, side) && self.pos[o] == (2 * pt.0 - pi.0, 2 * pt.1 - pi.1));
        let cover = a.ranged && self.field.at(pt) == crate::field::TREE;
        let pressed = a.ranged && (0..self.fighters.len()).any(|o| up(o, 1 - side) && dist(self.pos[o], pi) == 1);
        let (f, d, roll) = (&self.fighters[i], &self.fighters[t], rng.gen_range(1..=20));
        let warded = if f.undead && d.hallowed || f.beast && d.baned || f.troll && d.steeled { HALLOW } else { 0 };
        let bites = if f.hallowed && d.undead || f.baned && d.beast || f.steeled && d.troll { HALLOW } else { 0 };
        // A bolt goes through armor, an axe through a shield.
        let guard = d.ac + warded + 2 * cover as i32 - a.pierce.min(d.armor) - if a.hews { d.shield } else { 0 };
        let hit = a.hit + 2 * flank as i32 - 4 * pressed as i32 - 2 * f.numbed as i32;
        let telling = roll + a.crit as i32 >= 20;
        // Powers of the striker's weapon (and a creature's own), and of the foe's worn gear.
        let get = |k: &str| mod_of(&a.mods, k) + mod_of(&f.mods, k);
        let def = |k: &str| mod_of(&d.mods, k);
        let resist = |k: &str| 100 - (def(&format!("resist_{k}")) + def("resist_all")).clamp(0, 90);
        let landed = (telling || (roll > 1 && roll + hit >= guard)) && !(def("evade") > 0 && rng.gen_range(0..100) < def("evade"));
        let turned = landed && def("gift_block_once") > 0 && !d.blocked;
        let mut dmg = 0;
        let mut dots: Vec<(&'static str, i32, u32)> = vec![];
        let (mut thorns, mut numbs) = (0, false);
        if landed && !turned {
            let n = a.dice.0 * if telling { 2 } else { 1 };
            let blow = (0..n).map(|_| rng.gen_range(1..=a.dice.1) as i32).sum::<i32>() + a.bonus + bites - def("deflect");
            let slay = get("slay_beast") * d.beast as i32 + get("slay_undead") * d.undead as i32 + get("slay_man") * d.person as i32;
            let mut harm = blow.max(0) * (100 + slay + if telling { get("crit_pct") } else { 0 }) / 100;
            for k in ["fire", "cold", "lightning"] {
                if get(k) > 0 {
                    harm += rng.gen_range(1..=get(k)) * resist(k) / 100;
                }
            }
            if d.undead && get("holy") > 0 {
                harm += rng.gen_range(1..=get("holy"));
            }
            dmg = harm.max(1);
            if get("bleed") > 0 {
                dots.push(("bleed", get("bleed"), 3));
            }
            if get("poison") > 0 {
                dots.push(("poison", get("poison"), 3));
            }
            if telling && get("gift_ignite") > 0 {
                dots.push(("fire", 4, 3));
            }
            if !a.ranged {
                thorns = if def("thorns") > 0 { rng.gen_range(1..=def("thorns")) } else { 0 };
                numbs = def("gift_freeze_on_hit") > 0;
            }
        }
        let dmg = dmg + self.venom(i, t, dmg, rng);
        if turned {
            self.fighters[t].blocked = true;
            let text = format!("{}'s shield turns {}'s blow wholly", self.fighters[t].name, self.fighters[i].name);
            self.mark(t, text);
        }
        if numbs {
            self.fighters[i].numbed = true;
        }
        let d = &mut self.fighters[t];
        d.dots.extend(dots);
        let dealt = (dmg as f32).min(d.hp);
        d.hp = (d.hp - dmg as f32).max(0.0);
        if d.hp <= 0.0 {
            d.out = Out::Down;
        }
        let a = &mut self.fighters[i];
        let healed = (a.hp + dealt * a.drain).min(a.max) - a.hp;
        a.hp += healed;
        if thorns > 0 {
            a.hp = (a.hp - thorns as f32).max(0.0);
            if a.hp <= 0.0 {
                a.out = Out::Down;
            }
        }
        // [round, striker, struck, d20, harm, free?, thorns?, drained?]: the drain healed the striker
        // in the engine and the replay never knew, so its bar and log fell behind (Dec 2 2026).
        let mut b = json!([self.round, i, t, roll, dmg]);
        let row = b.as_array_mut().unwrap();
        if free || thorns > 0 || healed > 0.0 {
            row.push(json!(free as u8));
        }
        if thorns > 0 || healed > 0.0 {
            row.push(json!(thorns));
        }
        if healed > 0.0 {
            row.push(json!(healed));
        }
        self.blows.push(b);
    }

    /// A blow struck on one's turn: a swift weapon strikes again now and then (`double` in a
    /// hundred), a weapon gifted so twice in the opening round.
    fn attack(&mut self, i: usize, t: usize, a: Arm, rng: &mut impl Rng) {
        let again = mod_of(&a.mods, "double") + if self.round == 1 && mod_of(&a.mods, "gift_double_open") > 0 { 100 } else { 0 };
        self.strike(i, t, a.clone(), false, rng);
        if again > 0 && rng.gen_range(0..100) < again && self.fighters[t].out == Out::Standing && self.fighters[i].out == Out::Standing {
            self.strike(i, t, a, false, rng);
        }
    }

    /// As a round begins: bleeding, poison and fire bite (poison and fire as one resists them),
    /// and gear that heals in a fight heals; each shown in the replay.
    fn tend(&mut self, rng: &mut impl Rng) {
        for i in 0..self.fighters.len() {
            if self.fighters[i].out != Out::Standing {
                continue;
            }
            let f = &mut self.fighters[i];
            let (mut harm, mut how) = (0, vec![]);
            for (k, v, _) in &f.dots {
                let r = if *k == "bleed" { 0 } else { (mod_of(&f.mods, &format!("resist_{k}")) + mod_of(&f.mods, "resist_all")).clamp(0, 90) };
                harm += rng.gen_range(1..=*v) * (100 - r) / 100;
                how.push(match *k { "bleed" => "bleeds", "poison" => "is sick with poison", _ => "burns" });
            }
            f.dots.iter_mut().for_each(|d| d.2 -= 1);
            f.dots.retain(|d| d.2 > 0);
            how.dedup();
            let name = f.name.clone();
            if harm > 0 {
                f.hp = (f.hp - harm as f32).max(0.0);
                if f.hp <= 0.0 {
                    f.out = Out::Down;
                }
                self.mark_then(i, format!("{name} {} (−{harm})", how.join(" and ")), json!({"harm": harm}));
                continue;
            }
            let f = &mut self.fighters[i];
            let heal = mod_of(&f.mods, "regen").min((f.max - f.hp) as i32);
            if heal > 0 && self.round > 1 {
                f.hp += heal as f32;
                self.mark_then(i, format!("{name}'s wounds close (+{heal})"), json!({"heal": heal}));
            }
        }
    }

    /// Bolas thrown as the fight opens, each at the standing foe likeliest to run: one struck
    /// gets away a third as often (Adanneon, Tobin and Sherlock all ran from fights in session 580).
    /// Thrown before the opening run too: in round 1 they came after it (chat note 108.1).
    pub fn bolas(&mut self, rng: &mut impl Rng) {
        if std::mem::replace(&mut self.thrown, true) {
            return;
        }
        for i in 0..self.fighters.len() {
            let (name, side, hit) = (self.fighters[i].name.clone(), self.fighters[i].side, self.fighters[i].hit);
            if !self.fighters[i].bola || self.fighters[i].out != Out::Standing {
                continue;
            }
            let foes = self.standing(1 - side).into_iter().filter(|t| self.fighters[*t].person);
            let Some(t) = foes.max_by(|a, b| self.fighters[*a].flee.total_cmp(&self.fighters[*b].flee)) else { continue };
            let roll = rng.gen_range(1..=20);
            if roll == 20 || (roll > 1 && roll + hit >= self.fighters[t].ac) {
                self.fighters[t].flee /= 3.0;
                let text = format!("{name}'s bola tangles {}'s legs", self.fighters[t].name);
                self.mark(i, &text);
                self.notes.push(text);
            }
        }
    }

    /// A poisoned blade adds 1d6 (stronger with poisoning) to each blow that lands, while it lasts;
    /// gravebane adds 2d6, to the dead only.
    fn venom(&mut self, i: usize, t: usize, dmg: i32, rng: &mut impl Rng) -> i32 {
        let undead = self.fighters[t].undead;
        let f = &mut self.fighters[i];
        if dmg <= 0 || f.venom == 0 || f.grave && !undead {
            return 0;
        }
        f.venom -= 1;
        let n = if f.grave { 2 } else { 1 };
        ((0..n).map(|_| rng.gen_range(1..=6)).sum::<i32>() as f32 * f.venom_power).round() as i32
    }

    /// A blow struck from hiding before the fight begins: the better of two d20 (sure to land
    /// on a sleeper), the weapon's dice plus `extra` d6. Backstabs were plain attacks before.
    /// A roll of 20, or down to 17 with more stealth (`fatal`), strikes true and fells them outright
    /// (the user, Nov 2 2026: a backstab may kill at one blow if it goes very well).
    pub fn surprise(&mut self, i: usize, t: usize, extra: u32, sure: bool, blade: u32, rng: &mut impl Rng) {
        // Struck with the small blade drawn for it; the fight goes on with one's best weapon.
        let held = self.fighters[i].dice;
        if blade > 0 {
            self.fighters[i].dice = dice(blade);
        }
        // One comes out of hiding at the victim's side.
        self.place_all();
        let pt = self.pos[t];
        let beside = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (pt.0 + dx, pt.1 + dy))).filter(|p| *p != pt && self.field.cost(*p).is_some() && self.free(i, *p))
            .min_by_key(|p| dist(*p, self.pos[i]));
        if let Some(p) = beside {
            self.pos[i] = p;
            self.moves.push(json!([self.blows.len(), i, [[p.0, p.1]]]));
        }
        let a = self.fighters[i].clone();
        let roll = rng.gen_range(1..=20).max(rng.gen_range(1..=20));
        let lands = sure || roll == 20 || (roll > 1 && roll + a.hit >= self.fighters[t].ac);
        let strikes_true = lands && roll >= 20 - fatal(extra) as i32;
        if strikes_true {
            let (who, whom) = (a.name.clone(), self.fighters[t].name.clone());
            let text = format!("{who}'s blow from hiding strikes true and {whom} falls at once");
            self.mark(i, &text);
            self.notes.push(text);
        }
        let dmg = if strikes_true {
            self.fighters[t].hp.ceil() as i32
        } else if lands {
            let n = a.dice.0 * if roll == 20 { 2 } else { 1 };
            let base = (0..n).map(|_| rng.gen_range(1..=a.dice.1) as i32).sum::<i32>() + (0..extra).map(|_| rng.gen_range(1..=6) as i32).sum::<i32>() + a.bonus;
            base.max(1)
        } else {
            0
        };
        let dmg = dmg + self.venom(i, t, dmg, rng);
        let d = &mut self.fighters[t];
        d.hp = (d.hp - dmg as f32).max(0.0);
        if d.hp <= 0.0 {
            d.out = Out::Down;
        }
        // The Widow's Kiss: one struck from hiding by it cannot get away.
        if lands && mod_of(&a.weapon, "gift_no_flight") > 0 {
            d.flee = 0.0;
        }
        self.blows.push(json!([0, i, t, roll, dmg]));
        self.fighters[i].dice = held;
    }

    /// A fighter's choice at the turning point: fight on, run (and maybe be cut off) or
    /// yield (refused if a foe still standing means to kill).
    pub fn choose(&mut self, i: usize, answer: &str, rng: &mut impl Rng) {
        let name = self.fighters[i].name.clone();
        if self.fighters[i].stands {
            return;
        }
        // Each foe at one's side past the first cuts off a fifth of one's way out.
        self.place_all();
        let side = self.fighters[i].side;
        let pressing = self.standing(1 - side).into_iter().filter(|f| dist(self.pos[*f], self.pos[i]) == 1).count() as i32;
        let chance = self.fighters[i].flee * 0.8f64.powi((pressing - 1).max(0));
        let note = match answer {
            "flee" if rng.gen_bool(chance.clamp(0.0, 1.0)) => {
                // Those at one's side strike as one turns to run, and one runs for one's own edge.
                let edge = if side == 0 { 0 } else { self.field.w - 1 };
                let y = self.pos[i].1;
                let step = (self.pos[i].0 + if side == 0 { -1 } else { 1 }, y);
                self.walk(i, vec![step], rng);
                if self.fighters[i].out != Out::Standing {
                    return self.mark(i, format!("{name} turns to run and is cut down"));
                }
                let run: Vec<serde_json::Value> = if side == 0 { (edge..self.pos[i].0).rev().collect::<Vec<_>>() } else { (self.pos[i].0 + 1..=edge).collect() }
                    .into_iter().map(|x| json!([x, y])).collect();
                if !run.is_empty() {
                    self.moves.push(json!([self.blows.len(), i, run]));
                }
                self.fighters[i].out = Out::Fled;
                return self.mark_then(i, format!("{name} runs and gets away"), json!({"out": "fled"}));
            }
            "flee" => format!("{name} tries to run but is cut off"),
            "yield" => {
                let side = self.fighters[i].side;
                match self.standing(1 - side).into_iter().find(|f| self.fighters[*f].person && self.fighters[*f].mercy == "kill") {
                    Some(k) => format!("{name} yields but {} will not hear of it", self.fighters[k].name),
                    None => {
                        self.fighters[i].out = Out::Yielded;
                        return self.mark_then(i, format!("{name} yields"), json!({"out": "yielded"}));
                    }
                }
            }
            _ => return self.mark(i, format!("{name} {}", if self.round == 0 { "stands to fight" } else { "fights on" })),
        };
        self.mark(i, &note);
        self.notes.push(note);
    }
}

/// The chance side 0 wins, from fights played out with no one asked (people run at a
/// quarter of their health). Seeded, so the same sides read the same odds.
pub fn chance(fighters: &[Fighter]) -> f32 {
    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    let quiet: Vec<Fighter> = fighters.iter().cloned().map(|mut f| {
        f.say = false;
        f
    }).collect();
    let wins = (0..200).filter(|_| {
        let mut f = Fight::new(quiet.clone());
        f.keep_moves = false;
        f.run(&mut rng);
        f.winner() == Some(0)
    }).count();
    wins as f32 / 200.0
}

pub fn percent(p: f32) -> String {
    format!("about {}%", ((p * 20.0).round() * 5.0) as u32)
}

/// One side in a few words: "Edda and Mara", "3 skeletons".
pub fn side_text(fight: &Fight, side: usize) -> String {
    let mut people = vec![];
    let mut kinds: Vec<(String, u32)> = vec![];
    for f in fight.fighters.iter().filter(|f| f.side == side) {
        if f.person {
            people.push(f.name.clone());
        } else if let Some(k) = kinds.iter_mut().find(|k| k.0 == f.name) {
            k.1 += 1;
        } else {
            kinds.push((f.name.clone(), 1));
        }
    }
    people.extend(kinds.into_iter().map(|(k, n)| if n > 1 { format!("{n} {}", many(&k)) } else { a(&k) }));
    match people.len() {
        0 => "no one".into(),
        1 => people.remove(0),
        _ => {
            let last = people.pop().unwrap();
            format!("{} and {last}", people.join(", "))
        }
    }
}

/// What a finished fight leaves: health, the fallen woken later, robbed or killed as
/// the winners chose, broken creatures, runners gone down the road home. Logged
/// with every blow for a later viewer.
pub fn settle(world: &mut World, content: &Content, fight: &Fight, place: &str, opening: &str, log: &mut Log) {
    let mut rng = rand::thread_rng();
    let tick = world.tick;
    // Poison spent on blows that landed is gone from the blade, in a hunt too: a hare's death
    // left all three charges on it (review of Oct 23).
    for f in fight.fighters.iter().filter(|f| f.person) {
        if let Some(c) = world.characters.get_mut(&f.id).filter(|c| c.coated.is_some()) {
            c.coated = if f.venom == 0 { None } else { c.coated.take().map(|k| crate::state::Coat { hits: f.venom, ..k }) };
        }
    }
    let win = fight.winner();
    let taker = win.and_then(|s| fight.fighters.iter().find(|f| f.side == s && f.person && f.out == Out::Standing)).map(|f| (f.id.clone(), f.mercy.clone()));
    // Creatures that win take what plunderers take, and holds rob goods; beasts spare.
    let beasts: Vec<u64> = win.map_or(vec![], |s| fight.fighters.iter().filter(|f| f.side == s && f.out == Out::Standing).filter_map(|f| f.id.strip_prefix("creature:")?.parse().ok()).collect());
    // A lord of the wild or a lich brought down brings renown to every people that fought it.
    let mut slain: Vec<(String, u32, usize)> = fight.fighters.iter().filter(|f| f.out == Out::Down).filter_map(|f| {
        let mid: u64 = f.id.strip_prefix("creature:")?.parse().ok()?;
        let m = world.creatures.iter().find(|m| m.id == mid && m.faction.is_none())?;
        Some((content.wild.get(&m.kind)?.name.clone(), content.wild[&m.kind].glory, f.side)).filter(|x| x.1 > 0)
    }).collect();
    let liches: Vec<&Fighter> = fight.fighters.iter().filter(|f| world.characters.get(&f.id).is_some_and(|c| c.lich && c.alive)).collect();
    let mut fates = vec![];
    let mut crumbled: Vec<(String, u32)> = vec![];
    let mut news = None;
    for f in &fight.fighters {
        if let Some(mid) = f.id.strip_prefix("creature:").and_then(|m| m.parse::<u64>().ok()) {
            let Some(m) = world.creatures.iter().find(|m| m.id == mid).cloned() else { continue };
            news = news.or(m.faction.clone());
            if f.out != Out::Down {
                continue;
            }
            if m.faction.is_none() {
                // A slain bounty hunter's guild takes a quarter of the price on its mark as blood-price, so
                // a head that keeps killing them stops drawing them: 5,800 on Rufus sent some 40 hunters in
                // 8,000 ticks to die at the Stair, 800 renown to the Brotherhood (w1, session 1262).
                if content.wild.get(&m.kind).is_some_and(|d| d.bounty) {
                    if let Some(mark) = crate::creatures::most_wanted(world) {
                        let before = actions::bounty_on(world, &mark);
                        world.bounties.iter_mut().filter(|b| b.target == mark).for_each(|b| b.coins -= b.coins / 4);
                        fates.push(format!("its guild takes {} of the price on {}'s head for its blood", before - actions::bounty_on(world, &mark), world.char_name(&mark)));
                    }
                }
                world.creatures.retain(|x| x.id != mid);
                let mut loot = crate::creatures::drops(content, &m);
                let dropped = crate::creatures::roll_drops(content, &m.kind, &mut rng);
                for (k, v) in actions::spoils_gear(world, content, &m.kind, dropped) {
                    bag_add(&mut loot, &k, v);
                }
                let mut shared = String::new();
                match &taker {
                    Some((t, _)) => {
                        // Its coins go alike to all who stand at its fall: Nick took the Yellow Jack's
                        // 152,856 alone though four fought it, Raivo the Magpie Queen's 16,560 though two
                        // did, and in 20 sessions after no company went after a lord (w1, session 1415).
                        let stood: Vec<String> = fight.fighters.iter().filter(|o| Some(o.side) == win && o.person && o.out == Out::Standing && o.id != *t && world.characters.contains_key(&o.id)).map(|o| o.id.clone()).collect();
                        let each = loot.get(COINS).copied().unwrap_or(0) / (stood.len() as u32 + 1);
                        if each > 0 && !stood.is_empty() {
                            for o in &stood {
                                world.characters.get_mut(o).unwrap().coins += each;
                            }
                            bag_take(&mut loot, COINS, each * stood.len() as u32);
                            shared = format!("; its coins shared alike, {each} to each of the {} who stood", stood.len() + 1);
                        }
                        // A hunter dresses more of the kill, and the hunt teaches hunting: Merrin took
                        // 1 meat from every hare, and no one's hunting passed 10 (session 385).
                        let c = world.characters.get_mut(t).unwrap();
                        let wild = &content.wild[&m.kind];
                        if wild.game {
                            let h = actions::skill_level(c, "hunting");
                            for (k, v) in &wild.loot {
                                bag_add(&mut loot, k, v * h / 10);
                            }
                            actions::practice(tick, c, "hunting", 2.0);
                        }
                        actions::char_give(c, &loot)
                    }
                    None => {
                        for (k, v) in &loot {
                            bag_add(&mut world.places.get_mut(place).unwrap().ground, k, *v);
                        }
                    }
                }
                fates.push(format!("the {} dies{}{shared}", f.name, if loot.is_empty() { String::new() } else { format!(" ({})", content.bag_text(&loot)) }));
            } else {
                crate::creatures::fall(world, mid);
                match crumbled.iter_mut().find(|k: &&mut (String, u32)| k.0 == f.name) {
                    Some(k) => k.1 += 1,
                    None => crumbled.push((f.name.clone(), 1)),
                }
            }
            continue;
        }
        if matches!(f.out, Out::Down | Out::Fled) && world.characters.contains_key(&f.id) {
            actions::interrupt(world, content, &f.id, log);
        }
        let Some(c) = world.characters.get_mut(&f.id) else { continue };
        news = news.or(Some(c.faction.clone()));
        let hp = f.hp * 100.0 / f.max;
        c.health = if f.out == Out::Down { hp.max(5.0) } else { hp.max(1.0) };
        // A fight teaches more than an hour's work: nobody's weapon passed 27 while their trades
        // passed 50, at 1.75h of practice a fight (sessions 484-488).
        if let Some(a) = actions::arm(c, content).filter(|_| fight.round > 0) {
            actions::practice(tick, c, a, 2.0 + fight.round as f32);
        }
        if fight.round > 0 {
            actions::wear(world, content, &f.id, None, log);
            if f.bola && fight.fighters.iter().any(|o| o.side != f.side && o.person) {
                let c = world.characters.get_mut(&f.id).unwrap();
                if let Some(k) = c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.tangles)).map(|(k, _)| k.clone()) {
                    bag_take(&mut c.inventory, &k, 1);
                }
            }
            let bell = fight.fighters.iter().any(|o| o.side == f.side && o.blesses);
            if f.hallowed && !bell && fight.fighters.iter().any(|o| o.side != f.side && o.undead) {
                let c = world.characters.get_mut(&f.id).unwrap();
                if let Some(k) = hallowed(c, content).filter(|k| content.items[k].kind == "material") {
                    bag_take(&mut c.inventory, &k, 1);
                }
            }
            for troll in [false, true] {
                let armed = if troll { f.steeled } else { f.baned };
                if armed && fight.fighters.iter().any(|o| o.side != f.side && if troll { o.troll } else { o.beast }) {
                    let c = world.characters.get_mut(&f.id).unwrap();
                    if let Some(k) = baned(c, content, troll).filter(|k| content.items[k].kind != "ward") {
                        bag_take(&mut c.inventory, &k, 1);
                    }
                }
            }
        }
        let lost = win.is_some_and(|s| s != f.side) && matches!(f.out, Out::Down | Out::Yielded);
        // A fight keeps courage; a fallen foe spared keeps mercy, and the merciful win them.
        if fight.round > 0 {
            actions::live(world, content, &f.id, "fight", log);
        }
        if let Some((k, _)) = taker.as_ref().filter(|(_, mercy)| lost && mercy == "spare") {
            if actions::virtue_of(content, &world.characters[k]).is_some_and(|v| v.merciful) {
                let r = world.characters.get_mut(&f.id).unwrap().mind.relations.entry(k.clone()).or_default();
                r.shift(2);
                r.note = "spared my life when I lay at their mercy".into();
            }
            actions::live(world, content, k, "spare", log);
        }
        match (&taker, f.out) {
            (Some((k, mercy)), Out::Down) if lost && mercy == "kill" => {
                let (killer, victim) = (world.characters[k].clone(), world.characters[&f.id].clone());
                // Blood owed and taken is vengeance, not murder: its kin hold it against the avenger in turn.
                let avenged = actions::owes_blood(world, k, &f.id).map(|g| world.char_name(&g.victim));
                actions::claim_bounty(world, &f.id, k, log);
                actions::hurt(world, content, &f.id, 1000.0, &killer.name, log);
                actions::blood(world, content, &f.id, k, false, log);
                // Killing an enemy is war; killing anyone else makes a murderer in every witness's eyes.
                if let Some(v) = avenged {
                    fates.push(format!("{} kills {}, avenging {v}", killer.name, victim.name));
                    continue;
                }
                if !world.is_hostile(&killer.faction, &victim.faction) {
                    world.characters.get_mut(k).unwrap().reputation -= 20;
                    for w in world.characters.values_mut().filter(|w| w.alive && w.place == place && w.id != *k) {
                        w.mind.relations.entry(k.clone()).or_default().shift(-10);
                    }
                    actions::afflict(world, content, k, "murder", log);
                    actions::betray(world, content, k, "murder", log);
                }
                fates.push(format!("{} kills {}", killer.name, victim.name));
                continue;
            }
            (Some((k, mercy)), _) if lost && mercy == "rob" => {
                let purse = world.characters[&f.id].coins;
                let (took, got) = rob(world, content, &f.id, k, &mut rng);
                if purse - world.characters[&f.id].coins >= actions::ROBBED {
                    actions::afflict(world, content, &f.id, "robbed", log);
                }
                // One struck (side 1) and robbed by a face they know: claimed of the robber's people.
                let (v, r) = (&world.characters[&f.id], &world.characters[k]);
                if f.side == 1 && !got.is_empty() && world.masked(v, r).is_none() {
                    let (from, worth) = (v.faction.clone(), actions::theft_worth(content, &got));
                    let deed = format!("{} at {} and robbed them of {}", if f.out == Out::Down { format!("beat {} senseless", v.name) } else { format!("made {} yield", v.name) }, world.place_name(place), actions::bag_text_coins(content, &got));
                    actions::claim_robbery(world, content, &from, k, worth, &deed, log);
                }
                fates.push(format!("{} {}{took}", f.name, if f.out == Out::Down { "falls" } else { "yields" }));
            }
            (None, _) if lost => {
                // A hold's minions carry off goods together, once; beasts each take their own.
                let (held, wild): (Vec<u64>, Vec<u64>) = beasts.iter().partition(|b| world.creatures.iter().any(|m| m.id == **b && m.faction.is_some()));
                let took = if held.is_empty() { String::new() } else { crate::creatures::rob_goods(world, content, &held, &f.id) };
                for b in wild {
                    plunder(world, content, b, &f.id, log);
                }
                if !world.characters[&f.id].alive {
                    fates.push(format!("{} is slain", f.name));
                    continue;
                }
                fates.push(format!("{} {}{took}", f.name, if f.out == Out::Down { "falls" } else { "yields" }));
            }
            (_, Out::Down) => fates.push(format!("{} falls", f.name)),
            (_, Out::Fled) => {
                // One runs for home: a neighbour at random drove Aki, beaten by Ashford Fields, off from
                // Ashford next door into a bandit, a barrow and the Mint, at 13 health (session 2416).
                let home = world.factions.get(&world.characters[&f.id].faction).map(|p| p.home.clone());
                let homeward = home.and_then(|h| world.route(place, &h, &f.id)).and_then(|(_, way)| way.into_iter().next());
                if let Some(to) = homeward.or_else(|| world.neighbors(place, &f.id).choose(&mut rng).cloned()) {
                    let name = world.place_name(&to);
                    let c = world.characters.get_mut(&f.id).unwrap();
                    actions::finish_practice(tick, c);
                    (c.place, c.activity) = (to, None);
                    // Seraphine fled Nick's blade out of the Pact's gaol and stood "held" at the gaol-less
                    // Swarm-Elm, failing 26 deeds (session 1896): one held who runs is out, a gaol-breaker.
                    let broke = if c.gaoled > tick { (c.gaoled, c.bail, c.caught) = (0, 0, tick); ", out of the gaol" } else { "" };
                    let cloud = match crate::creatures::smoke(c, content) {
                        Some((k, _)) => {
                            bag_take(&mut c.inventory, &k, 1);
                            format!(" in a cloud from a broken {}", content.item_name(&k))
                        }
                        None => String::new(),
                    };
                    fates.push(format!("{} gets away{broke} to {name}{cloud}", f.name));
                }
                continue;
            }
            _ => {}
        }
        // Some beaten senseless keep the fear of it (its chance in content/flaws.json).
        if f.out == Out::Down && lost {
            actions::afflict(world, content, &f.id, "beaten", log);
        }
        // Beaten by someone, one is furious with them; by beasts, afraid.
        if lost {
            let how = if f.out == Out::Down { "beaten senseless" } else { "made to yield" };
            match &taker {
                // Corvin Thorne beat Velori senseless wearing her own face, and her day named him (session
                // 2404): one masked to the beaten is a face, not a name; finding them out is the answer.
                Some((k, _)) => {
                    let face = world.masked(&world.characters[&f.id], &world.characters[k]).map(|g| g.name.clone());
                    let (target, by) = match face { Some(n) => ("", n), None => (k.as_str(), world.char_name(k)) };
                    crate::mood::feel(world, content, &f.id, "anger", 60.0, target, format!("{how} by {by} at {}", world.place_name(place)), log)
                }
                None => crate::mood::feel(world, content, &f.id, "fear", 50.0, "", format!("{how} by beasts at {}", world.place_name(place)), log),
            };
        }
        if f.out == Out::Down {
            let c = world.characters.get_mut(&f.id).unwrap();
            actions::finish_practice(tick, c);
            c.activity = Some(Activity { action: actions::Action::Rest { hours: SENSELESS as u32 }, label: SENSELESS_LABEL.into(), started: tick, ends: tick + SENSELESS, why: String::new(), pending: Bag::new(), spent: Bag::new(), practice: None, crew: false, crew_size: 0, mentor: false });
        }
    }
    slain.extend(liches.into_iter().filter(|f| !world.characters[&f.id].alive).map(|f| (world.characters[&f.id].name.clone(), crate::state::LICH_GLORY, f.side)));
    for (name, glory, side) in slain {
        let mut peoples: Vec<String> = fight.fighters.iter().filter(|f| f.side != side && f.person).filter_map(|f| world.characters.get(&f.id)).map(|c| c.faction.clone()).collect();
        peoples.sort();
        peoples.dedup();
        for fid in &peoples {
            if let Some(f) = world.factions.get_mut(fid) {
                *f.glory.entry(format!("slew {name}")).or_default() += glory;
            }
        }
        let names: Vec<String> = peoples.iter().filter_map(|fid| world.factions.get(fid)).map(|f| f.name.clone()).collect();
        if !names.is_empty() {
            fates.push(format!("the slaying of {name} wins {} {glory} renown", names.join(" and ")));
        }
    }
    fates.extend(crumbled.into_iter().map(|(k, n)| if n == 1 { format!("{} crumbles", a(&k)) } else { format!("{n} {} crumble", many(&k)) }));
    let end = match win {
        Some(s) => format!("{} win{}", side_text(fight, s), if fight.fighters.iter().filter(|f| f.side == s).count() == 1 { "s" } else { "" }),
        None if fight.fighters.iter().any(|f| f.out == Out::Fled) => "the fight breaks up".into(),
        None => "both sides draw off".into(),
    };
    let notes = if fight.notes.is_empty() { String::new() } else { format!(" {}.", capital(&fight.notes.join("; "))) };
    let end = if fight.round == 0 { capital(&end) } else { end };
    // The living beaten by the dead are told what keeps them off, made of what (a hold robbed Corvin twice in session 190).
    let dead_won = win.is_some_and(|s| fight.fighters.iter().any(|o| o.side == s && o.undead));
    if dead_won && fight.fighters.iter().any(|f| f.person && !f.undead && !f.hallowed && Some(f.side) != win) {
        let wards = easiest(content, |d| (d.hallows || d.blesses) && !["weapon", "ammo"].contains(&d.kind.as_str()));
        // A ward made by no one is named with where it is found: the red coral the League fished up
        // off Isola Ardente lay unused (session 1490), as no beaten traveller was ever told of it.
        let found: Vec<String> = content.items.values().filter(|d| d.hallows).filter_map(|d| d.found.as_ref().map(|f| format!("{} (turned up gathering {} by {} {})", d.name, f.with.iter().map(|w| content.item_name(w)).collect::<Vec<_>>().join("/"), if f.skill.is_empty() { "skill" } else { f.skill.as_str() }, f.min_skill))).collect();
        let wards = [wards].into_iter().chain(found).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" or ");
        if !wards.is_empty() {
            fates.push(format!("{wards} would have kept the dead off, and a priest's knell tolled here (toll_knell) lays such dead for 30 days"));
        }
    }
    // Five fell to the Rat King at the fields in session 424, none knowing what turns a beast.
    let beasts_won = win.is_some_and(|s| fight.fighters.iter().any(|o| o.side == s && o.beast));
    if beasts_won && fight.fighters.iter().any(|f| f.person && !f.baned && Some(f.side) != win) {
        let banes = easiest(content, |d| d.bane);
        if !banes.is_empty() {
            fates.push(format!("{banes} would have turned the beast"));
        }
    }
    // A cave troll beat Rufus Slyshread twice at Rustwater Gully in session 583, and nothing turned trolls.
    let trolls_won = win.is_some_and(|s| fight.fighters.iter().any(|o| o.side == s && o.troll));
    if trolls_won && fight.fighters.iter().any(|f| f.person && !f.steeled && Some(f.side) != win) {
        let irons = easiest(content, |d| d.steels);
        if !irons.is_empty() {
            fates.push(format!("{irons} would have turned the troll"));
        }
    }
    let fates = if fates.is_empty() { String::new() } else { format!(" {}.", capital(&fates.join("; "))) };
    let after = match fight.round {
        0 => String::new(),
        1 => "After one round, ".into(),
        n => format!("After {n} rounds, "),
    };
    let text = format!("{opening}.{notes} {}{end}.{fates}", capital(&after));
    let people: Vec<&str> = fight.fighters.iter().filter(|f| f.person).map(|f| f.id.as_str()).collect();
    let data = json!({
        "news_for": news,
        "fighters": fight.fighters.iter().zip(&fight.start).map(|(f, h0)| json!({"id": f.id, "name": f.name, "side": f.side, "hp0": h0, "hp": f.hp, "max": f.max, "out": format!("{:?}", f.out),
            "hit": f.hit, "ac": f.ac, "dice": format!("{}d{}{}", f.dice.0, f.dice.1, if f.bonus == 0 { String::new() } else { format!("{:+}", f.bonus) }),
            "gear": f.gear, "stance": f.stance, "mercy": if f.person { f.mercy.as_str() } else { "" }, "back": f.ranged, "person": f.person})).collect::<Vec<_>>(),
        "blows": fight.blows,
        "marks": fight.marks,
        "field": {"w": fight.field.w, "h": fight.field.h, "ground": fight.field.rows()},
        "pos": fight.start_pos.iter().map(|p| json!([p.0, p.1])).collect::<Vec<_>>(),
        "moves": fight.moves,
    });
    log.push_data(tick, "combat", Some(place), &people, text, data);
}

/// The three easiest recipes for what helps, the lowest skill first: the
/// full list of nine wards ran 800 characters in every fight lost to the dead (session 516).
pub(crate) fn easiest(content: &Content, helps: impl Fn(&crate::content::ItemDef) -> bool) -> String {
    let mut found: Vec<_> = content.recipes.values()
        .flat_map(|r| r.outputs.keys().filter(|k| content.items.get(*k).is_some_and(&helps)).map(move |k| (r.min_skill, k, r)))
        .collect();
    found.sort_by(|x, y| (x.0, x.1).cmp(&(y.0, y.1)));
    found.iter().take(3)
        .map(|(_, k, r)| format!("{} ({}, {} {})", content.item_name(k), content.bag_text(&r.inputs), r.skill, r.min_skill))
        .collect::<Vec<_>>().join(" or ")
}

/// "a skeleton", "an oathsworn".
pub fn a(noun: &str) -> String {
    format!("{} {noun}", if noun.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" })
}

/// "skeletons", "highwaymen", "men-at-arms": "2 highwaymans" stood over a cache (the bug hunt, Nov 20 2026).
pub fn many(noun: &str) -> String {
    if let Some(rest) = noun.strip_prefix("man-") {
        format!("men-{rest}")
    } else if let Some(stem) = noun.strip_suffix("man") {
        format!("{stem}men")
    } else if ["dead", "sheep", "deer", "aurochs"].iter().any(|x| noun.ends_with(x)) {
        noun.to_string()
    } else if noun.ends_with(['s', 'x']) || noun.ends_with("ch") || noun.ends_with("sh") {
        format!("{noun}es")
    } else {
        format!("{noun}s")
    }
}

pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// A winner takes the loser's goods (not their gear) and coins, as much as their pack holds.
/// A money belt they do not find keeps some coins back (a Brotherhood band took all 335 of
/// Petra Bellweather's in session 418).
fn rob(world: &mut World, content: &Content, victim: &str, winner: &str, rng: &mut impl Rng) -> (String, Bag) {
    let belt = world.characters[victim].inventory.keys().filter_map(|k| content.items.get(k).filter(|d| d.belt > 0).map(|d| (k.clone(), d))).max_by_key(|(_, d)| d.belt);
    let hid = belt.filter(|(_, d)| !rng.gen_bool(d.wear.clamp(0.0, 1.0) as f64));
    let pack: Bag = world.characters[victim].inventory.iter()
        .filter(|(k, _)| content.items.get(*k).is_none_or(|i| i.power == 0 && i.work == 0.0) && hid.as_ref().is_none_or(|(b, _)| b != *k))
        .map(|(k, n)| (k.clone(), *n)).collect();
    // A padded satchel keeps its dearest goods from a robber as a false bottom does from a thief,
    // unless they find it (its `wear` the chance): Roadman George sought one for his star iron (session 661).
    let found = pack.keys().filter_map(|k| content.items.get(k)).any(|d| d.hides > 0 && rng.gen_bool(d.wear.clamp(0.0, 1.0) as f64));
    let goods: Bag = if found { pack } else { actions::exposed(&pack, content).into_iter().filter(|(k, _)| content.items.get(k).is_none_or(|d| d.hides == 0)).collect() };
    let mut got = content.fit(&world.characters[winner].inventory, &goods).unwrap_or_default();
    for (k, n) in &got {
        bag_take(&mut world.characters.get_mut(victim).unwrap().inventory, k, *n);
        bag_add(&mut world.characters.get_mut(winner).unwrap().inventory, k, *n);
    }
    let v = world.characters.get_mut(victim).unwrap();
    let coins = v.coins.saturating_sub(hid.as_ref().map_or(0, |(_, d)| d.belt));
    v.coins -= coins;
    let hidden = match &hid {
        Some((b, _)) if v.coins > 0 => format!(", but not the {} coins in the {} under their shirt", v.coins, content.item_name(b)),
        _ => String::new(),
    };
    world.characters.get_mut(winner).unwrap().coins += coins;
    bag_add(&mut got, COINS, coins);
    let text = if got.is_empty() { String::new() } else { format!(" and is robbed of {}{hidden}", actions::bag_text_coins(content, &got)) };
    (text, got)
}

/// What a creature that wins takes from someone beaten: a hold's minions goods they can
/// carry, a plunderer a quarter of the purse (at most 100), a seeker the thing it seeks.
fn plunder(world: &mut World, content: &Content, mid: u64, victim: &str, log: &mut Log) {
    let Some(m) = world.creatures.iter().find(|m| m.id == mid).cloned() else { return };
    let Some(def) = content.wild.get(&m.kind).filter(|_| m.faction.is_none()) else { return };
    let me = world.char_name(victim);
    if def.bounty && crate::creatures::quarry(world, content, &m).as_deref() == Some(victim) {
        let total = actions::bounty_on(world, victim);
        let mut told: Vec<String> = world.bounties.iter().filter(|b| b.target == victim).map(|b| b.by.clone()).collect();
        told.push(victim.to_string());
        // Taken before the death, so the price is not paid back to those who set it.
        world.bounties.retain(|b| b.target != victim);
        actions::hurt(world, content, victim, 1000.0, &a(&def.name), log);
        world.creatures.retain(|x| x.id != mid);
        let told: Vec<&str> = told.iter().map(|s| s.as_str()).collect();
        log.push(world.tick, "bounty", Some(&m.place), &told, format!("The {} takes {me}'s head and leaves the valley with the {total} coins on it.", def.name));
        return;
    }
    let took = if def.plunders { (world.characters[victim].coins / 4).min(100) } else { 0 };
    if took > 0 {
        world.characters.get_mut(victim).unwrap().coins -= took;
        bag_add(&mut world.creatures.iter_mut().find(|x| x.id == mid).unwrap().carrying, COINS, took);
        log.push_data(world.tick, "theft", Some(&m.place), &[victim], format!("The {} cuts {took} coins from {me}'s purse and keeps them.", def.name), serde_json::json!({"taken": true}));
    }
    if let Some(item) = def.seeks.as_ref().filter(|i| world.characters[victim].inventory.contains_key(*i)) {
        bag_take(&mut world.characters.get_mut(victim).unwrap().inventory, item, 1);
        bag_add(&mut world.creatures.iter_mut().find(|x| x.id == mid).unwrap().carrying, item, 1);
        log.push_data(world.tick, "theft", Some(&m.place), &[victim], format!("The {} tears {} from {me}'s hands and keeps it.", def.name, content.item_name(item)), serde_json::json!({"taken": true}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter(side: usize, hp: f32, hit: i32, ac: i32, dice: (u32, u32), bonus: i32) -> Fighter {
        Fighter { id: format!("f{side}{hit}"), name: "x".into(), side, hp, max: 100.0, hit, ac, dice, bonus, crit: 0, out: Out::Standing, person: true, say: false, turned: false, flee: 0.5, stands: false, mercy: "rob".into(), venom: 0, venom_power: 1.0, grave: false, drain: 0.0, undead: false, hallowed: false, blesses: false, beast: false, baned: false, troll: false, steeled: false, ranged: false, reach: false, pierce: 0, hews: false, armor: 0, shield: 0, other: None, bola: false, gear: vec![], stance: String::new(), speed: 5, weapon: Mods::new(), mods: Mods::new(), dots: vec![], numbed: false, blocked: false }
    }

    #[test]
    fn combat_interruption_preserves_only_elapsed_work_practice() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let def = crate::content::load_world_def(&dir, &content).unwrap();
        for out in [Out::Fled, Out::Down] {
            for (action, skill) in [
                (actions::Action::Gather { item: "wood".into(), hours: 6, at: None }, "woodcutting"),
                (actions::Action::Craft { recipe: "saw_planks".into(), times: 3 }, "carpentry"),
            ] {
                let mut world = World::from_def(&def, &content);
                world.tick = 21;
                let c = world.characters.get_mut("edda").unwrap();
                c.place = "greenwood".into();
                c.inventory = Bag::from([("wood".into(), 20)]);
                let mut log = Log::default();
                actions::begin(&mut world, &content, "edda", action, "", &mut log).unwrap();
                world.tick += 1;
                let mut worker = person(&world.characters["edda"], &content, 0, "steady", "spare");
                worker.out = out;
                let opponent = person(&world.characters["wren"], &content, 1, "steady", "spare");
                let fight = Fight::new(vec![worker, opponent]);
                settle(&mut world, &content, &fight, "greenwood", "", &mut log);
                assert_eq!(world.characters["edda"].skills[skill], 1.0);
                assert!(world.characters["edda"].activity.as_ref().is_none_or(|a| a.practice.is_none()));
            }
        }
    }

    // Bug: one fleeing a lost fight was set down at any neighbour, often farther out (session 2416).
    #[test]
    fn one_who_flees_runs_for_home() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut world = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        world.characters.get_mut("edda").unwrap().place = "fields".into();
        let mut runner = person(&world.characters["edda"], &content, 0, "steady", "spare");
        runner.out = Out::Fled;
        let foe = person(&world.characters["wren"], &content, 1, "steady", "spare");
        settle(&mut world, &content, &Fight::new(vec![runner, foe]), "fields", "", &mut Log::default());
        assert_eq!(world.characters["edda"].place, "ashford");
    }

    // Rule: a lich slain wins renown for every people with a hand in the fight, and only them
    // (the user, Oct 30 2026: Nagash's slaying, 200 to each).
    #[test]
    fn a_lich_slain_wins_renown_for_every_people_that_fought_it() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let def = crate::content::load_world_def(&dir, &content).unwrap();
        let mut world = World::from_def(&def, &content);
        world.characters.get_mut("mordekai").unwrap().lich = true;
        let before = world.renown("vel", &content);
        let mut log = Log::default();
        let edda = person(&world.characters["edda"], &content, 0, "steady", "kill");
        let ysolde = person(&world.characters["ysolde"], &content, 0, "steady", "kill");
        let mut lich = person(&world.characters["mordekai"], &content, 1, "steady", "kill");
        lich.out = Out::Down;
        let fight = Fight::new(vec![edda, ysolde, lich]);
        settle(&mut world, &content, &fight, "ashford", "", &mut log);
        assert!(!world.characters["mordekai"].alive);
        assert_eq!(world.factions["ashford"].glory.values().sum::<u32>(), crate::state::LICH_GLORY);
        assert_eq!(world.renown("vel", &content), before + crate::state::LICH_GLORY);
    }

    // Rule: a slain lord's coins go alike to all who stand at its fall, not all to the first
    // (Nick took the Yellow Jack's 152,856 alone though four fought it, w1 session 1415).
    #[test]
    fn a_slain_lords_coins_are_shared_by_who_stood() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let def = crate::content::load_world_def(&dir, &content).unwrap();
        let mut world = World::from_def(&def, &content);
        let place = world.characters["edda"].place.clone();
        let mut lord = Creature::new(777, "warlord", None, &place);
        lord.carrying.insert(COINS.into(), 1000);
        world.creatures.push(lord);
        let (e, y) = (world.characters["edda"].coins, world.characters["ysolde"].coins);
        let mut log = Log::default();
        let edda = person(&world.characters["edda"], &content, 0, "steady", "kill");
        let ysolde = person(&world.characters["ysolde"], &content, 0, "steady", "kill");
        let mut m = creature(&world, &content, &world.creatures.last().unwrap().clone(), 1);
        m.out = Out::Down;
        settle(&mut world, &content, &Fight::new(vec![edda, ysolde, m]), &place, "", &mut log);
        let (ge, gy) = (world.characters["edda"].coins - e, world.characters["ysolde"].coins - y);
        assert!(gy >= 500 && ge >= gy, "edda {ge}, ysolde {gy}");
    }

    // Rule: a bounty hunter that beats its mark takes the head and the price out of the valley;
    // the death must not hand the bounty back to those who set it.
    #[test]
    fn a_bounty_hunter_takes_the_head_and_the_price() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let def = crate::content::load_world_def(&dir, &content).unwrap();
        let mut world = World::from_def(&def, &content);
        world.bounties.push(crate::state::Bounty { target: "edda".into(), by: "ysolde".into(), coins: crate::creatures::HUNTED });
        let purse = world.characters["ysolde"].coins;
        let place = world.characters["edda"].place.clone();
        world.creatures.push(Creature::new(777, "bounty_hunter", None, &place));
        let mut log = Log::default();
        let mut edda = person(&world.characters["edda"], &content, 0, "steady", "rob");
        edda.out = Out::Down;
        let hunter = creature(&world, &content, &world.creatures.last().unwrap().clone(), 1);
        settle(&mut world, &content, &Fight::new(vec![edda, hunter]), &place, "", &mut log);
        assert!(!world.characters["edda"].alive);
        assert_eq!((world.characters["ysolde"].coins, world.bounties.len()), (purse, 0));
        assert!(!world.creatures.iter().any(|m| m.id == 777));
    }

    // Bug: a head that kept killing bounty hunters drew one after another forever (Rufus, ~40, w1 session 1262);
    // a slain hunter now costs the price a quarter.
    #[test]
    fn a_slain_bounty_hunter_costs_the_price_a_quarter() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let def = crate::content::load_world_def(&dir, &content).unwrap();
        let mut world = World::from_def(&def, &content);
        world.bounties.push(crate::state::Bounty { target: "edda".into(), by: "ysolde".into(), coins: 4000 });
        let place = world.characters["edda"].place.clone();
        world.creatures.push(Creature::new(777, "bounty_hunter", None, &place));
        let mut log = Log::default();
        let edda = person(&world.characters["edda"], &content, 0, "steady", "rob");
        let mut hunter = creature(&world, &content, &world.creatures.last().unwrap().clone(), 1);
        hunter.out = Out::Down;
        settle(&mut world, &content, &Fight::new(vec![edda, hunter]), &place, "", &mut log);
        assert_eq!(actions::bounty_on(&world, "edda"), 3000);
    }

    // Rule: a blow from hiding lands on a sleeper before anyone acts, and a poisoned blade
    // adds to the blows that land until its doses are spent.
    #[test]
    fn surprise_and_venom() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        let mut f = Fight::new(vec![fighter(0, 100.0, 0, 10, (1, 4), 0), fighter(1, 100.0, 0, 30, (1, 4), 0)]);
        f.surprise(0, 1, 2, true, 0, &mut rng);
        assert!(f.fighters[1].hp < 100.0);
        assert_eq!(f.blows.len(), 1);
        let mut f = Fight::new(vec![Fighter { venom: 2, ..fighter(0, 100.0, 50, 10, (1, 1), 0) }, fighter(1, 100.0, 0, 10, (1, 1), 0)]);
        assert!(f.venom(0, 1, 1, &mut rng) >= 1);
        f.venom(0, 1, 1, &mut rng);
        assert_eq!(f.fighters[0].venom, 0);
        assert_eq!(f.venom(0, 1, 1, &mut rng), 0);
        // Rule: gravebane bites only the dead, and a living foe leaves it unspent.
        let mut f = Fight::new(vec![Fighter { venom: 1, grave: true, ..fighter(0, 100.0, 50, 10, (1, 1), 0) }, fighter(1, 100.0, 0, 10, (1, 1), 0), Fighter { undead: true, ..fighter(1, 100.0, 0, 10, (1, 1), 0) }]);
        assert_eq!(f.venom(0, 1, 1, &mut rng), 0);
        assert!(f.venom(0, 2, 1, &mut rng) >= 2);
        assert_eq!(f.fighters[0].venom, 0);
    }

    // Rule: a blow from hiding now and then strikes true and fells a whole foe at once, more often
    // with more stealth (the user, Nov 2 2026); a d4 alone never would.
    #[test]
    fn a_blow_from_hiding_may_strike_true() {
        let felled = |extra: u32| {
            let mut rng = rand::rngs::StdRng::seed_from_u64(9);
            (0..2000).filter(|_| {
                let mut f = Fight::new(vec![fighter(0, 100.0, 0, 10, (1, 4), 0), fighter(1, 140.0, 0, 10, (1, 4), 0)]);
                f.surprise(0, 1, extra, true, 0, &mut rng);
                f.fighters[1].out == Out::Down
            }).count() as f32 / 2000.0
        };
        // At most 6d6 and a d4: only a true strike fells 140 health.
        let (novice, master) = (felled(actions::sneak_dice(10)), felled(actions::sneak_dice(50)));
        assert!((0.07..0.13).contains(&novice), "novice {novice}");
        assert!(master > 0.2 && master < 0.35, "master {master}");
    }

    // Rule: a bola thrown as the fight opens tangles the foe likeliest to run, who then gets away
    // a third as often; with no bola nobody's chance changes.
    #[test]
    fn a_bola_tangles_the_likeliest_runner() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        let slow = fighter(1, 100.0, 0, 10, (1, 1), 0);
        let runner = Fighter { flee: 0.9, ..slow.clone() };
        let mut f = Fight::new(vec![Fighter { bola: true, ..fighter(0, 100.0, 50, 10, (1, 1), 0) }, slow, runner]);
        f.bolas(&mut rng);
        assert!((f.fighters[2].flee - 0.3).abs() < 1e-9 && f.fighters[1].flee == 0.5);
        let mut f = Fight::new(vec![fighter(0, 100.0, 50, 10, (1, 1), 0), fighter(1, 100.0, 0, 10, (1, 1), 0)]);
        f.bolas(&mut rng);
        assert_eq!(f.fighters[1].flee, 0.5);
    }

    // Rule: one who stands (a lich at his people's home, the user's wish) neither runs nor yields:
    // Nagash got away from Ashford's sellswords like anyone (w1, Oct 30 2026).
    #[test]
    fn one_who_stands_neither_runs_nor_yields() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        let mut f = Fight::new(vec![fighter(0, 100.0, 0, 10, (1, 1), 0), Fighter { stands: true, flee: 1.0, ..fighter(1, 100.0, 0, 10, (1, 1), 0) }]);
        f.choose(1, "flee", &mut rng);
        f.choose(1, "yield", &mut rng);
        assert_eq!(f.fighters[1].out, Out::Standing);
    }

    #[test]
    #[ignore]
    fn calibrate() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let mk = |lvl: u32, gear: &[&str]| {
            let mut c = w.characters.values().next().unwrap().clone();
            c.inventory.clear();
            c.skills.clear();
            c.name = format!("L{lvl} {}", gear.join("+"));
            c.id = c.name.clone();
            c.health = 100.0;
            c.skills.insert("blades".into(), (lvl * lvl) as f32);
            for g in gear {
                c.inventory.insert(g.to_string(), 1);
            }
            c
        };
        // Levels 50-77 are where w1's fighters stood in Nov 2026.
        let people = [mk(7, &[]), mk(10, &["sword"]), mk(14, &["sword", "leather_armor"]), mk(17, &["sword", "mail", "whetstone"]), mk(24, &["kings_blade", "mail", "shield"]), mk(50, &["sword", "mail"]), mk(70, &["longsword", "mail", "shield"])];
        for a in &people {
            for b in &people {
                let p = chance(&[person(a, &content, 0, "steady", ""), person(b, &content, 1, "steady", "")]);
                print!("{:>5.2}", p);
            }
            // How many rounds a fight with one's equal lasts, run to the end.
            let mut rng = rand::rngs::StdRng::seed_from_u64(1);
            let rounds: u32 = (0..200).map(|_| {
                let mut f = Fight::new(vec![person(a, &content, 0, "steady", ""), person(a, &content, 1, "steady", "")]);
                f.run(&mut rng);
                f.round
            }).sum();
            println!("   {} (old strength {}), {:.1} rounds with an equal", a.name, actions::strength(a, &content), rounds as f32 / 200.0);
        }
        // Each weapon skill's style at level 50 against a guard of 15: how often it lands, and its harm's spread.
        let mut rng = rand::rngs::StdRng::seed_from_u64(2);
        for k in ["sword", "hand_axe", "iron_spear", "longbow", "javelins"] {
            let mut c = mk(50, &[k]);
            c.skills = [(content.items[k].arm.clone(), 2500.0)].into();
            let a = person(&c, &content, 0, "steady", "").blow(false, false);
            let blows: Vec<i32> = (0..10000).map(|_| {
                let roll = rng.gen_range(1..=20);
                let telling = roll + a.crit as i32 >= 20;
                if !telling && (roll == 1 || roll + a.hit < 15) { return 0 }
                (0..a.dice.0 * if telling { 2 } else { 1 }).map(|_| rng.gen_range(1..=a.dice.1) as i32).sum::<i32>() + a.bonus
            }).collect();
            let hits: Vec<f32> = blows.iter().filter(|b| **b > 0).map(|b| *b as f32).collect();
            let mean = hits.iter().sum::<f32>() / hits.len() as f32;
            let sd = (hits.iter().map(|h| (h - mean).powi(2)).sum::<f32>() / hits.len() as f32).sqrt();
            println!("{k:>12} ({}): lands {:.0}%, {}d{}+{}, harm {mean:.0} ± {sd:.0}, best {}", content.items[k].arm, hits.len() as f32 / 100.0, a.dice.0, a.dice.1, a.bonus, hits.iter().cloned().fold(0.0, f32::max));
        }
        let beast = |kind: &str, n: usize| -> Vec<Fighter> {
            (0..n).map(|i| creature(&w, &content, &Creature::new(i as u64, kind, None, ""), 1)).collect()
        };
        for (k, n) in [("goblin", 1), ("wolf", 1), ("bear", 1), ("highwayman", 1), ("troll", 1), ("ashen", 1), ("giant", 1), ("barrow_king", 1), ("skeleton", 3)] {
            let row: Vec<String> = people.iter().map(|a| format!("{:>5.2}", chance(&[vec![person(a, &content, 0, "steady", "")], beast(k, n)].concat()))).collect();
            println!("{} vs {n} {k}", row.join(""));
        }
    }

    // Rule: bows and pots strike alone in the opening round, and a blade reaches an archer
    // only once no friend of theirs stands in front.
    #[test]
    fn archers_shoot_first_from_behind_the_line() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(5);
        for _ in 0..50 {
            let front = Fighter { id: "front".into(), ..fighter(0, 100.0, 5, 12, (2, 6), 3) };
            let archer = Fighter { id: "archer".into(), ranged: true, ..fighter(0, 100.0, 5, 12, (2, 6), 3) };
            let foe = Fighter { id: "foe".into(), ..fighter(1, 100.0, 5, 12, (2, 6), 3) };
            let mut f = Fight::new(vec![front, archer, foe]);
            f.run(&mut rng);
            let mut front_down = false;
            for b in &f.blows {
                let (round, a, t) = (b[0].as_u64().unwrap(), b[1].as_u64().unwrap() as usize, b[2].as_u64().unwrap() as usize);
                if round == 1 {
                    assert_eq!(a, 1, "only the archer strikes in the opening round");
                }
                if a == 2 && t == 1 {
                    assert!(front_down, "the foe reached the archer past a standing friend");
                }
                front_down |= t == 0 && f.blows.iter().take_while(|x| *x != b).filter(|x| x[2] == 0).map(|x| x[4].as_i64().unwrap()).sum::<i64>() + b[4].as_i64().unwrap() >= 100;
            }
        }
    }

    // Rule: ratsbane turns a beast as salt turns the dead (the Rat King beat five people at the
    // fields in session 424), and a ratting dog is picked before bait so the bait is not spent.
    #[test]
    fn ratsbane_turns_the_rat_king() {
        let me = fighter(0, 100.0, 3, 11, (2, 8), 4);
        let king = vec![Fighter { id: "rk".into(), beast: true, ..fighter(1, 38.0, 10, 17, (1, 8), 11) }];
        let plain = chance(&[vec![me.clone()], king.clone()].concat());
        let baited = chance(&[vec![Fighter { baned: true, ..me }], king].concat());
        assert!(baited > plain + 0.15, "plain {plain}, baited {baited}");
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut c = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content).characters.into_values().next().unwrap();
        c.inventory = Bag::from([("ratsbane".to_string(), 2), ("boarhound".to_string(), 1)]);
        assert_eq!(baned(&c, &content, false).as_deref(), Some("boarhound"));
        // Cold iron turns trolls the same way (a cave troll beat Rufus twice in session 583).
        c.inventory.extend([("troll_nails".to_string(), 4)]);
        assert_eq!(baned(&c, &content, true).as_deref(), Some("troll_nails"));
    }

    // Rule: a money belt the robber does not find keeps its coins and stays worn; found, it goes too.
    #[test]
    fn a_money_belt_keeps_coins_from_a_robber() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut world = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let ids: Vec<String> = world.characters.keys().take(2).cloned().collect();
        let mut kept = [0, 0];
        for seed in 0..40 {
            let v = world.characters.get_mut(&ids[0]).unwrap();
            (v.coins, v.inventory) = (300, Bag::from([("smugglers_girdle".to_string(), 1)]));
            world.characters.get_mut(&ids[1]).unwrap().inventory.clear();
            rob(&mut world, &content, &ids[0], &ids[1], &mut rand::rngs::StdRng::seed_from_u64(seed));
            let v = &world.characters[&ids[0]];
            assert_eq!(v.inventory.contains_key("smugglers_girdle"), v.coins == 250);
            kept[(v.coins == 250) as usize] += 1;
        }
        assert!(kept[0] > 0 && kept[1] > kept[0], "{kept:?}");
    }

    // Rule: rolled gear's powers reach the fight (they live in ItemDef.mods, which nothing else
    // reads): worn armour's health and fire resist, the weapon's fire; a drake's fire is halved
    // and more by a flamewarding coat (the user, Nov 25 2026: items and combat together).
    #[test]
    fn rolled_gear_and_creature_fire_reach_the_fight() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let world = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let mut c = world.characters.values().next().unwrap().clone();
        let mods = |kv: &[(&str, i32)]| kv.iter().map(|(k, v)| (k.to_string(), *v)).collect::<Mods>();
        let mut works = world.works.clone();
        works.insert("mail@901".into(), crate::content::Work { item: "mail".into(), maker: "x".into(), rarity: 1, name: "warded mail".into(), mods: mods(&[("resist_fire", 50), ("hp", 20)]), ..Default::default() });
        works.insert("sword@902".into(), crate::content::Work { item: "sword".into(), maker: "x".into(), rarity: 1, name: "fiery sword".into(), mods: mods(&[("fire", 8)]), ..Default::default() });
        crate::content::know_works(&works);
        c.inventory = Bag::from([("mail@901".to_string(), 1), ("sword@902".to_string(), 1)]);
        c.health = 100.0;
        let f = person(&c, &content, 0, "steady", "");
        let plain = { c.inventory = Bag::from([("mail".to_string(), 1), ("sword".to_string(), 1)]); person(&c, &content, 0, "steady", "") };
        assert_eq!((f.max - plain.max, mod_of(&f.mods, "resist_fire"), mod_of(&f.weapon, "fire")), (20.0, 50, 8));
        let drake = || Fighter { mods: mods(&[("fire", 20)]), ..fighter(1, 100.0, 30, 10, (1, 1), 0) };
        let harm = |me: &Fighter| {
            let mut rng = rand::rngs::StdRng::seed_from_u64(4);
            (0..400).map(|_| {
                let mut x = Fight::new(vec![Fighter { hp: 1000.0, max: 1000.0, ..me.clone() }, drake()]);
                x.strike(1, 0, x.fighters[1].blow(false, false), false, &mut rng);
                1000.0 - x.fighters[0].hp
            }).sum::<f32>()
        };
        let (bare, warded) = (harm(&Fighter { mods: Mods::new(), ..f.clone() }), harm(&f));
        assert!(warded < bare * 0.7, "warded {warded} vs bare {bare}");
    }

    // Bug (Dec 2 2026): a draining blow healed its striker in the engine, and the replay, which
    // knew only the harm, showed their bar and log behind. The row carries what was drained.
    #[test]
    fn a_draining_blow_tells_the_replay_what_it_healed() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        let mut f = Fight::new(vec![Fighter { drain: 0.5, ..fighter(0, 50.0, 100, 10, (1, 6), 10) }, fighter(1, 100.0, 0, 0, (1, 4), 0)]);
        f.strike(0, 1, f.fighters[0].blow(false, false), false, &mut rng);
        let b = f.blows[0].as_array().unwrap();
        assert!(b[4].as_i64().unwrap() > 0);
        assert_eq!(b.len(), 8);
        assert_eq!(b[7].as_f64().unwrap() as f32, f.fighters[0].hp - 50.0);
    }

    // Rule: a weaker fighter keeps a real chance (the old single roll gave none past a gap of 20),
    // and the same seed plays the same fight.
    #[test]
    fn the_weak_keep_a_chance_and_seeds_repeat() {
        // Combat 14 with a sword against 17 with mail: strength 46 against 58.
        let weak = fighter(0, 100.0, 4, 10, (2, 12), 7);
        let strong = fighter(1, 100.0, 5, 13, (2, 12), 10);
        let p = chance(&[weak.clone(), strong.clone()]);
        assert!(p > 0.12 && p < 0.4, "weak won {p}");
        let play = |seed| {
            let mut f = Fight::new(vec![weak.clone(), strong.clone()]);
            f.run(&mut rand::rngs::StdRng::seed_from_u64(seed));
            f.blows
        };
        assert_eq!(play(3), play(3));
    }
}
