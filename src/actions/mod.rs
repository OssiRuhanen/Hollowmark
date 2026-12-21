//! Generic verbs: what a character can do here and now, validation of a
//! proposed action, and its effects. Model output is untrusted; everything is
//! checked here before it touches the world.

use crate::content::{Bag, Content, RecipeDef};
use crate::events::Log;
use crate::mood::feel;
use crate::state::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};


mod politics;
mod person;
mod goods;
mod blockers;
mod choices;
mod resolve;
mod begin;
mod deeds;
mod war;
mod happenings;
mod blood;
mod caravan;
mod crime;
mod works;
mod options;
mod spying;
mod orders;
#[cfg(test)]
mod tests;

pub use politics::*;
pub use person::*;
pub use goods::*;
pub use blockers::*;
pub use choices::*;
pub use resolve::*;
pub use begin::*;
pub use deeds::*;
pub use war::*;
pub use happenings::*;
pub use blood::*;
pub use caravan::*;
pub use crime::*;
pub use works::*;
pub use options::*;
pub use spying::*;
pub use orders::*;

fn one() -> u32 {
    1
}
fn two() -> u32 {
    2
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "verb", rename_all = "snake_case")]
pub enum Action {
    Move { to: String, #[serde(default, skip_serializing_if = "Bag::is_empty")] carry: Bag },
    /// `at` is the building a resource comes from (a farm, a coppice); none for the land's own.
    Gather { item: String, #[serde(default = "two")] hours: u32, #[serde(default, skip_serializing_if = "Option::is_none")] at: Option<u64> },
    Craft { recipe: String, #[serde(default = "one")] times: u32 },
    Build { building: String, #[serde(default, skip_serializing_if = "String::is_empty")] owner: String },
    Upgrade { building: u64 },
    Work { site: u64, #[serde(default = "two")] hours: u32 },
    /// Laying a foundation with nothing of its cost at hand: an activity only, materials come by working on it.
    Supply { site: u64 },
    Demolish { building: u64 },
    Talk { to: String, #[serde(default)] about: String },
    /// Teach someone here a skill one knows better.
    Teach { to: String, skill: String },
    Give { to: String, items: Bag },
    Offer { to: String, give: Bag, want: Bag, #[serde(default)] pay_later_hours: u32 },
    /// Coins handed now to someone here, `back` owed within `hours`.
    Lend { to: String, coins: u32, back: u32, #[serde(default)] hours: u32 },
    /// Coins to one of another people to be one's eyes among them (state::PAID_HOURS).
    Bribe { to: String, coins: u32 },
    /// Goods from another people's store on one's word, for one they trust (CREDIT_HOURS).
    Credit { #[serde(default)] people: String, items: Bag },
    /// A broken debt owed one sold to the counting house standing here, for half its worth.
    SellDebt { debt: u64 },
    Deposit { items: Bag },
    Withdraw { items: Bag },
    /// Trade with the caravan while it is here.
    Sell { items: Bag },
    /// From the caravan, or from someone's stall here.
    Buy { items: Bag, #[serde(default)] from: String },
    /// Cry prices on goods one carries: anyone where one stands may buy them at once (0 takes a price off).
    Hawk { prices: Bag },
    /// Sell and buy at the market of a people's home, in one deed (regions).
    Market { #[serde(default)] sell: Bag, #[serde(default)] buy: Bag },
    /// Set goods out on one's own stall here, price them, or take them back.
    Stall { #[serde(default)] put: Bag, #[serde(default)] prices: Bag, #[serde(default)] take: Bag, #[serde(default)] name: String },
    /// Win a wild beast here over with bait: a creature target ("creature:<id>").
    Tame { target: String },
    /// Put goods or coins away in one's home, or take them out.
    Stash { #[serde(default)] put: Bag, #[serde(default)] take: Bag },
    /// `as`: under another's name, spending a counterfeit seal.
    Post { text: String, #[serde(default, rename = "as")] under: String },
    /// Spread word at an inn or crossroads, told there without its source.
    Rumor { text: String },
    /// Read out a carried document that names someone's deed, where people gather.
    Proclaim { item: String },
    /// Go with someone as their company ("" parts).
    Follow { #[serde(default)] target: String },
    /// Raise a band against an enemy, join one, rally it, or leave it.
    Band { #[serde(default)] target: String, #[serde(default)] join: u64, #[serde(default)] rally: bool, #[serde(default)] leave: bool },
    /// Found a faith with its teaching, take one up, or preach one's own.
    Preach { faith: String, #[serde(default)] teaching: String, #[serde(default, deserialize_with = "boon_name")] gift: String },
    /// Take sanctuary in a church here: none may seize one there, and who lays hands on one breaks the peace.
    Sanctuary,
    /// Give coins to the offering box of the church here, consecrating it to one's faith if it is one's people's and free.
    Offering { #[serde(default)] coins: u32 },
    /// An hour's hands against the fire burning here (2 water carried make it count twice).
    Douse,
    /// Set fire to the enemy home here with a firepot carried, unseen or caught at it.
    Arson,
    /// Go masked (a mummer's mask or visor) under another name and people; no name takes it off.
    Disguise { #[serde(default)] name: String, #[serde(default)] people: String },
    /// Free one held in the gaol here: by paying their bail, or (bail false) breaking them out with lockpicks.
    Free { who: String, #[serde(default)] bail: bool },
    /// Seize a thief one has worked out: take back what they still carry, and hold them where a gaol stands.
    Arrest { who: String },
    /// Answer one's people's alarm: learn whom a fellow named for a theft from us, and go seize them.
    Alarm { thief: String },
    /// Fly a message by pigeon to someone anywhere in the valley.
    Send { to: String, text: String, #[serde(default, rename = "as")] under: String },
    /// Order goods for pay held now: from a maker by id, or on the board here for anyone.
    /// With store, for one's people's store at its home, paid from its treasury.
    Order { item: String, #[serde(default = "one")] count: u32, pay: u32, #[serde(default)] maker: String, #[serde(default)] store: bool },
    /// Hand over the goods of an order and take its pay.
    Deliver { order: u64 },
    /// Call off one's own order; its pay comes back.
    Unorder { order: u64 },
    Attack { target: String, #[serde(default)] stance: String, #[serde(default)] mercy: String, #[serde(default, skip_serializing_if = "String::is_empty")] spell: String },
    /// Call out the one one is furious with to a fair fight before all here, to yield (mood::call_out).
    CallOut { #[serde(default)] target: String },
    /// Strike at someone here from hiding: unseen, the first blow lands before they can act.
    Backstab { target: String, #[serde(default)] mercy: String },
    /// Smear a poison on one's weapon: the next blows that land carry it.
    Coat { #[serde(default)] item: String },
    /// Raid the enemy store here, or, by dark from a road away, the one `on` names.
    Raid { #[serde(default)] want: Bag, #[serde(default, skip_serializing_if = "String::is_empty")] on: String },
    /// Fall on another people's wagon on the road here: its purse to the company, its goods to the road.
    Waylay { wagon: String },
    /// Take a handful from someone or a stockpile here, hoping nobody sees.
    Steal { from: String, items: Bag },
    /// Slip a dose of poison (or a sleeping draught) into the food of someone here.
    Poison { target: String, #[serde(default)] item: String },
    /// Bind someone here asleep or senseless, or take the fetters off someone.
    Fetter { target: String },
    /// Burn a thief's mark on someone here asleep or senseless: known as a thief for a week, guilty or not.
    Brand { target: String },
    /// Try to break someone's fever (or your own) with a healing item, dress wounds, or wake a sleeper with salts.
    Tend { who: String, #[serde(default)] wake: bool },
    /// Call a fallen one's spirit back at home.
    Recall { who: String },
    /// Lay coins on the altar toward raising someone asked back.
    Pray { who: String, coins: u32 },
    /// Answer a grievance over one's own theft: hand back what one still holds of it, and coins.
    Amends { #[serde(default)] people: String, #[serde(default)] coins: u32 },
    /// Set coins from one's purse on someone's head, for whoever kills them in a fight.
    Bounty { target: String, coins: u32 },
    /// Forswear one's people and join the people whose home this is.
    Defect { to: String, #[serde(default)] oath: String },
    /// `kind` picks which minions (bone knights to raid, skeletons to gather); empty: any.
    Command { order: String, #[serde(default)] place: String, #[serde(default)] item: String, #[serde(default)] count: u32, #[serde(default, skip_serializing_if = "String::is_empty")] kind: String },
    Rest { #[serde(default = "one")] hours: u32 },
    /// Sleep for `hours`, or with 0 until rested; where one lies down sets how well.
    Sleep { #[serde(default)] hours: u32 },
    Invent { text: String },
    /// A spell at someone anywhere: `text` the thought planted, `about` whom they forget.
    Cast { spell: String, target: String, #[serde(default)] text: String, #[serde(default)] about: String },
    /// `of`: a ballad of someone (performing BALLAD+) that sways what the valley thinks of them; `mock` to shame.
    Perform { act: String, #[serde(default, skip_serializing_if = "String::is_empty")] of: String, #[serde(default, skip_serializing_if = "std::ops::Not::not")] mock: bool },
    /// A throw of dice for coins with everyone awake here; loaded dice win more and may be spotted.
    Dice { stake: u32 },
    Explore,
    Investigate,
    /// Pry into someone's affairs (here, at their home here, or dead) for what they know of something.
    Pry { whom: String, #[serde(default)] about: String },
    /// Read someone's tracks where one stands: which way they went from here.
    Track { whom: String },
    /// Spy on another people at their home: their treasury, stores, guards and aims.
    Spy,
    Raze { building: String },
    /// Take what lies on the ground here (all of it when items is empty).
    Pickup { #[serde(default)] items: Bag },
    /// Leave goods on the ground here: a lure, a trap for whoever picks it up.
    Drop { items: Bag },
    /// Bury goods out in the land for a map of the spot, `name` what it promises; dig where a map marks.
    Bury { items: Bag, #[serde(default)] name: String },
    Dig,
    /// A motion for the council's evening vote (see state::Motion).
    Propose { motion: String, #[serde(default)] building: u64, #[serde(default)] to: String, #[serde(default)] coins: u32, #[serde(default)] faction: String, #[serde(default)] why: String, #[serde(default, skip_serializing_if = "String::is_empty")] rule: String, #[serde(default, skip_serializing_if = "is_zero")] wage: u32, #[serde(default, skip_serializing_if = "String::is_empty")] law: String, #[serde(default, skip_serializing_if = "is_zero")] ask: u32, #[serde(default, skip_serializing_if = "Clauses::is_empty")] clauses: Clauses },
    Repair { building: u64, #[serde(default = "two")] hours: u32 },
    /// Mend a broken tool, weapon or armour one carries.
    Mend { item: String },
    /// Break a broken tool, weapon or armour into the parts that mend one.
    Scrap { item: String },
    /// An owner's (or a lone ruler's) terms for a building; a price of 0 takes it off sale.
    Manage { building: u64, #[serde(default)] rule: Option<String>, #[serde(default)] fee: Option<u32>, #[serde(default)] wage: Option<u32>, #[serde(default)] price: Option<u32> },
    Acquire { building: u64 },
    /// The Old Wyrm's own (wyrm.rs): on the wing to any place, circling over a people's home to
    /// fall on its treasury, calling that off, and going home to sleep.
    Fly { to: String },
    Circle { people: String },
    Relent,
    Slumber,
    /// Read the wardens' carving of a seal where one stands, and work the rite that breaks one (wyrm.rs).
    ReadSeal,
    /// `hour`: the hour the worker reads in the riddle, if any; outside it the rite is refused unspent.
    Rite { #[serde(default)] items: Bag, #[serde(default)] words: String, #[serde(default, skip_serializing_if = "Option::is_none")] hour: Option<u64> },
    Tribute { #[serde(default)] coins: u32, #[serde(default)] items: Bag },
    /// Fall on the Old Wyrm in its lair with all who bear what wounds it (wyrm.rs).
    Assail,
}

/// A sermon's gift read loosely: only a new faith takes one, so `false` or goods offered as alms
/// stand for none (Father Cain and Bob sent "gift": false, Ted {"wheat": 4}; 5 sermons failed so in session 1924).
fn boon_name<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match Value::deserialize(d)? { Value::String(s) => s, _ => String::new() })
}

/// One numbered option shown to the model. `template` is the action JSON; the
/// model fills or overrides fields with `args`.
pub struct Choice {
    pub label: String,
    pub template: Value,
    pub args: &'static str,
}

/// Hours awake before hunger or thirst reach 100 for one who carries nothing for it, if fewer
/// than `within`, and what they lack ("food or water"); None if they carry it or have no needs.
pub fn want_in(world: &World, content: &Content, c: &Character, within: f32) -> Option<(f32, String)> {
    // At home what lies in one's home or chest counts: leaving, one packs food and drink from it.
    let own = own_goods(world, c);
    let carries = |f: fn(&crate::content::ItemDef) -> bool| own.keys().any(|k| content.items.get(k).is_some_and(f));
    let short: Vec<(&str, f32)> = [("food", (100.0 - c.hunger) / 2.5, carries(|d| d.hunger > 0)), ("water", (100.0 - c.thirst) / 3.0, carries(|d| d.thirst > 0))]
        .into_iter().filter(|x| !x.2 && x.1 < within).map(|x| (x.0, x.1)).collect();
    if !world.has_needs(c) || short.is_empty() {
        return None;
    }
    Some((short.iter().map(|x| x.1).fold(f32::MAX, f32::min), short.iter().map(|x| x.0).collect::<Vec<_>>().join(" or ")))
}

pub fn travelling(c: &Character) -> bool {
    matches!(c.activity.as_ref().map(|a| &a.action), Some(Action::Move { .. })) || matches!(c.activity.as_ref().map(|a| &a.action), Some(Action::Raid { on, .. }) if !on.is_empty())
}

/// Where one on the road is going, and when they come there.
pub fn bound_for(c: &Character) -> Option<(&str, u64)> {
    c.activity.as_ref().and_then(|a| match &a.action {
        Action::Move { to, .. } => Some((to.as_str(), a.ends)),
        _ => None,
    })
}

/// Who holds `c` in fetters, while they hold; one wasting with hunger or thirst works free, and
/// so does one whose captor is dead or gone from them.
pub fn fettered_by<'a>(world: &World, c: &'a Character) -> Option<&'a str> {
    c.fettered.as_ref().filter(|(t, by)| *t > world.tick && c.hunger < 85.0 && c.thirst < 85.0 && world.characters.get(by).is_some_and(|b| b.alive && b.place == c.place)).map(|(_, by)| by.as_str())
}

/// Hours one taken captive in a fight stays bound, led wherever the captor goes.
pub const CAPTIVE_HOURS: u64 = 48;

/// Those `cid` holds in fetters where they stand, not already in a gaol.
pub fn captives(world: &World, cid: &str) -> Vec<String> {
    world.characters.values().filter(|o| o.gaoled <= world.tick && fettered_by(world, o) == Some(cid)).map(|o| o.id.clone()).collect()
}

/// A choice's label without its numbers and args: what counts as the same choice failing again.
pub fn choice_head(s: &str) -> String {
    s.split(" (").next().unwrap_or(s).split(" {").next().unwrap_or(s).to_string()
}

pub fn senseless(c: &Character) -> bool {
    c.activity.as_ref().is_some_and(|a| a.label == crate::combat::SENSELESS_LABEL)
}

/// Alive, awake, in their senses and loose: neither in gaol nor in fetters. The one test of being
/// able to act or answer now; filters each written by hand took part of it, and a meeting set a
/// gaoled member walking out to it (Nov 8 2026).
pub fn able(world: &World, c: &Character) -> bool {
    c.alive && !c.asleep && !senseless(c) && c.gaoled <= world.tick && fettered_by(world, c).is_none()
}

/// Hours a stay in sanctuary lasts before one chooses again.
const SANCTUARY_HOURS: u64 = 4;

/// What a hurt one's people pays one of another people who bears them into an infirmary.
pub const RESCUE_PAY: u32 = 30;

/// Performing a ballad of someone wants.
const BALLAD: u32 = 30;

/// Sheltering in a church: guards and holds pass one by, none may seize one, and an attack breaks the peace.
pub fn in_sanctuary(c: &Character) -> bool {
    c.activity.as_ref().is_some_and(|a| matches!(a.action, Action::Sanctuary))
}

/// A church at a place, for sermons that convert and for sanctuary.
fn church(world: &World, content: &Content, place: &str) -> Option<u64> {
    world.places[place].buildings.iter().find(|b| content.buildings.get(&b.kind).is_some_and(|d| d.station.as_deref() == Some("church"))).map(|b| b.id)
}

/// The faith the church here is consecrated to while any keep it; "" when it is open to all.
fn church_faith<'a>(world: &'a World, content: &Content, place: &str) -> &'a str {
    church(world, content, place).and_then(|id| world.places[place].buildings.iter().find(|b| b.id == id)).map(|b| b.faith.as_str())
        .filter(|f| !f.is_empty() && world.characters.values().any(|o| o.alive && o.faith == *f)).unwrap_or("")
}

/// Coins from a church's offering box that feed one hungry hearer of its faith's sermon.
const ALMS: u32 = 4;

/// Conviction a believer loses seeing a priest of their faith caught.
const SCANDAL: f32 = 15.0;

/// A priest of a faith caught this hour (stealing, poisoning, branded, out of gaol): believers there
/// who see it lose conviction, and it becomes a legend of the faith (Ossi, Nov 29 2026).
pub fn scandals(world: &mut World, log: &mut Log) {
    let tick = world.tick;
    let caught: Vec<(String, String, String)> = world.characters.values()
        .filter(|c| c.alive && c.caught == tick && world.faiths.get(&c.faith).is_some_and(|f| f.prophet == c.id || skill_level(c, "devotion") >= 10))
        .map(|c| (c.id.clone(), c.faith.clone(), c.place.clone())).collect();
    for (cid, faith, here) in caught {
        let me = world.char_name(&cid);
        let mut seen = 0;
        for o in world.characters.values_mut().filter(|o| o.alive && !o.asleep && o.place == here && o.faith == faith && o.id != cid) {
            o.conviction = (o.conviction - SCANDAL).max(0.0);
            seen += 1;
        }
        crate::state::legend(world, &faith, format!("Scandal: {me}, its priest, was caught a thief at {} ({})", world.place_name(&here), clock(tick)));
        log.push(tick, "scandal", Some(&here), &[&cid], format!("Scandal: {me}, a priest of {faith}, is caught a thief at {}; {seen} of its believers there see it and their faith is shaken.", world.place_name(&here)));
    }
}

/// A faith already preached whose name is this one's, or holds it or is held in it ("The Quiet",
/// "The Silent One" and "The Silent One's Quiet" were three faiths of four believers, w1 Oct 26).
fn same_faith(world: &World, name: &str) -> Option<String> {
    let key = crate::state::faith_key;
    let k = key(name);
    let within = |a: &str, b: &str| a.split(' ').all(|w| b.split(' ').any(|v| v == w));
    world.faiths.keys().find(|f| key(f) == k).or_else(|| world.faiths.keys().find(|f| { let x = key(f); x.len() >= 4 && k.len() >= 4 && (within(&k, &x) || within(&x, &k)) })).cloned()
}

/// How far a performance, ballad or sermon here carries: a great hall or cathedral's pull, or 1.
fn sway(world: &World, content: &Content, place: &str) -> f64 {
    world.places[place].buildings.iter().filter_map(|b| content.buildings.get(&b.kind)).map(|d| d.sway as f64).fold(1.0, f64::max)
}

/// The strongest ballad sheet one carries, and how much further it carries a ballad.
fn broadside(c: &Character, content: &Content) -> Option<(String, u32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k).filter(|d| d.ballad > 0).map(|d| (k.clone(), d.ballad))).max_by_key(|b| b.1)
}

/// The chance a sermon in a church wins over one who hears it: the preacher's devotion against
/// the listener's wits (investigation), and their trust in the preacher.
fn conversion_odds(preacher: &Character, o: &Character) -> f64 {
    let trust = o.mind.relations.get(&preacher.id).map_or(0, |r| r.trust);
    (0.1 + 0.03 * skill_level(preacher, "devotion") as f64 - 0.03 * skill_level(o, "investigation") as f64 + 0.03 * trust as f64).clamp(0.02, 0.6)
}

/// The longest-holding bonds one carries, and their hours.
fn binds(c: &Character, content: &Content) -> Option<(String, u64)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k).filter(|d| d.binds > 0).map(|d| (k.clone(), d.binds))).max_by_key(|b| b.1)
}

/// Is `fid` the people of `c`, sworn by its creed never to steal from each other or their own store?
pub fn sworn(content: &Content, c: &Character, fid: &str) -> bool {
    fid == c.faction && content.creeds.get(fid).is_some_and(|d| d.no_theft_within)
}

/// The pass `c` holds from people `by` now, if any: their own or their whole people's.
pub fn pass_of<'a>(world: &'a World, c: &Character, by: &str) -> Option<&'a crate::state::Pass> {
    world.passes.iter().find(|p| p.by == by && holds(world, c, p))
}

/// Whether `c` holds pass `p` now.
pub fn holds(world: &World, c: &Character, p: &crate::state::Pass) -> bool {
    c.faction != p.by && (p.to == c.id || p.to == c.faction) && (p.ends == 0 || world.tick < p.ends)
}

/// Whether pass `p` is `c`'s to take up: theirs, or work posted to anyone not of or at war with its giver.
pub fn offered(world: &World, c: &Character, p: &crate::state::Pass) -> bool {
    holds(world, c, p) || (p.to.is_empty() && p.ends == 0 && c.faction != p.by && !world.is_hostile(&c.faction, &p.by))
}

/// A commission `c` may work on the land they stand on, as `pick` wants: work a people's pass asks of them.
pub fn commission<'a>(world: &'a World, c: &Character, pick: impl Fn(&crate::state::Pass) -> bool) -> Option<&'a crate::state::Pass> {
    world.passes.iter().find(|p| (!p.build.is_empty() || !p.craft.is_empty()) && offered(world, c, p) && land_of(world, &c.place, &p.by) && pick(p))
}

/// One takes up a commission by starting its work: an open one becomes theirs.
fn take_up(world: &mut World, cid: &str, id: u64) {
    if let Some(p) = world.passes.iter_mut().find(|p| p.id == id && p.to.is_empty()) {
        p.to = cid.to_string();
    }
}

/// A craft commission is made in its host's name: their stations and store, as one of them would
/// (`home_purse` likewise lends the home's coins). Its goods go to the host when made.
fn as_guest<T>(world: &mut World, cid: &str, action: &Action, f: impl FnOnce(&mut World) -> T) -> T {
    let c = &world.characters[cid];
    let Action::Craft { recipe, .. } = action else { return f(world) };
    let Some((id, host)) = commission(world, c, |p| p.craft == *recipe && p.done < p.count).map(|p| (p.id, p.by.clone())) else { return f(world) };
    take_up(world, cid, id);
    let x = world.characters.get_mut(cid).unwrap();
    let (own, chest) = (std::mem::replace(&mut x.faction, host), std::mem::take(&mut x.chest));
    let out = f(world);
    let x = world.characters.get_mut(cid).unwrap();
    (x.faction, x.chest) = (own, chest);
    out
}

/// Goods made under a craft commission go into its host's store, each piece paid from its purse
/// to the maker: what was delivered, said.
fn deliver_commission(world: &mut World, content: &Content, cid: &str, recipe: &str, times: u32, made: &Bag) -> Option<String> {
    let c = &world.characters[cid];
    let i = world.passes.iter().position(|p| p.craft == recipe && p.done < p.count && holds(world, c, p) && land_of(world, &c.place, &p.by))?;
    let p = &mut world.passes[i];
    let n = times.min(p.count - p.done);
    let pay = p.purse * n / (p.count - p.done);
    (p.done, p.purse) = (p.done + n, p.purse - pay);
    let (by, finished) = (p.by.clone(), p.done >= p.count);
    if finished {
        p.ends = world.tick + PASS_LEAVE;
    }
    let f = world.factions.get_mut(&by)?;
    for (k, v) in made {
        bag_add(&mut f.stockpile, k, *v);
    }
    world.characters.get_mut(cid).unwrap().coins += pay;
    let done = if finished { format!("; the work is done, and their pass holds {PASS_LEAVE}h more") } else { String::new() };
    Some(format!("{} makes {} for {}'s store, paid {pay} coins{done}", world.char_name(cid), content.bag_text(made), world.people_name(&by)))
}

/// One raising a commission works in its people's name: their rules, their store at home.
fn for_host(c: Character, host: &Option<String>) -> Character {
    match host {
        Some(h) => Character { faction: h.clone(), chest: Bag::new(), ..c },
        None => c,
    }
}

/// What a host people's store at home gives toward `needs` here, taken out of it: what it covers.
fn host_draw(world: &mut World, content: &Content, fid: &str, here: &str, needs: &Bag) -> (Bag, Bag) {
    let Some(store) = world.factions.get(fid).filter(|f| f.home == here).map(|f| f.stockpile.clone()) else { return (Bag::new(), Bag::new()) };
    let (give, covered) = cover(content, &unclaimed(world, content, fid, store, needs), needs);
    let f = world.factions.get_mut(fid).unwrap();
    for (k, v) in &give {
        bag_take(&mut f.stockpile, k, *v);
    }
    (give, covered)
}

/// A people's land: its home, or a place it holds or occupies.
pub fn land_of(world: &World, place: &str, fid: &str) -> bool {
    world.factions.get(fid).is_some_and(|f| f.home == place) || world.places.get(place).is_some_and(|p| p.occupier.as_ref().or(p.owner.as_ref()).map(String::as_str) == Some(fid))
}

/// The people whose land `c` stands on whose pass binds `c` and `o`: one of it, the other holding its pass.
pub fn pass_binds(world: &World, c: &Character, o: &Character) -> bool {
    [(c, o), (o, c)].iter().any(|(own, guest)| land_of(world, &c.place, &own.faction) && (pass_of(world, guest, &own.faction).is_some() || (guest.faction != own.faction && world.sheltered(&own.faction, &c.place))))
}

/// One `c` does not rob, poison, bind or strike: a brother of their creed, or one a pass binds them to here.
pub fn spared(world: &World, content: &Content, c: &Character, o: &Character) -> bool {
    sworn(content, c, &o.faction) || pass_binds(world, c, o)
}

/// A people's store, homes and buildings `c` keeps their hands off: their own creed's, or, holding its pass, on its land.
pub fn spared_people(world: &World, content: &Content, c: &Character, fid: &str) -> bool {
    sworn(content, c, fid) || (land_of(world, &c.place, fid) && pass_of(world, c, fid).is_some()) || (c.faction != fid && world.sheltered(fid, &c.place))
}

/// Why a pass bars a deed (an action or an option's template) here, if it does.
fn pass_bars(world: &World, c: &Character, v: &serde_json::Value) -> Option<String> {
    let s = |k: &str| v[k].as_str().unwrap_or("").trim_start_matches('#').to_string();
    let who = |id: &str| world.characters.get(id).filter(|o| pass_binds(world, c, o));
    let people = |fid: &str| Some(fid.to_string()).filter(|f| !f.is_empty() && land_of(world, &c.place, f) && (pass_of(world, c, f).is_some() || (c.faction != *f && world.sheltered(f, &c.place))));
    let building = |id: &str| id.parse::<u64>().ok().and_then(|id| world.places[&c.place].buildings.iter().find(|b| b.id == id));
    let barred = match v["verb"].as_str().unwrap_or("") {
        "attack" | "backstab" | "poison" | "fetter" | "brand" => who(&s("target")).map(|o| o.name.clone()),
        "arrest" => who(&s("who")).map(|o| o.name.clone()),
        "steal" => {
            let from = s("from");
            who(&from).map(|o| o.name.clone()).or_else(|| people(&from).map(|f| world.people_name(&f)))
                .or_else(|| building(&from).and_then(|b| world.characters.get(b.owner.as_deref()?)).filter(|o| pass_binds(world, c, o) || people(&o.faction).is_some()).map(|o| o.name.clone()))
        }
        "raze" => building(&s("building")).and_then(|b| people(b.faction.as_deref()?)).map(|f| world.people_name(&f)),
        "raid" | "arson" if s("on").is_empty() => world.factions.iter().find(|(fid, f)| f.home == c.place && people(fid).is_some()).map(|(fid, _)| world.people_name(fid)),
        _ => None,
    }?;
    if let Some((fid, f)) = world.factions.iter().find(|(fid, f)| f.home == c.place && **fid != c.faction && world.sheltered(fid, &c.place)) {
        return Some(format!("{} have new-founded their town here and none lays hands on them, their folk, store or buildings till Day {}", world.people_name(fid), crate::state::day_of(f.shelter)));
    }
    Some(format!("a pass binds you and {barred} on this land: neither lays hands on the other, their store or home, until it lapses or you are off its land"))
}

/// A thief's name sticks for a week.
pub const THIEF_WEEK: u64 = 7 * 24;
/// Hours a people's store stays shut to one caught or traced robbing their own.
pub const KIN_SHUT: u64 = 14 * 24;

/// One caught or traced robbing their own people (a kinsman's pack or home, or its store) is shut
/// out of its store: in session 1802 about 9 thefts were on kin, the bail stayed in the family and
/// the goods went back, so robbing one's own cost nothing anyone felt. Eating at home goes on.
fn shut_out(world: &mut World, cid: &str, fid: &str) -> bool {
    let tick = world.tick;
    let t = world.characters.get_mut(cid).unwrap();
    let own = !fid.is_empty() && t.faction == fid;
    if own {
        t.barred = t.barred.max(tick + KIN_SHUT);
    }
    own
}

/// When `c` may next try stealing. To the Brotherhood it is a trade, done daily; anyone
/// else needs a week's nerve: in w1 sessions 175-208, 24 of 26 people stole, Liora and Merrin
/// some 60 times each, because the option stood in every prompt.
pub fn steal_again(content: &Content, c: &Character) -> u64 {
    match c.stole {
        0 => 0,
        t if content.creeds.get(&c.faction).is_some_and(|d| d.no_theft_within) => t - hour_of(t) + 24,
        t => t + THIEF_WEEK,
    }
}

/// How often today `c` did what begins with `what`, failures not counted.
/// A believer already moved by a sermon of their faith in the last day: another moves them no more.
fn moved_today(b: &Character, faith: &str, tick: u64) -> bool {
    b.sermon.as_ref().is_some_and(|h| h.faith == faith && tick < h.tick + 24)
}

fn done_today(world: &World, c: &Character, what: &str) -> usize {
    let day_start = world.tick - hour_of(world.tick);
    c.thoughts.iter().filter(|t| t.tick >= day_start && t.action.starts_with(what) && t.failed.is_none()).count()
}

/// A craft attempt named by its recipe, however it was chosen: "craft something else here"
/// lists recipes that change hour to hour, so Aki's weave_linen failed 8 times and Enna's
/// harden_spear 7 through it, never counted as the same attempt (session 387).
pub fn craft_key(action: &str) -> Option<String> {
    let rest = action.strip_prefix("craft ")?;
    let rid = match rest.strip_prefix("something else here").or(rest.strip_prefix("another recipe")) {
        Some(_) => action.split("\"recipe\":\"").nth(1)?.split('"').next()?,
        None => rest.split(':').next()?,
    };
    (!rid.is_empty()).then(|| format!("craft {rid}"))
}

fn wait_hours(t: &Thought) -> u32 {
    t.action.rsplit("\"hours\":").next().and_then(|s| s.trim_end_matches('}').trim().parse().ok()).unwrap_or(1)
}

fn is_wait(t: &Thought) -> bool {
    t.failed.is_none() && t.action.starts_with("wait:")
}

/// Held by a meeting or its company: one does not set off alone, unless hungry or thirsty.
pub fn held(world: &World, c: &Character) -> bool {
    c.held > world.tick && c.hunger < 70.0 && c.thirst < 70.0
}

/// A band called or marching holds its folk, leader too, unless hunger or thirst drives them off:
/// of 27 bands gathered in sessions 1640-1715 the leader broke 30 within hours and members left
/// the day they came (Jack and Aki from Iven's rally against Corvin), and none struck a person.
pub fn band_holds(world: &World, c: &Character) -> Option<String> {
    let b = world.band_of(&c.id).filter(|b| b.rally || world.tick < b.march)?;
    if world.has_needs(c) && (c.hunger >= 60.0 || c.thirst >= 60.0) {
        return None;
    }
    Some(if b.rally { "your band is called together: you stand with it till it gathers".into() } else { format!("your band marches till {}: you stand with it till then", clock(b.march)) })
}

/// One leaves the band they march in, or disbands the one they lead.
pub fn leave_band(world: &mut World, cid: &str, log: &mut Log) -> Result<(), String> {
    let (tick, here, me) = (world.tick, world.characters[cid].place.clone(), world.char_name(cid));
    let mine = world.band_of(cid).map(|b| b.id);
    let Some(id) = mine else { return Err("you are in no band".into()) };
    let i = world.bands.iter().position(|b| b.id == id).unwrap();
    if world.bands[i].leader == cid {
        let b = world.bands.remove(i);
        for m in &b.members {
            let x = world.characters.get_mut(m).unwrap();
            if x.follows == cid {
                x.follows.clear();
            }
        }
        let all: Vec<&str> = std::iter::once(cid).chain(b.members.iter().map(String::as_str)).collect();
        log.push(tick, "band", Some(&here), &all, format!("{me} disbands their band against {}.", world.foe_name(&b.target)));
    } else {
        let lead = world.bands[i].leader.clone();
        world.bands[i].members.retain(|m| m != cid);
        let x = world.characters.get_mut(cid).unwrap();
        if x.follows == lead {
            x.follows.clear();
        }
        log.push(tick, "band", Some(&here), &[cid, &lead], format!("{me} leaves {}'s band.", world.char_name(&lead)));
    }
    Ok(())
}

/// Held to defence: by their player, or by their people's war plan "defend" at war unless on patrol.
pub fn holds_back(world: &World, c: &Character) -> bool {
    c.hold || (!c.patrol && world.factions.get(&c.faction).is_some_and(|f| f.war_plan == "defend" && !f.hostile.is_empty()))
}

/// On patrol: by their own setting, or their people's war plan "attack" at war, unless held to defence.
pub fn on_patrol(world: &World, c: &Character) -> bool {
    !c.hold && (c.patrol || world.factions.get(&c.faction).is_some_and(|f| f.war_plan == "attack" && !f.hostile.is_empty()))
}

/// Fit to patrol: not hungry, thirsty, hurt or tired.
pub fn patrol_fit(world: &World, c: &Character) -> bool {
    !(world.has_needs(c) && (c.hunger >= 60.0 || c.thirst >= 60.0)) && c.health >= 50.0 && c.tired < 18.0
}

/// Where a people's patrol musters before it goes out (a Brotherhood player, Nov 15 2026: each
/// time their folk went alone they died): the place most of it stands at or is bound for, its home
/// first on a tie; the same for all of them, so they come together.
pub fn patrol_muster(world: &World, c: &Character) -> String {
    let home = world.factions.get(&c.faction).map(|f| f.home.as_str()).unwrap_or("");
    let mut count: BTreeMap<&str, usize> = BTreeMap::from([(c.place.as_str(), 1)]);
    for o in world.characters.values().filter(|o| o.id != c.id && o.alive && o.faction == c.faction && on_patrol(world, o)) {
        *count.entry(bound_for(o).map_or(o.place.as_str(), |(to, _)| to)).or_default() += 1;
    }
    count.into_iter().max_by_key(|(p, n)| (*n, *p == home, std::cmp::Reverse(*p))).map(|(p, _)| p.to_string()).unwrap_or_default()
}

/// Standing at one's people's home or on land it holds or occupies.
pub fn own_ground(world: &World, c: &Character) -> bool {
    world.factions.get(&c.faction).is_some_and(|f| f.home == c.place) || world.places.get(&c.place).is_some_and(|p| p.occupier.as_ref().or(p.owner.as_ref()) == Some(&c.faction))
}

/// A deed one held to defence does not do (an action or an option's template): a raid, a waylaying,
/// a burning, a band raised or joined, or a blow at a person off one's own ground; beasts are fair game.
fn strikes_out(v: &serde_json::Value, home: bool) -> bool {
    match v["verb"].as_str().unwrap_or("") {
        "raid" | "waylay" | "raze" | "arson" => true,
        "band" => v["leave"].as_bool() != Some(true),
        "attack" | "backstab" | "poison" => !home && !v["target"].as_str().is_some_and(|t| t.starts_with("creature:")),
        _ => false,
    }
}

fn held_why(world: &World, c: &Character) -> String {
    match c.follows.as_str() {
        "" => format!("you wait here for those you are to meet until {}: work here meanwhile (gather, craft, train, trade)", crate::state::clock(c.held)),
        lead => format!("you are in {}'s company until {}: you set off when they do; work beside them meanwhile", world.char_name(lead), crate::state::clock(c.held)),
    }
}

/// Hours one has waited, whole and idle (not resting a wound), since the tick.
pub fn waited_since(c: &Character, since: u64) -> u32 {
    c.thoughts.iter().filter(|t| t.tick >= since && is_wait(t)).map(wait_hours).sum()
}

/// Hours one has waited since the tick in a row, up to now, with no other deed between.
pub fn waiting_since(c: &Character, since: u64) -> u32 {
    c.thoughts.iter().rev().take_while(|t| t.tick >= since && is_wait(t)).map(wait_hours).sum()
}

/// A delivery stored twice is done, but the day's plan and the whisper's step still said
/// "deposit": 31 refusals in session 714, Beard storing beeswax he had not carried for three
/// days at his whisper's step, Gareth and Aki their "guard loaves" at their plan. Both go;
/// the next choice, or the night, sets new ones. A gift made twice is the same: 39 refusals
/// in sessions 716-720, Gareth giving Malachias his promised 8 cured meat three times.
/// A goal naming the goods goes too: plan and step cleared, Beard stored his silver-edged
/// sword 13 more times in session 729 at his goal "put the finished silver-edged sword into stock".
/// The id is matched as words too: Ted's goal "put my newly acquired greataxe into the Pact's
/// reserve" never matched "valley-steel greataxe", so he stored it 7 more times (session 1560).
/// And by its last word: Jack's goal "freely deposit my songbook" never matched "unfading songbook",
/// Mikey's "supply fresh bread" kept, and "stored it earlier today" led the failures in 6 of
/// sessions 2021-2028.
fn stored_done(world: &mut World, content: &Content, cid: &str, items: &Bag) {
    let names: Vec<String> = items.keys().filter(|k| *k != COINS).flat_map(|k| {
        let name = content.item_name(k).to_lowercase();
        let last = name.rsplit([' ', '-']).next().filter(|w| w.len() >= 4 && *w != name).map(str::to_string);
        [Some(name.clone()), Some(k.replace('_', " ")), last].into_iter().flatten()
    }).collect();
    let c = world.characters.get_mut(cid).unwrap();
    c.mind.goals.retain(|g| !names.iter().any(|n| g.text.to_lowercase().contains(n.as_str())));
    c.mind.plan.clear();
    if let Some(w) = &mut c.whisper {
        w.step.clear();
    }
}

/// Told twice today that what they would store is in already, storing leaves the menu until
/// tomorrow: Will stored his eggs and tried 12 more times in a day, Pete his two ingots 13 (109
/// such failures in sessions 961-972), each told "storing is done, do the next thing".
/// The last 24 hours, not since midnight: Pete stored the same saw and bread at 23:00, 01:00,
/// 17:00, 21:00, 03:00 and 04:00, each pair split by midnight, so it never left (session 2044).
fn stored_twice(world: &World, c: &Character) -> bool {
    let day_start = world.tick.saturating_sub(24);
    c.thoughts.iter().filter(|t| t.tick > day_start && t.failed.as_deref().is_some_and(|f| f.contains("stored it earlier today"))).count() >= 2
}

/// What failed three times today leaves the menu until tomorrow.
fn struck(world: &World, c: &Character, key: &str) -> bool {
    let day_start = world.tick - hour_of(world.tick);
    c.thoughts.iter().filter(|t| t.tick >= day_start && t.failed.is_some() && craft_key(&t.action).as_deref() == Some(key)).count() >= 3
}

// Talking again within a few hours mostly repeats itself (seen in session 1).
fn talked_lately(world: &World, c: &Character, o: &Character) -> bool {
    talk_again(world, c, o).is_some()
}

/// The hour `c` and `o` may talk again, if not yet.
fn talk_again(world: &World, c: &Character, o: &Character) -> Option<u64> {
    let last = c.mind.last_talk.get(&o.id).max(o.mind.last_talk.get(&c.id))?;
    (world.tick < last + 4).then(|| last + 4)
}

/// Hours one who turned down an offer hears no other from the same person: Hester offered
/// Corvin Slate plank 12 hours running, Merrin asked Ysolde 9 times (session 345, 144 of 160 offers refused).
pub const REFUSED_HOURS: u64 = 6;
/// Debts bind only across peoples; kin share a store (session 1966: most debts were housemates').
pub const KIN_NO_DEBT: &str = "between kin no debt is held: give it now, or put it in your people's store";
/// Hours within which the same gift to the same person is taken as already made.
const GIVEN_HOURS: u64 = 12;
/// The trust a letter of amends wins back to, at most: a fair word, not friendship.
const AMENDS_TRUST: i32 = 2;
/// The trust a love token wins, at most: fondness, not the sworn trust of 5.
const TOKEN_TRUST: i32 = 4;

/// When `to` last turned down an offer of `c`'s, if within REFUSED_HOURS.
fn turned_down(world: &World, c: &Character, to: &str) -> Option<u64> {
    c.mind.turned_down.get(to).copied().filter(|t| world.tick < t + REFUSED_HOURS)
}

// At most three conversations started per day; in session 2 half of all
// decisions were talk and plans stalled in coordination.
pub fn can_talk(world: &World, c: &Character, o: &Character) -> bool {
    done_today(world, c, "talk with") < 3 && !talked_lately(world, c, o)
}

/// Why someone here has no "talk with" option. Without it, models tried to
/// speak through empty gives (seen in session 29).
pub fn talk_note(world: &World, cid: &str) -> Option<String> {
    let c = &world.characters[cid];
    // The wyrm too: Corvin, who had talked with it lately, was refused with no reason twice (lab wyrm2).
    let others = beside(world, cid);
    if others.is_empty() {
        return None;
    }
    if done_today(world, c, "talk with") >= 3 {
        return Some("You have started three conversations today; talk again tomorrow, or post a notice.".into());
    }
    // Named with no hour, 21 talks were tried again too soon in session 609, most of them
    // to hand over goods already agreed or to pass word to a third.
    let waiting: Vec<String> = others.iter().filter_map(|o| talk_again(world, c, o).map(|t| format!("{} from {:02}:00", o.name, hour_of(t)))).collect();
    (!waiting.is_empty()).then(|| veil(world, c, &format!("You talked lately, so talk again only with {}; until then do what you agreed: give, offer or deliver the goods, or post a notice.", waiting.join(", "))))
}

/// Someone who left or died is not merely elsewhere; in session 29 two
/// characters spent days carrying planks to a man who had left a month before.
/// Saying where they are lets you go to them: in session 147 Jaquki asked
/// for Mira's planks 7 times while she worked at Tidewood.
/// Who can tell cid the hidden way to a place, those beside them first: in session
/// 615 Adanneon, told Sherlock was at Bloodbriar, set off for it 4 times while
/// Archeon, Beard and Brenna, who knew it, stood beside him unnamed as such.
fn way_guides(world: &World, cid: &str, to: &str) -> String {
    let here = world.characters.get(cid).map(|c| c.place.as_str()).unwrap_or("");
    let mut guides: Vec<&Character> = world.characters.values().filter(|o| o.id != cid && o.health > 0.0 && world.knows_way(&o.id, to)).collect();
    guides.sort_by_key(|o| o.place != here);
    if guides.is_empty() {
        return "explore the lands around it to find it".into();
    }
    let names: Vec<String> = guides.iter().take(4).map(|o| if o.place == here { format!("{} (here)", o.name) } else { o.name.clone() }).collect();
    format!("{} know it: talk with one and ask them to tell you the way", names.join(", "))
}

pub fn not_here(world: &World, cid: &str, id: &str) -> String {
    match world.characters.get(id) {
        // Rufus gave to "brotherhood" twice to pay his people their share (session 231).
        // An empty name matched the first people: Merrit, a Grey Warden, was told of Ashford Folk (session 597).
        None if id.is_empty() => "name whom (to: their id)".into(),
        // Ted and Mikey talked orders to the Pact's sellsword #49090 five times and were told it did not exist (session 1002).
        None if let Some(m) = id.strip_prefix("creature:").and_then(|d| d.parse::<u64>().ok()).and_then(|d| world.creatures.iter().find(|m| m.id == d)) => {
            let kind = world.creature_kinds.get(&m.kind).map_or(m.kind.clone(), |k| k.name.clone());
            match world.characters.get(cid).filter(|c| commands(world, c, m)) {
                Some(_) => format!("the {kind} #{} is a minion, not a person: give it orders with command", m.id),
                None => format!("the {kind} #{} is a minion, not a person: it heeds command from whoever hired or raised it, else from its people's own beside it, a leader or a necromancer, or any of its people if they have no leader", m.id),
            }
        }
        None => match world.factions.iter().find(|(k, _)| k.starts_with(id)) {
            Some((_, f)) => format!("{} are a people, not a person: deposit into their store at {}, or give to one of them", f.name, world.place_name(&f.home)),
            None => format!("no one called {id} lives in the valley now"),
        },
        Some(o) if !o.alive => format!("{} is dead", o.name),
        // Jack and Jaquki were told Voss was "nowhere to be seen" three times while she was on the road
        // from the Library's hidden home (session 1008): a hideout hides those in it from outsiders only.
        Some(o) if !travelling(o) && world.characters.get(cid).is_none_or(|c| c.faction != o.faction) && world.hideout(&o.faction, &o.place) => {
            let people = world.factions.get(&o.faction).map_or("they", |f| f.name.as_str());
            // Ted gave Ilyra plank three times from Bloodbriar, told she hid "here", and went on looking
            // for her there while she sat at the Library's hideout 10h off (session 2228).
            if world.characters.get(cid).is_some_and(|c| c.place == o.place) {
                format!("{} is nowhere to be seen: {people} keep out of outsiders' sight at their hideout; meet them elsewhere, or join them here once one of them trusts you", o.name)
            } else {
                format!("{} is not here: they keep to {people}'s hideout at {}, out of outsiders' sight; send word to meet them elsewhere, or fill an order of theirs", o.name, world.place_name(&o.place))
            }
        }
        Some(o) => match o.activity.as_ref().filter(|_| travelling(o)) {
            Some(a) => format!("{} is not here: last seen leaving {}, {}", o.name, world.place_name(&o.place), a.label),
            None if world.places.get(&o.place).is_some_and(|p| p.hidden) && !world.knows_way(cid, &o.place) => {
                format!("{} is not here: they are at {}, whose way is hidden from you; {}, or leave word for them (post a notice, an order on a board)", o.name, world.place_name(&o.place), way_guides(world, cid, &o.place))
            }
            None => format!("{} is not here: they are at {}; go there to deal with them", o.name, world.place_name(&o.place)),
        },
    }
}

/// Whether a stockpile takes these items. Water by a well need not be stored:
/// in session 29 it filled Grey Wardens' stockpile and bread no longer fit.
/// What one carries is checked first: in session 99 Grist, his 191 stone
/// already stored, was told "the stockpile is full" 13 times and kept trying.
fn stock_room(world: &World, content: &Content, cid: &str, fid: &str, items: &Bag) -> Result<(), String> {
    let c = &world.characters[cid];
    let own = own_goods(world, c);
    if !items.iter().all(|(k, n)| if k == COINS { c.coins >= *n } else { own.get(k).is_some_and(|h| h >= n) }) {
        // Mara stored 240 candles, tried again, took them back out and stored them again;
        // Tilda did the same with 157 and 314 stone (session 132): say the deed is done.
        // Only of one's own store: Pete, told so of Ashford Folk's, sought the stone in his own (session 915).
        let stored = fid == c.faction && world.factions.get(fid).is_some_and(|f| items.keys().any(|k| k != COINS) && items.iter().all(|(k, n)| k == COINS || f.stockpile.get(k).is_some_and(|h| h >= n)));
        let done = if stored { "; the stockpile already holds them, so storing is done: leave them there and do the next thing" } else { "" };
        return Err(format!("{}{done}", lacking(world, content, &world.characters[cid], items)));
    }
    if let Some(k) = items.keys().find(|k| world.drawn_at_home(fid, k, content)) {
        return Err(format!("{} is drawn fresh here whenever it is needed; it need not be stored", content.item_name(k)));
    }
    let adding: u32 = items.iter().filter(|(k, _)| *k != COINS).map(|(_, v)| v).sum();
    let held = world.stock_held(fid, content);
    let cap = world.stock_capacity(fid, content);
    let room = cap.saturating_sub(held);
    // Brother Malachias was told "full (18 items, room for 42 more)" of 47; Rufus
    // and Velora pushed 50 plank for a storehouse into a full store eight times
    // and never laid its free foundations (session 432).
    if adding > room {
        let full = if room == 0 { format!("the stockpile is full ({held} of {cap} items)") } else { format!("the stockpile has room for only {room} more items ({held} of {cap}), not {adding}: store {room} or fewer") };
        let home = world.factions.get(fid).map_or("", |f| f.home.as_str());
        let lay = if world.free_plots(home, content) > 0 {
            "lay a storehouse's foundations here (free: build)".to_string()
        } else {
            let land: Vec<String> = world.places.iter().filter(|(id, p)| p.owner.as_deref() == Some(fid) && id.as_str() != home && world.free_plots(id, content) > 0).map(|(_, p)| p.name.clone()).collect();
            if land.is_empty() { "free a plot at home for a storehouse".to_string() } else { format!("lay a storehouse on your people's land, where it counts as well as at home ({}: no plot is free here)", land.join(", ")) }
        };
        return Err(format!("{full}; use what is stored, or {lay} and carry its materials straight into the work"));
    }
    Ok(())
}
