//! Generic verbs: what a character can do here and now, validation of a
//! proposed action, and its effects. Model output is untrusted; everything is
//! checked here before it touches the world.

use crate::content::{Bag, Content, RecipeDef};
use crate::events::Log;
use crate::state::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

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
    Move { to: String },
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
    Deposit { items: Bag },
    Withdraw { items: Bag },
    /// Trade with the caravan while it is here.
    Sell { items: Bag },
    /// From the caravan, or from someone's stall here.
    Buy { items: Bag, #[serde(default)] from: String },
    /// Cry prices on goods one carries: anyone where one stands may buy them at once (0 takes a price off).
    Hawk { prices: Bag },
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
    /// Go with someone as their company ("" parts).
    Follow { #[serde(default)] target: String },
    /// Raise a band against an enemy, join one, rally it, or leave it.
    Band { #[serde(default)] target: String, #[serde(default)] join: u64, #[serde(default)] rally: bool, #[serde(default)] leave: bool },
    /// Found a faith with its teaching, take one up, or preach one's own.
    Preach { faith: String, #[serde(default)] teaching: String },
    /// Take sanctuary in a church here: none may seize one there, and who lays hands on one breaks the peace.
    Sanctuary,
    /// Go masked (a mummer's mask or visor) under another name and people; no name takes it off.
    Disguise { #[serde(default)] name: String, #[serde(default)] people: String },
    /// Free one held in the gaol here: by paying their bail, or (bail false) breaking them out with lockpicks.
    Free { who: String, #[serde(default)] bail: bool },
    /// Bring a thief one has worked out to the gaol here.
    Arrest { who: String },
    /// Fly a message by pigeon to someone anywhere in the valley.
    Send { to: String, text: String, #[serde(default, rename = "as")] under: String },
    /// Order goods for pay held now: from a maker by id, or on the board here for anyone.
    Order { item: String, #[serde(default = "one")] count: u32, pay: u32, #[serde(default)] maker: String },
    /// Hand over the goods of an order and take its pay.
    Deliver { order: u64 },
    /// Call off one's own order; its pay comes back.
    Unorder { order: u64 },
    Attack { target: String, #[serde(default)] stance: String, #[serde(default)] mercy: String, #[serde(default, skip_serializing_if = "String::is_empty")] spell: String },
    /// Strike at someone here from hiding: unseen, the first blow lands before they can act.
    Backstab { target: String, #[serde(default)] mercy: String },
    /// Smear a poison on one's weapon: the next blows that land carry it.
    Coat { #[serde(default)] item: String },
    Raid { #[serde(default)] want: Bag },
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
    /// Spy on another people at their home: their treasury, stores, guards and aims.
    Spy,
    Raze { building: String },
    /// Take what lies on the ground here (all of it when items is empty).
    Pickup { #[serde(default)] items: Bag },
    /// Leave goods on the ground here: a lure, a trap for whoever picks it up.
    Drop { items: Bag },
    /// A motion for the council's evening vote (see state::Motion).
    Propose { motion: String, #[serde(default)] building: u64, #[serde(default)] to: String, #[serde(default)] coins: u32, #[serde(default)] faction: String, #[serde(default)] why: String, #[serde(default, skip_serializing_if = "String::is_empty")] rule: String, #[serde(default, skip_serializing_if = "is_zero")] wage: u32, #[serde(default, skip_serializing_if = "String::is_empty")] law: String, #[serde(default, skip_serializing_if = "is_zero")] ask: u32, #[serde(default, skip_serializing_if = "Clauses::is_empty")] clauses: Clauses, #[serde(default, skip_serializing_if = "String::is_empty")] people: String },
    Repair { building: u64, #[serde(default = "two")] hours: u32 },
    /// Mend a broken tool, weapon or armour one carries.
    Mend { item: String },
    /// Break a broken tool, weapon or armour into the parts that mend one.
    Scrap { item: String },
    /// An owner's (or a lone ruler's) terms for a building; a price of 0 takes it off sale.
    Manage { building: u64, #[serde(default)] rule: Option<String>, #[serde(default)] fee: Option<u32>, #[serde(default)] wage: Option<u32>, #[serde(default)] price: Option<u32> },
    Acquire { building: u64 },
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
    let carries = |f: fn(&crate::content::ItemDef) -> bool| c.inventory.keys().any(|k| content.items.get(k).is_some_and(f));
    let short: Vec<(&str, f32)> = [("food", (100.0 - c.hunger) / 2.5, carries(|d| d.hunger > 0)), ("water", (100.0 - c.thirst) / 3.0, carries(|d| d.thirst > 0))]
        .into_iter().filter(|x| !x.2 && x.1 < within).map(|x| (x.0, x.1)).collect();
    if !world.has_needs(c) || short.is_empty() {
        return None;
    }
    Some((short.iter().map(|x| x.1).fold(f32::MAX, f32::min), short.iter().map(|x| x.0).collect::<Vec<_>>().join(" or ")))
}

pub fn travelling(c: &Character) -> bool {
    matches!(c.activity.as_ref().map(|a| &a.action), Some(Action::Move { .. }))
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

/// Hours a stay in sanctuary lasts before one chooses again.
const SANCTUARY_HOURS: u64 = 4;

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

/// A faith already preached whose name is this one's, or holds it or is held in it ("The Quiet",
/// "The Silent One" and "The Silent One's Quiet" were three faiths of four believers, w1 Oct 26).
fn same_faith(world: &World, name: &str) -> Option<String> {
    let key = crate::state::faith_key;
    let k = key(name);
    world.faiths.keys().find(|f| key(f) == k).or_else(|| world.faiths.keys().find(|f| { let x = key(f); x.len() >= 4 && k.len() >= 4 && (x.contains(&k) || k.contains(&x)) })).cloned()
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

/// A branding iron one carries.
fn branding(c: &Character, content: &Content) -> Option<String> {
    c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.brands)).map(|(k, _)| k.clone())
}

/// Is `fid` the people of `c`, sworn by its creed never to steal from each other or their own store?
pub fn sworn(content: &Content, c: &Character, fid: &str) -> bool {
    fid == c.faction && content.creeds.get(fid).is_some_and(|d| d.no_theft_within)
}

/// A thief's name sticks for a week, and so does a bar from one's own store.
pub const THIEF_WEEK: u64 = 7 * 24;

/// When `c` may next try stealing. To the Brotherhood it is a trade, done daily; anyone
/// else needs a week's nerve: in w1 sessions 175-208, 24 of 26 people stole, Liora and Merrin
/// some 60 times each, because the option stood in every prompt.
fn steal_again(content: &Content, c: &Character) -> u64 {
    match c.stole {
        0 => 0,
        t if content.creeds.get(&c.faction).is_some_and(|d| d.no_theft_within) => t - hour_of(t) + 24,
        t => t + THIEF_WEEK,
    }
}

/// How often today `c` did what begins with `what`, failures not counted.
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

/// Held by the voice's gathering: one does not set off alone, unless hungry or thirsty.
pub fn held(world: &World, c: &Character) -> bool {
    c.held > world.tick && c.hunger < 70.0 && c.thirst < 70.0
}

fn held_why(world: &World, c: &Character) -> String {
    match c.follows.as_str() {
        "" => format!("your voice gathers you here and you wait for the others until {}: work here meanwhile (gather, craft, train, trade)", crate::state::clock(c.held)),
        lead => format!("your voice set you in {}'s company until {}: you set off when they do; work beside them meanwhile", world.char_name(lead), crate::state::clock(c.held)),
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
fn stored_done(world: &mut World, content: &Content, cid: &str, items: &Bag) {
    let names: Vec<String> = items.keys().filter(|k| *k != COINS).map(|k| content.item_name(k).to_lowercase()).collect();
    let c = world.characters.get_mut(cid).unwrap();
    c.mind.goals.retain(|g| !names.iter().any(|n| g.text.to_lowercase().contains(n.as_str())));
    c.mind.plan.clear();
    if let Some(w) = &mut c.whisper {
        w.step.clear();
    }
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
fn can_talk(world: &World, c: &Character, o: &Character) -> bool {
    done_today(world, c, "talk with") < 3 && !talked_lately(world, c, o)
}

/// Why someone here has no "talk with" option. Without it, models tried to
/// speak through empty gives (seen in session 29).
pub fn talk_note(world: &World, cid: &str) -> Option<String> {
    let c = &world.characters[cid];
    let others = present(world, cid);
    if others.is_empty() {
        return None;
    }
    if done_today(world, c, "talk with") >= 3 {
        return Some("You have started three conversations today; talk again tomorrow, or post a notice.".into());
    }
    // Named with no hour, 21 talks were tried again too soon in session 609, most of them
    // to hand over goods already agreed or to pass word to a third.
    let waiting: Vec<String> = others.iter().filter_map(|o| talk_again(world, c, o).map(|t| format!("{} from {:02}:00", o.name, hour_of(t)))).collect();
    (!waiting.is_empty()).then(|| format!("You talked lately, so talk again only with {}; until then do what you agreed: give, offer or deliver the goods, or post a notice.", waiting.join(", ")))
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

fn not_here(world: &World, cid: &str, id: &str) -> String {
    match world.characters.get(id) {
        // Rufus gave to "brotherhood" twice to pay his people their share (session 231).
        // An empty name matched the first people: Merrit, a Grey Warden, was told of Ashford Folk (session 597).
        None if id.is_empty() => "name whom (to: their id)".into(),
        None => match world.factions.iter().find(|(k, _)| k.starts_with(id)) {
            Some((_, f)) => format!("{} are a people, not a person: deposit into their store at {}, or give to one of them", f.name, world.place_name(&f.home)),
            None => format!("no one called {id} lives in the valley now"),
        },
        Some(o) if !o.alive => format!("{} is dead", o.name),
        Some(o) if world.hideout(&o.faction, &o.place) => format!("{} is nowhere to be seen", o.name),
        Some(o) => match o.activity.as_ref().filter(|a| a.label.starts_with("travelling")) {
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
        return Err(format!("{}{done}", lacking(content, &world.characters[cid], items)));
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
        return Err(format!("{full}; use what is stored, or lay a storehouse's foundations here (free: build) and carry its materials straight into the work"));
    }
    Ok(())
}

/// The hour of a council meeting, at its home; motions wait until then.
pub const COUNCIL_HOUR: u64 = 20;
/// Councils meet once a week: daily meetings turned into politicking (session 33).
pub const COUNCIL_EVERY: u64 = 7;

/// Do councils meet now? Weekly.
pub fn council_now(world: &World) -> bool {
    hour_of(world.tick) == COUNCIL_HOUR && day_of(world.tick) % COUNCIL_EVERY == 0
}

/// When a faction's next council meets, as the characters read it.
pub fn next_council(world: &World) -> String {
    let mut day = day_of(world.tick);
    if hour_of(world.tick) >= COUNCIL_HOUR {
        day += 1;
    }
    day = day.div_ceil(COUNCIL_EVERY) * COUNCIL_EVERY;
    format!("Day {day} {COUNCIL_HOUR}:00")
}

pub fn find_faction(world: &World, s: &str) -> String {
    // "crimson_pact", "the_grey_wardens", "ashfordfolk" all name a faction (wild session 87).
    let key = |x: &str| norm(x).trim_start_matches("the_").replace('_', "");
    let n = key(s);
    world.factions.iter().find(|(k, f)| key(k) == n || key(&f.name) == n).map(|(k, _)| k.clone()).unwrap_or_else(|| norm(s))
}

/// The construction a pay motion's "#id" names.
fn site_named<'a>(world: &'a World, to: &str) -> Option<&'a Site> {
    let id = to.strip_prefix('#')?.parse::<u64>().ok()?;
    world.places.values().flat_map(|p| &p.sites).find(|s| s.id == id)
}

fn offer_what(ally: bool, secret: bool, treaty: bool) -> String {
    if secret { "a secret alliance".into() } else if ally { "an alliance".into() } else if treaty { "a treaty".into() } else { format!("peace and a truce of {TRUCE_DAYS} days") }
}

fn people_name<'a>(world: &'a World, fid: &'a str) -> &'a str {
    world.factions.get(fid).map_or(fid, |f| &f.name)
}

/// ", they paying 100 coins and asking 50" from the offering side; `to` names the other side.
fn terms_text(give: u32, ask: u32, to: &str) -> String {
    match (give, ask) {
        (0, 0) => String::new(),
        (g, 0) => format!(", {g} coins paid to {to}"),
        (0, a) => format!(", {a} coins asked of {to}"),
        (g, a) => format!(", {g} coins paid to {to} and {a} asked of {to}"),
    }
}

/// Most a treaty may pay or ask a day, and run.
pub const TRIBUTE: u32 = 500;
pub const TREATY_DAYS: u32 = 360;

/// A treaty's clauses in words, its offerer called `we` and its answerer `them`.
pub fn clauses_text(world: &World, content: &Content, c: &Clauses, them: &str, we: &str) -> String {
    let lands = |ps: &[String]| ps.iter().map(|p| world.place_name(p)).collect::<Vec<_>>().join(", ");
    let mut parts = vec![];
    if c.daily > 0 {
        parts.push(format!("{} coins a day paid to {them}", c.daily));
    }
    if c.tribute > 0 {
        parts.push(format!("{} coins a day asked of {them}", c.tribute));
    }
    if c.trade {
        parts.push("no tax, duty or toll on each other's people".to_string());
    }
    if !c.cede.is_empty() {
        parts.push(format!("{we} give up {}", lands(&c.cede)));
    }
    if !c.claim.is_empty() {
        parts.push(format!("{} asked of {them}", lands(&c.claim)));
    }
    if !c.goods.is_empty() {
        parts.push(format!("{we} hand over {} from our store", content.bag_text(&c.goods)));
    }
    if !c.wants.is_empty() {
        parts.push(format!("{} asked of {them}'s store", content.bag_text(&c.wants)));
    }
    if !c.terms.is_empty() {
        parts.push(format!("promising \"{}\"", c.terms));
    }
    if c.union {
        parts.push(format!("{we} and {them} become one people, the smaller folding into the larger with its folk, store, lands and home"));
    }
    if parts.is_empty() {
        return String::new();
    }
    let days = if c.days > 0 { format!(", for {} days", c.days) } else if c.standing() { ", until broken".to_string() } else { String::new() };
    let seal = if c.seal.is_empty() { String::new() } else { format!(", under the seal of {}", people_name(world, &c.seal)) };
    format!("; {}{days}{seal}", parts.join(", "))
}

/// Why `fid` may not offer `other` these clauses, if it may not: lands named must be the giver's
/// own and no people's home.
fn clauses_bar(world: &World, content: &Content, fid: &str, other: &str, c: &Clauses) -> Option<String> {
    let homes: Vec<&str> = world.factions.values().map(|f| f.home.as_str()).collect();
    for (lands, whose) in [(&c.cede, fid), (&c.claim, other)] {
        for p in lands {
            let Some(place) = world.places.get(p) else { return Some(format!("there is no place '{p}'")) };
            if homes.contains(&p.as_str()) {
                return Some(format!("{} is a people's home and is not given in a treaty", place.name));
            }
            if place.owner.as_deref() != Some(whose) {
                return Some(format!("{} is not {}'s land", place.name, people_name(world, whose)));
            }
            // In war one asks only what one holds: land is won by occupying it (docs/factions.md).
            if whose == other && world.is_hostile(fid, other) && place.occupier.as_deref() != Some(fid) {
                return Some(format!("{} is not occupied by {}: at war a people asks only for land it has occupied", place.name, people_name(world, fid)));
            }
        }
    }
    for (goods, whose) in [(&c.goods, fid), (&c.wants, other)] {
        let store = &world.factions[whose].stockpile;
        if let Some((k, n)) = goods.iter().find(|(k, n)| store.get(*k).copied().unwrap_or(0) < **n) {
            return Some(format!("{}'s store holds {} {}, not {n}", people_name(world, whose), store.get(k).copied().unwrap_or(0), content.item_name(k)));
        }
    }
    if c.daily > TRIBUTE || c.tribute > TRIBUTE || c.days > TREATY_DAYS {
        return Some(format!("a treaty pays or asks at most {TRIBUTE} coins a day and runs at most {TREATY_DAYS} days"));
    }
    if !c.seal.is_empty() {
        let fee = world.notary(&c.seal, content);
        if fee == 0 || c.seal == fid || c.seal == other {
            return Some(format!("{} cannot seal it: only a third people with a notary's house seals a treaty", people_name(world, &c.seal)));
        }
        if !c.standing() {
            return Some("a seal binds only terms that run on (daily, tribute, trade or terms)".into());
        }
        if world.factions.get(fid).is_some_and(|f| f.treasury < fee) || world.factions.get(other).is_some_and(|f| f.treasury < fee) {
            return Some(format!("each side pays {} {fee} coins from its treasury to seal it", people_name(world, &c.seal)));
        }
    }
    None
}

/// What a treaty's clauses do once both peoples agree (`a` offered them, `b` accepted): lands and
/// their common buildings change hands, and terms that run on are kept as the pair's treaty.
fn sign_clauses(world: &mut World, content: &Content, a: &str, b: &str, c: &Clauses) {
    let tick = world.tick;
    let fee = if c.standing() { world.notary(&c.seal, content) } else { 0 };
    for x in [a, b] {
        world.factions.get_mut(x).unwrap().treasury -= fee;
    }
    if let Some(n) = world.factions.get_mut(&c.seal) {
        n.treasury += 2 * fee;
    }
    for (goods, from, to) in [(&c.goods, a, b), (&c.wants, b, a)] {
        for (k, n) in goods {
            bag_take(&mut world.factions.get_mut(from).unwrap().stockpile, k, *n);
            bag_add(&mut world.factions.get_mut(to).unwrap().stockpile, k, *n);
        }
    }
    for (lands, from, to) in [(&c.cede, a, b), (&c.claim, b, a)] {
        for p in lands {
            let place = world.places.get_mut(p).unwrap();
            place.owner = Some(to.to_string());
            (place.occupier, place.taking) = (None, None);
            for bl in place.buildings.iter_mut().filter(|bl| bl.faction.as_deref() == Some(from) && bl.owner.is_none()) {
                bl.faction = Some(to.to_string());
            }
        }
    }
    if c.standing() {
        world.treaties.retain(|t| !((t.a == a && t.b == b) || (t.a == b && t.b == a)));
        let id = world.new_id();
        let until = (c.days > 0).then(|| tick + c.days as u64 * 24);
        world.treaties.push(Treaty { id, a: a.into(), b: b.into(), clauses: Clauses { cede: vec![], claim: vec![], goods: Bag::new(), wants: Bag::new(), ..c.clone() }, since: tick, until });
    }
}

/// Word of a treaty broken goes to every people, with the breaker's tally.
fn tell_broken(world: &World, t: &Treaty, by: &str, other: &str, how: &str, log: &mut Log) {
    let n = world.factions[by].broken;
    let seal = if t.clauses.seal.is_empty() { String::new() } else { format!(", sealed by {}, who take their forfeit (it counts twice)", people_name(world, &t.clauses.seal)) };
    log.push(world.tick, "council", None, &[], format!("The {} {how} their treaty with {}{seal}: they have broken {n} treat{} now.", people_name(world, by), people_name(world, other), if n == 1 { "y" } else { "ies" }));
}

/// Each dawn treaties pay what they owe: a treasury that cannot breaks its treaty; one run its
/// days ends, and both hear.
pub fn treaty_dawn(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    for t in world.treaties.clone() {
        if t.until.is_some_and(|u| u <= tick) {
            world.treaties.retain(|x| x.id != t.id);
            for (x, y) in [(&t.a, &t.b), (&t.b, &t.a)] {
                log.push_data(tick, "council", None, &[], format!("Your treaty with {} has run its days and ends.", people_name(world, y)), json!({"news_for": x}));
            }
            continue;
        }
        for (payer, to, coins) in [(&t.a, &t.b, t.clauses.daily), (&t.b, &t.a, t.clauses.tribute)] {
            if coins == 0 || !world.factions.contains_key(to) {
                continue;
            }
            match world.factions.get_mut(payer) {
                Some(f) if f.treasury >= coins => {
                    f.treasury -= coins;
                    world.factions.get_mut(to).unwrap().treasury += coins;
                }
                _ => {
                    if let Some(t) = world.break_treaty(payer, to, content) {
                        tell_broken(world, &t, payer, to, &format!("fail to pay the {coins} coins a day of"), log);
                    }
                    break;
                }
            }
        }
    }
}

pub fn motion_text(world: &World, content: &Content, m: &Motion) -> String {
    match m {
        Motion::Demolish { building } => {
            let kind = world.places.values().flat_map(|p| &p.buildings).find(|b| b.id == *building).map_or("building".to_string(), |b| content.building_name(&b.kind));
            format!("tear down the {kind} #{building}")
        }
        Motion::Pay { to, coins } => match site_named(world, to) {
            Some(s) => format!("pay {coins} coins from the treasury into the purse of the {} #{}", content.building_name(&s.kind), s.id),
            None => format!("pay {coins} coins from the treasury to {}", world.char_name(to)),
        },
        Motion::Terms { building, rule, fee, wage } => {
            let kind = world.places.values().flat_map(|p| &p.buildings).find(|b| b.id == *building).map_or("building".to_string(), |b| content.building_name(&b.kind));
            let who = match rule.as_str() { "" => "anyone", _ => "only its people" };
            format!("open the {kind} #{building} to {who} at {fee} coins a use, its repairers paid {wage} an hour")
        }
        Motion::Sell { building, to, coins } => {
            let kind = world.places.values().flat_map(|p| &p.buildings).find(|b| b.id == *building).map_or("building".to_string(), |b| content.building_name(&b.kind));
            format!("sell the {kind} #{building} to {} for {coins} coins", world.char_name(to))
        }
        Motion::War { faction } => format!("declare war on {}", world.factions.get(faction).map_or(faction.as_str(), |f| &f.name)),
        Motion::Peace { faction, give, ask, clauses } => format!("offer peace to {}{}{}", people_name(world, faction), terms_text(*give, *ask, "them"), clauses_text(world, content, clauses, "them", "we")),
        Motion::Ally { faction, give, ask, secret, clauses } => format!("offer {} to {}{}{}", if *secret { "a secret alliance" } else { "an alliance" }, people_name(world, faction), terms_text(*give, *ask, "them"), clauses_text(world, content, clauses, "them", "we")),
        Motion::Treaty { faction, give, ask, clauses } => format!("offer a treaty to {}{}{}", people_name(world, faction), terms_text(*give, *ask, "them"), clauses_text(world, content, clauses, "them", "we")),
        Motion::Break { faction } => format!("break the alliance and treaty with {}", people_name(world, faction)),
        Motion::Accept { from, ally, give, ask, secret, clauses, treaty } => {
            let what = offer_what(*ally, *secret, *treaty);
            format!("accept the offer of {what} from {}{}{}", people_name(world, from), terms_text(*give, *ask, "us"), clauses_text(world, content, clauses, "us", "they"))
        }
        Motion::JoinWar { ally, against } => format!("answer our ally {}'s call to war against {} (no breaks the alliance)", people_name(world, ally), people_name(world, against)),
        Motion::Law { text, replaces: None } => format!("make it law: \"{text}\""),
        Motion::Law { text, replaces: Some(n) } => format!("rewrite law {n} as: \"{text}\""),
        Motion::Repeal { law } => format!("strike law {law} off the book"),
        Motion::Creed { text } => format!("make their creed: \"{text}\""),
        Motion::Aim { text, replaces: None } => format!("set the people an aim: \"{text}\""),
        Motion::Aim { text, replaces: Some(n) } => format!("rewrite aim {n} as: \"{text}\""),
        Motion::Tax { rate } => format!("set the tax on every sale at home to {rate} coins in a hundred, for the treasury"),
        Motion::Tithe { rate } => format!("tithe {rate} coins in a hundred of every sale our people make away from home (packs and stalls elsewhere), for the treasury"),
        Motion::Duty { rate } => format!("set the duty on every sale to the caravan at home to {rate} coins in a hundred, for the treasury"),
        Motion::Toll { coins } => format!("set the toll each outsider pays the treasury on coming into our home to {coins} coins"),
        Motion::Guards { count } => match guard_hire(content) {
            Some((kind, r)) => format!("hire {count} {kind}(s) from the treasury to guard home ({} each, and their keep each dawn)", bag_text_coins(content, &r.inputs)),
            None => format!("hire {count} guards"),
        },
    }
}

/// Whether one's night may put an aim forward: their people has none and none waits. Three Pact
/// members put three near-alike aims of winter food the same night, and all passed (lab, Oct 26).
pub fn may_aim(world: &World, c: &Character) -> bool {
    world.factions.get(&c.faction).is_some_and(|f| f.aims.is_empty() && (f.governance != "despot" || c.leader)
        && !f.proposals.iter().any(|p| p.by == c.id || matches!(p.motion, Motion::Aim { .. })))
}

/// An aim the night puts forward goes to the council as one's motion, or stands as a ruler's
/// decree: no member proposed one by day in a lab of 96 hours (Oct 26 2026).
/// Who sets how a people holds the others: its leader, or with none its first living member (the
/// night's chancellor), weighing what its voice beyond wishes.
pub fn chancellor(world: &World, c: &Character) -> bool {
    let Some(f) = world.factions.get(&c.faction) else { return false };
    let mut members = world.characters.values().filter(|o| o.alive && o.faction == c.faction);
    c.alive && (c.leader || !world.characters.values().any(|o| o.alive && o.faction == c.faction && o.leader) && members.next().is_some_and(|o| o.id == c.id)) && !f.home.is_empty()
}

pub fn night_aim(world: &mut World, content: &Content, cid: &str, v: &Value, log: &mut Log) {
    if let Some(m) = v.get("stances").and_then(|x| x.as_object()).filter(|_| chancellor(world, &world.characters[cid])) {
        let fid = world.characters[cid].faction.clone();
        for (other, st) in m {
            let other = find_faction(world, other);
            if world.set_stance(&fid, &other, st.as_str().unwrap_or("")) {
                let text = format!("{} holds {} as {} now.", world.factions[&fid].name, people_name(world, &other), world.stance(&fid, &other));
                log.push_data(world.tick, "council", None, &[cid], text, json!({"news_for": fid}));
            }
        }
    }
    let c = &world.characters[cid];
    let text: String = v.get("people_aim").and_then(|x| x.as_str()).unwrap_or("").trim().chars().take(160).collect();
    if text.is_empty() || !may_aim(world, c) {
        return;
    }
    let (tick, fid, me, home) = (world.tick, c.faction.clone(), world.char_name(cid), world.factions[&c.faction].home.clone());
    let m = Motion::Aim { text, replaces: None };
    let what = motion_text(world, content, &m);
    if world.rules(c) {
        enact_law(world, &fid, &m);
        log.push_data(tick, "council", Some(&home), &[cid], format!("{me} decrees for {}: {what}.", world.factions[&fid].name), json!({"news_for": fid}));
        return;
    }
    let id = world.new_id();
    let text = format!("{me} puts a motion #{id} to {}: {what}. The council votes at {}.", council_of(&world.factions[&fid].name), next_council(world));
    world.factions.get_mut(&fid).unwrap().proposals.push(Proposal { id, by: cid.into(), motion: m, why: String::new(), tick, ballots: BTreeMap::new() });
    log.push_data(tick, "council", Some(&home), &[cid], text, json!({"news_for": fid}));
}

/// Write a law into a people's book, or strike one off; false when it cannot be done.
fn enact_law(world: &mut World, fid: &str, m: &Motion) -> bool {
    let tick = world.tick;
    let f = world.factions.get_mut(fid).unwrap();
    match m {
        Motion::Law { text, replaces: None } if f.laws.len() < LAWS => f.laws.push(Law { text: text.clone(), since: tick }),
        Motion::Law { text, replaces: Some(n) } if (1..=f.laws.len()).contains(n) => f.laws[n - 1] = Law { text: text.clone(), since: tick },
        Motion::Repeal { law } if (1..=f.laws.len()).contains(law) => {
            f.laws.remove(law - 1);
        }
        Motion::Creed { text } => f.creed = text.clone(),
        Motion::Aim { text, replaces: None } => {
            if f.aims.len() >= AIMS {
                f.aims.remove(0);
            }
            f.aims.push(Law { text: text.clone(), since: tick });
        }
        Motion::Aim { text, replaces: Some(n) } if (1..=f.aims.len()).contains(n) => f.aims[n - 1] = Law { text: text.clone(), since: tick },
        _ => return false,
    }
    true
}

/// Take a building down; half its cost comes back to its owner's stockpile
/// (or the ground when that is elsewhere, or when someone salvages it).
pub fn tear_down(world: &mut World, content: &Content, here: &str, building: u64, salvage: bool) -> Bag {
    let place = world.places.get_mut(here).unwrap();
    let Some(b) = place.buildings.iter().find(|x| x.id == building).cloned() else { return Bag::new() };
    place.buildings.retain(|x| x.id != building);
    place.resources.retain(|r| r.building != Some(building));
    // A home's stash falls where it stood: Edda pulled down her own house and its bread and coins
    // were gone (engine review, Oct 22).
    for (k, v) in &b.stash {
        bag_add(&mut place.ground, k, *v);
    }
    world.orphaned_upgrades(here, content);
    let back: Bag = content.buildings[&b.kind].cost.iter().map(|(k, v)| (k.clone(), v / 2)).filter(|(_, v)| *v > 0).collect();
    // An owner's salvage lies on the ground for them, not in the common store.
    match b.faction.as_ref().and_then(|fid| world.factions.get_mut(fid)).filter(|f| f.home == here && b.owner.is_none() && !salvage) {
        Some(f) => back.iter().for_each(|(k, v)| bag_add(&mut f.stockpile, k, *v)),
        None => back.iter().for_each(|(k, v)| bag_add(&mut world.places.get_mut(here).unwrap().ground, k, *v)),
    }
    back
}

/// Why a people may not now make war on, peace with or an alliance with another, if they may not.
fn diplomacy_bar(world: &World, fid: &str, other: &str, what: &str) -> Option<String> {
    let Some(o) = world.factions.get(other).filter(|_| other != fid) else { return Some("that people is gone".into()) };
    let f = &world.factions[fid];
    let (war, allied) = (f.hostile.iter().any(|h| h == other), f.allies.iter().any(|h| h == other));
    match what {
        "war" if war => Some(format!("you are already at war with {}", o.name)),
        "war" if allied => Some(format!("{} are your allies; break the alliance first", o.name)),
        "war" => world.truce(fid, other).map(|t| format!("your truce with {} holds until Day {}", o.name, day_of(t))),
        "peace" if !war => Some(format!("you are not at war with {}", o.name)),
        "treaty" if war => Some(format!("you are at war with {}; offer peace, which may carry the same terms", o.name)),
        "ally" if war => Some(format!("you are at war with {}; make peace first", o.name)),
        "ally" if allied => Some(format!("{} are your allies already", o.name)),
        _ => None,
    }
}

/// Word of an alliance sworn or broken: a secret one to its two peoples only, an open one to all.
fn tell_pact(world: &World, a: &str, b: &str, text: String, log: &mut Log) {
    if world.factions[a].secret.iter().any(|x| x == b) {
        for f in [a, b] {
            log.push_data(world.tick, "council", None, &[], text.clone(), json!({"news_for": f}));
        }
    } else {
        log.push(world.tick, "council", None, &[], text);
    }
}

/// A war's allies on both sides are called to it: each one's council (or ruler) answers.
fn call_allies(world: &mut World, a: &str, b: &str, by: &str, log: &mut Log) {
    let tick = world.tick;
    for (side, foe) in [(a, b), (b, a)] {
        let called: Vec<String> = world.factions[side].allies.iter().filter(|x| *x != foe && diplomacy_bar(world, x, foe, "war").is_none()).cloned().collect();
        for x in called {
            let id = world.new_id();
            let call = Motion::JoinWar { ally: side.to_string(), against: foe.to_string() };
            world.factions.get_mut(&x).unwrap().proposals.push(Proposal { id, by: by.to_string(), motion: call, why: String::new(), tick, ballots: BTreeMap::new() });
            log.push_data(tick, "council", None, &[], format!("Your allies {} call you to their war against {}: your {} answers, and refusing breaks the alliance.", people_name(world, side), people_name(world, foe), council_of(&world.factions[&x].name)), json!({"news_for": x}));
        }
    }
}

/// Count a meeting's votes and carry out what passed. A motion passes with
/// more yes than no and at least two yes (one in a faction of one).
pub fn settle_motions(world: &mut World, content: &Content, fid: &str, votes: &BTreeMap<u64, (u32, u32)>, log: &mut Log) {
    let tick = world.tick;
    let members = world.characters.values().filter(|c| c.alive && c.faction == fid).count() as u32;
    let f = world.factions.get_mut(fid).unwrap();
    let (mut decided, waiting): (Vec<Proposal>, Vec<Proposal>) = std::mem::take(&mut f.proposals).into_iter().partition(|p| votes.contains_key(&p.id));
    // Repeals go last, the highest law first: repealing laws 2 and 3 at one meeting struck 2 and then 4.
    decided.sort_by_key(|p| match p.motion { Motion::Repeal { law } => (1, std::cmp::Reverse(law)), _ => (0, std::cmp::Reverse(0)) });
    f.proposals = waiting;
    let (name, home) = (f.name.clone(), f.home.clone());
    let head = if name.starts_with("The ") { format!("{name} council") } else { format!("The {name} council") };
    for p in decided {
        // Folded into another people by a union passed before this one.
        if !world.factions.contains_key(fid) {
            break;
        }
        let (yes, no) = votes[&p.id];
        let what = motion_text(world, content, &p.motion);
        if yes <= no || yes < 2.min(members) {
            log.push_data(tick, "council", Some(&home), &[&p.by], format!("{} rejects motion #{} to {what} ({yes} for, {no} against).", head, p.id), json!({"news_for": fid}));
            match &p.motion {
                Motion::Accept { from, .. } => log.push_data(tick, "council", None, &[], format!("The {name} refuse your offer."), json!({"news_for": from})),
                // A call refused breaks the alliance, and the valley hears of it.
                Motion::JoinWar { ally, against } => {
                    let text = format!("The {name} refuse {}'s call to war against {}, and their alliance is broken.", people_name(world, ally), people_name(world, against));
                    tell_pact(world, fid, ally, text, log);
                    world.ally(fid, ally, false, false);
                }
                _ => {}
            }
            continue;
        }
        let mut done = format!("{} passes motion #{} to {what} ({yes} for, {no} against).", head, p.id);
        match &p.motion {
            Motion::Demolish { building } => {
                let back = tear_down(world, content, &home, *building, false);
                done += &format!(" {} is salvaged.", content.bag_text(&back));
            }
            Motion::Tax { rate } => world.factions.get_mut(fid).unwrap().tax = *rate,
            Motion::Tithe { rate } => world.factions.get_mut(fid).unwrap().tithe = *rate,
            Motion::Duty { rate } => world.factions.get_mut(fid).unwrap().duty = Some(*rate),
            Motion::Toll { coins } => world.factions.get_mut(fid).unwrap().toll = *coins,
            Motion::Guards { count } => done += &hire_guards(world, content, fid, *count),
            Motion::Pay { to, coins } => {
                // Into a construction's purse, if it is one: Tilda put the palisade's planks to a
                // vote five times as pay to "100" or "300" (session 483).
                let site = site_named(world, to).map(|s| s.id);
                let f = world.factions.get_mut(fid).unwrap();
                let purse = match site {
                    Some(id) => world.places.values_mut().flat_map(|p| p.sites.iter_mut()).find(|s| s.id == id).map(|s| &mut s.purse),
                    None => world.characters.get_mut(to).filter(|o| o.alive).map(|o| &mut o.coins),
                };
                match purse {
                    Some(purse) if f.treasury >= *coins => {
                        f.treasury -= coins;
                        *purse += coins;
                    }
                    _ => done += " But it cannot be paid now.",
                }
            }
            Motion::Terms { building, rule, fee, wage } => match world.places.values_mut().flat_map(|p| p.buildings.iter_mut()).find(|b| b.id == *building && b.owner.is_none()) {
                Some(b) => (b.rule, b.fee, b.wage) = (rule.clone(), *fee, *wage),
                None => done += " But it is no longer theirs in common.",
            },
            Motion::Sell { building, to, coins } => {
                let paid = world.characters.get(to).is_some_and(|o| o.alive && o.faction == fid && o.coins >= *coins);
                match world.places.values_mut().flat_map(|p| p.buildings.iter_mut()).find(|b| b.id == *building && b.owner.is_none()).filter(|_| paid) {
                    Some(b) => {
                        b.owner = Some(to.clone());
                        world.characters.get_mut(to).unwrap().coins -= coins;
                        world.factions.get_mut(fid).unwrap().treasury += coins;
                    }
                    None => done += " But it cannot be sold now.",
                }
            }
            Motion::War { faction } => match diplomacy_bar(world, fid, faction, "war") {
                Some(why) => done += &format!(" But {why}."),
                None => {
                    if let Some(t) = world.break_treaty(fid, faction, content) {
                        tell_broken(world, &t, fid, faction, "declare war and break", log);
                    }
                    world.war(fid, faction);
                    log.push_data(tick, "council", None, &[], format!("The {name} have declared war on you."), json!({"news_for": faction}));
                    call_allies(world, fid, faction, &p.by, log);
                }
            },
            Motion::Peace { faction, give, ask, clauses } | Motion::Ally { faction, give, ask, clauses, .. } | Motion::Treaty { faction, give, ask, clauses } => {
                let (ally, secret, treaty) = (matches!(p.motion, Motion::Ally { .. }), matches!(p.motion, Motion::Ally { secret: true, .. }), matches!(p.motion, Motion::Treaty { .. }));
                match diplomacy_bar(world, fid, faction, if ally { "ally" } else if treaty { "treaty" } else { "peace" }).or_else(|| clauses_bar(world, content, fid, faction, clauses)) {
                    Some(why) => done += &format!(" But {why}."),
                    None => {
                        let id = world.new_id();
                        let offer = Motion::Accept { from: fid.to_string(), ally, give: *give, ask: *ask, secret, clauses: clauses.clone(), treaty };
                        // "The Brotherhood of Thieves offer you a secret alliance from Brotherhood of Thieves: your the Ashford Folk council answers it" (w1, Oct 29 2026).
                        let text = format!("{} offer you {}{}{}: {} answers it.", people_name(world, fid), offer_what(ally, secret, treaty), terms_text(*give, *ask, "us"), clauses_text(world, content, clauses, "us", "they"), council_of(&world.factions[faction].name));
                        let them = world.factions.get_mut(faction).unwrap();
                        them.proposals.retain(|q| !matches!(&q.motion, Motion::Accept { from, .. } if from == fid));
                        them.proposals.push(Proposal { id, by: p.by.clone(), motion: offer, why: p.why.clone(), tick, ballots: BTreeMap::new() });
                        log.push_data(tick, "council", None, &[], text, json!({"news_for": faction}));
                    }
                }
            }
            Motion::Break { faction } => {
                if let Some(t) = world.break_treaty(fid, faction, content) {
                    tell_broken(world, &t, fid, faction, "break", log);
                }
                if world.factions[fid].allies.contains(faction) {
                    tell_pact(world, fid, faction, format!("The {name} break their alliance with {}.", people_name(world, faction)), log);
                    world.ally(fid, faction, false, false);
                }
            }
            Motion::Accept { from, ally, give, ask, secret, clauses, treaty } => {
                let bar = diplomacy_bar(world, fid, from, if *ally { "ally" } else if *treaty { "treaty" } else { "peace" }).or_else(|| clauses_bar(world, content, from, fid, clauses));
                let fee = if clauses.standing() { world.notary(&clauses.seal, content) } else { 0 };
                let paid = world.factions.get(from).is_some_and(|o| o.treasury >= *give + fee) && world.factions[fid].treasury >= *ask + fee;
                match bar {
                    Some(why) => done += &format!(" But {why}."),
                    None if !paid => done += " But the coins are not in the treasuries, and the offer falls.",
                    None => {
                        world.factions.get_mut(from).unwrap().treasury -= give;
                        world.factions.get_mut(fid).unwrap().treasury += give;
                        world.factions.get_mut(fid).unwrap().treasury -= ask;
                        world.factions.get_mut(from).unwrap().treasury += ask;
                        sign_clauses(world, content, from, fid, clauses);
                        let terms = clauses_text(world, content, clauses, &format!("the {name}"), people_name(world, from));
                        if clauses.union {
                            let other = people_name(world, from).to_string();
                            let (gone, _) = world.unite(from, fid);
                            let (gone, into) = if gone == fid { (&name, &other) } else { (&other, &name) };
                            log.push(tick, "council", None, &[], format!("The {name} and {other} sign a treaty{terms}: {gone} are folded into {into}, one people now."));
                        } else if *treaty {
                            log.push(tick, "council", None, &[], format!("The {name} and {} sign a treaty{terms}.", people_name(world, from)));
                        } else if *ally {
                            world.ally(fid, from, true, *secret);
                            let text = format!("The {name} and {} swear {}{terms}.", people_name(world, from), if *secret { "an alliance in secret: no other people hears of it" } else { "an alliance" });
                            tell_pact(world, fid, from, text, log);
                        } else {
                            world.peace(fid, from, tick + TRUCE_DAYS * 24);
                            log.push(tick, "council", None, &[], format!("The {name} and {} make peace{terms}; neither may make war on the other until Day {}.", people_name(world, from), day_of(tick) + TRUCE_DAYS));
                        }
                    }
                }
            }
            Motion::JoinWar { ally, against } => match diplomacy_bar(world, fid, against, "war") {
                Some(why) => done += &format!(" But {why}."),
                None => {
                    world.war(fid, against);
                    // A secret ally who marches comes to light.
                    let out = if world.factions[fid].secret.contains(ally) { world.ally(fid, ally, true, false); " Their secret alliance is out." } else { "" };
                    log.push_data(tick, "council", None, &[], format!("The {name} join {}'s war and declare war on you.{out}", people_name(world, ally)), json!({"news_for": against}));
                }
            },
            Motion::Law { .. } | Motion::Repeal { .. } | Motion::Creed { .. } | Motion::Aim { .. } => {
                if !enact_law(world, fid, &p.motion) {
                    done += match p.motion { Motion::Law { replaces: None, .. } => " But the book of laws is full.", Motion::Aim { .. } => " But that aim is already gone.", _ => " But that law is already gone." };
                }
            }
        }
        log.push_data(tick, "council", Some(&home), &[&p.by], done, json!({"news_for": fid}));
    }
}

/// Goods priced in a pack, sold as from a stall to anyone where its owner stands awake.
/// Roadman George hauled 26 planks 14h for Alban's order #44418 (525 coins), and on arrival Corvin
/// bought them out of his pack at 6 each (session 912): what an open order of oneself or one's
/// people wants is not cried.
pub fn tray(world: &World, o: &Character) -> Stall {
    let owed = |k: &str| world.orders.iter().filter(|w| !w.ready && w.item == k && w.by != o.id && (w.maker == o.id || w.maker == o.faction)).map(|w| w.count).sum::<u32>();
    let goods: Bag = o.wares.keys().filter_map(|k| o.inventory.get(k).map(|n| n.saturating_sub(owed(k))).filter(|n| *n > 0).map(|n| (k.clone(), n))).collect();
    Stall { place: o.place.clone(), name: format!("{}'s pack", o.name), goods, prices: o.wares.clone(), till: 0 }
}

/// What a buyer asking a stall for `k` gets: `k`, else what passes for it there (the paste garnets
/// the Brotherhood asked for to sell as cut ones, proposal of session 518).
fn stall_key(content: &Content, goods: &Bag, k: &str) -> String {
    if goods.contains_key(k) {
        return k.into();
    }
    goods.keys().find(|g| content.sold_as(g) == k).cloned().unwrap_or_else(|| k.into())
}

/// What `c` may buy here: the stalls, then the packs of those here who cry their wares (true), by owner.
pub fn stalls_here(world: &World, c: &Character) -> Vec<(String, Stall, bool)> {
    let stalls = world.stalls.iter().filter(|(o, st)| **o != c.id && st.place == c.place).map(|(o, st)| (o.clone(), st.clone(), false));
    let packs = present(world, &c.id).into_iter().filter(|o| !o.asleep && !o.wares.is_empty()).map(|o| (o.id.clone(), tray(world, o), true));
    stalls.chain(packs).filter(|(_, st, _)| !st.goods.is_empty()).collect()
}

/// Those an option reaches, or "anyone here" when it reaches all who stand here (HERE names them):
/// the same six to eight names ran in talk, teach and give at Bloodbriar (Oct 30 2026).
fn whom(ids: &[&str], here: usize) -> String {
    if ids.len() >= 3 && ids.len() == here { "anyone here".into() } else { ids.join(", ") }
}

pub fn present<'a>(world: &'a World, cid: &str) -> Vec<&'a Character> {
    let me = &world.characters[cid];
    world
        .characters
        .values()
        .filter(|c| c.id != cid && c.alive && c.place == me.place && !travelling(c))
        .filter(|c| c.faction == me.faction || !world.hideout(&c.faction, &c.place))
        .collect()
}

/// The farthest a glass `c` carries sees, in hours of road; 0 without one, or on the road.
pub fn sight(content: &Content, c: &Character) -> u64 {
    if travelling(c) {
        return 0;
    }
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(i, _)| content.items.get(i)).map(|d| d.sees as u64).max().unwrap_or(0)
}

/// Other peoples' folk a spyglass shows at the places within its reach, with the hours to each:
/// a watchtower one carries. Those inside a hideout stay hidden.
pub fn in_sight<'a>(world: &'a World, content: &Content, c: &Character) -> Vec<(&'a Character, u64)> {
    let reach = sight(content, c);
    if reach == 0 {
        return vec![];
    }
    let far = world.distances(&c.place, &c.id);
    world.characters.values()
        .filter(|o| o.alive && o.faction != c.faction && o.place != c.place && !world.hideout(&o.faction, &o.place))
        .filter_map(|o| far.get(&o.place).filter(|h| **h <= reach).map(|h| (o, *h)))
        .collect()
}

fn is_present(world: &World, cid: &str, other: &str) -> bool {
    present(world, cid).iter().any(|c| c.id == other)
}

/// Carry out an agreed offer: `to` gets `give` (or a debt for it), `from`
/// gets `want`, if both still stand together and hold their side.
pub fn settle(world: &mut World, content: &Content, o: &Offer, log: &mut Log) -> Result<(), String> {
    let (from, to) = (&world.characters[&o.from], &world.characters[&o.to]);
    let (from_name, to_name, here) = (from.name.clone(), to.name.clone(), from.place.clone());
    if (to.place != here && !o.bird) || !to.alive || !from.alive {
        return Err(format!("{to_name} is no longer beside {from_name}"));
    }
    if !char_has(to, &o.want) {
        return Err(format!("{to_name} doesn't have {}", bag_text_coins(content, &o.want)));
    }
    if o.pay_later_hours == 0 && !char_has(from, &o.give) {
        return Err(format!("{from_name} doesn't have {}", bag_text_coins(content, &o.give)));
    }
    let tick = world.tick;
    if o.pay_later_hours == 0 {
        char_take(world.characters.get_mut(&o.from).unwrap(), &o.give);
        char_give(world.characters.get_mut(&o.to).unwrap(), &o.give);
    } else {
        let id = world.new_id();
        world.contracts.push(Contract { id, debtor: o.from.clone(), creditor: o.to.clone(), owed: o.give.clone(), due: tick + o.pay_later_hours as u64, status: Deal::Open });
    }
    char_take(world.characters.get_mut(&o.to).unwrap(), &o.want);
    char_give(world.characters.get_mut(&o.from).unwrap(), &o.want);
    eat_now(world, content, &o.from);
    eat_now(world, content, &o.to);
    // "accepts offer #2142: 4 bread for 2 wheat" left Edda handing Petra the bread again (lab, Day 98).
    let (give, want) = (bag_text_coins(content, &o.give), bag_text_coins(content, &o.want));
    let done = if o.pay_later_hours > 0 { format!("{from_name} gets {want} now and owes {to_name} {give} within {}h", o.pay_later_hours) } else { format!("{to_name} got {give}, {from_name} got {want}") };
    let (place, how) = if o.bird { (None, "seal it by bird") } else { (Some(here.as_str()), "shake on it") };
    log.push(tick, "trade", place, &[&o.from, &o.to], format!("{to_name} and {from_name} {how}; {done}."));
    Ok(())
}

/// Move goods or coins from one person to another beside them, at once. Used
/// by the give verb and by a gift made while talking.
pub fn hand_over(world: &mut World, content: &Content, from: &str, to: &str, items: &Bag, log: &mut Log) -> Result<(), String> {
    let items = norm_bag(content, items);
    bag_parse_check(content, &items)?;
    if !is_present(world, from, to) {
        return Err(not_here(world, from, to));
    }
    hand_out(world, content, from, &items)?;
    char_give(world.characters.get_mut(to).unwrap(), &items);
    eat_now(world, content, to);
    let text = format!("{} gives {} to {}.", world.char_name(from), bag_text_coins(content, &items), world.char_name(to));
    log.push(world.tick, "give", Some(&world.characters[from].place.clone()), &[from, to], text);
    // Rufus and Corvin spent ten ideas in session 700 on a casket whose lid poisons whoever opens
    // it, not a thief who reaches in: a gift springs on the one handed it. Rufus wanted a catch
    // so a casket could pass between brothers unsprung (four ideas, session 745).
    let caught = items.keys().any(|k| content.items.get(k).is_some_and(|d| d.catches));
    if let Some((k, harm)) = items.keys().find_map(|k| content.items.get(k).filter(|d| d.opens > 0.0).map(|d| (k.clone(), d.opens))).filter(|_| !caught) {
        opened(world, content, to, &k, harm, from, log);
    }
    // Aki spread a false word of Vaelith and wanted to send him a written apology (session 856).
    let letters: Bag = items.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.amends > 0)).map(|(k, n)| (k.clone(), *n)).collect();
    if !letters.is_empty() {
        let by = letters.iter().map(|(k, n)| content.items[k].amends * *n as i32).sum();
        let t = world.characters.get_mut(to).unwrap();
        for (k, n) in letters.iter().filter(|(k, _)| !content.items[*k].token) {
            bag_take(&mut t.inventory, k, *n);
        }
        let cap = if letters.keys().any(|k| content.items[k].token) { TOKEN_TRUST } else { AMENDS_TRUST };
        make_amends(world, from, to, by, cap);
    }
    // A gift, not a debt paid: it keeps generosity, and the generous win the one given to.
    if !world.contracts.iter().any(|k| k.status == Deal::Open && k.debtor == from && k.creditor == to) {
        // A treasure given wins the one given it, by its worth: the masterworks were made by no one.
        let worth: u32 = items.iter().filter_map(|(k, n)| content.items.get(k).filter(|d| d.treasure).map(|d| d.value * n)).sum();
        let won = if worth > 0 { (worth / crate::state::TREASURE_TRUST).max(1) as i32 } else { 0 };
        let generous = i32::from(virtue_of(content, &world.characters[from]).is_some_and(|v| v.generous));
        if won + generous > 0 {
            let r = world.characters.get_mut(to).unwrap().mind.relations.entry(from.to_string()).or_default();
            r.shift(won + generous);
        }
        live(world, content, from, "give", log);
    }
    settle_debts(world, content, from, to, &items, log);
    Ok(())
}

/// The first letter of amends one carries, to go by bird with a message.
fn amends_carried(content: &Content, c: &Character) -> Option<String> {
    c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.amends > 0)).map(|(k, _)| k.clone())
}

/// A letter of amends read: trust lost comes back, up to a fair word (a love token: fondness), never past it.
fn make_amends(world: &mut World, from: &str, to: &str, by: i32, cap: i32) {
    let r = world.characters.get_mut(to).unwrap().mind.relations.entry(from.to_string()).or_default();
    r.trust = r.trust.max((r.trust + by).min(cap));
}

/// The hungry eat what they are handed at once. Rufus Slyshread, hunger 100, was given a
/// loaf and in the same hour gave it to the Wardens' stockpile, then starved (session 231).
fn eat_now(world: &mut World, content: &Content, cid: &str) {
    if world.has_needs(&world.characters[cid]) {
        crate::sim::auto_consume(world.characters.get_mut(cid).unwrap(), content);
    }
}

pub fn skill_level(c: &Character, skill: &str) -> u32 {
    level(c.skills.get(skill).copied().unwrap_or(0.0))
}

/// A master works faster with a flattening curve: level 9 2.5x, 25 3.5x, 100 6x. At
/// 1 + 0.2 a level Edda milled 10.4 times a novice at level 47 and Ashford held 2000 flour (session 146).
fn skill_mult(c: &Character, skill: &str) -> f32 {
    (1.0 + 0.5 * (skill_level(c, skill) as f32).sqrt()) * if c.boons.contains_key("work") { crate::content::WELL_FED } else { 1.0 }
        * if c.boons.contains_key("hangover") { crate::content::HANGOVER } else { 1.0 }
}

/// The best tool held for a skill.
/// Whether a thing serves this one: some answer only to the hand they were made for.
fn serves(i: &crate::content::ItemDef, c: &Character) -> bool {
    i.only.is_empty() || i.only == c.id
}

fn tool<'a>(c: &Character, content: &'a Content, skill: &str) -> Option<(&'a str, f32)> {
    c.inventory
        .iter()
        .filter(|(_, n)| **n > 0)
        .filter_map(|(id, _)| content.items.get_key_value(id.as_str()))
        // A tool helps the work it is made for: iron tools baked, brewed and played a tune once.
        .filter(|(_, i)| i.work > 0.0 && i.skills.iter().any(|s| s == skill) && serves(i, c))
        .map(|(id, i)| (id.as_str(), i.work))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

pub fn tool_mult(c: &Character, content: &Content, skill: &str) -> f32 {
    tool(c, content, skill).map_or(1.0, |t| t.1)
}

/// An explorer's kit, chart or needle counts as levels of exploring: work 1.3 is +3.
/// A ruin-reader's lens adds its levels where old writing lies (Seraphine's idea, session 901).
const RUIN_KINDS: [&str; 5] = ["ruin", "barrow", "necropolis", "abbey", "strongroom"];

fn explore_level(c: &Character, content: &Content, kind: &str) -> u32 {
    let ruin = RUIN_KINDS.contains(&kind);
    let lens = if ruin { c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(i, _)| content.items.get(i)).map(|d| d.reads_ruins).max().unwrap_or(0) } else { 0 };
    skill_level(c, "exploring") + ((tool_mult(c, content, "exploring") - 1.0) * 10.0).round() as u32 + lens
}

/// Boots name "travel" in their skills; iron tools do not shorten a road.
fn boots<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    c.inventory
        .iter()
        .filter(|(_, n)| **n > 0)
        .filter_map(|(id, _)| content.items.get_key_value(id.as_str()))
        .filter(|(_, i)| i.work > 0.0 && i.skills.iter().any(|s| s == "travel"))
        .map(|(id, i)| (id.as_str(), i.work))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// A journey's hours, cut by the boots one wears.
pub fn journey(c: &Character, content: &Content, hours: u64) -> u64 {
    boots(c, content).map_or(hours, |(_, w)| ((hours as f32 / w).round() as u64).max(1))
}

/// A beast one tamed that bears a rider, here and at rest, with its saddle in one's pack.
/// Old Dirty Bastard went for a Tidewood bear "to ride once it trusts me" (session 709).
fn mount(world: &World, c: &Character) -> Option<(u64, f32)> {
    world.creatures.iter().filter(|m| m.owner.as_deref() == Some(c.id.as_str()) && m.place == c.place && m.heading.is_none() && m.busy_until <= world.tick)
        .filter_map(|m| world.creature_kinds.get(&m.kind).filter(|k| k.rides > 1.0 && c.inventory.get(&k.saddle).is_some_and(|n| *n > 0)).map(|k| (m.id, k.rides)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// A journey's hours on the faster of one's boots and one's mount.
pub fn ride_hours(world: &World, content: &Content, c: &Character, hours: u64) -> u64 {
    let walked = journey(c, content, hours);
    mount(world, c).map_or(walked, |(_, r)| walked.min(((hours as f32 / r).round() as u64).max(1)))
}

/// The best thing carried to pry with (a listening cup, an eavesdropper's horn).
fn ear<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    c.inventory
        .iter()
        .filter(|(_, n)| **n > 0)
        .filter_map(|(id, _)| content.items.get_key_value(id.as_str()))
        .filter(|(_, i)| i.pries > 0.0)
        .map(|(id, i)| (id.as_str(), i.pries))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// The best weapon, armor, shield, ammo and ward (a lantern) held.
/// The skill one's own weapon is fought with; bare hands have none.
pub fn arm<'a>(c: &Character, content: &'a Content) -> Option<&'a str> {
    wielded(c, content).0.map(|k| content.items[k].arm.as_str()).filter(|a| !a.is_empty())
}

/// The weapons one fights with, near and far: of each, the one carried in the skill one knows
/// best (the strongest at a tie). One fought with the strongest carried, so it paid to hoard
/// arms of every kind; now carrying more changes nothing, and one fights as one has learnt.
pub fn weapons<'a>(c: &Character, content: &'a Content) -> [Option<&'a str>; 2] {
    [false, true].map(|far| {
        c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(id, _)| content.items.get_key_value(id.as_str()))
            .filter(|(_, i)| i.kind == "weapon" && i.power > 0 && i.ranged == far && serves(i, c))
            .max_by_key(|(_, i)| (skill_level(c, &i.arm), i.power)).map(|(id, _)| id.as_str())
    })
}

/// One's own weapon and the other one carried: the far one leads when its skill is the greater
/// (an archer shoots from the back and draws the near one once reached), else the near one
/// (the far one is loosed in the opening round only).
pub fn wielded<'a>(c: &Character, content: &'a Content) -> (Option<&'a str>, Option<&'a str>) {
    let lvl = |k: &str| skill_level(c, &content.items[k].arm);
    match weapons(c, content) {
        [Some(n), Some(f)] if lvl(f) > lvl(n) => (Some(f), Some(n)),
        [None, f] => (f, None),
        [n, f] => (n, f),
    }
}

/// Bare hands fight at half one's best weapon skill (Corvin, at 20, carried no weapon).
pub fn arm_level(c: &Character, content: &Content) -> u32 {
    match arm(c, content) {
        Some(a) => skill_level(c, a),
        None => content.items.values().filter(|i| !i.arm.is_empty()).map(|i| skill_level(c, &i.arm)).max().unwrap_or(0) / 2,
    }
}

/// Might: one's best level in the skills of a hardy trade (heavy work and arms).
pub fn might(c: &Character, content: &Content) -> u32 {
    content.professions.values().filter(|p| p.hardy).flat_map(|p| &p.skills).map(|s| skill_level(c, s)).max().unwrap_or(0)
}

/// Might that carries one point of bulk.
pub const MIGHT_PER_BULK: u32 = 10;

/// How heavy one's armor and shield are for them (their bulk past what one's might carries), and
/// the heaviest piece. The best armor was always worth carrying: six in w1 wore fine mail, a
/// thief and an archer among them (Oct 25 2026).
pub fn burden<'a>(c: &Character, content: &'a Content) -> (u32, Option<&'a str>) {
    let worn: Vec<&str> = gear(c, content).into_iter().map(|g| g.0).filter(|k| content.items[*k].bulk > 0).collect();
    let b = worn.iter().map(|k| content.items[*k].bulk).sum::<u32>().saturating_sub(might(c, content) / MIGHT_PER_BULK);
    (b, worn.into_iter().max_by_key(|k| content.items[*k].bulk).filter(|_| b > 0))
}

/// How many times likelier a thief is caught in armor too heavy for them.
pub fn clank(c: &Character, content: &Content) -> f64 {
    1.0 + 0.5 * burden(c, content).0 as f64
}

/// A weapon one would not fight with, for one who carries one of its reach in a skill they know better.
fn unwielded(c: &Character, content: &Content, k: &str) -> String {
    let Some(d) = content.items.get(k).filter(|d| d.kind == "weapon") else { return String::new() };
    match weapons(c, content)[d.ranged as usize].map(|m| &content.items[m]) {
        Some(h) if skill_level(c, &h.arm) > skill_level(c, &d.arm) => format!(" (you would fight on with your {}, your {} being the greater)", h.name, h.arm),
        _ => String::new(),
    }
}

/// What one fights with: one's own weapon first, the other one, then the best armor, shield,
/// ammo (for a weapon fought with) and ward carried.
pub fn gear<'a>(c: &Character, content: &'a Content) -> Vec<(&'a str, i32)> {
    let (main, other) = wielded(c, content);
    let arms: Vec<(&str, i32)> = main.into_iter().chain(other).map(|k| (k, content.items[k].power)).collect();
    let fits = |i: &crate::content::ItemDef| i.with.is_empty() || i.with.iter().any(|w| arms.iter().any(|a| a.0 == w));
    let rest: Vec<(&str, i32)> = ["armor", "shield", "ammo", "ward"]
        .iter()
        .filter_map(|kind| {
            c.inventory
                .iter()
                .filter(|(_, n)| **n > 0)
                .filter_map(|(id, _)| content.items.get_key_value(id.as_str()))
                .filter(|(_, i)| i.kind == *kind && i.power > 0 && fits(i) && serves(i, c))
                .map(|(id, i)| (id.as_str(), i.power))
                .max_by_key(|g| g.1)
        })
        .collect();
    [arms, rest].concat()
}

/// Tools and gear wear out: a job may break the tool used for `skill`, a
/// fight (no skill) the weapon or armor. Smiths and leatherworkers stay busy.
pub fn wear(world: &mut World, content: &Content, cid: &str, skill: Option<&str>, log: &mut Log) {
    let c = &world.characters[cid];
    let used: Vec<&str> = match skill {
        Some("travel") => boots(c, content).map(|t| t.0).into_iter().collect(),
        Some("sleep") => bedding(c, content).filter(|b| b.1 > shelter(world, content, c).0).map(|b| b.0).into_iter().collect(),
        Some("light") => lamp(c, content).filter(|_| in_the_dark(world, c)).map(|l| l.0).into_iter().collect(),
        Some("pry") => ear(c, content).map(|t| t.0).into_iter().collect(),
        Some("tame") => halter(c, content).map(|t| t.0).into_iter().collect(),
        Some("deft") => gloves(c, content).map(|t| t.0).into_iter().collect(),
        Some("litter") => c.inventory.keys().filter_map(|k| content.items.get_key_value(k)).filter(|(_, d)| d.mends > 0.0).max_by(|a, b| a.1.mends.total_cmp(&b.1.mends)).map(|(id, _)| id.as_str()).into_iter().collect(),
        Some(s) if content.items.contains_key(s) => vec![s],
        Some(s) => tool(c, content, s).map(|t| t.0).into_iter().collect(),
        None => gear(c, content).into_iter().map(|g| g.0).collect(),
    };
    let mut rng = rand::thread_rng();
    for id in used {
        if rng.gen_bool(content.items[id].wear.clamp(0.0, 1.0) as f64) {
            let c = world.characters.get_mut(cid).unwrap();
            bag_take(&mut c.inventory, id, 1);
            let broken = format!("broken_{id}");
            let kept = content.items.contains_key(&broken);
            if kept {
                bag_add(&mut c.inventory, &broken, 1);
            }
            let place = c.place.clone();
            log.push(world.tick, "broke", Some(&place), &[cid], format!("{}'s {} breaks{}.", world.char_name(cid), content.item_name(id), if kept { "; it can be mended" } else { "" }));
        }
    }
}

/// A skilled healer nearly always breaks a fever; anyone else, about a third of the time.
/// Sickbeds (an infirmary where the tender stands) add a third again.
fn cure_odds(world: &World, c: &Character, content: &Content) -> f32 {
    let beds = if world.station_level(&c.place, "infirmary", content) > 0 { 0.3 } else { 0.0 };
    (0.3 + beds + 0.04 * skill_level(c, &content.fever.skill) as f32).min(1.0)
}

/// The least of the healing items one carries.
fn rousing(c: &Character, content: &Content) -> Option<String> {
    c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.rouses)).map(|(k, _)| k.clone())
}

/// A healer's hands get more from a remedy than its hurt bearer does: x1 untrained, x2 at
/// herbalism 25, more with a surgeon's kit (Veyra, herbalism 33, could only hand salves over, session 454).
fn dressing(c: &Character, content: &Content) -> f32 {
    (1.0 + skill_level(c, &content.fever.skill) as f32 / 25.0) * tool_mult(c, content, &content.fever.skill)
}

fn remedy(c: &Character, content: &Content) -> Option<String> {
    c.inventory.keys().filter(|k| content.items.get(*k).is_some_and(|d| d.heal > 0)).min_by_key(|k| content.items[*k].heal).cloned()
}

/// A fever takes someone unless they carry a ward, which it uses up.
pub fn fall_ill(world: &mut World, content: &Content, id: &str, log: &mut Log) -> bool {
    let tick = world.tick;
    let c = world.characters.get_mut(id).unwrap();
    if let Some(w) = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.wards_fever)).cloned() {
        bag_take(&mut c.inventory, &w, 1);
        let text = format!("A fever comes for {}, but their {} holds it off.", c.name, content.item_name(&w));
        log.push(tick, "fever", Some(&c.place.clone()), &[id], text);
        return false;
    }
    c.fever = Some(tick + content.fever.hours);
    true
}

/// Levels one person can hold in all: seven skills at 100.
pub const SKILL_CAP: u32 = 700;

/// Practice teaches the same up to level 80, then steeply less: a third as much at 88, a sixth at 100.
/// It once slowed from the first level (a third as much at 50): masters rose a level a month.
/// Past the cap, the skill longest unused fades a level at a time.
pub fn practice(tick: u64, c: &mut Character, skill: &str, hours: f32) {
    c.skill_used.insert(skill.to_string(), tick);
    let slow = 1.0 + skill_level(c, skill).saturating_sub(80) as f32 / 4.0;
    *c.skills.entry(skill.to_string()).or_insert(0.0) += hours / slow;
    while skill_total(c) > SKILL_CAP {
        let Some(old) = fading_skill(c).filter(|k| k != skill) else { break };
        let l = skill_level(c, &old) - 1;
        if l == 0 {
            c.skills.remove(&old);
        } else {
            c.skills.insert(old, (l * l) as f32);
        }
    }
}

/// What a crew gets done beside one alone.
pub const CREW: f32 = 1.25;

/// The skill a piece of work practises.
pub fn work_skill(a: &crate::state::Activity) -> Option<&str> {
    match a.action {
        Action::Work { .. } => Some("building"),
        _ => a.practice.as_deref(),
    }
}

/// Whether one works at `skill` beside others here, awake: everyone worked alone, and nothing
/// made working beside another worth more (w1, Oct 2026).
pub fn crewed(world: &World, cid: &str, skill: &str) -> bool {
    crew_count(world, cid, skill) > 0
}

/// How many others here are at work at `skill` beside one.
pub fn crew_count(world: &World, cid: &str, skill: &str) -> u32 {
    present(world, cid).into_iter().filter(|o| !o.asleep && o.activity.as_ref().and_then(work_skill) == Some(skill)).count() as u32
}

/// Whether `master` is a far better hand at `skill` than one at `level`: twice it and five more.
pub fn leads(master: u32, level: u32) -> bool {
    master >= (2 * level).max(level + 5)
}

/// Whether a far better hand works at `skill` beside one here: they learn twice as fast. Sherlock
/// waited hours for Malachias at the training yard and nothing made a master worth drilling beside (Day 2614).
pub fn mentored(world: &World, cid: &str, skill: &str) -> bool {
    let mine = skill_level(&world.characters[cid], skill);
    present(world, cid).into_iter().any(|o| !o.asleep && o.activity.as_ref().and_then(work_skill) == Some(skill) && leads(skill_level(o, skill), mine))
}

/// A master's treatise that still teaches one at `skill`: carried, else shelved (true) in their
/// people's store at home beside a bookcase, where it does not wear.
fn treatise<'a>(world: &World, content: &'a Content, c: &Character, skill: &str) -> Option<(&'a str, bool)> {
    let mine = skill_level(c, skill);
    let book = |bag: &Bag| bag.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k.as_str())).find(|(_, d)| d.teaches > mine && d.skills.iter().any(|s| s == skill)).map(|(k, _)| k.as_str());
    if let Some(b) = book(&c.inventory) {
        return Some((b, false));
    }
    let store = &world.factions.get(&c.faction).filter(|f| f.home == c.place)?.stockpile;
    let shelved = store.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.shelves));
    shelved.then(|| book(store)).flatten().map(|b| (b, true))
}

/// One starts work at `skill`: they and those already at it here learn as a crew (the first at work
/// once got nothing of the quarter more the view promised "each of you"), and each from a far better hand.
fn crew_up(world: &mut World, content: &Content, cid: &str, skill: &str, log: &mut Log) {
    let book = treatise(world, content, &world.characters[cid], skill);
    let (crew, mentor) = (crew_count(world, cid, skill), book.is_some() || mentored(world, cid, skill));
    if let Some((b, false)) = book {
        wear(world, content, cid, Some(b), log);
    }
    let mine = skill_level(&world.characters[cid], skill);
    let others: Vec<String> = present(world, cid).into_iter().filter(|o| !o.asleep).map(|o| o.id.clone()).collect();
    for o in others {
        let o = world.characters.get_mut(&o).unwrap();
        let theirs = skill_level(o, skill);
        if let Some(a) = o.activity.as_mut().filter(|a| a.practice.as_deref() == Some(skill)) {
            a.crew = true;
            a.crew_size = a.crew_size.max(crew);
            a.mentor |= leads(mine, theirs);
        }
    }
    if let Some(a) = world.characters.get_mut(cid).unwrap().activity.as_mut() {
        (a.practice, a.crew, a.crew_size, a.mentor) = (Some(skill.to_string()), crew > 0, crew, mentor);
    }
}

/// How much more one learns beside others: a quarter for each other at the work, up to three (the
/// user, Oct 30 2026: together one learns better), twice beside a far better hand.
fn learning(crew: u32, mentor: bool) -> f32 {
    (1.0 + (CREW - 1.0) * crew.min(3) as f32) * if mentor { 2.0 } else { 1.0 }
}

/// Days one keeps one's professions before changing them again.
pub const PROFESSION_DAYS: u64 = 3;

/// Why `verb` is not this person's to do, or None: a deed some profession names (a builder's
/// foundations) is open only to that trade; deeds no profession names are anyone's.
pub fn set_aside(content: &Content, c: &Character, verb: &str) -> Option<String> {
    let by: Vec<&str> = content.professions.iter().filter(|(_, d)| d.verbs.iter().any(|v| v == verb)).map(|(k, _)| k.as_str()).collect();
    if by.is_empty() || c.professions.is_empty() || c.professions.iter().any(|p| by.contains(&p.as_str())) {
        return None;
    }
    Some(format!("only a {} may {verb}; you may take up the trade at night", by.join(" or ")))
}

pub fn skill_total(c: &Character) -> u32 {
    c.skills.values().map(|x| level(*x)).sum()
}

/// The skill that fades first once the cap is reached: the one used longest ago.
pub fn fading_skill(c: &Character) -> Option<String> {
    c.skills.iter().filter(|(_, x)| level(**x) > 0).min_by_key(|(k, _)| c.skill_used.get(*k).copied().unwrap_or(0)).map(|(k, _)| k.clone())
}

/// Expected units from gathering `hours` at a resource.
/// Where a people's bone shrine stands and its minions hold the place, the land is the
/// dead's: the living gather there at 60%, the dead at 125%, until the guards are broken.
pub fn dead_land(world: &World, content: &Content, place: &str) -> Option<String> {
    world.places[place].buildings.iter()
        .filter(|b| content.buildings.get(&b.kind).is_some_and(|d| d.blights))
        .filter_map(|b| b.faction.clone())
        .find(|f| !crate::creatures::holders(world, f, place).is_empty())
}

pub fn land_mult(world: &World, content: &Content, c: &Character) -> f32 {
    match dead_land(world, content, &c.place) {
        None => 1.0,
        Some(_) if world.has_needs(c) => 0.6,
        Some(_) => 1.25,
    }
}

/// Hours awake (less what sleep gave back) at which one tires, is worn out, and drops asleep where one stands.
pub const TIRED: f32 = 18.0;
pub const SPENT: f32 = 36.0;
pub const COLLAPSE: f32 = 72.0;

/// How tiredness slows work and fighting: a night without sleep costs a quarter, two cost half.
pub fn vigour(content: &Content, c: &Character) -> f32 {
    let shaky = if c.craving < crave_after(c) { 1.0 } else { shaking(content, c) };
    shaky * if c.tired >= SPENT { 0.5 } else if c.tired >= TIRED { 0.75 } else { 1.0 }
}

/// How hard one works and fights while one's hands shake: a weakened flaw shakes them half as much.
pub fn shaking(content: &Content, c: &Character) -> f32 {
    let s = flaw_of(content, c).map_or(1.0, |f| if f.shake > 0.0 { f.shake } else { 0.6 });
    if c.eased { (1.0 + s) / 2.0 } else { s }
}

/// Hours without what a flaw craves before the hands shake (work and fights at 60%, greed 80%).
pub const CRAVE: u32 = 24;
/// Hours sober before a drunkard reaches for the drink carried.
pub const THIRST_AGAIN: u32 = 6;
/// Hours of a vow kept that weaken a flaw, and as many again that end it.
pub const VOW_HOURS: u32 = 7 * 24;
/// Strong drink taken lately (halved each day) that makes a drunkard of one with no flaw.
pub const HABIT: u32 = 8;
/// Coins one must lose to a thief or a robber at once to take greed from it.
pub const ROBBED: u32 = 50;

/// A weakened flaw hungers half as often.
pub fn crave_after(c: &Character) -> u32 {
    if c.eased { 2 * CRAVE } else { CRAVE }
}

/// One's flaw, if one has one.
pub fn flaw_of<'a>(content: &'a Content, c: &Character) -> Option<&'a crate::content::FlawDef> {
    content.flaws.get(&c.flaw)
}

/// A flaw's hunger, held to by the engine so no model reasons it away: a craved drink carried
/// is drunk once the thirst for it comes back, a growing purse calms greed, drunkenness wears off.
/// A vow kept weakens the flaw and then ends it, the faster beside one sworn to one by an oath;
/// a drink taken breaks the vow and makes it strong again. One with no flaw who drinks too often
/// becomes a drunkard.
pub fn indulge(world: &mut World, content: &Content, cid: &str, log: &mut Log) {
    let tick = world.tick;
    let c = &world.characters[cid];
    let sworn = c.vowed && world.oaths.iter().any(|p| p.members.iter().any(|m| m == cid)
        && p.members.iter().any(|m| m != cid && world.characters.get(m).is_some_and(|o| o.alive && o.place == c.place)));
    let c = world.characters.get_mut(cid).unwrap();
    if tick % 24 == 0 {
        c.tipple /= 2;
    }
    c.drunk = c.drunk.saturating_sub(1);
    let (name, place) = (c.name.clone(), c.place.clone());
    // A good word earned when three kept words were enough (18 of 24 carried one) waits for the ten.
    if virtue_of(content, c).is_some_and(|v| v.grows_from == "word") && c.word < WORD {
        c.virtue.clear();
    }
    // A virtue not lived fades, and then is gone.
    if let Some(v) = virtue_of(content, c).filter(|v| v.fade_days > 0) {
        c.idle += 1;
        if c.idle >= v.fade_days * 24 {
            c.idle = 0;
            if c.fading {
                (c.virtue, c.fading) = (String::new(), false);
                log.push(tick, "virtue", Some(&place), &[cid], format!("{name}'s {} is gone, for want of living it.", v.name));
            } else {
                c.fading = true;
                log.push(tick, "virtue", Some(&place), &[cid], format!("{name}'s {} fades for want of living it.", v.name));
            }
        }
    }
    let c = world.characters.get_mut(cid).unwrap();
    if c.tipple >= HABIT / 2 {
        betray(world, content, cid, "drink", log);
    }
    let c = world.characters.get_mut(cid).unwrap();
    let Some(f) = flaw_of(content, c) else {
        if c.tipple >= HABIT {
            afflict(world, content, cid, "habit", log);
        }
        return;
    };
    if c.vowed {
        c.kept += if sworn { 2 } else { 1 };
        if c.kept >= VOW_HOURS {
            c.kept = 0;
            if c.eased {
                c.flaw.clear();
                (c.eased, c.vowed, c.craving, c.drunk) = (false, false, 0, 0);
                c.mind.memories.push(Memory { tick, text: format!("I kept my vow and mastered my {}.", f.name) });
                log.push(tick, "flaw", Some(&place), &[cid], format!("{name} has kept their vow: their {} is mastered.", f.name));
                grant(world, content, cid, &f.name, log);
                return;
            }
            c.eased = true;
            log.push(tick, "flaw", Some(&place), &[cid], format!("{name}'s {} loosens its hold: a week of their vow kept.", f.name));
        }
    }
    if f.craves.is_empty() {
        return;
    }
    c.craving += 1;
    if f.craves.iter().any(|k| k == COINS) && c.coins > c.purse {
        c.craving = 0;
    }
    c.purse = c.coins;
    let thirst = if c.eased { 2 * THIRST_AGAIN } else { THIRST_AGAIN };
    if c.drunk > 0 || c.craving < thirst || c.asleep {
        return;
    }
    // Rufus sought a bitter cordial that steadies a drinker's hands without loosening his tongue (session 733).
    if let Some(k) = c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.steadies)).map(|(k, _)| k.clone()).filter(|_| !f.craves.iter().any(|k| k == COINS)) {
        bag_take(&mut c.inventory, &k, 1);
        c.craving = 0;
        log.push(tick, "drink", Some(&place), &[cid], format!("{name} takes a {} instead of the cup: the thirst passes and the hands steady.", content.item_name(&k)));
        return;
    }
    let Some(k) = f.craves.iter().find(|k| c.inventory.get(*k).is_some_and(|n| *n > 0)).cloned() else { return };
    bag_take(&mut c.inventory, &k, 1);
    c.thirst = (c.thirst - content.items[&k].thirst as f32).max(0.0);
    (c.craving, c.drunk, c.blurt) = (0, if c.eased { f.drunk_hours.div_ceil(2) } else { f.drunk_hours }, f.blurts);
    let fall = if c.vowed { " Their vow is broken, and the drink has them as strongly as ever." } else if c.eased { " The drink has them as strongly as ever." } else { "" };
    (c.vowed, c.eased, c.kept) = (false, false, 0);
    log.push(tick, "drink", Some(&place), &[cid], format!("{name} drains a {} and is drunk again.{fall}", content.item_name(&k)));
}

/// What befell one gives one the flaw it breeds (`FlawDef::gained_by`), if one has none.
/// The same blow to one who has it already breaks a vow against it and makes it strong again.
pub fn afflict(world: &mut World, content: &Content, cid: &str, how: &str, log: &mut Log) {
    let tick = world.tick;
    let Some((id, f)) = content.flaws.iter().find(|(_, f)| f.gained_by == how) else { return };
    if f.chance > 0.0 && !rand::thread_rng().gen_bool(f.chance.min(1.0)) {
        return;
    }
    let Some(c) = world.characters.get_mut(cid).filter(|c| c.alive) else { return };
    let (name, place) = (c.name.clone(), c.place.clone());
    if flaw_of(content, c).is_some_and(|g| g.gained_by == how) {
        if c.vowed || c.eased {
            let vow = if c.vowed { ", and their vow with it" } else { "" };
            (c.vowed, c.eased, c.kept) = (false, false, 0);
            log.push(tick, "flaw", Some(&place), &[cid], format!("{name}'s {} takes hold of them again{vow}.", f.name));
        }
        return;
    }
    if !c.flaw.is_empty() {
        return;
    }
    c.flaw = id.clone();
    (c.eased, c.vowed, c.kept, c.craving, c.tipple, c.purse) = (false, false, 0, 0, 0, c.coins);
    log.push(tick, "flaw", Some(&place), &[cid], format!("{name} {}", f.onset));
}

/// Debts repaid and orders delivered in a row, no debt broken, that make a good word.
pub const WORD: u32 = 10;

/// One's virtue, if one has one.
pub fn virtue_of<'a>(content: &'a Content, c: &Character) -> Option<&'a crate::content::VirtueDef> {
    content.virtues.get(&c.virtue)
}

/// A virtue grows from a flaw mastered (by its name), or from "word" kept; a new one takes the old one's place.
fn grant(world: &mut World, content: &Content, cid: &str, from: &str, log: &mut Log) {
    let Some((id, v)) = content.virtues.iter().find(|(_, v)| v.grows_from == from) else { return };
    let c = world.characters.get_mut(cid).unwrap();
    (c.virtue, c.fading, c.idle) = (id.clone(), false, 0);
    let (name, place) = (c.name.clone(), c.place.clone());
    log.push(world.tick, "virtue", Some(&place), &[cid], format!("{name} {}", v.onset));
}

/// A deed done keeps the virtue that asks for it; word kept (a debt repaid, an order delivered)
/// time after time grows a good word.
pub fn live(world: &mut World, content: &Content, cid: &str, how: &str, log: &mut Log) {
    let Some(c) = world.characters.get_mut(cid).filter(|c| c.alive) else { return };
    if virtue_of(content, c).is_some_and(|v| v.lived_by == how) {
        (c.idle, c.fading) = (0, false);
    }
    if how == "keep_word" {
        c.word += 1;
        if c.word >= WORD && c.virtue.is_empty() {
            grant(world, content, cid, "word", log);
        }
    }
}

/// A deed that ends the virtue it betrays at once.
pub fn betray(world: &mut World, content: &Content, cid: &str, how: &str, log: &mut Log) {
    let Some(c) = world.characters.get_mut(cid) else { return };
    if how == "break_word" {
        c.word = 0;
    }
    let Some(v) = virtue_of(content, c).filter(|v| v.lost_by == how) else { return };
    (c.virtue, c.fading, c.idle) = (String::new(), false, 0);
    let (name, place) = (c.name.clone(), c.place.clone());
    log.push(world.tick, "virtue", Some(&place), &[cid], format!("{name} has lost their {}.", v.name));
}


/// How fast one gathers here and now: the land, one's tiredness, and for the living the dark of night,
/// which a lamp lifts.
pub fn pace(world: &World, content: &Content, c: &Character) -> f32 {
    let dark = if in_the_dark(world, c) { lamp(c, content).map_or(0.5, |l| l.1.max(0.5)) } else { 1.0 };
    land_mult(world, content, c) * vigour(content, c) * dark
}

fn in_the_dark(world: &World, c: &Character) -> bool {
    crate::sim::is_night(world.tick) && world.has_needs(c)
}

/// The best lamp one carries and the pace it gives by night.
fn lamp<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k).filter(|(_, d)| d.lamp > 0.0).map(|(id, d)| (id.as_str(), d.lamp))).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Where one would sleep here and how much tiredness an hour of it gives back: one's own home
/// best, a roof of one's people's or an inn open to one well, the bare ground poorly. An inn
/// that charges is named, to be paid. Bedding one carries (a bedroll, a tent) beats a poorer one.
pub fn bed<'a>(world: &'a World, content: &Content, c: &Character) -> (f32, String, Option<&'a Building>) {
    let (rate, at, inn) = shelter(world, content, c);
    let own = bedding(c, content).filter(|b| b.1 > rate);
    match (own, drum(world, content, c).filter(|d| d.2 > own.map_or(rate, |b| b.1))) {
        (_, Some((who, id, v))) => (v, format!("to the beat of {} {}", if who == c.id { "your".to_string() } else { format!("{}'s", world.char_name(&who)) }, content.item_name(id)), None),
        (Some((id, beds)), None) => (beds, format!("in your {}", content.item_name(id)), None),
        _ => (rate, at, inn),
    }
}

/// The best lulling drum carried by a sleeper or anyone beside them: its bearer, the drum and how
/// much an hour asleep to its beat rests. Viihdyttäjä Aki dreamt of a drum-and-song rite to rest
/// in the field, sleeping as long as the music lasts (session 898).
fn drum<'a>(world: &World, content: &'a Content, c: &Character) -> Option<(String, &'a str, f32)> {
    std::iter::once(c)
        .chain(present(world, &c.id))
        .flat_map(|o| o.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k).filter(|(_, d)| d.lulls > 0.0).map(|(id, d)| (o.id.clone(), id.as_str(), d.lulls))))
        .max_by(|a, b| a.2.total_cmp(&b.2))
}

/// The best litter a hurt one may rest on, carried by them or anyone beside them: its bearer, the
/// litter and the health more an hour it mends. Mikey invented a casualty litter five times (session 739).
fn litter<'a>(world: &World, content: &'a Content, c: &Character) -> Option<(String, &'a str, f32)> {
    std::iter::once(c)
        .chain(present(world, &c.id))
        .flat_map(|o| o.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k).filter(|(_, d)| d.mends > 0.0).map(|(id, d)| (o.id.clone(), id.as_str(), d.mends))))
        .max_by(|a, b| a.2.total_cmp(&b.2))
}

/// The best bedding one carries and how much an hour asleep in it rests.
fn bedding<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k).filter(|(_, d)| d.beds > 0.0).map(|(id, d)| (id.as_str(), d.beds))).max_by(|a, b| a.1.total_cmp(&b.1))
}

fn shelter<'a>(world: &'a World, content: &Content, c: &Character) -> (f32, String, Option<&'a Building>) {
    if home_of(world, content, &c.id).is_some_and(|(pid, _)| pid == c.place) {
        return (3.0, "in your own home".into(), None);
    }
    // The Brotherhood keep no homes; their hideout is their roof.
    if world.hideout(&c.faction, &c.place) {
        return (2.0, "in your people's hideout".into(), None);
    }
    let roofs = world.places[&c.place].buildings.iter().filter(|b| content.buildings.get(&b.kind).is_some_and(|d| d.housing > 0));
    let mut inn = None;
    for b in roofs {
        if b.faction.as_deref() == Some(c.faction.as_str()) {
            return (2.0, "under a roof of your people's".into(), None);
        }
        if content.buildings[&b.kind].station.as_deref() == Some("inn") && b.open_to(c) && b.fee_for(c) <= c.coins {
            inn = inn.or(Some(b));
        }
    }
    match inn {
        Some(b) => (2.0, format!("at the {} #{} ({} coins)", content.building_name(&b.kind), b.id, b.fee_for(c)), Some(b)),
        None => (1.5, "on the bare ground".into(), None),
    }
}

/// Sleep by night is deep, by day shallow: the living rest half as well in daylight. Sleep had
/// no rhythm (w1 sessions 485-494 lay down as often at noon as at ten, a third of them for naps),
/// and Jaquki and Petra, sworn to set out together once rested, were never awake at once.
pub fn depth(world: &World, c: &Character, tick: u64) -> f32 {
    if crate::sim::is_night(tick) || !world.has_needs(c) { 1.0 } else { 0.5 }
}

/// Sleep deepens with the debt past TIRED. A night under a roof gave back 16, what a 16-hour day
/// costs, so a debt once made (a long road, a collapse on the bare ground) was never repaid: 16 of
/// 27 stood past 36h awake at half pace, and 24 dropped where they stood (session 906).
pub fn deep(tired: f32) -> f32 {
    (tired / TIRED).max(1.0)
}

/// Hours of sleep that rest one fully here from now, up to 12, and what they give back.
pub fn sleep_hours(world: &World, content: &Content, c: &Character) -> (u32, f32) {
    let rate = bed(world, content, c).0;
    let (mut h, mut got) = (0, 0.0);
    while h < 12 && got < c.tired {
        got += rate * depth(world, c, world.tick + h as u64) * deep(c.tired - got);
        h += 1;
    }
    (h.max(1), got)
}

/// Worn past bearing, one drops asleep where one stands, whatever one was doing.
/// Work cut off by a fight or a gaol ends as nightfall ends it: the finished part is kept and
/// unused inputs come back (Edda, felled while sawing 20 wood, lost 10 to the fight). A journey
/// is not cut short this way: it would land the traveller where they were going.
pub fn interrupt(world: &mut World, content: &Content, cid: &str, log: &mut Log) {
    if world.characters[cid].activity.as_ref().is_some_and(|a| !matches!(a.action, Action::Move { .. })) {
        complete(world, content, cid, log);
    }
}

pub fn collapse(world: &mut World, content: &Content, cid: &str, log: &mut Log) {
    interrupt(world, content, cid, log);
    let hours = sleep_hours(world, content, &world.characters[cid]).0;
    let (name, here, at) = (world.characters[cid].name.clone(), world.characters[cid].place.clone(), bed(world, content, &world.characters[cid]).1);
    start(world, cid, Action::Sleep { hours }, "asleep".into(), hours as u64, "", Bag::new());
    let c = world.characters.get_mut(cid).unwrap();
    (c.asleep, c.steady) = (true, None);
    log.push(world.tick, "collapse", Some(&here), &[cid], format!("{name}, awake past bearing, drops asleep {at} at {}.", world.place_name(&here)));
}

/// `land`: pace where the gatherer stands.
pub fn gather_yield(c: &Character, content: &Content, r: &Resource, hours: u32, land: f32) -> u32 {
    let rate = skill_mult(c, &r.def.skill) * tool_mult(c, content, &r.def.skill) * land / r.def.hours_per_unit;
    ((rate * hours as f32).floor() as u32).min(r.def.stock.floor() as u32)
}

/// "missing 4 plank", and where to get it: Cerys tried the Fields storehouse
/// upgrade 19 times "missing 4 plank", then set off 5h to saw her own, while
/// her people's stockpile 2h away held 320 (session 78).
fn missing_text(world: &World, content: &Content, c: &Character, missing: &Bag) -> String {
    let mut s = format!("missing {}", content.bag_text(missing));
    if let Some(f) = world.factions.get(&c.faction).filter(|f| f.home == c.place) {
        s += &format!(" even counting {} here", stockpile_of(&f.name));
    }
    for item in missing.keys().filter(|k| *k != COINS) {
        s += &where_to_get(world, content, c, item, false);
    }
    s
}

/// "; plank: buy at ..., craft ...": the three nearest ways to come by `item`, or nothing.
/// `store`: name one's people's stockpile here too, when what failed did not draw on it.
fn where_to_get(world: &World, content: &Content, c: &Character, item: &str, store: bool) -> String {
    let mut src = if store { crate::view::sources(world, content, c, item) } else { crate::view::missing_sources(world, content, c, item) };
    // Sherlock asked an empty store for charcoal 10 times, told of an order, a stall 8h off
    // and a 60-stone kiln, never of burn_charcoal from 3 wood (session 489): ranked as the day view ranks.
    crate::view::rank_sources(c, &mut src);
    if src.is_empty() { return String::new() }
    format!("; {}: {}", content.item_name(item), src.iter().take(3).cloned().collect::<Vec<_>>().join(", "))
}

/// A foundation costs nothing to lay: the builder puts in what they have of its cost and the
/// rest comes as people work on it. With packs of weight 100 a new quarter's 1600 stone can
/// only come a load at a time, and building must not become carrying goods about (the user, session 150).
fn lay(world: &mut World, content: &Content, cid: &str, cost: &Bag, private: bool) -> Bag {
    let usable = if private { own_goods(world, &world.characters[cid]) } else { usable_bag(world, &world.characters[cid]) };
    let (give, covered) = cover(content, &usable, cost);
    consume(world, cid, &give);
    bag_missing(&covered, cost)
}

/// What a builder can put in from `usable` of what a construction `needs`: the pieces given,
/// and what they cover. A timber frame covers 24 plank, so a palisade far from home need not
/// be carried there 240 plank at a time (11 foundations planned for nights, session 193).
pub fn cover(content: &Content, usable: &Bag, needs: &Bag) -> (Bag, Bag) {
    let (give, covered, _) = cover_over(content, usable, needs);
    (give, covered)
}

/// `cover`, and what the stand-ins given cover beyond the need: a course broken for one stone leaves 23.
fn cover_over(content: &Content, usable: &Bag, needs: &Bag) -> (Bag, Bag, Bag) {
    let (mut give, mut covered, mut over) = (Bag::new(), Bag::new(), Bag::new());
    // What is left once earlier needs took theirs: 60 ashlar given as ashlar were counted again for
    // the cathedral's stone, consume failed and all of it was marked in (Oct 29 2026).
    let left = |b: &str, give: &Bag| usable.get(b).copied().unwrap_or(0).saturating_sub(give.get(b).copied().unwrap_or(0));
    for (k, v) in needs {
        let mut rest = (*v).min(left(k, &give));
        bag_add(&mut give, k, rest);
        // The smallest first, so an hour's mending spends a wattle panel before a 24-stone course.
        let mut stand: Vec<(&String, u32)> = content.items.iter().filter_map(|(b, i)| i.stands_for.get(k).map(|n| (b, *n))).collect();
        stand.sort_by_key(|s| s.1);
        for (b, n) in stand {
            let pieces = left(b, &give).min(v.saturating_sub(rest).div_ceil(n));
            bag_add(&mut give, b, pieces);
            rest += pieces * n;
        }
        bag_add(&mut over, k, rest.saturating_sub(*v));
        bag_add(&mut covered, k, rest.min(*v));
    }
    give.retain(|_, n| *n > 0);
    covered.retain(|_, n| *n > 0);
    over.retain(|_, n| *n > 0);
    (give, covered, over)
}

/// Whether `usable` covers all of `need`, each piece counted once.
pub fn covers(content: &Content, usable: &Bag, need: &Bag) -> bool {
    bag_has(&cover(content, usable, need).1, need)
}

/// What `usable` covers of each material, its stand-ins counted (a star-cramped course for 24 stone):
/// Bloodbriar's builders failed to mend for want of stone with 21 such courses in their store (session 718).
pub fn stood_for(content: &Content, usable: &Bag) -> Bag {
    let mut out = usable.clone();
    for (b, n) in usable {
        for (k, m) in content.items.get(b).map(|d| &d.stands_for).into_iter().flatten() {
            bag_add(&mut out, k, n * m);
        }
    }
    out
}

/// What a mending spends of `held` for `need`, and what its stand-ins leave over: a course broken for one stone leaves 23.
/// The spare was once counted from every piece given, so 2 ashlar for 1 ashlar and 2 stone left 22 stone (Oct 29 2026).
pub fn mend_spend(content: &Content, held: &Bag, need: &Bag) -> (Bag, Bag) {
    let (give, _, spare) = cover_over(content, held, need);
    (give, spare)
}

/// Lay out a construction here, a new `kind` or an upgrade of building `of`: the builder puts
/// in what they have of `cost` and sets to work, or only lays it out when they have none of it.
fn lay_site(world: &mut World, content: &Content, cid: &str, why: &str, log: &mut Log, kind: &str, of: Option<&Building>, owner: Option<String>, cost: &Bag, work: u32) {
    let c = &world.characters[cid];
    let (here, me, faction) = (c.place.clone(), c.name.clone(), c.faction.clone());
    let def = &content.buildings[kind];
    let needed = lay(world, content, cid, cost, owner.is_some() && !def.common());
    let id = world.new_id();
    world.places.get_mut(&here).unwrap().sites.push(Site {
        id,
        kind: kind.to_string(),
        faction: Some(faction),
        started_by: cid.to_string(),
        work_done: 0.0,
        work_needed: work as f32,
        upgrade: of.map(|b| b.id),
        owner: owner.clone(),
        materials: if needed.is_empty() { 0 } else { cost.values().sum() },
        needed: needed.clone(),
        hands: vec![cid.to_string()],
        purse: 0,
    });
    let rest = if needed.is_empty() { String::new() } else { format!(" It still wants {}; anyone may bring it.", content.bag_text(&needed)) };
    let (said, laying, working) = match of {
        None => (format!("{me} lays the foundations of a {}{} at {}.{rest}", def.name, owner.as_ref().map_or(String::new(), |o| format!(" for {}", world.char_name(o))), world.place_name(&here)), format!("laying the foundations of a {}", def.name), format!("building a {}", def.name)),
        Some(b) => (format!("{me} begins upgrading the {} #{} at {} to level {}.{rest}", def.name, b.id, world.place_name(&here), b.level + 1), format!("laying out the {} upgrade", def.name), format!("upgrading the {}", def.name)),
    };
    log.push(world.tick, "build_start", Some(&here), &[cid], said);
    if needed == *cost {
        start(world, cid, Action::Supply { site: id }, laying, 1, why, Bag::new());
        return;
    }
    let hours = (def.work as u64).min(4);
    start(world, cid, Action::Work { site: id, hours: hours as u32 }, working, hours, why, Bag::new());
}

/// Working on a construction brings what the worker has at hand of what it still wants.
/// A construction of one's own takes only what its workers carry; a common one takes from stores too.
fn own_site(content: &Content, s: &Site) -> bool {
    s.owner.is_some() && !content.buildings[&s.kind].common()
}

fn bring(world: &mut World, content: &Content, cid: &str, here: &str, site: u64) -> Bag {
    let Some(s) = world.places[here].sites.iter().find(|s| s.id == site) else { return Bag::new() };
    let usable = if own_site(content, s) { own_goods(world, &world.characters[cid]) } else { usable_bag(world, &world.characters[cid]) };
    let (got, covered) = cover(content, &usable, &s.needed);
    // The purse pays the going price for what comes out of one's own pack, not the common store.
    let worth: u32 = got.iter().map(|(k, v)| (*v).min(world.characters[cid].inventory.get(k).copied().unwrap_or(0)) * going_price(world, content, k)).sum();
    consume(world, cid, &got);
    let s = world.places.get_mut(here).unwrap().sites.iter_mut().find(|s| s.id == site).unwrap();
    for (k, v) in &covered {
        bag_take(&mut s.needed, k, *v);
    }
    let paid = worth.min(s.purse);
    s.purse -= paid;
    world.characters.get_mut(cid).unwrap().coins += paid;
    got
}

/// What a construction's purse pays an hour of work on it.
pub const SITE_WAGE: u32 = 5;

/// "; its purse of 900 coins pays you 5 an hour and the going price for what you bring from your pack".
pub fn purse_text(s: &crate::state::Site) -> String {
    if s.purse == 0 { return String::new() }
    format!("; its purse of {} coins pays you {SITE_WAGE} an hour and the going price for what you bring from your pack", s.purse)
}

/// Whose a construction is when not one's own: Merrit worked stone and wood and put 871 coins
/// into "my hearth" #28787, Brother Malachias's of the Last Dawn (session 594).
pub fn site_whose(world: &World, c: &Character, s: &crate::state::Site) -> String {
    let people = s.faction.as_ref().filter(|f| **f != c.faction).and_then(|f| world.factions.get(f)).map(|f| f.name.clone());
    match (s.owner.as_deref().filter(|o| *o != c.id), people) {
        (Some(o), Some(p)) => format!(", {}'s own of {p}, not yours", world.char_name(o)),
        (Some(o), None) => format!(", {}'s own, not yours", world.char_name(o)),
        (None, Some(p)) => format!(", {p}'s, not your people's"),
        (None, None) => String::new(),
    }
}

/// One's own home if it stands here (only homes have a stash).
fn home_here<'a>(world: &'a World, c: &Character) -> Option<&'a Building> {
    world.places[&c.place].buildings.iter().find(|b| b.owner.as_deref() == Some(c.id.as_str()) && !b.stash.is_empty())
}

/// One's own goods here: the pack, and the home or chest when standing at it. Elspeth carried 60 hive
/// frames out of her home and back 13 times between laying an apiary and working it (session 381).
/// Brother Malachias put 9 flax in his chest at the Tithe Barn and was told "missing 1 flax" twice
/// dipping candles beside it (session 579).
fn own_goods(world: &World, c: &Character) -> Bag {
    let mut bag = c.inventory.clone();
    let chest = Some(&c.chest).filter(|_| world.factions.get(&c.faction).is_some_and(|f| f.home == c.place));
    for (k, v) in home_here(world, c).map(|h| &h.stash).into_iter().chain(chest).flatten().filter(|(k, _)| *k != COINS) {
        bag_add(&mut bag, k, *v);
    }
    bag
}

/// Take up to `n` of an item from one's home here, then one's chest here; what is still wanted.
fn draw_stored(world: &mut World, cid: &str, k: &str, n: u32) -> u32 {
    let (here, faction) = (world.characters[cid].place.clone(), world.characters[cid].faction.clone());
    let mut rest = n;
    if let Some(h) = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|b| b.owner.as_deref() == Some(cid) && !b.stash.is_empty()) {
        let m = h.stash.get(k).copied().unwrap_or(0).min(rest);
        bag_take(&mut h.stash, k, m);
        rest -= m;
    }
    if rest > 0 && world.factions.get(&faction).is_some_and(|f| f.home == here) {
        let chest = &mut world.characters.get_mut(cid).unwrap().chest;
        let m = chest.get(k).copied().unwrap_or(0).min(rest);
        bag_take(chest, k, m);
        rest -= m;
    }
    rest
}

/// Everything usable for building/crafting at this place: own goods plus
/// the faction stockpile when at home.
pub fn usable_bag(world: &World, c: &Character) -> Bag {
    let mut bag = own_goods(world, c);
    // A recipe may cost coins (hiring a sellsword); they come from the purse.
    if c.coins > 0 {
        bag_add(&mut bag, COINS, c.coins);
    }
    if let Some(f) = world.factions.get(&c.faction) {
        if f.home == c.place {
            for (k, v) in &f.stockpile {
                bag_add(&mut bag, k, *v);
            }
        }
    }
    bag
}

pub fn char_has(c: &Character, bag: &Bag) -> bool {
    bag.iter().all(|(k, v)| {
        if k == COINS { c.coins >= *v } else { c.inventory.get(k).copied().unwrap_or(0) >= *v }
    })
}

/// Take a bag from someone who gives it away, or say what they do carry: Aldric
/// deposited 102 wood that was already in eleven times (wild session 88).
fn hand_out(world: &mut World, content: &Content, cid: &str, items: &Bag) -> Result<(), String> {
    // Grist bid the Vel stockpile take the 19 bones in his home beside it 13 times (session 492), and
    // Archeon bade Ted take 68 plank from the chest beside him twice, told he carried none (session 738):
    // the home or chest one stands at gives, as it pays for crafts.
    let c = &world.characters[cid];
    let own = own_goods(world, c);
    let short: Bag = items.iter().filter(|(k, _)| *k != COINS).map(|(k, n)| (k.clone(), n.saturating_sub(c.inventory.get(k).copied().unwrap_or(0)))).filter(|(_, n)| *n > 0).collect();
    if !short.is_empty() && items.iter().all(|(k, n)| k == COINS || own.get(k).copied().unwrap_or(0) >= *n) {
        for (k, n) in &short {
            draw_stored(world, cid, k, *n);
        }
        char_give(world.characters.get_mut(cid).unwrap(), &short);
    }
    if char_take(world.characters.get_mut(cid).unwrap(), items) {
        return Ok(());
    }
    // Hester tried four times to hand Cerys six wheat she had put into the Ashford stockpile
    // beside her, told only "you carry 0 wheat" (session 402): say where it lies.
    let c = &world.characters[cid];
    let mut e = lacking(content, c, items);
    for k in items.keys().filter(|k| *k != COINS && c.inventory.get(*k).copied().unwrap_or(0) < items[*k]) {
        e += &where_to_get(world, content, c, k, true);
    }
    Err(e)
}

fn lacking(content: &Content, c: &Character, items: &Bag) -> String {
    let have: Bag = items.keys().map(|k| (k.clone(), if k == COINS { c.coins } else { c.inventory.get(k).copied().unwrap_or(0) })).collect();
    format!("you don't have {}; you carry {}", bag_text_coins(content, items), bag_text_coins(content, &have))
}

pub fn char_take(c: &mut Character, bag: &Bag) -> bool {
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

/// Consume `cost` from inventory first, then one's home here, then the faction stockpile (at home).
/// A spirit called back rises hurt where it was called, and a fallen leader takes the crown back.
/// It rises fed: Brother Malachias, who starved, would have risen at hunger 100 at the Hollow
/// Altar, where only water grows, and died again within ten hours (session 468).
/// The risen remember their death and how long they lay dead, and wake to a new day: Jaquki's
/// day ended at "turns pale and sick after eating" with her old plan, and nothing told her she
/// had been killed (session 472).
pub fn rise(world: &mut World, who: &str, here: &str) {
    let (tick, at) = (world.tick, world.place_name(here));
    let r = world.characters.get_mut(who).unwrap();
    (r.alive, r.spirit, r.offered, r.health, r.place, r.activity, r.asleep) = (true, false, 0, 40.0, here.to_string(), None, false);
    // Death ends a gaol term: one raised mid-sentence sat held at the altar (review of Oct 23).
    (r.hunger, r.thirst, r.gaoled, r.bail) = (0.0, 0.0, 0, 0);
    let days = (tick - r.died) / 24;
    let text = format!("I {}, and lay dead {days} days; on Day {} the gods raised me at {at}. My goods lay where I fell, and the world has moved on without me.", crate::view::death(r), day_of(tick));
    r.mind.today.clear();
    r.mind.plan.clear();
    r.mind.memories.push(Memory { tick, text });
    if r.leader {
        let faction = r.faction.clone();
        for o in world.characters.values_mut().filter(|o| o.faction == faction && o.id != who) {
            o.leader = false;
        }
    }
}

fn consume(world: &mut World, cid: &str, cost: &Bag) -> bool {
    consume_from(world, cid, cost, false)
}

/// With `common_first` a craft at home spends the stockpile before one's home and chest: Bennet
/// kept twelve seed wheat in his chest and his sowing ate it three times while the stockpile
/// beside him held wheat (session 849).
fn consume_from(world: &mut World, cid: &str, cost: &Bag, common_first: bool) -> bool {
    let c = &world.characters[cid];
    if !bag_has(&usable_bag(world, c), cost) {
        return false;
    }
    let (faction, here) = (c.faction.clone(), c.place.clone());
    let at_home = world.factions.get(&faction).is_some_and(|f| f.home == here);
    for (k, v) in cost {
        let c = world.characters.get_mut(cid).unwrap();
        if k == COINS {
            c.coins -= v;
            continue;
        }
        let own = c.inventory.get(k).copied().unwrap_or(0).min(*v);
        bag_take(&mut c.inventory, k, own);
        let mut rest = v - own;
        if common_first && at_home {
            let pile = &mut world.factions.get_mut(&faction).unwrap().stockpile;
            let m = pile.get(k).copied().unwrap_or(0).min(rest);
            bag_take(pile, k, m);
            rest -= m;
        }
        let rest = draw_stored(world, cid, k, rest);
        if rest > 0 && at_home {
            bag_take(&mut world.factions.get_mut(&faction).unwrap().stockpile, k, rest);
        }
    }
    true
}

/// Raivo ordered "keeping_food" three times and Gareth took a "horn" from home (session 741), told only
/// it was unknown: name the goods that share a word with it or are of its kind, keeping food first.
fn unknown_item(content: &Content, k: &str) -> String {
    // Alban ordered a "great hall foundation" about ten times from three makers (session 786).
    let key = format!("_{}_", k.to_lowercase().replace(|ch: char| !ch.is_alphanumeric(), "_"));
    if let Some((_, b)) = content.buildings.iter().filter(|(id, _)| key.contains(&format!("_{id}_"))).max_by_key(|(id, _)| id.len()) {
        return format!("a {} is a building, not goods: a builder of your people lays its foundations where it shall stand (build), with you as owner if you pay them", b.name);
    }
    if key.contains("_foundation") {
        return format!("'{k}' is not goods: a builder of your people lays foundations where the building shall stand (build)");
    }
    let words: Vec<String> = k.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.len() >= 3).map(String::from).collect();
    let mut like: Vec<_> = content.items.iter().filter(|(id, d)| {
        let name = format!("{id} {}", d.name).to_lowercase();
        words.iter().any(|w| d.kind == *w || name.split(|ch: char| !ch.is_alphanumeric()).any(|n| n == w))
    }).collect();
    // Aki took "sea_silk" three times, told of six silk goods but not the bolt of sea-silk (session 852).
    let tail = key.trim_end_matches('_').to_string();
    let close = |id: &String, d: &crate::content::ItemDef| !(words.contains(id) || format!("_{}", d.name.to_lowercase().replace(|ch: char| !ch.is_alphanumeric(), "_")).ends_with(&tail));
    like.sort_by(|a, b| close(a.0, a.1).cmp(&close(b.0, b.1)).then(a.1.spoils.total_cmp(&b.1.spoils)).then(b.1.value.cmp(&a.1.value)));
    let like: Vec<&str> = like.iter().take(6).map(|(id, _)| id.as_str()).collect();
    if like.is_empty() {
        format!("'{k}' is not a known item: name the goods themselves, e.g. {{\"plank\": 1}}")
    } else {
        format!("'{k}' is not a known item; goods by that word: {}", like.join(", "))
    }
}

fn bag_parse_check(content: &Content, bag: &Bag) -> Result<(), String> {
    for (k, v) in bag {
        if k != COINS && !content.items.contains_key(k) {
            return Err(unknown_item(content, k));
        }
        if *v == 0 {
            // Hester sold her guardian gargoyle 0 times to the caravan to keep it (session 522).
            return Err(format!("an amount of 0 moves nothing, and what you keep needs no doing: it stays yours; to move some, say how many {} (at least 1), e.g. {{\"{k}\": 5}}", if k == COINS { "coins".into() } else { content.item_name(k) }));
        }
    }
    if bag.is_empty() {
        return Err("no items named: items must list what changes hands, e.g. {\"plank\": 2}; to speak, use talk".into());
    }
    Ok(())
}

/// Why a building is idle, if it is: nobody needs it, so anyone may pull it down for half its
/// materials. In w1 (session 287) about 140 of 375 buildings did nothing: second ovens and mills
/// beside better ones, wells nobody drew from, houses with no newcomers to fill them.
pub fn idle(world: &World, content: &Content, place: &str, b: &Building) -> Option<&'static str> {
    let d = content.buildings.get(&b.kind)?;
    if b.owner.is_some() || d.defense != 0 || d.plots > 0 || d.storage > 0 || d.minion_capacity > 0 || d.pens > 0 || d.anchor || d.hides {
        return None;
    }
    let p = &world.places[place];
    let mut why = None;
    if let Some(st) = &d.station {
        // A better one here, or one as good and older, open to all for nothing, serves instead.
        let spare = |x: &Building| x.id != b.id && x.rule.is_empty() && x.fee == 0 && content.buildings.get(&x.kind).and_then(|e| e.station.as_ref()) == Some(st) && (x.power() > b.power() || x.power() == b.power() && x.id < b.id);
        if !p.buildings.iter().any(spare) {
            return None;
        }
        why = Some("another like it serves here");
    }
    if d.resource.is_some() {
        if !p.resources.iter().any(|r| r.building == Some(b.id) && r.used > 0 && world.tick > r.used + IDLE_DAYS * 24) {
            return None;
        }
        why = Some("nobody has worked it for a week");
    }
    if d.housing > 0 {
        if world.characters.values().filter(|c| c.alive).count() < crate::state::NEWCOMER_LIMIT {
            return None;
        }
        why = why.or(Some("no newcomers come to live in it"));
    }
    why
}

/// A source unworked this long is idle.
const IDLE_DAYS: u64 = 7;

/// A building worn to nothing and unused this long falls to ruin.
pub const RUIN_DAYS: u64 = 30;

/// Buildings worn to nothing that nobody has worked at, gathered from or mended for
/// RUIN_DAYS: they fall in. In w1 (session 475) 328 of 339 buildings stood below 25%
/// and none had been mended in ten days; about 160 did nothing. Defences, halls that
/// keep minions or open plots, and stores and homes at their people's home stand on.
pub fn ruins(world: &World, content: &Content) -> Vec<(String, u64)> {
    let mut out = vec![];
    for (pid, p) in &world.places {
        let home = |b: &Building| b.faction.as_ref().and_then(|f| world.factions.get(f)).is_some_and(|f| &f.home == pid);
        for b in p.buildings.iter().filter(|b| b.condition <= 0.0) {
            let Some(d) = content.buildings.get(&b.kind) else { continue };
            if d.defense != 0 || d.plots > 0 || d.minion_capacity > 0 || d.pens > 0 || d.anchor || d.hides || d.gaol > 0 || (d.storage > 0 || d.housing > 0) && (home(b) || b.owner.is_some()) {
                continue;
            }
            let used = p.resources.iter().filter(|r| r.building == Some(b.id)).map(|r| r.used).fold(b.used, u64::max);
            if world.tick > used + RUIN_DAYS * 24 {
                out.push((pid.clone(), b.id));
            }
        }
    }
    out
}

/// Enemy buildings here that may be burnt: away from their people's home, with
/// none of those people awake here and none of their guards holding the place.
pub fn razable<'a>(world: &'a World, c: &Character) -> Vec<&'a Building> {
    world.places[&c.place].buildings.iter().filter(|b| {
        let Some(fid) = b.faction.as_deref() else { return false };
        world.is_hostile(fid, &c.faction)
            && world.factions.get(fid).is_some_and(|f| f.home != c.place)
            && !present(world, &c.id).iter().any(|o| o.faction == fid && !o.asleep)
            && crate::creatures::holders(world, fid, &c.place).is_empty()
    }).collect()
}

/// Peoples' names for their ids ("the Brotherhood of Thieves").
fn peoples(world: &World, ids: &[String]) -> String {
    ids.iter().map(|f| world.factions.get(f).map_or(f.clone(), |x| x.name.clone())).collect::<Vec<_>>().join(", ")
}

/// What `species` raises in place of `bid` when only another kind may: a crypt for a house.
pub fn own_kind<'a>(content: &'a Content, species: &String, bid: &str) -> Option<&'a str> {
    let b = &content.buildings[bid];
    if b.species.is_empty() || b.species.contains(species) {
        return None;
    }
    content.buildings.iter()
        .find(|(_, o)| o.species.contains(species) && ((b.housing > 0 && o.housing > 0) || (b.station.is_some() && o.station == b.station)))
        .map(|(id, _)| id.as_str())
}

/// What bounds a people's minions: what each member may keep, or the buildings that
/// house them, those `c`'s kind and people can raise named.
pub fn why_no_room(world: &World, content: &Content, fid: &str, species: Option<&str>) -> String {
    let cap = world.minion_capacity(fid, content);
    if cap == world.minion_limit(fid) {
        return format!("your people keep all they may, {MINIONS_PER_MEMBER} for each living one and 1 more for every 4 levels of a necromancer's skill");
    }
    let ours = |d: &crate::content::BuildingDef| species.is_none_or(|s| d.species.is_empty() || d.species.iter().any(|x| x == s)) && (d.factions.is_empty() || d.factions.iter().any(|x| x == fid));
    let houses: Vec<String> = content.buildings.values().filter(|d| d.minion_capacity > 0 && ours(d)).map(|d| format!("a {} houses {} a level", d.name, d.minion_capacity)).collect();
    format!("your people's buildings lodge {cap}, all taken; build or upgrade one for more: {}", houses.join(", "))
}

/// Why this character cannot lay the foundations of `bid` here, if anything
/// but the materials stops them. Shared by options, validation and goal hints.
pub fn build_blocker(world: &World, content: &Content, c: &Character, at: &str, bid: &str) -> Option<String> {
    build_blocker_for(world, content, c, at, bid, None)
}

/// The foundation this character laid at `at` that still waits on materials: one each at a time.
/// Jaquki's keep, wanting 842 stone, kept the rest of the Pact from laying any at Bloodbriar,
/// while Beard was told to lay his forge's for free five nights running (session 621).
/// An upgrade takes no plot and does not count: Alban's watchtower upgrade, wanting 448 plank and
/// stone, hid the bathhouse foundation from him three nights while Velora beside him was offered it (session 918).
pub fn own_waiting_site<'a>(world: &'a World, c: &Character, at: &str) -> Option<&'a crate::state::Site> {
    world.places[at].sites.iter().find(|s| !s.needed.is_empty() && s.upgrade.is_none() && s.faction.as_deref() == Some(&c.faction) && s.started_by == c.id)
}

/// The Necropolis is the dead's own ground: none of the living's buildings rise or grow there (the
/// user's wish), and a house the living share with the dead is the living's too. Nagash raised a
/// storehouse there and went on to upgrade it.
pub fn foreign_ground(world: &World, content: &Content, at: &str, bid: &str) -> Option<String> {
    let b = &content.buildings[bid];
    let (s, _) = world.species_grounds.iter().find(|(s, g)| g.contains(&world.places[at].kind) && b.species != [s.to_string()])?;
    let theirs: Vec<&str> = content.buildings.values().filter(|d| d.species == [s.to_string()]).map(|d| d.name.as_str()).collect();
    Some(format!("{} is the {s}'s own ground: only their buildings rise and grow there ({})", world.place_name(at), theirs.join(", ")))
}

/// How a full place grows: the walls that could go up there next, or one's own raised a level.
pub fn enlarge(world: &World, content: &Content, c: &Character, at: &str) -> String {
    let fid = c.faction.as_str();
    // Name the walls that could go up here next: nobody guessed them.
    let walls: Vec<String> = content.buildings.iter()
        // Hester at full Ashford was told to raise the Brotherhood's thieves' den (session 243).
        .filter(|(id, d)| d.plots > 0 && (d.factions.is_empty() || d.factions.iter().any(|f| f == fid)) && (d.species.is_empty() || d.species.contains(&c.species)) && !world.has_building(at, id, content) && d.requires.iter().all(|r| world.has_required(at, r, content)) && foreign_ground(world, content, at, id).is_none())
        .map(|(_, d)| format!("build a {} (+{} plots; {})", d.name, d.plots, content.bag_text(&d.cost)))
        // Session 75: Ashford and the Fields sat full while their own
        // palisades could be raised a level for more room.
        .chain(world.places[at].buildings.iter()
            .filter(|x| x.faction.as_deref() == Some(fid) && x.level < MAX_LEVEL && foreign_ground(world, content, at, &x.kind).is_none())
            .filter_map(|x| content.buildings.get(&x.kind).filter(|d| d.plots > 0).map(|d| (x, d)))
            .map(|(x, d)| format!("upgrade the {} #{} (+{} plots; {})", d.name, x.id, d.plots, content.bag_text(&World::upgrade_cost(d, x.level)))))
        .collect();
    if walls.is_empty() { "a wall would enlarge it".to_string() } else { format!("{} to enlarge it", walls.join(" or ")) }
}

/// Storage and housing count only at home: Vel raised 14 storehouses and 8 crypts across the valley for nothing (w1).
fn home_only(b: &crate::content::BuildingDef) -> bool {
    (b.storage > 0 || b.housing > 0) && b.defense == 0 && b.station.is_none() && b.resource.is_none() && b.minion_capacity == 0 && b.plots == 0 || b.pens > 0
}

/// As `build_blocker`, for a building to be owned by `owner` (a character id), if any.
pub fn build_blocker_for(world: &World, content: &Content, c: &Character, at: &str, bid: &str, owner: Option<&str>) -> Option<String> {
    let b = &content.buildings[bid];
    // Adanneon carried all a cliff hideout costs to Smugglers' Stair four nights,
    // told "BUILD IT NOW" with no build choice: he was no builder (session 278).
    if let Some(why) = set_aside(content, c, "build").filter(|_| owner != Some(c.id.as_str()) || b.common()) {
        let own = if b.common() { String::new() } else { " in common; lay it as your own (owner: you)".to_string() };
        // Tobias, Petra, Mara and Ysolde planned houses, an inn, ovens and hearths four nights
        // running while Corvin, a builder of Tobias's people, stood beside him wanting work (session 312).
        let builders = || world.characters.values().filter(|o| o.alive && o.id != c.id && o.faction == c.faction && !o.professions.is_empty() && set_aside(content, o, "build").is_none());
        // Alban was sent to Adanneon, Bob and Corvin for a great hall (building 35) none of them could lay (session 786).
        let mut by: Vec<_> = builders().filter(|o| skill_level(o, "building") >= b.min_skill).collect();
        by.sort_by_key(|o| o.place != c.place);
        let by: Vec<_> = by.iter().take(3).map(|o| format!("{} [{}] at {}", o.name, o.id, world.place_name(&o.place))).collect();
        if by.is_empty() {
            return Some(match builders().max_by_key(|o| skill_level(o, "building")) {
                Some(o) => format!("{why}{own}; no builder among your people has the building level {} a {} needs (best: {} at {})", b.min_skill, b.name, o.name, skill_level(o, "building")),
                None => format!("{why}{own}; no builder is among your people"),
            });
        }
        return Some(format!("{why}{own}, or pay a builder of your people ({}) to raise it", by.join(", ")));
    }
    if !b.species.is_empty() && !b.species.contains(&c.species) {
        // Severine and Grist, both undead, traded planks for a human house four nights running (s131).
        let instead = own_kind(content, &c.species, bid).map(|o| format!("; your kind raises a {} instead", content.buildings[o].name)).unwrap_or_default();
        return Some(format!("only the {} raise a {}{instead}", b.species.join(", "), b.name));
    }
    if !b.factions.is_empty() && !b.factions.contains(&c.faction) {
        return Some(format!("only the {} raise a {}", peoples(world, &b.factions), b.name));
    }
    if let Some(why) = foreign_ground(world, content, at, bid) {
        return Some(why);
    }
    if let Some(f) = world.factions.get(&c.faction).filter(|f| home_only(b) && f.home != at) {
        return Some(format!("a {} away from home stores and houses nothing; raise it at {}", b.name, world.place_name(&f.home)));
    }
    let lvl = skill_level(c, "building");
    if lvl < b.min_skill {
        return Some(format!("laying the foundations of a {} needs building level {} (yours {lvl}); a skilled builder must start it, then anyone can help", b.name, b.min_skill));
    }
    site_blocker(world, content, at, bid, c, owner)
}

/// What about the place itself stops faction `fid` putting a `bid` up there (one `owner`'s own, if named).
fn site_blocker(world: &World, content: &Content, at: &str, bid: &str, c: &Character, own: Option<&str>) -> Option<String> {
    let fid = c.faction.as_str();
    let b = &content.buildings[bid];
    let place = &world.places[at];
    // Severine raised her first bone shrine at the Necropolis, where home already anchors (lab).
    if b.anchor && world.factions.get(fid).is_some_and(|f| f.home == at) {
        return Some(format!("home already anchors your minions; a {} counts out in the valley", b.name));
    }
    // Ashford stood at Grey Quarry three days unable to start its own pit beside
    // the Wardens' (wild session 42): another people's workings block only walls and halls.
    let mine = |x: &Building| b.resource.is_none() || x.faction.as_deref() == Some(fid);
    // Mara, Oswin and Liora planned a second ditch at Ashford Fields, Corvin a
    // second tower, four sessions running beside ones at level 3 (session 93):
    // once every one here is at the highest level, another may go up.
    // One wall of each kind a place: Ashford dug 37 drainage ditches, 111 plots at 30 stone each (session 146).
    // Grist tried 10 times in session 150 to raise or tear down the Wardens' watchtower
    // and the Folk's saw pit at Greenwood, told to "raise its level": say whose it is.
    let owner = |x: &Building| match x.faction.as_deref() {
        Some(f) if f == fid => None,
        f => Some(f.and_then(|f| world.factions.get(f)).map_or("nobody's".to_string(), |f| format!("{}'{}", f.name, if f.name.ends_with('s') { "" } else { "s" }))),
    };
    if b.plots > 0 && world.has_building(at, bid, content) {
        return Some(match place.buildings.iter().find(|x| x.kind == bid).and_then(owner) {
            Some(o) => format!("{} already has its {}, and it is {o}: only they raise it; yours can go up elsewhere", place.name, b.name),
            None => format!("{} already has its {}; raise its level for more room", place.name, b.name),
        });
    }
    // Petra walked to the East Road Verge four times to lay her own oven beside the Wardens'
    // common one, told to use it or upgrade it (session 486): one's own goes up beside others'.
    let theirs = |x: &Building| own.is_none_or(|o| x.owner.as_deref() == Some(o));
    if !b.stacks() && world.has_building(at, bid, content) && let Some(x) = place.buildings.iter().find(|x| x.kind == bid && mine(x) && theirs(x) && x.level < MAX_LEVEL) {
        // Mordekai gathered stone for "the shrine's next elevation" all session 192, told to
        // upgrade a bone shrine, which has no levels: say so, and where another may go.
        return Some(match owner(x) {
            Some(o) => format!("{} already has a {}, {o}: anyone may use it, only they upgrade it", place.name, b.name),
            None if !b.levels() => format!("{} already has a {}, and it has no levels to raise: one is all a place needs, so lay another at a different place", place.name, b.name),
            None if own.is_none() && !b.common() => format!("{} already has a {}; use it, upgrade it for more, or lay one of your own (owner \"you\")", place.name, b.name),
            None => format!("{} already has a {}; use it, or upgrade it for more", place.name, b.name),
        });
    }
    if let Some(item) = b.needs_land.as_ref().filter(|i| !place.resources.iter().any(|r| r.building.is_none() && &r.def.item == *i)) {
        return Some(format!("a {} goes only where the land itself yields {item}, not at {}", b.name, place.name));
    }
    if let Some(r) = b.requires.iter().find(|r| !world.has_required(at, r, content)) {
        // Wenna planned a hen coop at full Ashford four nights, told only it "needs a wheat farm
        // at Ashford first", while no plot was free for the farm either (session 903).
        let then = site_blocker(world, content, at, r, c, None).map_or(String::new(), |why| format!(", and that cannot go up yet: {why}"));
        return Some(format!("a {} needs a {} at {} first{then}", b.name, content.buildings[r].name, place.name));
    }
    if b.plots == 0 && world.free_plots(at, content) < 1 {
        let grow = enlarge(world, content, c, at);
        // Not "tear something down": Vel razed 13 of its own buildings over
        // two sessions hunting for one plot. Point at room next door instead,
        // but not for what counts only at home: Old Dirty Bastard walked between full
        // Ashford and the Fields with his sheepfold four nights (session 765).
        let room: Vec<String> = world.roads_from(at).iter()
            .filter(|n| !home_only(b) && world.free_plots(n, content) > 0)
            .map(|n| format!("{} ({} free)", world.places[n].name, world.free_plots(n, content)))
            .collect();
        let next = if room.is_empty() { String::new() } else { format!(", or build next door: {}", room.join(", ")) };
        // An idle building's plot is anyone's to clear.
        let spare: Vec<String> = place.buildings.iter().filter(|x| idle(world, content, at, x).is_some()).take(3).map(|x| format!("{} #{}", content.building_name(&x.kind), x.id)).collect();
        let next = if spare.is_empty() { next } else { format!("{next}, or pull down an idle one here ({}) to free its plot", spare.join(", ")) };
        return Some(format!("no free building plot at {}; {grow}{next}", place.name));
    }
    None
}

/// Where a missing station stands, or what raising one takes. Petra tried
/// distill_mash three times, told only "needs a still, and there is none
/// here", while no still stood anywhere in the valley (session 450).
fn station_where(world: &World, content: &Content, c: &Character, st: &str) -> String {
    let is = |kind: &str| content.buildings.get(kind).and_then(|d| d.station.as_deref()) == Some(st);
    let hours = world.distances(&c.place, &c.id);
    let near = world.places.iter().filter(|(_, p)| p.buildings.iter().any(|b| is(&b.kind)))
        .filter_map(|(pid, p)| Some((*hours.get(pid)?, &p.name))).min();
    if let Some((h, name)) = near {
        return format!("; the nearest stands at {name} ({h}h away)");
    }
    // Wenna was told no cart shed stood in the valley while one stood at Bloodbriar, on a road she did not know (session 903).
    if world.places.values().any(|p| p.buildings.iter().any(|b| is(&b.kind))) {
        return "; one stands only where you know no road yet: ask its keepers the way, or explore".into();
    }
    if let Some((p, s)) = world.places.values().find_map(|p| Some((p, p.sites.iter().find(|s| is(&s.kind))?))) {
        return format!("; one is going up at {}, still wanting {}: bring it some", p.name, content.bag_text(&s.needed));
    }
    content.buildings.iter().find(|(k, _)| is(k)).map_or(String::new(), |(_, d)| {
        let by = if d.requires.is_empty() { String::new() } else { format!(", beside a {}", d.requires.iter().map(|r| content.building_name(r)).collect::<Vec<_>>().join(" and ")) };
        format!("; none stands in the valley: build a {} ({}{by}); its foundations cost nothing and anyone may bring the rest", d.name, content.bag_text(&d.cost))
    })
}

/// Why a recipe cannot be made here by this character, if it cannot. The
/// options and `begin` both ask this, so an offered craft does not fail.
pub fn craft_blocker(world: &World, content: &Content, c: &Character, rid: &str) -> Option<String> {
    // Elspeth tried to craft "pick_lock" 11 times and Adanneon "cliff_hideout" twice (sessions 470-473).
    let Some(r) = content.recipes.get(rid) else {
        let building = content.buildings.iter().find(|(k, d)| *k == rid || d.name.replace(' ', "_") == rid);
        // Raivo crafted "straw_skep" 5 times, never told plait_skep makes it (session 480).
        let item = content.items.get_key_value(&find_item(content, rid.strip_prefix("make_").unwrap_or(rid)));
        return Some(match (building, item) {
            (Some((k, _)), _) => format!("{k} is a building, not a recipe: build it"),
            (_, Some((k, i))) => format!("no recipe '{rid}': {} is goods, not a recipe{}", i.name, where_to_get(world, content, c, k, false)),
            // Grist crafted "gather_stone" and "mine_stone", Sherlock "eat_raw_meat" (sessions 476-480).
            _ if ["gather_", "mine_", "dig_", "fish_", "chop_", "cut_", "hunt_", "forage_"].iter().any(|p| rid.starts_with(p)) => format!("no recipe '{rid}': gathering is its own option, gather, where the goods are found"),
            // Ted crafted "build_wall", "build_palisade", "build_battlement" and "build_spiked_barricade" 6 times
            // at Bloodbriar for "one defense addition", its bone spire site wanting only bones (session 768).
            // Alban crafted "lay_foundation" and "bathhouse_foundation" (session 918).
            _ if ["build_", "raise_", "construct_", "erect_", "fortify", "lay_"].iter().any(|p| rid.starts_with(p)) || ["wall", "palisade", "barricade", "battlement", "rampart", "foundation"].iter().any(|w| rid.contains(w)) => {
                let p = &world.places[&c.place];
                // Alban was told "here you can found palisade" four times while their own well site
                // still waited on stone, and so no foundation was offered him (session 792).
                let (usable, mine) = (usable_bag(world, c), own_waiting_site(world, c, &c.place));
                let ok: Vec<&str> = content.buildings.iter().filter(|(id, d)| build_blocker(world, content, c, &c.place, id).is_none() && (mine.is_none() || bag_has(&usable, &d.cost))).map(|(s, _)| s.as_str()).collect();
                let none = mine.map_or("nothing".into(), |w| format!("nothing more until the {} you laid here has all it wants", content.building_name(&w.kind)));
                let sites: Vec<String> = p.sites.iter().filter(|s| !s.needed.is_empty()).map(|s| format!("the {} site here wants {}", content.building_name(&s.kind), content.bag_text(&s.needed))).collect();
                let walls: Vec<String> = p.buildings.iter().filter(|b| content.buildings.get(&b.kind).is_some_and(|d| d.defense > 0)).map(|b| content.building_name(&b.kind)).collect();
                format!("no recipe '{rid}': buildings and defenses go up by build, not craft; here you can found {}{}{}",
                    if ok.is_empty() { none } else { ok.join(", ") },
                    if sites.is_empty() { String::new() } else { format!("; {}: bring it or buy it delivered", sites.join("; ")) },
                    if walls.is_empty() { String::new() } else { format!("; already standing here: {} (a worn one is mended by repair)", walls.join(", ")) })
            }
            // Veyra crafted "mend_assay_case" and "repair_assay_case", her mend not offered for
            // want of what it takes, and was told only there is no such recipe (session 528).
            _ if ["upgrade", "strengthen", "improve"].iter().any(|w| rid.contains(w)) => match set_aside(content, c, "upgrade") {
                Some(why) => format!("no recipe '{rid}': raising a building a level is upgrade, not craft; {why}, or ask, hire or order a builder to raise it"),
                None => format!("no recipe '{rid}': raising a building a level is upgrade, not craft, offered beside your people's buildings that can rise"),
            },
            _ if ["mend_", "repair_", "fix_"].iter().any(|p| rid.starts_with(p)) => {
                let have = usable_bag(world, c);
                // Mordekai, told only the whole cost, sought ingots in his home and invented recipes (session 580).
                let ways: Vec<String> = have.keys().filter_map(|k| k.strip_prefix("broken_")).filter_map(|i| content.mend(i, &have).map(|(_, need)| {
                    let short: Vec<String> = need.iter().filter(|(k, n)| have.get(*k).copied().unwrap_or(0) < **n)
                        .map(|(k, n)| format!("{} {}{}", n - have.get(k).copied().unwrap_or(0), content.item_name(k), where_to_get(world, content, c, k, false))).collect();
                    format!("a broken {} takes {}{}", content.item_name(i), content.bag_text(&need), if short.is_empty() { String::new() } else { format!(" (you lack {})", short.join("; ")) })
                })).collect();
                // Aki mended a whole harp six times after making it anew (session 630).
                let whole = find_item(content, rid.split_once('_').map_or("", |s| s.1));
                let none = if have.contains_key(&whole) { format!("you hold nothing broken; your {} is whole: use it", content.item_name(&whole)) } else { "you hold nothing broken".into() };
                format!("no recipe '{rid}': mend is its own option, offered once what it takes is at hand; {}", if ways.is_empty() { none } else { ways.join(", ") })
            }
            // Cerys crafted "read_corvin_poison_tally" thrice to read it (session 580).
            _ if ["read_", "study_", "examine_", "consult_", "decipher_"].iter().any(|p| rid.starts_with(p)) => {
                let tools: Vec<String> = c.inventory.keys().filter_map(|k| content.items.get(k).filter(|d| d.kind == "tool").map(|d| format!("{} (your {} work x{})", d.name, d.skills.join(" and "), d.work))).collect();
                format!("no recipe '{rid}': nothing is read by a deed; a tool you carry, such as a ledger or tally, serves by itself when you use its skills (pry, investigate, forge...){}", if tools.is_empty() { String::new() } else { format!("; you carry {}", tools.join(", ")) })
            }
            // Old Dirty Bastard crafted "feed_boar" 6 times for the boar they tamed, Jaquki "pen_hens" 3 times (session 657).
            _ if rid.starts_with("feed_") || rid.starts_with("pen_") || rid.starts_with("tend_") => {
                let mut kinds: Vec<&str> = world.creatures.iter().filter(|m| m.owner.as_deref() == Some(c.id.as_str())).map(|m| m.kind.as_str()).collect();
                kinds.dedup();
                // He tried again in session 762 with 10 salt meat in his pack, told only "eats 2 raw meat":
                // name every keep it takes, and whether the pack already holds it.
                let keep: Vec<String> = kinds.iter().map(|k| {
                    let options = world.upkeeps_of(&c.faction, k);
                    let fed = options.iter().any(|b| !b.is_empty() && b.iter().all(|(i, n)| c.inventory.get(i).copied().unwrap_or(0) >= *n));
                    let eats: Vec<String> = options.iter().map(|b| content.bag_text(b)).collect();
                    format!("your {} eats {}{}", k.replace('_', " "), eats.join(" or "), if fed { ", and your pack holds it: nothing more to do" } else { "" })
                }).collect();
                format!("no recipe '{rid}': a beast you tamed eats its keep from your pack by itself each day ({}), else from your people's store, and each feeding from your pack teaches you husbandry; livestock (hens, pigs, sheep, cows) are penned by storing them in your people's stockpile at home, in the pens there (hen coop, pigsty, sheepfold, byre), and eat from it",
                    if keep.is_empty() { "you keep none now".into() } else { keep.join("; ") })
            }
            // Old Dirty Bastard crafted "tame_boar" 6 times at Greenwood with wheat and halter, where no
            // boar stood; Corvin "explore_cairn_ridge" twice with no food for the road (session 715).
            _ if ["tame", "taming", "explor"].iter().any(|w| rid.contains(w)) => {
                let near = |places: Vec<&String>| -> String {
                    let mut at: Vec<(u64, &str)> = places.into_iter().filter_map(|p| Some((world.route(&c.place, p, &c.id)?.0, world.places.get(p)?.name.as_str()))).collect();
                    at.sort();
                    at.dedup();
                    at.iter().take(3).map(|(h, n)| if *h == 0 { format!("{n} (here)") } else { format!("{n} ({h}h)") }).collect::<Vec<_>>().join(", ")
                };
                if !rid.contains("explor") {
                    let named: Vec<&String> = content.wild.iter().filter(|(k, d)| d.tame.is_some() && rid.contains(k.as_str())).map(|(k, _)| k).collect();
                    let kinds: Vec<&String> = if named.is_empty() { content.wild.iter().filter(|(_, d)| d.tame.is_some()).map(|(k, _)| k).collect() } else { named };
                    let seen: Vec<String> = kinds.iter().filter_map(|k| {
                        let (d, t) = (&content.wild[*k], content.wild[*k].tame.as_ref()?);
                        let at = near(world.creatures.iter().filter(|m| &m.kind == *k && m.owner.is_none() && m.faction.is_none()).map(|m| &m.place).collect());
                        (!at.is_empty()).then(|| format!("{} ({} as bait) at {at}", d.name, t.bait_text(content)))
                    }).collect();
                    format!("no recipe '{rid}': taming is its own option, tame, offered where a wild beast stands with its bait in your pack; {}", if seen.is_empty() { "none roams the country you know now".into() } else { format!("wild ones stand now: {}", seen.join("; ")) })
                } else {
                    format!("no recipe '{rid}': exploring is its own option, explore, {}", explore_terms(world, content, c).1)
                }
            }
            // Father Cain crafted "preach", "preach_incense", "preach_sermon" and Mikey "perform" once their
            // two a day were spent, some 58 times in sessions 780-828, told only of steal.
            _ if ["preach", "sermon", "perform", "sing_hymn"].iter().any(|p| rid.starts_with(p)) => {
                let (verb, done) = if rid.starts_with("perform") || rid.starts_with("sing") { ("perform", done_today(world, c, "perform for")) } else { ("preach", done_today(world, c, "preach")) };
                let why = if done >= 2 { format!("you did it {done} times today, all it gives a day; the next after midnight, so do other work now") } else { "it needs someone awake here to hear".into() };
                format!("no recipe '{rid}': {verb} is its own option, offered twice a day where someone awake hears it; {why}")
            }
            // Beard crafted "drill_smithing" 8 times toward his goal of smithing 35 by drills (session 723).
            _ if rid.starts_with("drill_") || rid.starts_with("practice_") || rid.starts_with("train_") => {
                let drills: Vec<&str> = content.recipes.iter().filter(|(_, r)| r.drill()).map(|(k, _)| k.as_str()).collect();
                let skill = rid.split_once('_').map_or("", |s| s.1);
                let mut work: Vec<(&String, u32)> = content.recipes.iter().filter(|(_, r)| r.skill == skill && !r.drill() && r.min_skill <= skill_level(c, skill)).map(|(k, r)| (k, r.min_skill)).collect();
                work.sort_by_key(|(_, m)| std::cmp::Reverse(*m));
                let work = if work.is_empty() { String::new() } else { format!("; {skill} grows by its own work, each {skill} recipe you make (beside a far better hand twice as much): {}", work.iter().take(3).map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(", ")) };
                format!("no recipe '{rid}': drills train only arms at a training yard and a thief's hands at a cutpurse's dummy ({}){work}", drills.join(", "))
            }
            _ if rid.starts_with("eat_") || rid.starts_with("drink_") => format!("no recipe '{rid}': you eat and drink by yourself from what you carry (raw meat and fish once hunger reaches 85)"),
            // Mikey, Malachias, Will and others crafted "send_bird" and "private_bird" about 30 times in sessions 650-702.
            _ if ["bird", "pigeon", "message", "letter"].iter().any(|w| rid.contains(w)) => format!("no recipe '{rid}': a message goes by send, offered with a messenger pigeon in your pack or in your people's stockpile where you stand (Ashford's holds most); a farmer rears them (rear_pigeons)"),
            _ => format!("no recipe '{rid}'; craft makes goods by a recipe id from your options, and deeds such as picking a lock or breaking into a store are done by steal"),
        });
    };
    // A camp kettle carried serves as a hearth where none stands open: Brother Malachias failed
    // griddle_bread three times at St. Aud's for want of one (session 640).
    let serves: Vec<_> = content.items.iter().filter(|(_, d)| d.serves.is_some() && d.serves == r.station).collect();
    if let Some(st) = r.station.as_ref().filter(|st| world.station_for(c, st, content).is_none() && !serves.iter().any(|(k, _)| c.inventory.get(*k).is_some_and(|n| *n > 0))) {
        // One stands here but its owner keeps it, or asks more than one has.
        let shut: Vec<String> = world.places[&c.place].buildings.iter().filter(|b| content.buildings.get(&b.kind).and_then(|d| d.station.as_deref()) == Some(st.as_str())).map(|b| keeper_terms(world, b)).collect();
        let kit: String = serves.iter().filter_map(|(k, d)| content.recipes.iter().find(|(_, q)| q.outputs.contains_key(*k)).map(|(q, x)| format!("; a {} carried serves for one ({q}, {} {})", d.name, x.skill, x.min_skill))).collect();
        return Some(if shut.is_empty() { format!("{rid} needs a {st}, and there is none here{kit}") } else { format!("{rid} needs a {st}; the one here is {}{kit}", shut.join("; ")) });
    }
    // Raivo of Ashford learned necromancy gathering at Ashford's ossuary and raised his own skeletons (lab).
    if !r.species.is_empty() && !r.species.contains(&c.species) {
        return Some(format!("only the {} can {rid}", r.species.join(", ")));
    }
    if !r.factions.is_empty() && !r.factions.contains(&c.faction) {
        return Some(format!("only the {} can {rid}", peoples(world, &r.factions)));
    }
    if skill_level(c, &r.skill) < r.min_skill {
        return Some(format!("{rid} needs {} level {}", r.skill, r.min_skill));
    }
    // Jaquki dipped candles from beeswax and melted them back 23 times in session 588, and with
    // Brenna and Aki some 100 melts in sessions 575-588: what one made today is not unmade at a loss.
    let undoes = |q: &RecipeDef| !r.inputs.is_empty() && !r.outputs.is_empty() && r.inputs.keys().all(|i| q.outputs.contains_key(i)) && r.outputs.keys().all(|o| q.inputs.contains_key(o));
    let recent = c.thoughts.iter().rev().take_while(|t| t.tick + 12 > world.tick).filter(|t| t.failed.is_none());
    if let Some(q) = recent.filter_map(|t| craft_key(&t.action)).map(|k| k.trim_start_matches("craft ").to_string()).find(|q| q != rid && content.recipes.get(q).is_some_and(undoes)) {
        let names = |b: &Bag| b.keys().map(|k| content.item_name(k)).collect::<Vec<_>>().join(", ");
        return Some(format!("you made {} from {} by {q} within the last 12 hours, and {rid} would only turn it back at a loss: sell, stall or use it", names(&r.inputs), names(&r.outputs)));
    }
    if r.rite.as_ref().is_some_and(|x| x.blight > 0.0) && !world.places[&c.place].resources.iter().any(|x| x.def.skill == "farming" && x.def.stock >= 2.0) {
        return Some(format!("no crop stands in the fields here for {rid} to blight: wheat and flax grow at farms, flax fields and open fields"));
    }
    if r.rite.as_ref().is_some_and(|x| x.renew > 0.0) && !world.places[&c.place].buildings.iter().any(|b| b.condition < 100.0) {
        return Some(format!("every building here is sound, so {rid} has nothing to mend; work it where buildings stand worn"));
    }
    if r.rite.as_ref().is_some_and(|x| x.quicken > 0.0) && !world.places[&c.place].resources.iter().any(|x| x.def.skill == "farming" && x.def.max - x.def.stock >= 10.0) {
        return Some(format!("no field here stands short of full (or none grows here), so {rid} would waste its seed; work it where a farm or field is bare or blighted"));
    }
    if r.creature.is_some() && world.minion_room(&c.faction, content) == 0 {
        return Some(format!("no room for more minions; {}", why_no_room(world, content, &c.faction, Some(&c.species))));
    }
    if let Some(k) = r.creature.as_ref().filter(|k| !crate::creatures::keeps_one_more(world, &c.faction, k, &c.id, r.inputs.get(COINS).copied().unwrap_or(0))) {
        return Some(format!("your people and the masters of its minions could not keep a month of their hired hands' pay with one more {k} ({} coins a day each now, more with each one kept)", world.upkeep_of(&c.faction, k).get(COINS).copied().unwrap_or(0)));
    }
    if r.sows {
        let out = r.outputs.values().sum::<u32>() as f32;
        return match sown_field(world, content, c, r, false) {
            None => Some(match sown_field(world, content, c, r, true) {
                Some(i) => format!("the {} field here was sown today; it takes one sowing a day, the next from {}", r.outputs.keys().next().map_or(String::new(), |k| content.item_name(k)), clock(world.places[&c.place].resources[i].sown + SOW_GAP)),
                None => format!("{rid} wants a field of its own here"),
            }),
            Some(i) => {
                let f = &world.places[&c.place].resources[i];
                (f.def.stock + out > f.def.max).then(|| format!("the field stands at {:.0} of {:.0} {} already; gather it before sowing", f.def.stock, f.def.max, f.def.item))
            }
        };
    }
    if !craft_fits(world, content, c, r, 1) {
        return Some(content.full(&c.inventory));
    }
    None
}

/// Hours before a field may be sown again.
const SOW_GAP: u64 = 24;

/// The emptiest field here that a sown recipe may go into: the yield of an open station of
/// its kind, not sown within the day unless `lately` (Aki sowed Ashford's hives 24 times in
/// session 479 and carried 136 honey).
fn sown_field(world: &World, content: &Content, c: &Character, r: &RecipeDef, lately: bool) -> Option<usize> {
    let st = r.station.as_deref()?;
    let item = r.outputs.keys().next()?;
    let place = &world.places[&c.place];
    let open = |id: u64| place.buildings.iter().any(|b| b.id == id && content.buildings.get(&b.kind).and_then(|d| d.station.as_deref()) == Some(st) && b.open_to(c) && b.fee_for(c) <= c.coins);
    place.resources.iter().enumerate()
        .filter(|(_, x)| &x.def.item == item && x.building.is_some_and(open))
        .filter(|(_, x)| lately || x.sown == 0 || world.tick >= x.sown + SOW_GAP)
        .min_by(|a, b| (a.1.def.stock - a.1.def.max).total_cmp(&(b.1.def.stock - b.1.def.max)))
        .map(|(i, _)| i)
}

/// When a sown recipe may next be sown here, if its field here was sown within the day.
pub fn next_sowing(world: &World, content: &Content, c: &Character, r: &RecipeDef) -> Option<u64> {
    if !r.sows || sown_field(world, content, c, r, false).is_some() {
        return None;
    }
    sown_field(world, content, c, r, true).map(|i| world.places[&c.place].resources[i].sown + SOW_GAP)
}

/// Whether `n` batches' output fits the pack once their inputs are out of it, or the home one crafts at.
fn craft_fits(world: &World, content: &Content, c: &Character, r: &RecipeDef, n: u32) -> bool {
    let used: Bag = r.inputs.iter().map(|(k, v)| (k.clone(), (v * n).min(c.inventory.get(k).copied().unwrap_or(0)))).collect();
    content.weight(&r.outputs) * n <= content.room(&c.inventory) + content.weight(&used) + home_room(world, content, c).map_or(0, |h| h.1)
}

/// One's home standing here and the room left in it. Lord Mordekai, pack full of toll-tokens,
/// was refused dressing ashlar six times at his own home in session 525.
fn home_room(world: &World, content: &Content, c: &Character) -> Option<(u64, u32)> {
    home_of(world, content, &c.id).filter(|(pid, _)| *pid == c.place).map(|(_, h)| (h.id, (content.buildings[&h.kind].stash * h.level).saturating_sub(content.weight(&h.stash))))
}

/// How many of `item` a pack has room for; a drawn drink (water at a well) can always be taken for the day.
pub fn pack_room_for(content: &Content, c: &Character, item: &str) -> u32 {
    let d = content.items.get(item);
    let room = content.room(&c.inventory) / d.map_or(1, |d| d.weight.max(1));
    // A full pack may still draw a drink, but not a hoard: Liora, starving, was offered
    // only the well and carried 171 water at weight 276 of 100 (session 177).
    if d.is_some_and(|d| d.drawn) && c.inventory.get(item).copied().unwrap_or(0) < 6 { return room.max(6); }
    // So may the hungry gather a meal: Brother Malachias, weight 105 of 100, starved at Tidewood
    // beside 20 berries his view told him to gather but his options did not offer (session 468).
    match d.filter(|d| d.hunger > 0 && c.hunger >= 50.0 && (d.kind == "food" || c.hunger >= 85.0)) {
        Some(d) => room.max((c.hunger / d.hunger as f32).ceil() as u32),
        None => room,
    }
}

/// How much of `item` a gatherer may bring in: what their pack holds, and all of it for one of a
/// people, whose overflow goes to its store. The Crimson Pact asked for it (session 629).
pub fn gather_room(world: &World, content: &Content, c: &Character, item: &str) -> u32 {
    let drawn = content.items.get(item).is_some_and(|d| d.drawn);
    if !drawn && world.factions.contains_key(&c.faction) { u32::MAX } else { pack_room_for(content, c, item) }
}

/// A relic not yet found that the tales place in country like this.
pub fn untold_relic<'a>(world: &World, content: &'a Content, pid: &str) -> Option<&'a crate::content::RelicDef> {
    let kind = &world.places[pid].kind;
    content.explore.relics.iter().find(|r| r.kinds.contains(kind) && !world.relics_found.contains(&r.item))
}

/// Whether explore is offered here, and on what terms, with where something is still hidden nearby.
pub fn explore_terms(world: &World, content: &Content, c: &Character) -> (bool, String) {
    let hidden_at = |p: &String| finds_left(world, content, p) > 0 || untold_relic(world, content, p).is_some() || !unknown_roads(world, &c.id, p).0.is_empty() || dowsable(world, content, c, p);
    let mut at: Vec<(u64, &str)> = world.places.keys().filter(|p| world.knows_way(&c.id, p) && hidden_at(p)).filter_map(|p| Some((world.route(&c.place, p, &c.id)?.0, world.places.get(p)?.name.as_str()))).collect();
    at.sort();
    at.dedup();
    let hidden = at.iter().take(3).map(|(h, n)| if *h == 0 { format!("{n} (here)") } else { format!("{n} ({h}h)") }).collect::<Vec<_>>().join(", ");
    let food: u32 = road_supplies(content, c).iter().map(|(_, n)| n).sum();
    let offered = food >= SUPPLIES && hidden_at(&c.place);
    (offered, format!("offered with {SUPPLIES} food in your pack (you carry {food}) where something is still hidden; {}", if hidden.is_empty() { "the country you know is charted".into() } else { format!("still hidden near you: {hidden}") }))
}

/// Finds still hidden in the country around a place.
pub fn finds_left(world: &World, content: &Content, pid: &str) -> u32 {
    let p = &world.places[pid];
    p.finds.unwrap_or_else(|| content.explore.finds.get(&p.kind).copied().unwrap_or(0))
}

/// Country searched out where a dowsing rod carried still finds a vein: its kind holds one and
/// the last found there is dug out. Miners stood idle at spent seams with no find left to make.
pub fn dowsable(world: &World, content: &Content, c: &Character, pid: &str) -> bool {
    let p = &world.places[pid];
    finds_left(world, content, pid) == 0
        && c.inventory.iter().any(|(i, n)| *n > 0 && content.items.get(i).is_some_and(|d| d.dowses))
        && content.explore.veins.iter().any(|v| v.kinds.contains(&p.kind))
        && !p.resources.iter().any(|r| r.found && r.def.stock >= 1.0)
}

/// One find spent from the country around `here`: a shorter road first (once
/// a place), else a vein its kind can hold or a cache left on the ground.
fn find(world: &mut World, content: &Content, here: &str, cid: &str, me: &str, lvl: u32) -> String {
    let e = &content.explore;
    // Country searched out still hides its relic: then it is the only find.
    let sure = finds_left(world, content, here) == 0;
    if let Some(r) = untold_relic(world, content, here).filter(|r| r.min_skill <= lvl && (sure || rand::thread_rng().gen_bool(0.5))) {
        world.relics_found.insert(r.item.clone());
        let c = world.characters.get_mut(cid).unwrap();
        bag_add(&mut c.inventory, &r.item, 1);
        c.reputation += 5;
        return format!("{me} finds {} near {}, as the tales told: {}. There is no other like it.", content.item_name(&r.item), world.place_name(here), r.tale);
    }
    if !world.places[here].found_road {
        let known = world.roads_from(here);
        let far = world.distances(here, cid);
        let best = world.places.iter()
            .filter(|(p, q)| *p != here && !q.hidden && !known.contains(p))
            .filter_map(|(p, _)| {
                let hours = *far.get(p)?;
                let direct = world.road_hours(here, p);
                (direct as f32 <= hours as f32 * e.shortcut).then(|| (hours - direct, direct, p.clone()))
            })
            .max_by_key(|x| x.0);
        if let Some((saved, direct, to)) = best {
            world.routes.push((here.to_string(), to.clone()));
            world.places.get_mut(here).unwrap().found_road = true;
            return format!("{me} finds a straighter way from {} to {}: {direct}h, {saved}h shorter than any road before.", world.place_name(here), world.place_name(&to));
        }
    }
    use rand::seq::SliceRandom;
    let mut rng = rand::thread_rng();
    let place = &world.places[here];
    let veins: Vec<&crate::content::VeinDef> = e.veins.iter().filter(|v| v.kinds.contains(&place.kind) && v.min_skill <= lvl && !place.resources.iter().any(|r| r.found && r.def.stock >= 1.0)).collect();
    // Searched out, only a dowsing rod finds more, and only a vein.
    let caches: Vec<&crate::content::CacheDef> = e.caches.iter().filter(|c| c.min_skill <= lvl && !sure).collect();
    if let Some(v) = veins.choose(&mut rng).filter(|_| caches.is_empty() || rng.gen_bool(0.5)) {
        let def = crate::content::ResourceDef { item: v.item.clone(), stock: v.stock, max: v.stock, regen_per_day: 0.0, hours_per_unit: v.hours_per_unit, skill: v.skill.clone(), source: v.source.clone() };
        world.places.get_mut(here).unwrap().resources.push(Resource { def, building: None, found: true, used: 0, sown: 0 });
        return format!("{me} finds {} {} in the country around {}: anyone may dig it out, and it does not grow back.", v.stock, content.item_name(&v.item), world.place_name(here));
    }
    let Some(c) = caches.choose(&mut rng) else { return format!("{me} charts the country around {}.", world.place_name(here)) };
    let ground = &mut world.places.get_mut(here).unwrap().ground;
    for (k, n) in &c.bag {
        bag_add(ground, k, *n);
    }
    format!("{me} finds {} near {}: {}, left lying for the taking.", c.text, world.place_name(here), bag_text_coins(content, &c.bag))
}

fn in_enemy_home(world: &World, c: &Character) -> bool {
    world.factions.iter().any(|(fid, f)| f.home == c.place && world.is_hostile(fid, &c.faction))
}

pub fn can_command(world: &World, c: &Character) -> bool {
    world.creatures.iter().any(|m| commands(world, c, m))
}

/// A minion obeys whoever raised or hired it while they live; a leader or necromancer
/// commands the rest of the faction's. Severine and Ysolde turned the same two skeletons
/// between holding a road and gathering bones every hour for a day (lab).
/// Skeletons that wandered to Tidewood would be no one's: the dead stay near their house.
/// Home and the faction's shrines anchor them: an outpost is how a house of the dead grows.
fn beyond_leash(world: &World, content: &Content, c: &Character, to: &str) -> Result<(), String> {
    let Some(home) = world.factions.get(&c.faction).map(|f| f.home.clone()) else { return Ok(()) };
    let anchors: Vec<String> = std::iter::once(home)
        .chain(world.places.iter().filter(|(_, p)| p.buildings.iter().any(|b| b.faction.as_deref() == Some(&c.faction) && content.buildings.get(&b.kind).is_some_and(|d| d.anchor))).map(|(pid, _)| pid.clone()))
        .collect();
    let far = anchors.iter().map(|a| world.route(a, to, &c.faction).map_or(0, |(h, _)| h)).min().unwrap_or(0);
    let leashed = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(&c.faction)).filter_map(|m| world.creature_kinds.get(&m.kind)).filter(|k| k.leash > 0).map(|k| k.leash).min();
    if let Some(leash) = leashed.filter(|l| far > *l) {
        let from: Vec<String> = anchors.iter().map(|a| world.place_name(a)).collect();
        let reach: Vec<&str> = content.buildings.values().filter(|d| d.anchor).map(|d| d.name.as_str()).collect();
        let nearer = if reach.is_empty() { String::new() } else { format!(" (a {} of yours nearer would reach it)", reach.join(" or ")) };
        return Err(format!("your minions go at most {leash}h from {}; {} is {far}h away{nearer}", from.join(" or "), world.place_name(to)));
    }
    Ok(())
}

/// What `c`'s minions could gather that their people's stockpile lacks, nearest first, within their leash.
fn minion_wants(world: &World, content: &Content, c: &Character) -> Vec<String> {
    let mine: Vec<&Creature> = world.creatures.iter().filter(|m| commands(world, c, m)).collect();
    let hours = world.distances(&c.place, &c.id);
    let mut found: BTreeSet<(u64, String)> = BTreeSet::new();
    for (pid, p) in &world.places {
        let Some(h) = hours.get(pid).copied().or((*pid == c.place).then_some(0)) else { continue };
        for r in p.resources.iter().filter(|r| r.def.stock >= 1.0 && !crate::creatures::stock_plenty(world, content, &c.faction, &r.def.item)) {
            if mine.iter().any(|m| world.creature_kinds.get(&m.kind).is_none_or(|k| k.can_gather(&r.def.skill))) && beyond_leash(world, content, c, pid).is_ok() {
                found.insert((h as u64, format!("{} at {} [{pid}]", r.def.item, p.name)));
            }
        }
    }
    found.into_iter().map(|(_, s)| s).take(4).collect()
}

fn commands(world: &World, c: &Character, m: &Creature) -> bool {
    if m.faction.as_deref() != Some(&c.faction) {
        return false;
    }
    match m.owner.as_deref().filter(|o| world.characters.get(*o).is_some_and(|x| x.alive)) {
        Some(o) => o == c.id,
        None => c.leader || skill_level(c, "necromancy") >= 1,
    }
}

/// What `c` reads with the masked here shown as they go: their guise's name for the real one,
/// their alias for the real id (whole words only: corvin is not corvin_).
pub fn veil(world: &World, c: &Character, text: &str) -> String {
    let mut out = text.to_string();
    for o in world.characters.values().filter(|o| o.place == c.place) {
        let Some(g) = world.masked(c, o) else { continue };
        out = out.replace(&o.name, &g.name);
        let mut s = String::new();
        let mut word = String::new();
        for ch in out.chars().chain(std::iter::once(' ')) {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                word.push(ch);
                continue;
            }
            s += if word == o.id { &g.alias } else { &word };
            word.clear();
            s.push(ch);
        }
        s.pop();
        out = s;
    }
    out
}

/// Caught in the act, a mask is torn off: "; the mask comes off: it is Velora Goldsmile".
fn unmask(world: &mut World, cid: &str) -> String {
    let c = world.characters.get_mut(cid).unwrap();
    if c.guise.take().is_some_and(|g| world.tick < g.until) { format!("; the mask comes off: it is {}", c.name) } else { String::new() }
}

/// Hours a mask is worn.
pub const GUISE_HOURS: u64 = 8;

/// Where people talk: an inn or a crossroads. Rumours and gossip go round there.
pub fn talk_place(world: &World, place: &str) -> bool {
    let p = &world.places[place];
    p.kind == "crossroads" || p.buildings.iter().any(|b| b.kind == "inn")
}

/// One notice a day: boards were a quarter of all decisions.
fn posted_today(world: &World, cid: &str) -> bool {
    world.places.values().flat_map(|p| &p.notices).any(|n| n.hand() == cid && world.tick < n.tick + 24)
}

/// Writing under another living person's name spends a counterfeit seal: (seal, their id).
fn forged_hand(world: &World, content: &Content, cid: &str, under: &str) -> Result<Option<(String, String)>, String> {
    if under.is_empty() || under == cid {
        return Ok(None);
    }
    let seal = world.characters[cid].inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.forges)).map(|(k, _)| k.clone());
    let seal = seal.ok_or("writing in another's name wants a counterfeit seal (cut_false_seal, forgery 0)")?;
    let name = world.characters.get(under).map(|o| o.name.clone()).unwrap_or_default();
    let o = world.characters.values().find(|o| o.alive && o.id != cid && (o.id == under || o.name == name)).ok_or(format!("nobody living called {under} to write as"))?;
    Ok(Some((seal, o.id.clone())))
}

/// The false coin a buyer's pack pays of a cost before real coins (the Brotherhood's proposal, session 608).
fn false_coins(content: &Content, c: &Character, cost: u32) -> Bag {
    let mut left = cost;
    let mut fake = Bag::new();
    for (k, n) in c.inventory.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.false_coin)) {
        let m = (*n).min(left);
        if m > 0 {
            fake.insert(k.clone(), m);
            left -= m;
        }
    }
    fake
}

/// A seller awake here whose investigation beats the payer's forgery by 10 rings false coin and
/// will not sell; the caravan's assayer sees as investigation 20. Spending it hands the pieces over.
fn pass_false_coins(world: &mut World, cid: &str, seller: Option<&str>, fake: &Bag, log: &mut Log) -> Result<u32, String> {
    let n: u32 = fake.values().sum();
    if n == 0 {
        return Ok(0);
    }
    let c = &world.characters[cid];
    let (here, me, forgery) = (c.place.clone(), c.name.clone(), skill_level(c, "forgery"));
    let eye = seller.map_or(20, |o| world.characters.get(o).filter(|o| !o.asleep && o.place == here).map_or(0, |o| skill_level(o, "investigation")));
    let who = seller.map_or("the caravan's assayer".to_string(), |o| world.char_name(o));
    if eye > forgery + 10 {
        let hour = hour_of(world.tick);
        if let Some(o) = seller.and_then(|o| world.characters.get_mut(o)) {
            o.mind.today.push_back(format!("{hour:02}:00 {me} tried to pay you in false coin; you rang it and refused."));
        }
        log.push(world.tick, "market", Some(&here), &[cid], format!("{who} rings {me}'s coin on the counter: false, and says so for all to hear."));
        return Err(format!("{who} rang your false coin and will not sell (their eye beats your forgery {forgery} by more than 10): leave the false pieces in a stash or store to pay in real coin, or pass them where eyes are duller"));
    }
    let buyer = world.characters.get_mut(cid).unwrap();
    char_take(buyer, fake);
    if let Some(o) = seller.and_then(|o| world.characters.get_mut(o)) {
        char_give(o, fake);
    }
    Ok(n)
}

/// Food an exploring trip eats.
const SUPPLIES: u32 = 3;

/// Food an explorer carries for the road, raw catch included: Roadman George (exploring 26)
/// walked to the Kings' Barrow, where wake 878 hid the Low-Water Town, with fish in his pack and
/// was not offered explore, as raw fish did not count; none explored in 20 sessions (881).
fn road_supplies(content: &Content, c: &Character) -> Vec<(String, u32)> {
    let food = |k: &str| content.items.get(k).is_some_and(|i| i.kind == "food" || i.kind == "raw_food");
    c.inventory.iter().filter(|(k, n)| **n > 0 && food(k)).map(|(k, n)| (k.clone(), *n)).collect()
}

/// The options shown to a character this turn. Only things that can succeed
/// right now are listed; plan hints (view.rs) cover what is missing.
pub fn choices(world: &World, content: &Content, cid: &str) -> Vec<Choice> {
    // At home the home's coins are spent as if carried (see `home_purse`): offer what they buy.
    let c = &Character { coins: world.characters[cid].coins + world.home_coins(&world.characters[cid]), ..world.characters[cid].clone() };
    let mut out = vec![];
    work_choices(world, content, c, &mut out);
    build_choices(world, content, c, &mut out);
    trade_choices(world, content, c, &mut out);
    fight_choices(world, content, c, &mut out);
    crime_choices(world, content, c, &mut out);
    command_choices(world, content, c, &mut out);
    order_choices(world, content, c, &mut out);
    if !held(world, c) {
        travel_choices(world, content, c, &mut out);
    }
    let others = present(world, cid);
    let sick: Vec<&Character> = std::iter::once(c).chain(others.iter().copied()).filter(|o| o.fever.is_some()).collect();
    if let (Some(cure), false) = (remedy(c, content), sick.is_empty()) {
        let names: Vec<String> = sick.iter().map(|o| if o.id == c.id { "yourself".to_string() } else { o.name.clone() }).collect();
        out.push(Choice {
            label: format!("tend a fever: {} (uses a {}; breaks {:.0}% of the time)", names.join(", "), content.item_name(&cure), cure_odds(world, c, content) * 100.0),
            template: json!({"verb":"tend","who":""}),
            args: "who",
        });
    }
    let hurt: Vec<String> = others.iter().filter(|o| o.health < 90.0 && o.fever.is_none()).map(|o| format!("{} (health {:.0})", o.name, o.health)).collect();
    if let (Some(cure), false) = (remedy(c, content), hurt.is_empty()) {
        out.push(Choice {
            label: format!("dress someone's wounds: {} (uses a {}; your herbalism heals x{:.1} what it heals its own bearer; ask a fee first)", hurt.join(", "), content.item_name(&cure), dressing(c, content)),
            template: json!({"verb":"tend","who":""}),
            args: "who",
        });
    }
    let sleepers: Vec<&str> = others.iter().filter(|o| o.asleep).map(|o| o.name.as_str()).collect();
    if let (Some(salts), false) = (rousing(c, content), sleepers.is_empty()) {
        out.push(Choice {
            label: format!("wake someone asleep here ({}) with your {}: before a thief robs or binds them", sleepers.join(", "), content.item_name(&salts)),
            template: json!({"verb":"tend","who":"","wake":true}),
            args: "who",
        });
    }
    if world.factions.get(&c.faction).is_some_and(|f| f.home == c.place) {
        for d in world.characters.values().filter(|d| d.spirit && !world.at_altar(d) && d.faction == c.faction) {
            let cost = &world.recall_cost(d);
            out.push(Choice {
                label: format!("call back the spirit of {} ({}): they rise here again, hurt (costs {} from your pack and the stockpile{})", d.name, crate::view::death(d), bag_text_coins(content, cost), if bag_has(&usable_bag(world, c), cost) { "" } else { "; not enough yet" }),
                template: json!({"verb":"recall","who":d.id}),
                args: "",
            });
        }
    }
    if c.place == world.altar {
        let price = world.altar_price();
        for d in world.characters.values().filter(|d| world.at_altar(d)) {
            out.push(Choice {
                label: format!("lay coins on the altar for {} ({} of {price} given; they rise here when it is full; you have {})", d.name, d.offered, c.coins),
                template: json!({"verb":"pray","who":d.id,"coins":price - d.offered}),
                args: "coins",
            });
        }
    }
    if let Some((fid, f)) = world.factions.iter().find(|(k, f)| f.home == c.place && **k != c.faction) {
        let backers = backers(world, c, fid);
        if !backers.is_empty() {
            out.push(Choice {
                label: format!("forswear {} and join {} ({} would take you in): {}", world.factions[&c.faction].name, f.name, backers.join(", "), if world.characters.values().any(|o| o.faction == c.faction && o.id != c.id) { "your people will count you a traitor" } else { "you are the last of them, and they end with it, their store left at their home" }),
                template: json!({"verb":"defect","to":fid,"oath":""}),
                args: "oath (the words you swear them)",
            });
        }
    }
    // Rest was chosen 146 times of 182 at full health, "before the theft", "before handling the
    // saw", as if it eased tiredness (session 481); three starved resting with food 2h off.
    let starving = world.has_needs(c) && [(c.hunger, 0), (c.thirst, 1)].iter().any(|(l, i)| *l >= 85.0 && !c.inventory.keys().any(|k| content.items.get(k).is_some_and(|d| if *i == 0 { d.hunger > 0 } else { d.thirst > 0 })));
    let unfed = if starving { "; you are starving and it does not feed you" } else { "" };
    // By day only the tired are offered sleep: naps at 8-13h awake were a third of all sleeps.
    let bedtime = crate::sim::is_night(world.tick) || crate::sim::is_night(world.tick + 2);
    let sleepy = c.tired >= if bedtime { 8.0 } else { TIRED };
    // Hester, Jaquki and Raivo waited 23 times "to sleep" with no sleep offered (session 580).
    // "Not sleep: 2h awake is too few" read as a wait to grow tired enough: Second-hand Mikey waited 17
    // times at 0-17h awake "before tired hands turn work dangerous", and 55 of 87 waits came before 14h (session 678).
    let awake = if sleepy { String::new() } else { format!("; at {:.0}h awake your hands are fresh: work slows only past {TIRED:.0}h, and you may not sleep yet", c.tired) };
    let on = match litter(world, content, c).filter(|_| c.fever.is_none()) {
        Some((who, id, m)) => format!(" (+{m:.0} on {} {})", if who == c.id { "your".to_string() } else { format!("{}'s", world.char_name(&who)) }, content.item_name(id)),
        None => String::new(),
    };
    // The Quiet's "one silent hour" was kept hour after hour at Bloodbriar, each wait the first in
    // the model's eyes: Will waited 36 of his last 40 choices, Ted 23 and Jack 15 (session 771).
    let day_start = world.tick - hour_of(world.tick);
    let waited = waited_since(c, day_start);
    let waited = if waited >= 2 { format!("; you have waited {waited}h today already, and nothing came of it") } else { String::new() };
    let rest = if c.health < 100.0 { format!("rest: mends 3 health an hour{on}{unfed}{awake}") } else { format!("wait: does no work; only sleep eases tiredness{unfed}{awake}{waited}") };
    out.push(Choice { label: rest, template: json!({"verb":"rest","hours":1}), args: "hours 1-4" });
    if sleepy {
        let ((h, got), at) = (sleep_hours(world, content, c), bed(world, content, c).1);
        // Twelve hours on the bare ground were offered as resting Hester from 39h awake; it gave back 12 (lab).
        let rests = if got >= c.tired { "rests you".to_string() } else { format!("rests only {got:.0} of") };
        // Björn, at 5 health by the Archive's keepers, chose sleep there 4 times of 5 under its DANGER
        // line and was felled twice in his sleep (session 498).
        let beast = world.creatures.iter().filter(|m| m.place == c.place && m.faction.is_none()).filter_map(|m| content.wild.get(&m.kind)).find(|d| d.aggressive && d.species != c.species);
        let beast = beast.map_or(String::new(), |d| format!(" (DANGER: {} here falls on sleepers; sleep elsewhere)", crate::combat::a(&d.name)));
        out.push(Choice {
            label: format!("sleep {at}{beast}{}: {h}h {rests} your {:.0}h awake", if starving { " (you are starving: sleep does not feed you, and you may not wake; get food or drink first)" } else { "" }, c.tired),
            template: json!({"verb":"sleep","hours":0}),
            args: "hours 1-12, or 0 until rested",
        });
    }
    // Inventing repeats itself when the wanted action does not exist (seen
    // with drainage work): once a day is enough for the makers to hear it.
    let invented_today = done_today(world, c, "try to invent") > 0;
    covert_choices(world, content, c, &mut out);
    // Viihdyttäjä Aki, an entertainer, rested 36 hours of 147 with nothing to perform (sessions 170-172).
    let performed = done_today(world, c, "perform for");
    let ashore = sailors(world, content, &c.place);
    let tars = if ashore == 0 { String::new() } else { format!(" and the {ashore} sailors ashore") };
    if performed < 2 && (ashore > 0 || others.iter().any(|o| !o.asleep)) {
        out.push(Choice {
            label: format!("perform for those here{tars}, for tips and trust; visitors it moves tire at half pace {}h (2h; performing {}{})", cheer_hours(c), skill_level(c, "performing"), match instrument(c, content) {
                Some((k, w)) => format!("; your {} plays {w}-fold", content.item_name(k)),
                None => String::new(),
            }),
            template: json!({"verb":"perform","act":""}),
            args: "act (what you perform, in a few words)",
        });
    }
    if skill_level(c, "performing") >= BALLAD && done_today(world, c, "sing a ballad") == 0 && others.iter().any(|o| !o.asleep) {
        out.push(Choice {
            label: match broadside(c, content) {
                Some((k, n)) => format!("sing a ballad of someone (2h; spends one {}, carried {}x as far)", content.item_name(&k), n + 1),
                None => "sing a ballad of someone (2h)".into(),
            },
            template: json!({"verb":"perform","act":"","of":"","mock":false}),
            args: "of (whom), act (the ballad, in a few words), mock (true to shame them)",
        });
    }
    if done_today(world, c, "preach") < 2 && others.iter().any(|o| !o.asleep) {
        let other: Vec<String> = world.faiths.keys().filter(|f| **f != c.faith).take(3).map(|f| format!("\"{f}\"")).collect();
        let other = if other.is_empty() { String::new() } else { format!("; or take up {}", other.join(", ")) };
        let other = match c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k)).filter(|d| d.incense > 0).max_by_key(|d| d.incense) {
            Some(d) if !c.faith.is_empty() => format!("; burns one {} (+{}% to win each)", d.name, d.incense) + &other,
            _ => other,
        };
        out.push(Choice {
            label: if c.faith.is_empty() { format!("preach: found a faith with its teaching{other}") } else { format!("preach {} here: all hear its teaching, its believers are heartened and give you an offering (2h){}{other}", c.faith, if church(world, content, &c.place).is_some() { "; in this church it may win over those of other faiths or none (your devotion against their wits)" } else if c.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.wayside)) { "; your reliquary may win over those of other faiths or none, at half a church's odds" } else { "" }) },
            template: json!({"verb":"preach","faith":c.faith,"teaching":""}),
            args: if !c.faith.is_empty() && crate::state::faith_elder(world, &c.faith).as_deref() == Some(c.id.as_str()) { "faith (its name), teaching (as its elder: its believers' common work)" } else if c.faith.is_empty() { "faith (its name), teaching (to found a new one)" } else { "faith (its name), teaching (your sermon's words, or a new faith's)" },
        });
    }
    // Sanctuary is offered to one in danger: enemies or their minions here, or caught at a theft this week.
    let danger = others.iter().any(|o| !o.asleep && world.is_hostile(&o.faction, &c.faction))
        || world.creatures.iter().any(|m| m.place == c.place && m.faction.as_ref().is_some_and(|f| world.is_hostile(f, &c.faction)))
        || c.caught > 0 && world.tick < c.caught + 7 * 24;
    if danger && church(world, content, &c.place).is_some() {
        out.push(Choice {
            label: format!("take sanctuary in the church ({SANCTUARY_HOURS}h): none may seize you there, guards and holds pass you by, and whoever attacks you breaks the peace before everyone"),
            template: json!({"verb":"sanctuary"}),
            args: "",
        });
    }
    if let Some((k, p)) = dice(c, content).filter(|_| done_today(world, c, "throw dice") < 2 && c.coins > 0 && (ashore > 0 || others.iter().any(|o| !o.asleep))) {
        let loaded = if p > 0.5 { "; loaded, so each player may spot it (their investigation against your stealth): spotted, you pay every stake, lose the dice and are known as a cheat for a week" } else { "" };
        out.push(Choice {
            label: format!("throw dice with those here{tars} (1h): each awake one not hungry stakes up to `stake` coins (at most a tenth of their purse) against yours, one throw each; your {} win {:.0}% of throws{loaded}; twice a day", content.item_name(k), p * 100.0),
            template: json!({"verb":"dice","stake":5}),
            args: "stake (coins a throw)",
        });
    }
    // Spells at someone anywhere, shown only to those who can cast one now.
    let spells: Vec<String> = content.spells.iter().filter(|(_, d)| !d.in_fight() && can_cast(content, c, d).is_ok())
        .map(|(id, d)| format!("{id} ({}{}: {})", content.bag_text(&d.reagents), match d.effect.as_str() { "plant" => "; text", "forget" => "; about", _ => "" }, d.note)).collect();
    if !spells.is_empty() {
        out.push(Choice {
            label: format!("cast a spell at anyone in the valley, near or far (1h; unseen; a hallowed thing or devotion may turn it): {}", spells.join(", ")),
            template: json!({"verb":"cast","spell":"","target":""}),
            args: "spell, target (anyone), text (the thought, for grave_whisper), about (whom they forget, for veil_of_forgetting)",
        });
    }
    if !invented_today {
    out.push(Choice {
        label: "try to invent a tool, good, building, beast or rite the world lacks, worth striving for in your trade (not a message, order or plan; the makers may add it)".into(),
        template: json!({"verb":"invent","text":""}),
        args: "text",
    });
    }
    // A model can lock onto one reply: Mara deposited 18 candles she no longer
    // carried 20 times, her "why" each time saying she would stop (session 123).
    // A choice that failed three times today leaves the menu until tomorrow.
    let day_start = world.tick - hour_of(world.tick);
    let failed: Vec<String> = c.thoughts.iter().filter(|t| t.tick >= day_start && t.failed.is_some()).map(|t| choice_head(&t.action)).collect();
    out.retain(|ch| failed.iter().filter(|f| **f == choice_head(&ch.label)).count() < 3);
    // Mara kept her stall 61 times in session 156, moving the same 7 bandages
    // in and out; a fifth of all choices were stall keeping. A stall sells and
    // its till pays without its keeper, so three times a day is enough.
    // But a stall that sold out may be filled again: Tobias's bread sold out by
    // noon and he stood with 6 loaves while customers asked for them (session 255).
    // So may one ware sold out of several: with ale still out, Tobias was left only "take
    // goods back" and tried 5 times to restock his 10 loaves through it (session 447).
    let sold_out = world.stalls.get(&c.id).is_some_and(|st| st.goods.is_empty() || st.prices.keys().any(|k| !st.goods.contains_key(k) && c.inventory.contains_key(k)));
    let stalled = done_today(world, c, "keep your one stall");
    if stalled >= 3 && !sold_out {
        out.retain(|ch| ch.template["verb"] != "stall");
        // But goods may still come back off it: Rowena's 285 wheat sat on her full
        // stall while she failed 4 times to take wheat for her household from an
        // empty stockpile, no choice left that could reach it (session 267).
        if world.stalls.get(&c.id).is_some_and(|st| st.place == c.place) && content.room(&c.inventory) > 0 {
            out.push(Choice {
                label: "take goods back off your stall into your pack".into(),
                template: json!({"verb":"stall","take":{}}),
                args: "take {\"<item>\": n}",
            });
        }
    }
    out.retain(|ch| ch.template["owner"] == c.id.as_str() || set_aside(content, c, ch.template["verb"].as_str().unwrap_or("")).is_none());
    // What one's trade, skills, plan and goals never touch is not offered: in sessions 464-466 a
    // council motion was picked 0 times in 1,453 offers, pulling down an idle building 0 in 1,219,
    // razing 0 in 895, setting terms 8 in 2,577, repairs 5 in 1,506 and upgrades 5 in 1,492, and
    // only the sleuth investigated. The night's plan names the rest. Thieves and carpenters who play
    // keep the stage (eyes off purses), and teaching stays, which a lab without it lost (13 to 0).
    let aims = aims(c);
    let means = |words: &[&str]| words.iter().any(|w| aims.contains(w));
    let skilled = |k: &str| top_skills(c).iter().any(|s| *s == k);
    let council_day = day_of(world.tick) % COUNCIL_EVERY == 0;
    let mender = trade_does(content, c, "repair");
    out.retain(|ch| match ch.template["verb"].as_str().unwrap_or("") {
        "perform" => skilled("performing") || skill_level(c, "performing") >= 10 || means(&["perform", "song", "sing", "music", "tale", "audience", "tips"]),
        // In w1's last 20 sessions nobody investigated: the robbed, who alone knew of an unseen
        // theft, never saw the option unless investigation was among their best skills.
        "investigate" => skilled("investigation") || means(&["investigat", "culprit", "who stole", "thief who"]) || robbed_here(world, c),
        // 22 of 27 keep a secret: prying is for a sleuth and for a plan that means to find something out.
        "pry" => skilled("investigation") || means(&["pry", "proof", "evidence", "find out", "learn what", "spy on", "papers", "suspect"]) || present(world, &c.id).iter().any(|o| o.loose_until > world.tick || o.drunk > 0),
        "spy" => skilled("investigation") || skilled("stealth") || means(&["spy", "scout", "their stores", "their treasury", "their guards", "weak", "raid", "heist"]),
        // An offer or a call waiting for a ruler's word is always shown.
        // So is a regent's word for a people none of whose folk lives.
        "propose" => ch.template["motion"] == "accept" || ch.template.get("people").is_some() || council_day || peace_foe(world, c).is_some() || means(&["council", "motion", "withdraw", "vote", "law", "decree", "statute", "forbid", "outlaw", "creed", "declare war", "war on", "war against", "peace", "allian", "allies", "treaty", "truce"]),
        "demolish" => means(&["tear down", "pull down", "demolish", "salvage", "abandon"]) || ch.template["building"] != 0 && means(&["relinquish", "give up", "household", "move my home", "move home", "new home"]),
        "raze" => means(&["burn", "raze", "arson", "torch"]),
        "preach" => !c.faith.is_empty() || skilled("devotion") || c.professions.iter().any(|p| p == "priest") || means(&["faith", "believ", "preach", "worship", "sermon", "prophet", "convert"]) || world.faiths.keys().any(|f| aims.contains(&f.to_lowercase())),
        "manage" => means(&["fee", "terms", "rent", "wage", "price"]),
        // A builder sees what of their people's here is worn to half: nobody mended unasked.
        "repair" => means(&["repair", "mend"]) || mender && world.places[&c.place].buildings.iter().any(|b| b.worn() && b.faction.as_deref() == Some(c.faction.as_str())),
        "upgrade" => means(&["upgrade", "\"build\""]),
        "build" if ch.template["building"] == "" => means(&["build", "foundation"]),
        _ => true,
    });
    for ch in &mut out {
        ch.label = veil(world, c, &ch.label);
    }
    out
}

/// Whether one can cast a spell now: the skill for it, and its reagents in the pack.
pub fn can_cast(content: &Content, c: &Character, d: &crate::content::SpellDef) -> Result<(), String> {
    let lvl = skill_level(c, &d.skill);
    if lvl < d.min_skill {
        return Err(format!("{} wants {} {} (yours {lvl})", d.name, d.skill, d.min_skill));
    }
    if !bag_has(&c.inventory, &d.reagents) {
        return Err(format!("{} burns {} from your pack", d.name, content.bag_text(&d.reagents)));
    }
    Ok(())
}

/// Whether a spell is turned: a hallowed thing carried, or devotion against the caster's skill.
pub fn resists(content: &Content, caster: &Character, t: &Character, d: &crate::content::SpellDef) -> bool {
    let dev = skill_level(t, "devotion") as f64;
    crate::combat::hallowed(t, content).is_some() || rand::thread_rng().gen_bool(dev / (dev + skill_level(caster, &d.skill).max(1) as f64))
}

/// A spell at someone anywhere in the valley, unseen: their mind read, a thought planted in it, or
/// someone made to fall out of it. Nagash's powers, open to any with the skill.
fn cast(world: &mut World, content: &Content, cid: &str, spell: &str, target: &str, text: &str, about: &str, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let Some(d) = content.spells.get(spell) else {
        return Err(format!("no spell '{spell}'; known: {}", content.spells.keys().cloned().collect::<Vec<_>>().join(", ")));
    };
    if d.in_fight() {
        return Err(format!("{} is cast in a fight: name it as you attack (spell) or when one asks you to join", d.name));
    }
    let c = world.characters[cid].clone();
    can_cast(content, &c, d)?;
    let Some(t) = world.characters.get(target).filter(|t| t.alive && t.id != cid).cloned() else {
        return Err(format!("no one living called '{target}' to cast at"));
    };
    let text: String = text.trim().chars().take(200).collect();
    if d.effect == "plant" && text.is_empty() {
        return Err("say the thought to plant (text)".into());
    }
    if d.effect == "forget" && !world.characters.contains_key(about) {
        return Err("name whom they are to forget (about)".into());
    }
    for (k, v) in &d.reagents {
        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, k, *v);
    }
    practice(tick, world.characters.get_mut(cid).unwrap(), &d.skill, 1.0);
    let at = format!("{:02}:00", hour_of(tick));
    if resists(content, &c, &t, d) {
        world.characters.get_mut(target).unwrap().mind.today.push_back(format!("{at} Something cold brushed against your mind, and you shut it out."));
        log.push(tick, "spell", None, &[cid, target], format!("{} casts {} at {}, but their mind is shut to it.", c.name, d.name, t.name));
        return Ok(());
    }
    let what = match d.effect.as_str() {
        "read" => {
            let goals: Vec<&str> = t.mind.goals.iter().map(|g| g.text.as_str()).collect();
            let thoughts: Vec<&str> = t.mind.memories.iter().rev().take(3).map(|m| m.text.as_str()).collect();
            let seen = format!("{at} You read {}'s mind. Secret aim: {}. Plan: {}. Goals: {}. On their mind: {}.", t.name,
                if t.secret.is_empty() { "none" } else { &t.secret }, if t.mind.plan.is_empty() { "none" } else { &t.mind.plan }, goals.join(" | "), thoughts.join(" | "));
            world.characters.get_mut(cid).unwrap().mind.today.push_back(seen.clone());
            seen
        }
        "plant" => {
            let o = world.characters.get_mut(target).unwrap();
            o.mind.today.push_back(format!("{at} A thought comes to you: {text}"));
            o.mind.memories.push(Memory { tick, text: text.clone() });
            format!("plants a thought in {}: \"{text}\"", t.name)
        }
        "forget" => {
            let (gone, gone_name) = (about.to_string(), world.char_name(about));
            let o = world.characters.get_mut(target).unwrap();
            o.mind.relations.remove(&gone);
            o.mind.memories.retain(|m| !m.text.contains(&gone_name));
            o.mind.today.retain(|l| !l.contains(&gone_name));
            o.mind.knowledge.retain(|k| !k.contains(&gone_name));
            o.mind.threads.retain(|th| !th.with.contains(&gone));
            format!("makes {} forget {gone_name}", t.name)
        }
        e => return Err(format!("{} does nothing ({e})", d.name)),
    };
    // Unseen: only the caster knows (and the viewer's god's eye).
    log.push(tick, "spell", None, &[cid], format!("{} casts {} at {}: {what}", c.name, d.name, t.name));
    Ok(())
}

/// Whether one of one's trades does `verb` (a builder repairs).
pub fn trade_does(content: &Content, c: &Character, verb: &str) -> bool {
    c.professions.iter().any(|p| content.professions.get(p).is_some_and(|d| d.verbs.iter().any(|v| v == verb)))
}

/// What one carries besides gear, said where it is given or stored: the night's plan
/// said "deposit 20 wheat" after the wheat was stored, and 42 deposits and 30 gifts
/// failed on goods no longer carried (sessions 163-165).
fn goods_text(content: &Content, c: &Character) -> String {
    let goods = goods(content, c);
    if goods.is_empty() { "no goods, only gear".into() } else { content.bag_text(&goods) }
}

fn goods(content: &Content, c: &Character) -> Bag {
    const GEAR: [&str; 6] = ["tool", "weapon", "armor", "shield", "ammo", "ward"];
    c.inventory.iter().filter(|(k, _)| content.items.get(*k).is_none_or(|d| !GEAR.contains(&d.kind.as_str()))).map(|(k, v)| (k.clone(), *v)).collect()
}

/// One's professions' skills, or before taking any up one's three best skills.
pub fn top_skills(c: &Character) -> Vec<&String> {
    // Two trades may share a skill: a baker and brewer both mill (Cerys, session 466).
    if !c.profession_skills.is_empty() {
        let mut top: Vec<&String> = vec![];
        for k in &c.profession_skills {
            if !top.contains(&k) {
                top.push(k);
            }
        }
        return top;
    }
    let mut top: Vec<(&String, &f32)> = c.skills.iter().collect();
    top.sort_by(|a, b| b.1.total_cmp(a.1));
    top.into_iter().take(3).map(|(k, _)| k).collect()
}

/// One's plan and goals in lower case, to find what they name.
pub fn aims(c: &Character) -> String {
    format!("{} {}", c.mind.plan, c.mind.goals.iter().map(|g| format!("{} {}", g.text, json!(g.targets))).collect::<String>()).to_lowercase()
}

/// Whom the plan, goals or a whisper mean to fight though their people is at peace with one's own:
/// no attack is offered on them and no band can be raised or joined until a war. The Brotherhood
/// planned a "Nagash raid" for five days at peace with Vel, waiting for all six to agree, and no
/// line said a war was wanted first (sessions 816-818).
pub fn peace_foe(world: &World, c: &Character) -> Option<(String, String)> {
    if !world.factions.contains_key(&c.faction) {
        return None;
    }
    // The foe and the blow in one sentence: Raivo's goals named Beard, his band's own, beside a fight.
    let all = format!("{} {}", aims(c), c.whispers.iter().filter(|w| w.done == 0).map(|w| w.text.to_lowercase()).collect::<Vec<_>>().join(". "));
    let fights: Vec<&str> = all.split(['.', ';', '!', '?', '\n']).filter(|s| ["attack", "raid", "kill", "slay", "fight", "assault", "ambush", "strike", "march on"].iter().any(|w| s.contains(w))).collect();
    let at_peace = |fid: &str| fid != c.faction && world.factions.contains_key(fid) && !world.is_hostile(fid, &c.faction);
    let named = |n: &str| n.len() >= 4 && fights.iter().any(|s| s.contains(&n.to_lowercase()));
    world.characters.values().filter(|o| o.alive && at_peace(&o.faction)).find(|o| o.name.split([' ', ',']).next().is_some_and(named)).map(|o| (o.name.split(',').next().unwrap_or(&o.name).to_string(), o.faction.clone()))
        .or_else(|| world.factions.iter().find(|(fid, f)| at_peace(fid) && named(&f.name)).map(|(fid, f)| (f.name.clone(), fid.clone())))
}

/// What an item goes for: the middle of the prices stalls in the valley ask, else its worth in
/// content. Worth alone put most goods at 0c in the answer to an offer: a comb of honey asked for
/// 2 coins looked fair, and four offers in five were turned down (sessions 469-473).
pub fn going_price(world: &World, content: &Content, item: &str) -> u32 {
    let mut asked: Vec<u32> = world.stalls.values().filter_map(|s| s.prices.get(item).copied()).filter(|p| *p > 0).collect();
    asked.sort();
    asked.get(asked.len() / 2).copied().unwrap_or_else(|| content.items.get(item).map_or(0, |d| d.value))
}

/// What one's goals' crafts, buildings and holdings still lack beyond what one can reach.
pub fn goal_short(world: &World, content: &Content, c: &Character) -> Bag {
    let have = usable_bag(world, c);
    let mut short = Bag::new();
    for t in c.mind.goals.iter().flat_map(|g| &g.targets) {
        let craft = t.craft.as_ref().and_then(|r| content.recipes.get(r)).map(|r| &r.inputs);
        let build = t.build.as_ref().and_then(|b| content.buildings.get(b)).map(|b| &b.cost);
        for (k, n) in craft.into_iter().chain(build).chain(t.have.as_ref()).flatten().filter(|(k, _)| *k != COINS) {
            let lack = n.saturating_sub(have.get(k).copied().unwrap_or(0));
            if lack > 0 {
                let e = short.entry(k.clone()).or_insert(0);
                *e = (*e).max(lack);
            }
        }
    }
    short
}

/// Whether goods are worth naming to someone: food, drink and remedies, what
/// their plan or goals name, or what their best skills work with.
pub fn wanted(content: &Content, aims: &str, top: &[&String], k: &str) -> bool {
    content.items.get(k).is_some_and(|d| d.hunger > 0 || d.thirst > 0 || d.heal > 0 || aims.contains(&d.name.to_lowercase()))
        || aims.contains(k)
        || content.recipes.values().any(|r| top.contains(&&r.skill) && r.inputs.contains_key(k))
}

/// Upgrade, demolish and motions may name a building by its kind ("storehouse"):
/// it is one's own of that kind here, the lowest level first. The view lists
/// kinds, not the dozens of ids a town has. Manage too, one's own first: Father Cain's
/// {"building":"chapel"} failed 4 times to parse (session 660).
pub fn name_building(world: &World, content: &Content, c: &Character, choice: &Choice, args: &mut Value) {
    if !matches!(choice.template["verb"].as_str(), Some("upgrade" | "demolish" | "propose" | "manage")) {
        return;
    }
    let Some(s) = args.get("building").and_then(Value::as_str) else { return };
    if s.rsplit('#').next().is_some_and(|n| n.trim().parse::<u64>().is_ok()) {
        return;
    }
    let n = norm(s);
    // To demolish, a foundation one laid comes before a finished building.
    let kind = |k: &str| norm(k) == n || content.buildings.get(k).is_some_and(|d| norm(&d.name) == n);
    if let Some(site) = world.places[&c.place].sites.iter().find(|x| choice.template["verb"] == "demolish" && x.started_by == c.id && kind(&x.kind)) {
        args["building"] = Value::from(site.id);
        return;
    }
    // One's own anywhere may be managed: Nick's {"building":"training_yard"} failed away from Bloodbriar (session 807).
    let own = world.places.values().flat_map(|p| &p.buildings).find(|b| choice.template["verb"] == "manage" && b.owner.as_deref() == Some(c.id.as_str()) && kind(&b.kind));
    let pick = own.into_iter().chain(world.places[&c.place].buildings.iter())
        .filter(|b| kind(&b.kind))
        .min_by_key(|b| (b.owner.as_deref() != Some(c.id.as_str()), b.faction.as_deref() != Some(c.faction.as_str()), b.level));
    if let Some(b) = pick {
        args["building"] = Value::from(b.id);
    }
}

/// Goods in the shapes models send them, as one bag: a list of bags, [{"coins":30},{"sword":1}]
/// (session 888: 2 offers failed), a bag wrapped as {"items":{"beeswax":1}} or one good as
/// {"item":"wood","count":5} (sessions 880-891: Ilyra's, Mara's, Beard's and Mikey's offers failed).
fn one_bag(val: &Value) -> Value {
    let Some(list) = val.as_array().cloned().or_else(|| val.is_object().then(|| vec![val.clone()])) else { return val.clone() };
    if !list.iter().all(Value::is_object) {
        return val.clone();
    }
    let mut bag = serde_json::Map::new();
    for o in list.iter().filter_map(Value::as_object) {
        // With coins beside it too, {"items":{"tanned_leather":2},"coins":30} (session 897: Raivo's offer).
        let one = match (o.get("items").filter(|i| i.is_object()), o.get("item").and_then(Value::as_str)) {
            (Some(inner), _) => {
                let rest: serde_json::Map<String, Value> = o.iter().filter(|(k, _)| *k != "items").map(|(k, v)| (k.clone(), v.clone())).collect();
                one_bag(&Value::Array(vec![inner.clone(), Value::Object(rest)])).as_object().cloned().unwrap_or_default()
            }
            (_, Some(item)) => serde_json::Map::from_iter([(item.to_string(), o.get("count").or(o.get("amount")).or(o.get("price")).cloned().unwrap_or(Value::from(1)))]),
            _ => o.clone(),
        };
        for (item, n) in one {
            let had = bag.get(&item).and_then(Value::as_u64).unwrap_or(0);
            bag.insert(item, n.as_u64().map_or(n.clone(), |n| Value::from(had + n)));
        }
    }
    Value::Object(bag)
}

/// Merge model args into a choice template and parse the action.
/// The one "#id" an option's label lists beside `name`, when only one is.
fn named_in_label(label: &str, name: &str) -> Option<u64> {
    let name = name.trim().trim_start_matches('#').trim().to_lowercase().replace('_', " ");
    if name.is_empty() {
        return None;
    }
    let mut ids = label.split([',', ';', ':', '(', ')']).filter(|seg| seg.to_lowercase().replace('_', " ").contains(&name)).filter_map(|seg| {
        seg.split_once('#')?.1.split(|ch: char| !ch.is_ascii_digit()).next()?.parse::<u64>().ok()
    });
    let id = ids.next()?;
    ids.all(|other| other == id).then_some(id)
}

pub fn resolve(choice: &Choice, args: &Value) -> Result<Action, String> {
    let mut v = choice.template.clone();
    if let (Some(obj), Some(a)) = (v.as_object_mut(), args.as_object()) {
        for (k, val) in a {
            // An option with no args is whole: Liora's {"target":"hare"} replaced "hunt the hare #7928"'s creature twice (session 177).
            let fixed = choice.args.is_empty() && obj.get(k).is_some_and(|t| t.as_str().is_some_and(|s| !s.is_empty()) || t.as_u64().is_some_and(|n| n > 0));
            if k != "verb" && !val.is_null() && !fixed {
                // Ids and counts sent as "1653", "#1653" (session 29) or "mill #304" (session 45) are numbers,
                // and a label's "#43106 nick's against ilyra" its number (session 888: Jack's band join failed twice).
                let num = val.as_str().and_then(|s| s.rsplit('#').next()?.trim().split(|ch: char| !ch.is_ascii_digit()).next()?.parse::<u64>().ok());
                // A building named by its kind, "watch post" or "bread_oven", is the one the option lists by that name
                // (session 894: Garrick's repair; some 40 such failures since session 640).
                let num = num.or_else(|| val.as_str().filter(|_| matches!(k.as_str(), "building" | "site")).and_then(|s| named_in_label(&choice.label, s)));
                let val = if matches!(k.as_str(), "items" | "give" | "want" | "prices" | "put" | "take") { one_bag(val) } else { val.clone() };
                // A flag sent as a word, {"mock": "true"}: 6 ballads failed in sessions 885-897.
                let val = match val.as_str() { Some("true") => Value::Bool(true), Some("false") => Value::Bool(false), _ => val };
                // An order id too: "#8420" failed 6 call-offs in sessions 185-186; a minion's order is a word.
                let numeric = matches!(k.as_str(), "site" | "building" | "hours" | "times" | "count" | "coins" | "pay_later_hours" | "join")
                    || (k == "order" && obj["verb"] != "command");
                // A construction named by its bare number, {"to": 22940}, is a word here (session 483: 3 purses unfilled).
                let word = val.as_u64().filter(|_| k == "to").map(|n| Value::from(format!("#{n}")));
                obj.insert(k.clone(), num.filter(|_| numeric).map(Value::from).or(word).unwrap_or(val));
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
    c.activity = Some(Activity { action, label, started: tick, ends: tick + hours.max(1), why: why.to_string(), pending, spent: Bag::new(), practice: None, crew: false, crew_size: 0, mentor: false });
}

pub fn norm(s: &str) -> String {
    s.trim().to_lowercase().replace([' ', '-'], "_")
}

/// The place a move "to" a person or their home means: their home's place if it names a home
/// (by word or number), else where they are or are travelling to; never into a hideout.
fn whither(world: &World, content: &Content, cid: &str, to: &str) -> Option<(String, String)> {
    let words: Vec<&str> = to.split(|ch: char| !ch.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let homeward = words.iter().any(|w| ["home", "house", "hut", "cottage"].contains(w));
    let o = world.characters.values().filter(|o| o.alive && o.id != cid).find(|o| {
        home_of(world, content, &o.id).is_some_and(|(_, b)| words.contains(&b.id.to_string().as_str()))
            || o.name.to_lowercase().split(' ').any(|n| n.len() > 2 && words.contains(&n))
    })?;
    let (p, what) = match (home_of(world, content, &o.id), o.activity.as_ref().map(|a| &a.action)) {
        (Some((p, _)), _) if homeward || o.place == p => (p.to_string(), format!("{}'s home stands", o.name)),
        (_, Some(Action::Move { to })) => (to.clone(), format!("{} is bound", o.name)),
        _ => (o.place.clone(), format!("{} is", o.name)),
    };
    (!world.hideout(&o.faction, &p) && !world.hideout(&o.faction, &o.place)).then_some((p, what))
}

/// Accept ids, display names, "the X" or a first name.
pub fn find_place(world: &World, s: &str) -> String {
    let n = norm(s);
    // Sherlock set off 8 times for "St. Aud’s Tithe Barn" with a curly apostrophe (session 282):
    // names match without their apostrophes and stops.
    let key = |s: &str| norm(s).replace(['\'', '’', '‘', '.'], "").trim_start_matches("the_").to_string();
    let n2 = key(s);
    world
        .places
        .iter()
        .find(|(id, p)| **id == n || key(&p.name) == n2)
        .map(|(id, _)| id.clone())
        // "Ashford Infirmary" is a building at Ashford: Mara set off for it eight times (session 171).
        .or_else(|| world.places.iter().filter(|(_, p)| n2.starts_with(&format!("{}_", key(&p.name)))).max_by_key(|(_, p)| p.name.len()).map(|(id, _)| id.clone()))
        // A people means its home: Ted set off 5 times for "Vel" (session 674).
        .or_else(|| world.factions.get(&find_faction(world, s)).map(|f| f.home.clone()))
        // A part of one place's name means it: "East Road", "St. Aud's", "Wolf's Queen Cairn"
        // failed some 25 travels in sessions 640-674.
        .or_else(|| {
            let words = |s: &str| s.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|w| !w.is_empty() && *w != "the").map(String::from).collect::<Vec<_>>();
            let want = words(s);
            let mut hits = world.places.iter().filter(|(_, p)| !want.is_empty() && want.iter().all(|w| words(&p.name).contains(w)));
            match (hits.next(), hits.next()) {
                (Some((id, _)), None) => Some(id.clone()),
                _ => None,
            }
        })
        .unwrap_or(n)
}

pub fn find_char(world: &World, s: &str) -> String {
    if s.starts_with("creature:") {
        return s.to_string();
    }
    let n = norm(s);
    // An id is that person, whoever wears their name: Wren's letter to "brann" went to Edda,
    // masked as Brann far off (review of Oct 23).
    // Seraphine gave to "rufus", a dead namesake, and was told her living crewmate Rufus [rufus_] was dead (session 580).
    if world.characters.get(&n).is_some_and(|c| !c.alive) {
        let heir = format!("{n}_");
        if world.characters.get(&heir).is_some_and(|c| c.alive) {
            return heir;
        }
    }
    if world.characters.contains_key(&n) {
        return n;
    }
    // A masked one's alias, or the guise's name, means the wearer (a real namesake comes after).
    if let Some(c) = world.characters.values().find(|c| world.guise(c).is_some_and(|g| g.alias == n || norm(&g.name) == n)) {
        return c.id.clone();
    }
    // A name's first words mean its bearer: "corvin_thorne" for Corvin Thorne — The Keeper of Whispers [corvin__]
    // and "mara_quill" failed 21 birds in session 819.
    let head = |name: &str| n.contains('_') && format!("{}_", norm(&name.replace(',', ""))).starts_with(&format!("{n}_"));
    world
        .characters
        .iter()
        .filter(|(id, c)| **id == n || norm(&c.name) == n || c.name.split_whitespace().any(|w| norm(w) == n) || head(&c.name))
        // The living first: "Voss" meant dead Ansel, not Seraphine, and her gifts failed "not here" (Oct 29 2026).
        .min_by_key(|(_, c)| !c.alive)
        .map(|(id, _)| id.clone())
        // Viihdyttäjä Aki's id "viihdyttj" came back as "viihddyttj", "viihdytтj" and three more (session 300),
        // and as "viihdyttja_aki" (session 819): a name off by a letter or two means the one person it is closest to.
        .or_else(|| {
            let near = |c: &crate::state::Character, id: &str| c.name.split_whitespace().map(norm).chain([norm(&c.name), id.to_string()]).map(|w| edits(&w, &n)).min().unwrap_or(9);
            let mut d: Vec<(usize, &String)> = world.characters.iter().map(|(id, c)| (near(c, id), id)).filter(|(d, _)| *d <= 2 && n.chars().count() > 4).collect();
            d.sort();
            (d.len() == 1 || d.len() > 1 && d[0].0 < d[1].0).then(|| d[0].1.clone())
        })
        // Beasts sent as "deer #2766" or "2766": 40 hunts failed so in session 46.
        .or_else(|| Some(format!("creature:{}", s.rsplit('#').next()?.trim().parse::<u64>().ok()?)))
        .unwrap_or(n)
}

/// Letters to add, drop or change to turn `a` into `b`.
fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let cur = row[j + 1];
            row[j + 1] = (prev + (x != b[j]) as usize).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// Ids, display names and their plurals ("iron_tool" for "iron tools",
/// "healing_salves"); stray characters such as zero-width spaces are dropped
/// (all seen in session 29).
pub fn find_item(content: &Content, s: &str) -> String {
    // Names are cleaned the same way: "mason's maul" failed 13 times in session 59.
    let clean = |s: &str| {
        let mut n = norm(s);
        n.retain(|ch| ch.is_alphanumeric() || ch == '_');
        n
    };
    // A count copied into the name is not part of it: {"1 sneering gargoyle": 1} and
    // {"3_matched_weights": 3} failed 157 times by session 375; the amount given counts.
    let n = clean(s);
    let n = match n.trim_start_matches(|ch: char| ch.is_ascii_digit()).strip_prefix('_') {
        Some(rest) if !rest.is_empty() && n.as_bytes()[0].is_ascii_digit() => rest.to_string(),
        _ => n,
    };
    if n == "coin" || n == "coins" || n == "gold" {
        return COINS.into();
    }
    let forms = [n.clone(), n.strip_suffix('s').unwrap_or(&n).to_string(), format!("{n}s")];
    forms
        .iter()
        .find(|f| content.items.contains_key(*f))
        .cloned()
        .or_else(|| content.items.iter().find(|(_, d)| forms.contains(&clean(&d.name))).map(|(k, _)| k.clone()))
        // Session 33: "healing_sal_ve" failed 11 times; a stray break is not a new item.
        .or_else(|| {
            let bare = |s: &str| s.replace('_', "");
            content.items.iter().find(|(k, d)| bare(k) == bare(&n) || bare(&clean(&d.name)) == bare(&n)).map(|(k, _)| k.clone())
        })
        // "gold bar", "soot powder", "vel bone toll token" and "silver pilgrim medal" failed 20
        // times in sessions 590-606: words that fit one item's name alone mean that item.
        .or_else(|| {
            let words = |s: &str| s.split('_').filter(|w| !w.is_empty()).map(|w| w.trim_end_matches('s').to_string()).collect::<Vec<_>>();
            let want = words(&n);
            let mut hits = content.items.iter().filter(|(_, d)| want.len() > 1 && want.iter().all(|w| words(&clean(&d.name)).contains(w)));
            match (hits.next(), hits.next()) {
                (Some((k, _)), None) => Some(k.clone()),
                _ => None,
            }
        })
        .unwrap_or(n)
}

/// A recipe by its id, or by the goods only it makes: Severine crafted "grave_rot_powder"
/// 4 times and others "make_vel_toll_token", "make_wax_candle" (sessions 590-606).
fn find_recipe(content: &Content, s: &str) -> String {
    let n = norm(s);
    if content.recipes.contains_key(&n) {
        return n;
    }
    let item = find_item(content, n.strip_prefix("make_").unwrap_or(&n));
    let mut makers = content.recipes.iter().filter(|(_, r)| r.outputs.contains_key(&item));
    match (makers.next(), makers.next()) {
        (Some((k, _)), None) => k.clone(),
        _ => n,
    }
}

pub fn norm_bag(content: &Content, b: &Bag) -> Bag {
    // An amount of 0 stays so validation can name it: thirteen sent {"coins": 0} or
    // {"stone": 0} and were told only "no items named" (session 180).
    let mut out = Bag::new();
    for (k, v) in b {
        *out.entry(find_item(content, k)).or_insert(0) += v;
    }
    // Beside real amounts a 0 only pads: Gareth's {"bread": 0, "water": 6}, Mordekai's
    // {"coins": 0, "dressed ashlar": 2} and seven more failed whole for it (session 372).
    if out.values().any(|v| *v > 0) {
        out.retain(|_, v| *v > 0);
    }
    out
}

/// Asked to move more than there is, one moves what there is: 241 of 590 failures in w1
/// sessions 238-242 named goods not at hand, often only too many of them.
fn fit(world: &World, c: &Character, a: Action) -> Action {
    let clamp = |want: &Bag, have: &Bag| -> Option<Bag> {
        let got: Bag = want.iter().map(|(k, v)| (k.clone(), (*v).min(have.get(k).copied().unwrap_or(0)))).filter(|(_, v)| *v > 0).collect();
        (got.len() == want.len() && got != *want).then_some(got)
    };
    // What one's home and chest here hold too: 1 bone carried cut a deposit of 20 to 1, the 19 at home never drawn (Oct 29 2026).
    let mut pack = own_goods(world, c);
    if c.coins > 0 {
        pack.insert(COINS.into(), c.coins);
    }
    let store = world.factions.get(&c.faction).filter(|f| f.home == c.place).map(|f| f.stockpile.clone());
    match a {
        Action::Deposit { items } => Action::Deposit { items: clamp(&items, &pack).unwrap_or(items) },
        Action::Give { to, items } => {
            // A gift to someone at home may come from the stockpile too (session 870).
            let mut have = pack.clone();
            for (k, v) in store.iter().flatten().filter(|_| world.characters.contains_key(&to) && to != c.id) {
                bag_add(&mut have, k, *v);
            }
            Action::Give { items: clamp(&items, &have).unwrap_or(items), to }
        }
        Action::Sell { items } => Action::Sell { items: clamp(&items, &c.inventory).unwrap_or(items) },
        Action::Withdraw { items } => match &store {
            Some(s) => Action::Withdraw { items: clamp(&items, s).unwrap_or(items) },
            None => Action::Withdraw { items },
        },
        // Vaelith and Bennet "repaired" the stone wall #43431 still being raised, told there was no such building (session 900).
        Action::Repair { building, hours } if world.places[&c.place].sites.iter().any(|s| s.id == building) => Action::Work { site: building, hours },
        a => a,
    }
}

/// Models often use names instead of ids; map them before validation.
pub fn normalize(world: &World, content: &Content, a: Action) -> Action {
    match a {
        Action::Move { to } => Action::Move { to: find_place(world, &to) },
        Action::Gather { item, hours, at } => Action::Gather { item: find_item(content, &item), hours, at },
        Action::Craft { recipe, times } => Action::Craft { recipe: find_recipe(content, &recipe), times },
        Action::Mend { item } => Action::Mend { item: find_item(content, &item).trim_start_matches("broken_").to_string() },
        Action::Scrap { item } => Action::Scrap { item: find_item(content, &item).trim_start_matches("broken_").to_string() },
        // "bread oven" is the oven's name; Petra's foundation failed six times on it (session 164).
        Action::Build { building, owner } => {
            let n = norm(&building);
            // A people named as owner means in common: Father Cain's chapel for "the_crimson_pact" was
            // refused as not one of his people, 15 of 20 such refusals (session 636).
            let people = world.factions.iter().any(|(id, f)| norm(id) == norm(&owner) || norm(&f.name) == norm(&owner));
            let owner = if owner.is_empty() || norm(&owner) == "common" || people { String::new() } else { find_char(world, &owner) };
            Action::Build { building: content.buildings.iter().find(|(id, d)| **id == n || norm(&d.name) == n).map_or(n, |(id, _)| id.clone()), owner }
        }
        Action::Talk { to, about } => Action::Talk { to: find_char(world, &to), about },
        Action::Perform { act, of, mock } if !of.is_empty() => Action::Perform { act, of: find_char(world, &of), mock },
        Action::Send { to, text, under } => Action::Send { to: find_char(world, &to), text, under: if under.is_empty() { under } else { find_char(world, &under) } },
        Action::Post { text, under } => Action::Post { text, under: if under.is_empty() { under } else { find_char(world, &under) } },
        Action::Disguise { name, people } => Action::Disguise { name, people: if matches!(people.trim().to_lowercase().as_str(), "" | "none" | "stranger") { String::new() } else { find_faction(world, &people) } },
        Action::Teach { to, skill } => Action::Teach { to: find_char(world, &to), skill: norm(&skill) },
        Action::Give { to, items } => {
            // A faction's id or name means its stockpile, even when it is also a word of someone's name ("vel").
            let f = find_faction(world, &to);
            let to = if world.factions.contains_key(&f) { f } else { find_char(world, &to) };
            Action::Give { to, items: norm_bag(content, &items) }
        }
        // Petra and Ansel, out of coin, offered {"coins": 0} for a flour 4 times: giving nothing is a plea (session 210).
        Action::Offer { to, give, want, pay_later_hours } => Action::Offer { to: find_char(world, &to), give: norm_bag(content, &give).into_iter().filter(|(_, n)| *n > 0).collect(), want: norm_bag(content, &want), pay_later_hours },
        Action::Deposit { items } => Action::Deposit { items: norm_bag(content, &items) },
        Action::Withdraw { items } => Action::Withdraw { items: norm_bag(content, &items) },
        Action::Sell { items } => Action::Sell { items: norm_bag(content, &items) },
        Action::Buy { items, from } => Action::Buy { items: norm_bag(content, &items), from: if from.is_empty() || norm(&from) == "caravan" { String::new() } else { find_char(world, &from) } },
        // A 0 here takes a ware off, so it is kept: Alban's {"golden elixir": 0, "wheat spirit": 14}
        // lost the 0 and failed as "cried already", 13 times (session 501).
        Action::Hawk { prices } => Action::Hawk { prices: prices.iter().map(|(k, p)| (find_item(content, k), *p)).collect() },
        Action::Stall { put, prices, take, name } => Action::Stall { put: norm_bag(content, &put), prices: norm_bag(content, &prices), take: norm_bag(content, &take), name },
        Action::Stash { put, take } => Action::Stash { put: norm_bag(content, &put), take: norm_bag(content, &take) },
        Action::Tame { target } => Action::Tame { target: find_char(world, &target) },
        Action::Follow { target } => Action::Follow { target: if target.is_empty() || target == "none" { String::new() } else { find_char(world, &target) } },
        Action::Band { target, join, rally, leave } => Action::Band { target: if target.is_empty() { target } else { find_char(world, &target) }, join, rally, leave },
        // A masked prisoner is offered as "stranger999": freeing that name found nobody (review of Oct 23).
        Action::Free { who, bail } => Action::Free { who: find_char(world, &who), bail },
        Action::Arrest { who } => Action::Arrest { who: find_char(world, &who) },
        Action::Propose { motion, building, to, coins, faction, why, rule, wage, law, ask, clauses, people } => {
            let lands = |ps: Vec<String>| ps.iter().map(|p| find_place(world, p)).collect();
            let seal = if clauses.seal.trim().is_empty() { String::new() } else { find_faction(world, &clauses.seal) };
            let clauses = Clauses { cede: lands(clauses.cede), claim: lands(clauses.claim), terms: clauses.terms.trim().chars().take(200).collect(), seal, goods: norm_bag(content, &clauses.goods), wants: norm_bag(content, &clauses.wants), ..clauses };
            Action::Propose { motion: norm(&motion), building, to: find_char(world, &to), coins, faction: find_faction(world, &faction), why, rule: norm(&rule), wage, law, ask, clauses, people: if people.is_empty() { people } else { find_faction(world, &people) } }
        }
        Action::Attack { target, stance, mercy, spell } => Action::Attack { target: find_char(world, &target), stance: norm(&stance), mercy: norm(&mercy), spell: norm(&spell) },
        Action::Cast { spell, target, text, about } => Action::Cast { spell: norm(&spell), target: find_char(world, &target), text, about: if about.is_empty() { about } else { find_char(world, &about) } },
        Action::Backstab { target, mercy } => Action::Backstab { target: find_char(world, &target), mercy: norm(&mercy) },
        Action::Coat { item } => Action::Coat { item: find_item(content, &item) },
        Action::Raid { want } => Action::Raid { want: norm_bag(content, &want).into_iter().filter(|(_, v)| *v > 0).collect() },
        Action::Steal { from, items } => {
            let f = find_faction(world, &from);
            let from = if world.factions.contains_key(&f) { f } else { find_char(world, &from) };
            Action::Steal { from, items: norm_bag(content, &items) }
        }
        Action::Poison { target, item } => Action::Poison { target: find_char(world, &target), item: find_item(content, &item) },
        Action::Fetter { target } => Action::Fetter { target: find_char(world, &target) },
        Action::Brand { target } => Action::Brand { target: find_char(world, &target) },
        Action::Pry { whom, about } => Action::Pry { whom: find_char(world, &whom), about },
        Action::Tend { who, wake } => Action::Tend { who: find_char(world, &who), wake },
        Action::Order { item, count, pay, maker } => {
            // A recipe's name means what it makes: Severine ordered "lace_lamellar" (session 176).
            let id = find_item(content, &item);
            let id = if content.items.contains_key(&id) { id } else { content.recipes.get(&norm(&item)).and_then(|r| r.outputs.keys().next().cloned()).unwrap_or(id) };
            Action::Order { item: id, count, pay, maker: if maker.trim().is_empty() { String::new() } else {
                let f = find_faction(world, &maker);
                if world.factions.contains_key(&f) && !world.characters.contains_key(&norm(&maker)) { f } else { find_char(world, &maker) }
            } }
        }
        Action::Recall { who } => Action::Recall { who: find_char(world, &who) },
        Action::Pray { who, coins } => Action::Pray { who: find_char(world, &who), coins },
        Action::Defect { to, oath } => Action::Defect { to: find_faction(world, &to), oath },
        Action::Command { order, place, item, count, kind } => {
            // "bone knight", "bone knights" and "bone_knight" all name the kind.
            let k = norm(&kind);
            let kind = world.creature_kinds.iter().find(|(id, d)| [id.as_str(), norm(&d.name).as_str()].iter().any(|n| k == *n || k.strip_suffix('s') == Some(n))).map_or(k.clone(), |(id, _)| id.clone());
            // The day view says "2 bone_knight hold Grey Quarry", and Severine and Mordekai sent
            // "hold" and "hold Grey Quarry" back four times (session 303): hold is guarding a place.
            let order = norm(&order).split('_').next().unwrap_or_default().to_string();
            let order = if order == "hold" { "guard".into() } else { order };
            Action::Command { order, place: find_place(world, &place), item: find_item(content, &item), count, kind }
        }
        other => other,
    }
}

/// What one carries of `items`; all of them when one carries none, so the failure names them.
fn carried_of(c: &Character, items: Bag) -> Bag {
    let carried: Bag = items.iter().map(|(k, v)| (k.clone(), (*v).min(if k == COINS { c.coins } else { c.inventory.get(k).copied().unwrap_or(0) }))).filter(|(_, v)| *v > 0).collect();
    if carried.is_empty() { items } else { carried }
}

/// What one keeps back from the shared store: Brother Malachias went to the Tithe Barn
/// with no coin and no bread, and begged and stole for it (w1 session 266).
const KEEP_COINS: u32 = 10;
const KEEP_FOOD: u32 = 2;

/// The last coins stay in the pack. Food goes in freely, for one eats from the store at home:
/// keeping the last 2 back failed storing for years, Raivo's last ham 6 times (session 732);
/// one leaving home with none takes some for the road instead (`road_food`).
fn keep_back(c: &Character, mut items: Bag) -> Bag {
    if let Some(n) = items.get_mut(COINS) {
        *n = (*n).min(c.coins.saturating_sub(KEEP_COINS));
    }
    items.retain(|_, n| *n > 0);
    items
}

/// One setting off from home with less than 2 food takes the store's most plentiful food
/// (Malachias stored all his food and went begging, session 266).
fn road_food(world: &mut World, content: &Content, cid: &str) -> String {
    let c = &world.characters[cid];
    let food = |k: &str| content.items.get(k).is_some_and(|d| d.kind == "food" && d.hunger > 0);
    let have: u32 = c.inventory.iter().filter(|(k, _)| food(k)).map(|(_, n)| n).sum();
    if have >= KEEP_FOOD || !world.has_needs(c) {
        return String::new();
    }
    let Some(f) = world.factions.get_mut(&c.faction).filter(|f| f.home == c.place) else { return String::new() };
    let Some((k, n)) = f.stockpile.iter().filter(|(k, n)| **n > 0 && food(k)).max_by_key(|(_, n)| **n).map(|(k, n)| (k.clone(), (*n).min(KEEP_FOOD - have))) else { return String::new() };
    bag_take(&mut f.stockpile, &k, n);
    bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, &k, n);
    format!(", taking {n} {} from the store for the road", content.item_name(&k))
}

/// Put goods into a faction's stockpile, coins into its treasury, if it has room for them.
fn store(world: &mut World, content: &Content, cid: &str, fid: &str, items: &Bag) -> Result<(), String> {
    stock_room(world, content, cid, fid, items)?;
    hand_out(world, content, cid, items)?;
    let f = world.factions.get_mut(fid).unwrap();
    for (k, v) in items {
        if k == COINS { f.treasury += v } else { bag_add(&mut f.stockpile, k, *v) }
    }
    // Beard stored 4 ingots, and the next hour his whisper's step still said "Deposit my four
    // carried iron ingots": 34 of 134 failures in session 756 stored again what was stored.
    let c = world.characters.get_mut(cid).unwrap();
    stored_step(&mut c.mind.plan);
    if let Some(w) = &mut c.whisper {
        stored_step(&mut w.step);
    }
    Ok(())
}

/// Drop a plan's first step if it was to store something: it is done.
fn stored_step(text: &mut String) {
    let cut = ["; ", ". ", ", then "].iter().filter_map(|s| text.find(s).map(|i| (i, i + s.len()))).min();
    let (head, rest) = cut.unwrap_or((text.len(), text.len()));
    if text[..head].to_lowercase().split(|ch: char| !ch.is_alphanumeric()).any(|w| matches!(w, "deposit" | "store" | "stores" | "storing" | "stockpile")) {
        *text = text[rest..].trim().to_string();
    }
}

/// Validate and begin an action. Instant effects happen now; timed outputs
/// are delivered by `complete`. Talk is run by the simulation (it needs minds).
pub fn begin(world: &mut World, content: &Content, cid: &str, action: Action, why: &str, log: &mut Log) -> Result<(), String> {
    let action = normalize(world, content, action);
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let action = fit(world, &c, action);
    // One's own building is anyone's to raise: 69 times in w1 someone gave up baking, farming or
    // smithing to become a builder only to lay their own mill, fold or house (sessions 638-818).
    let own = matches!(&action, Action::Build { owner, .. } if owner == cid || matches!(owner.as_str(), "you" | "me" | "myself" | "self"));
    if let Some(aside) = serde_json::to_value(&action).ok().and_then(|v| set_aside(content, &c, v["verb"].as_str()?)).filter(|_| !own) {
        return Err(aside);
    }
    let here = c.place.clone();
    // Told under the guise while masked: "Brother Anselm steals...".
    let me = world.char_name(cid);
    match action.clone() {
        Action::Move { mut to } => {
            if !world.places.contains_key(&to) {
                // Merrin set off 9 times for a "care_house" by Ashford's east well while at Ashford (session 216).
                // Tamsin set off 9 times for "Rufus Slyshread's home" (sessions 475-479).
                // Brother Malachias set off 7 times for "Viihdyttäjä Aki", "Aki's house #3970" and the like
                // to escort Aki (session 510): a person or their home leads to where they are or it stands.
                match whither(world, content, cid, &to) {
                    Some((p, what)) if p == here => return Err(format!("you are already at {}, where {what}: a home is part of its place, so you are there; do the next thing here", world.place_name(&here))),
                    Some((p, _)) => to = p,
                    None => return Err(format!("'{to}' is not a place; a house, well or other building is part of the place it stands in, and you are at {}", world.place_name(&here))),
                }
            }
            if to == here {
                // Orren set off 10 times for "The Crossroads shed" while at the Crossroads (sessions 475-479).
                return Err(format!("you are already at {}: its buildings, stores and people are here, so act on them now", world.place_name(&here)));
            }
            if let Some(by) = fettered_by(world, &c) {
                return Err(format!("you are in fetters {} put on you, until {}: they can strike them off, someone with picks can free you, or bargain for it", world.char_name(by), crate::state::clock(c.fettered.as_ref().unwrap().0)));
            }
            if held(world, &c) {
                return Err(held_why(world, &c));
            }
            // Grist set off 5 times for Bloodbriar, a hidden wood he never found, and heard only "no road" (session 543).
            if world.places.get(&to).is_some_and(|p| p.hidden) && !world.knows_way(cid, &to) {
                return Err(format!("the way to {} is hidden and you have not found it; {}", world.place_name(&to), way_guides(world, cid, &to)));
            }
            // Vaelith went out from the Athenaeum in Seraphine's company, never learnt the hidden
            // gullies between, and tried six times to go home to "no road" (session 831).
            let Some((hours, path)) = world.route(&here, &to, &c.id) else {
                let guides: Vec<&str> = world.characters.values().filter(|o| o.id != c.id && o.alive && world.route(&here, &to, &o.id).is_some()).take(4).map(|o| o.name.as_str()).collect();
                if guides.is_empty() {
                    return Err("no road leads there".into());
                }
                return Err(format!("the road to {} goes by hidden ways you have not found; {} know it: follow one of them there (you learn the way), or ask them to tell you it", world.place_name(&to), guides.join(", ")));
            };
            let ridden = mount(world, &c).filter(|_| ride_hours(world, content, &c, hours) < journey(&c, content, hours));
            let hours = ride_hours(world, content, &c, hours);
            wear(world, content, cid, Some("travel"), log);
            // The mount goes the same road at the rider's pace and waits where they get down.
            let riding = ridden.map_or(String::new(), |(id, _)| {
                let m = world.creatures.iter_mut().find(|m| m.id == id).unwrap();
                (m.heading, m.busy_until, m.order) = (Some(to.clone()), tick + hours, Order::Idle);
                let kind = m.kind.clone();
                practice(tick, world.characters.get_mut(cid).unwrap(), "husbandry", 0.5);
                format!(", riding their {}", world.creature_kinds.get(&kind).map_or(kind, |k| k.name.clone()))
            });
            // A captive goes where the captor goes, the same road at the same pace.
            let led = captives(world, cid);
            let along = if led.is_empty() { String::new() } else { format!(", leading {} in fetters", led.iter().map(|o| world.char_name(o)).collect::<Vec<_>>().join(", ")) };
            // Ted and Nick agreed "we advance on Vel only together" night after night and never set
            // off (session 682): a company sets off with the one it goes with, the same road and pace.
            let company: Vec<String> = world.characters.values().filter(|o| o.follows == cid && o.alive && o.place == here && !o.asleep && !travelling(o) && !senseless(o) && o.gaoled <= tick && fettered_by(world, o).is_none()).map(|o| o.id.clone()).collect();
            let with = if company.is_empty() { String::new() } else { format!(", {} with them", company.iter().map(|o| world.char_name(o)).collect::<Vec<_>>().join(", ")) };
            let packed = road_food(world, content, cid);
            log.push(tick, "depart", Some(&here), &[cid], format!("{me} sets off for {} ({hours}h){riding}{with}{along}{packed}.", world.place_name(&to)));
            world.characters.get_mut(cid).unwrap().follows.clear();
            start(world, cid, Action::Move { to: to.clone() }, format!("travelling to {}", world.place_name(&to)), hours, why, Bag::new());
            for o in &company {
                interrupt(world, content, o, log);
                let label = format!("travelling to {} with {me}", world.place_name(&to));
                start(world, o, Action::Move { to: to.clone() }, label, hours, "", Bag::new());
                world.characters.get_mut(o).unwrap().steady = None;
                // Who walks a hidden road beside its guide knows it after.
                for p in path.iter().filter(|p| !world.knows_way(o, p)).cloned().collect::<Vec<_>>() {
                    world.places.get_mut(&p).unwrap().known.push(o.clone());
                }
            }
            for o in &led {
                interrupt(world, content, o, log);
                let (by, place) = (world.char_name(cid), world.place_name(&to));
                let t = world.characters.get_mut(o).unwrap();
                t.asleep = false;
                t.activity = Some(Activity { action: Action::Move { to: to.clone() }, label: format!("led in fetters by {by} to {place}"), started: tick, ends: tick + hours.max(1), why: String::new(), pending: Bag::new(), spent: Bag::new(), practice: None, crew: false, crew_size: 0, mentor: false });
            }
        }
        Action::Gather { item, hours, at } => {
            let hours = hours.clamp(1, 6);
            let land = pace(world, content, &c);
            let place = &world.places[&here];
            // The source the option named; the richest other one if it is gone; not one its keeper keeps from you.
            let keeps = |r: &Resource| r.building.and_then(|id| place.buildings.iter().find(|b| b.id == id)).filter(|b| !b.open_to(&c) || b.fee_for(&c) > c.coins).map(|b| keeper_terms(world, b));
            let mine = |r: &Resource| r.def.item == item && r.def.stock >= 1.0 && keeps(r).is_none();
            let Some(i) = place.resources.iter().position(|r| mine(r) && r.building == at)
                .or_else(|| place.resources.iter().enumerate().filter(|(_, r)| mine(r)).max_by(|a, b| a.1.def.stock.total_cmp(&b.1.def.stock)).map(|(i, _)| i))
            else {
                return Err(match place.resources.iter().find_map(|r| (r.def.item == item).then(|| keeps(r)).flatten()) {
                    Some(t) => format!("the {item} here is {t}"),
                    None => format!("there is no {item} to gather here"),
                });
            };
            let source = place.resources[i].building.and_then(|id| place.buildings.iter().find(|b| b.id == id)).cloned();
            let at = place.resources[i].building;
            let room = gather_room(world, content, &c, &item);
            if room == 0 {
                return Err(content.full(&c.inventory));
            }
            let skill = place.resources[i].def.skill.clone();
            let crewed = crewed(world, cid, &skill);
            let place = world.places.get_mut(&here).unwrap();
            let r = &mut place.resources[i];
            let crew = if crewed { CREW } else { 1.0 };
            let got_in = |h: u32| ((gather_yield(&c, content, r, h, land) as f32 * crew).round() as u32).min(r.def.stock.max(0.0) as u32).min(room);
            // Archeon and Gideon gathered the last gold bar ("1 per 2h") for 1h, and failed (session 612):
            // too few hours stretch to the fewest that bring one in.
            let Some(hours) = (hours..=6).find(|&h| got_in(h) > 0) else {
                return Err(format!("even 6h is too little time to gather any {} at your skill; take up a tool for it or let a better hand gather", content.item_name(&item)));
            };
            let got = got_in(hours);
            r.def.stock -= got as f32;
            r.used = world.tick;
            if let Some(b) = &source {
                pay_fee(world, content, cid, b, log);
            }
            let mut pending = Bag::new();
            bag_add(&mut pending, &item, got);
            wear(world, content, cid, Some(&skill), log);
            wear(world, content, cid, Some("light"), log);
            start(world, cid, Action::Gather { item: item.clone(), hours, at }, format!("gathering {}", content.item_name(&item)), hours as u64, why, pending);
            crew_up(world, content, cid, &skill, log);
        }
        Action::Craft { recipe, times } => {
            // Grist crafted "dressed_ashlar" 9 times and others "wax_candle", "salt_meat" (sessions 545-555):
            // naming the goods crafts a recipe that makes them, one that can be made here first.
            // Bennet crafted "brew_healing_salve" six times, a deed and the goods' name, and brew_salve
            // the hour after each (session 852): an id ending in the goods' name names them too.
            let slug = |i: &crate::content::ItemDef| i.name.to_lowercase().replace(|ch: char| !ch.is_alphanumeric(), "_");
            let named = |k: &String, i: &crate::content::ItemDef| *k == recipe || i.name.replace(' ', "_") == recipe || recipe.ends_with(&format!("_{}", slug(i))) || slug(i) == recipe;
            let recipe = match content.items.iter().filter(|(k, i)| !content.recipes.contains_key(&recipe) && named(k, i)).max_by_key(|(_, i)| slug(i).len()) {
                Some((k, _)) => {
                    let makers: Vec<&String> = content.recipes.iter().filter(|(_, r)| r.outputs.contains_key(k)).map(|(id, _)| id).collect();
                    makers.iter().find(|id| craft_blocker(world, content, &c, id).is_none()).or(makers.first()).map_or(recipe, |id| id.to_string())
                }
                None => recipe,
            };
            if let Some(why) = craft_blocker(world, content, &c, &recipe) {
                let st = content.recipes.get(&recipe).and_then(|r| r.station.as_deref()).filter(|_| why.ends_with("there is none here"));
                return Err(why + &st.map(|st| station_where(world, content, &c, st)).unwrap_or_default());
            }
            let r = content.recipes[&recipe].clone();
            // As many batches as the pack can hold (craft_blocker made sure of one).
            let field = if r.sows { sown_field(world, content, &c, &r, false) } else { None };
            let times = match field {
                // One sowing a day.
                Some(_) => 1,
                None => (1..=times.clamp(1, 5)).rev().find(|n| craft_fits(world, content, &c, &r, *n)).unwrap_or(1),
            };
            let mut need = Bag::new();
            for (k, v) in &r.inputs {
                bag_add(&mut need, k, v * times);
            }
            if r.creature.is_some() {
                let room = world.minion_room(&c.faction, content);
                if room < times {
                    return Err(format!("only room for {room} more minions; {}", why_no_room(world, content, &c.faction, Some(&c.species))));
                }
            }
            if !consume_from(world, cid, &need, true) {
                let missing = bag_missing(&usable_bag(world, &c), &need);
                return Err(missing_text(world, content, &c, &missing));
            }
            let mut pending = Bag::new();
            for (k, v) in &r.outputs {
                bag_add(&mut pending, k, v * times);
            }
            // An upgraded station works faster: a level 2 oven bakes twice as fast, a worn one at half.
            let station = r.station.as_ref().and_then(|st| world.station_for(&c, st, content)).cloned();
            let crewed = crewed(world, cid, &r.skill);
            // A drill's hours are its practice: neither skill nor company cuts them short.
            let speed = if r.drill() { 1.0 } else { skill_mult(&c, &r.skill) * tool_mult(&c, content, &r.skill) * station.as_ref().map_or(1.0, |b| b.power()) * vigour(content, &c) * if crewed { CREW } else { 1.0 } };
            if let Some(b) = &station {
                pay_fee(world, content, cid, b, log);
                let tick = world.tick;
                if let Some(b) = world.places.get_mut(&c.place).unwrap().buildings.iter_mut().find(|x| x.id == b.id) {
                    b.used = tick;
                }
            }
            let hours = ((r.hours * times) as f32 / speed).ceil() as u64;
            wear(world, content, cid, Some(&r.skill), log);
            // A kit carried in a station's stead wears with its use (a cutpurse's dummy drilled on).
            let kit = r.station.as_ref().filter(|_| station.is_none()).and_then(|st| c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.serves.as_ref() == Some(st))));
            if let Some((k, _)) = kit {
                wear(world, content, cid, Some(k), log);
            }
            start(world, cid, Action::Craft { recipe: recipe.clone(), times }, format!("crafting {recipe} x{times}"), hours, why, pending);
            // What was paid is kept with the work, so a recipe changed meanwhile cannot change it.
            let act = world.characters.get_mut(cid).unwrap().activity.as_mut().unwrap();
            act.spent = need;
            crew_up(world, content, cid, &r.skill, log);
        }
        Action::Build { building, owner } => {
            build(world, content, cid, building, owner, why, log)?;
        }
        Action::Upgrade { building } => {
            upgrade(world, content, cid, building, why, log)?;
        }
        Action::Work { site, hours } => {
            let hours = hours.clamp(1, 6);
            let s = world.places[&here].sites.iter().find(|s| s.id == site).ok_or("there is no such construction here")?;
            let name = content.building_name(&s.kind);
            if !s.needed.is_empty() {
                let got = bring(world, content, cid, &here, site);
                let s = world.places[&here].sites.iter().find(|s| s.id == site).unwrap();
                if !got.is_empty() {
                    let rest = if s.needed.is_empty() { String::new() } else { format!("; it still wants {}", content.bag_text(&s.needed)) };
                    log.push(tick, "supply", Some(&here), &[cid], format!("{me} puts {} into the {name} #{site}{rest}.", content.bag_text(&got)));
                } else if s.work_done + 0.01 >= s.work_allowed() {
                    let stores = if own_site(content, s) && !cover(content, &usable_bag(world, &c), &s.needed).0.is_empty() { "; your people's stores do not go into a building of one's own: withdraw what it wants first" } else { "" };
                    // Tobias and Petra worked their still five times for 41 stone and Elspeth hers four nights, told only it "still wants" stone (session 456): name where to get it.
                    let get: String = s.needed.keys().map(|k| where_to_get(world, content, &c, k, true)).collect();
                    return Err(format!("the {name} #{site} has had all the work its materials allow; it still wants {}, and you have none of it at hand{stores}{get}", content.bag_text(&s.needed)));
                }
            }
            let s = world.places.get_mut(&here).unwrap().sites.iter_mut().find(|s| s.id == site).unwrap();
            if !s.hands.iter().any(|h| h == cid) {
                s.hands.push(cid.to_string());
            }
            start(world, cid, action, format!("building a {name}"), hours as u64, why, Bag::new());
        }
        Action::Supply { .. } => return Err("bring materials by working on the site".into()),
        Action::Demolish { building } => {
            if let Some(s) = world.places[&here].sites.iter().find(|s| s.id == building && s.faction.as_deref() == Some(&c.faction)).cloned() {
                if s.started_by != cid && !c.leader {
                    return Err(format!("only {} or your leader can abandon this foundation", world.char_name(&s.started_by)));
                }
                world.places.get_mut(&here).unwrap().sites.retain(|x| x.id != building);
                // Its purse goes back to the people's treasury, not with the foundations (review of Oct 23).
                if let Some(f) = world.factions.get_mut(&c.faction) {
                    f.treasury += s.purse;
                }
                let name = content.building_name(&s.kind);
                let purse = if s.purse > 0 { format!("; its purse of {} coins goes back to the treasury", s.purse) } else { String::new() };
                log.push(tick, "abandoned", Some(&here), &[cid], format!("{me} abandons the unfinished {name} at {}{purse}.", world.place_name(&here)));
                start(world, cid, action, format!("clearing the {name} foundations"), 1, why, Bag::new());
                return Ok(());
            }
            let b = building_here(world, content, &here, building)?;
            // An idle building is anyone's to pull down: the salvager carries off what they can.
            if idle(world, content, &here, &b).is_some() {
                let name = content.building_name(&b.kind);
                let back = tear_down(world, content, &here, building, true);
                let took = content.cut(content.room(&c.inventory), &back);
                let ground = &mut world.places.get_mut(&here).unwrap().ground;
                for (k, v) in &took {
                    bag_take(ground, k, *v);
                }
                char_give(world.characters.get_mut(cid).unwrap(), &took);
                // Another people's: they hold it against the salvager.
                if let Some(fid) = b.faction.as_ref().filter(|f| **f != c.faction) {
                    for o in world.characters.values_mut().filter(|o| &o.faction == fid) {
                        o.mind.relations.entry(cid.to_string()).or_default().shift(-1);
                    }
                }
                let left = if took == back { String::new() } else { "; the rest lies on the ground".into() };
                log.push_data(tick, "demolished", Some(&here), &[cid], format!("{me} pulls down the idle {name} #{building} at {} and carries off {}{left}.", world.place_name(&here), content.bag_text(&took)), json!({"building": b.kind}));
                start(world, cid, action, format!("pulling down the {name}"), 2, why, Bag::new());
                return Ok(());
            }
            if b.faction.as_deref() != Some(&c.faction) {
                return Err("you can only tear down your own faction's buildings".into());
            }
            let def = content.buildings[&b.kind].clone();
            let despot = world.factions.get(&c.faction).is_some_and(|f| f.governance == "despot");
            if let Some(o) = b.owner.as_ref().filter(|o| *o != cid) {
                return Err(format!("the {} is {}'s; only they tear it down", def.name, world.char_name(o)));
            }
            if despot && !c.leader && b.owner.is_none() {
                return Err("only your leader decides what is torn down".into());
            }
            if !despot && b.owner.is_none() && !world.rules(&c) {
                return Err(format!("in your council a building comes down only by vote: propose it (motion demolish, building {building}) and the council decides at {}", next_council(world)));
            }
            // One's own home: its coins go into the purse, its goods fall here to be carried.
            let coins = b.stash.get(COINS).copied().filter(|_| b.owner.as_deref() == Some(cid)).unwrap_or(0);
            if let Some(h) = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|x| x.id == building).filter(|_| coins > 0) {
                h.stash.remove(COINS);
                world.characters.get_mut(cid).unwrap().coins += coins;
            }
            let back = tear_down(world, content, &here, building, false);
            let purse = if coins > 0 { format!("; {coins} coins from it go into {me}'s purse") } else { String::new() };
            log.push_data(tick, "demolished", Some(&here), &[cid], format!("{me} tears down the {} at {}; {} is salvaged{purse}.", def.name, world.place_name(&here), content.bag_text(&back)), json!({"building": b.kind}));
            start(world, cid, action, format!("tearing down the {}", def.name), 2, why, Bag::new());
        }
        Action::Talk { to, .. } => {
            if !is_present(world, cid, &to) {
                return Err(not_here(world, cid, &to));
            }
            if !can_talk(world, &c, &world.characters[&to]) {
                return Err(talk_note(world, cid).unwrap_or_default());
            }
            start(world, cid, action, format!("talking with {}", world.char_name(&to)), 1, why, Bag::new());
        }
        // A lesson of 2h counts as 2h of practice for each level the teacher leads by, so a
        // pupil closes in on the teacher but never passes them.
        Action::Teach { to, skill } => {
            if !is_present(world, cid, &to) {
                return Err(not_here(world, cid, &to));
            }
            let o = &world.characters[&to];
            let (mine, theirs) = (skill_level(&c, &skill), skill_level(o, &skill));
            if o.asleep {
                return Err(format!("{} is asleep", o.name));
            }
            if done_today(world, &c, "teach") >= 2 {
                return Err("you have taught or taken a lesson twice today; again tomorrow".into());
            }
            // Asked of one who knows it better, the lesson goes the other way if they trust the
            // asker: Seraphine Vex, 70, "taught" Aki, 85, performing five times to take the lessons
            // she had paid him for, and Aki, trusting her 5, never thought to give them (session 909).
            if mine < theirs {
                let trust = o.mind.relations.get(cid).map_or(0, |r| r.trust);
                if trust < 3 {
                    return Err(format!("your {skill} is {mine} and {}'s {theirs}: they would teach you only trusting you more (trust {trust} of 3); until then they must choose to teach you", o.name));
                }
                let (master, pupil) = (o.name.clone(), world.characters.get_mut(cid).unwrap());
                practice(tick, pupil, &skill, 2.0 * (theirs - mine) as f32);
                let text = format!("{master} gives {me} a lesson in {skill} ({me} now {}).", skill_level(pupil, &skill));
                log.push(tick, "teach", Some(&here), &[to.as_str(), cid], text);
                start(world, cid, action, format!("taking a lesson from {master}"), 2, why, Bag::new());
                return Ok(());
            }
            if mine == theirs {
                return Err(format!("your {skill} is {mine}, as {}'s: you can only teach what you know better", o.name));
            }
            let o = world.characters.get_mut(&to).unwrap();
            practice(tick, o, &skill, 2.0 * (mine - theirs) as f32);
            let text = format!("{me} teaches {} {skill} ({} now {}).", o.name, o.name, skill_level(o, &skill));
            log.push(tick, "teach", Some(&here), &[cid, to.as_str()], text);
            start(world, cid, action, format!("teaching {}", world.char_name(&to)), 2, why, Bag::new());
        }
        Action::Give { to, items, .. } => {
            bag_parse_check(content, &items)?;
            // What one carries of it is given: Liora offered twelve bread she did not have,
            // thirty failed gifts in three sessions (163-165).
            let asked = items.clone();
            let own = own_goods(world, &c);
            // Ilyra stored a grimoire and a blade for Seraphine, then could neither take them out again
            // (stored within the hours) nor give them, carrying none (session 870): at home a gift to
            // someone may come from one's people's stockpile, as withdrawing would.
            let stocked = world.factions.get(&c.faction).filter(|f| f.home == here && tick >= c.barred && world.characters.contains_key(&to) && to != cid).map(|f| f.stockpile.clone()).unwrap_or_default();
            let items = if items.iter().all(|(k, n)| k != COINS && own.get(k).copied().unwrap_or(0) + stocked.get(k).copied().unwrap_or(0) >= *n) { items } else { carried_of(&c, items) };
            // Coins into a construction's purse pay whoever works on it and brings what it wants.
            // A site named "#901" reads as "creature:901" by now, as a home's does.
            if let Some(id) = to.rsplit(|ch: char| !ch.is_ascii_digit()).next().and_then(|d| d.parse::<u64>().ok()).filter(|id| world.places[&here].sites.iter().any(|s| s.id == *id)) {
                let coins = items.get(COINS).copied().unwrap_or(0);
                if coins == 0 || items.len() > 1 {
                    return Err("a construction's purse takes coins only, items {\"coins\": n}; its materials go in by working on it".into());
                }
                // A purse given with no coins in hand wrapped them to four billion (review of Oct 23).
                if coins > c.coins {
                    return Err(format!("you carry only {} coins", c.coins));
                }
                world.characters.get_mut(cid).unwrap().coins -= coins;
                let s = world.places.get_mut(&here).unwrap().sites.iter_mut().find(|s| s.id == id).unwrap();
                s.purse += coins;
                let (name, purse) = (content.building_name(&s.kind), s.purse);
                log.push(tick, "give", Some(&here), &[cid], format!("{me} puts {coins} coins in the purse of the {name} #{id} ({purse} in all): it pays whoever works on it {SITE_WAGE} an hour and the going price for what they bring."));
                start(world, cid, action, "giving".into(), 1, why, Bag::new());
                return Ok(());
            }
            // Velora, at Smugglers' Stair with 9 wheat spirit, gave to "brotherhood" three times
            // and was told to deposit there (session 420): a people's name in short is that people.
            let to = match world.factions.keys().find(|k| !world.characters.contains_key(&to) && k.starts_with(to.as_str())) {
                Some(k) if !to.is_empty() => k.clone(),
                _ => to,
            };
            // Giving to a settlement (any faction, at its home) fills its stockpile. In session 36
            // gifts to "grey_wardens" away from the Crossroads were told no such people lived.
            if let Some(f) = world.factions.get(&to).filter(|f| f.home != here) {
                return Err(format!("{} is at {}; give it there, or to someone here", stockpile_of(&f.name), world.place_name(&f.home)));
            }
            // Giving to one's own stockpile is depositing (which pours drawn water out), but coins given
            // fill the treasury: Sherlock, the Wardens' last, voted a guard and had no way to fund it,
            // stored coins going to his chest (session 717).
            if to == c.faction {
                let mut items = items;
                let Some(coins) = items.remove(COINS).filter(|n| *n > 0) else {
                    return begin(world, content, cid, Action::Deposit { items }, why, log);
                };
                // Corvin gave Rufus 458 coins, then the treasury the same 458 he no longer had, and
                // his purse wrapped to four billion (session 743).
                if coins > c.coins {
                    return Err(format!("you carry only {} coins", c.coins));
                }
                // The goods first: coins put in before a full store refused them were given again on the retry (Oct 29 2026).
                let goods = !items.is_empty();
                if goods {
                    begin(world, content, cid, Action::Deposit { items }, why, log)?;
                }
                world.characters.get_mut(cid).unwrap().coins -= coins;
                let f = world.factions.get_mut(&to).unwrap();
                f.treasury += coins;
                log.push(tick, "give", Some(&here), &[cid], format!("{me} gives {coins} coins to the treasury of {} ({} in all), for their council to spend.", f.name, f.treasury));
                if !goods {
                    start(world, cid, action, "giving".into(), 1, why, Bag::new());
                }
                return Ok(());
            }
            if world.factions.contains_key(&to) {
                store(world, content, cid, &to, &items)?;
                let own = world.factions.get(&c.faction).map_or("your people".to_string(), |f| f.name.clone());
                log.push(tick, "give", Some(&here), &[cid], format!("{me} gives {} to {}, a gift: theirs now, not {own}'s.", bag_text_coins(content, &items), stockpile_of(&world.factions[&to].name)));
                start(world, cid, action, "giving".into(), 1, why, Bag::new());
                return Ok(());
            }
            // In session 31 Sabine starved beside bread, "giving" it to herself 14 times.
            // Cerys "gave" grain to herself five times to keep it behind her own doors, homeless,
            // her storehouse only room in Ashford's stockpile (session 360): giving to oneself puts away at home.
            if to == cid {
                let home = home_of(world, content, cid).map(|(pid, h)| (pid.to_string(), h.id));
                return match home {
                    Some((pid, _)) if pid == here => begin(world, content, cid, Action::Stash { put: items, take: Bag::new() }, why, log),
                    _ if has_chest(world, content, &c) => begin(world, content, cid, Action::Stash { put: items, take: Bag::new() }, why, log),
                    Some((pid, id)) => Err(format!("you cannot give to yourself; your own goods keep in your home #{id} at {}: put them away there", world.place_name(&pid))),
                    None => Err(format!("you cannot give to yourself, and you have no home to keep goods only you open (a storehouse is only room for your people's stockpile): {}", home_blocker(world, content, &c).err().unwrap_or("take an empty house of your people's, or lay the foundations of a house with yourself as owner".into()))),
                };
            }
            // Corvin paid Bob his 143 coins three times in twelve hours, and Aki gave Gareth the same
            // 3 firepots twice more, told only he carried none (session 696): the same gift is made once.
            let since = tick.saturating_sub(GIVEN_HOURS);
            let given = c.thoughts.iter().rev().filter(|t| t.tick >= since && t.failed.is_none() && t.action.starts_with("give"))
                .find(|t| t.action.find("{\"items\"").and_then(|i| serde_json::from_str::<Value>(&t.action[i..]).ok())
                    .is_some_and(|v| v["to"].as_str() == Some(to.as_str()) && serde_json::from_value::<Bag>(v["items"].clone()).is_ok_and(|b| norm_bag(content, &b) == asked)));
            if let Some(t) = given {
                stored_done(world, content, cid, &asked);
                return Err(format!("you gave {} {} at {}:00 already, so it is in their hands: giving it again would give it twice; do the next thing, or name another amount if you mean to give more", world.char_name(&to), bag_text_coins(content, &asked), hour_of(t.tick)));
            }
            let short: Bag = items.iter().map(|(k, n)| (k.clone(), n.saturating_sub(own.get(k).copied().unwrap_or(0)))).filter(|(k, n)| *n > 0 && stocked.get(k).copied().unwrap_or(0) >= *n).collect();
            if !short.is_empty() && is_present(world, cid, &to) {
                let f = world.factions.get_mut(&c.faction).unwrap();
                for (k, n) in &short {
                    bag_take(&mut f.stockpile, k, *n);
                }
                char_give(world.characters.get_mut(cid).unwrap(), &short);
                log.push(tick, "withdraw", Some(&here), &[cid], format!("{me} takes {} from the stockpile to give.", content.bag_text(&short)));
            }
            hand_over(world, content, cid, &to, &items, log)?;
            start(world, cid, action, "giving".into(), 1, why, Bag::new());
        }
        Action::Offer { to, mut give, want, pay_later_hours } => {
            // 448 pleas (an empty give) in sessions 338-348 won 6 gifts: Petra, with 776 coins, begged
            // Edda for flour, Hester for plank and Tobias for 4 coins. Point at what can work instead.
            // Still 15 in session 405, Tilda with 1022 coins asking for one waybread: a plea for goods
            // from a full purse offers their worth in coins.
            let worth: u32 = want.iter().map(|(k, n)| n * content.items.get(k).map_or(0, |d| d.value.max(1))).sum();
            if give.is_empty() && !want.contains_key(COINS) && bag_parse_check(content, &want).is_ok() && (1..=c.coins).contains(&worth) {
                give.insert(COINS.into(), worth);
            }
            // Malachias, 4 coins in purse, asked 6 bread on credit with give {} twice (session 580).
            if give.is_empty() {
                return Err(format!("a bare plea is almost always turned down (6 of 448 were taken); offer coins (you have {}) or goods for it, buy it at a stall, order it, or ask in talk, where a gift can change hands; to hand over what you carry, give it{}", c.coins, if worth > c.coins { format!("; on credit, give names what you will pay later, e.g. {{\"coins\": {worth}}}") } else { String::new() }));
            }
            bag_parse_check(content, &give)?;
            // Asking nothing back is a gift: Ysolde's plank and coins for Liora failed so (session 180).
            if !give.is_empty() && want.values().all(|v| *v == 0) {
                return begin(world, content, cid, normalize(world, content, Action::Give { to, items: give }), why, log);
            }
            bag_parse_check(content, &want)?;
            // Corvin Thorne wanted sealed offers carried by bird to whoever is named, with no public
            // notice (session 853): 0 of 16 stall buys crossed peoples, every deal waiting on a meeting.
            let away = world.characters.get(&to).is_some_and(|o| o.alive && o.id != cid) && !is_present(world, cid, &to);
            let bird = if away { bird_at_hand(world, content, &c) } else { None };
            if !is_present(world, cid, &to) && bird.is_none() {
                let e = not_here(world, cid, &to);
                return Err(if away { format!("{e}, or send your offer sealed by a messenger bird (a farmer rears pigeons: rear_pigeons at a farm)") } else { e });
            }
            if world.characters[&to].asleep {
                return Err(format!("{} is asleep", world.char_name(&to)));
            }
            if let Some(t) = turned_down(world, &c, &to) {
                return Err(format!("{} turned down your offer {}h ago and will hear no other from you for {}h; trade with someone else, sell at a stall, or order what you need", world.char_name(&to), world.tick - t, t + REFUSED_HOURS - world.tick));
            }
            // Grist offered Mordekai coins for a bone he did not have 6 times (wild session 57).
            // Session 234: Cerys asked Hester for 11, 23, 50, 5 and 9 plank blind, and Mordekai for 4, 2, 3;
            // say what they hold, and what their stall here sells.
            let t = &world.characters[&to];
            // Session 363: "Nella doesn't carry 3 iron hoops, 3 plank; they carry 2 iron hoops, 9 plank",
            // and sellers asked buyers for more coins than their purse 9 times: name only what falls short.
            if !char_has(t, &want) {
                let held = |k: &String| if k == COINS { t.coins } else { t.inventory.get(k).copied().unwrap_or(0) };
                let short: Bag = want.iter().filter(|(k, n)| held(k) < **n).map(|(k, n)| (k.clone(), *n)).collect();
                let have: Bag = short.keys().map(|k| (k.clone(), held(k))).collect();
                let mut e = format!("{} carries only {} (you asked {}): ask no more than they carry", t.name, bag_text_coins(content, &have), bag_text_coins(content, &short));
                if let Some(st) = world.stalls.get(&to).filter(|st| st.place == here) {
                    let sold: Bag = short.keys().filter_map(|k| st.goods.get(k).map(|n| (k.clone(), *n))).collect();
                    if !sold.is_empty() {
                        e += &format!(", and their stall here sells {}: buy it", content.bag_text(&sold));
                    }
                }
                let me = &world.characters[cid];
                for h in short.keys().filter(|k| *k != COINS).filter_map(|k| home_holds(world, content, me, k)) {
                    e += &format!("; {h}");
                }
                // Session 384: Old Hesk asked Petra (4 times), Lyra and Tobias for a ledger board none
                // of them had, while the Ashford and Vel stockpiles held 36: say where it is to be had.
                for k in short.keys().filter(|k| *k != COINS && held(k) == 0 && home_holds(world, content, me, k).is_none()) {
                    e += &where_to_get(world, content, me, k, false);
                }
                return Err(e);
            }
            // A trade paid now hands over only what one carries.
            if pay_later_hours == 0 && !char_has(&c, &give) {
                return Err(format!("you do not carry {}: offer what is in your pack, or name pay_later_hours to owe it", bag_text_coins(content, &give)));
            }
            // Hester owed Petra 90 coins "within 1h", one hour of work (lab): a debt runs a day to a week.
            let pay_later_hours = if pay_later_hours == 0 { 0 } else { pay_later_hours.clamp(24, 168) };
            let later = if pay_later_hours > 0 { format!(" (paid within {pay_later_hours}h)") } else { String::new() };
            let (terms, by) = (format!("{} for {}{later}", bag_text_coins(content, &give), bag_text_coins(content, &want)), world.char_name(&to));
            if let Some((b, _, stored)) = &bird {
                let from = if *stored { &mut world.factions.get_mut(&c.faction).unwrap().stockpile } else { &mut world.characters.get_mut(cid).unwrap().inventory };
                bag_take(from, b, 1);
                log.push(tick, "offer", None, &[cid, &to], format!("{me}'s {} finds {by} with a sealed offer: {terms}.", content.item_name(b)));
            } else {
                log.push(tick, "offer", Some(&here), &[cid, &to], format!("{me} offers {by} {terms}."));
            }
            world.offers.push(Offer { from: cid.into(), to, give, want, pay_later_hours, bird: bird.is_some() });
            start(world, cid, action, "making an offer".into(), 1, why, Bag::new());
        }
        Action::Deposit { items } => {
            bag_parse_check(content, &items)?;
            let f = world.factions.get(&c.faction).ok_or("you have no faction")?;
            if f.home != here {
                return Err("you can only deposit at your home settlement".into());
            }
            // Drawn water is not stored but poured out: people emptied their packs of it 23 times
            // in vain once packs had a weight (lab).
            let (poured, items): (Bag, Bag) = items.into_iter().partition(|(k, _)| world.drawn_at_home(&c.faction, k, content));
            if !poured.is_empty() {
                // Will the Farmer drew water and poured it out at Bloodbriar 20 times in session 730, and Roadman
                // George 28 at a time in 731, for a winter reserve the spring already is: once a day, then it fails.
                // Before the pack check: Jaquki, his 62 water poured out, was told only "you do not carry 2 water"
                // and poured again 5 times in session 846, his plan kept.
                let day_start = world.tick - hour_of(world.tick);
                let named = |a: &str| poured.keys().any(|k| a.contains(&format!("\"{k}\"")) || a.contains(&format!("\"{}\"", content.item_name(k))));
                if c.thoughts.iter().any(|t| t.tick >= day_start && t.failed.is_none() && (t.action.starts_with("deposit") || t.action.starts_with("give")) && named(&t.action)) {
                    stored_done(world, content, cid, &poured);
                    return Err(format!("you poured out {} here already today: the source here gives it to every craft and thirst at home, so your people need no store of it; keep what you carry for the road and do the next thing", content.bag_text(&poured)));
                }
                if !char_has(&c, &poured) {
                    return Err(format!("you do not carry {}", content.bag_text(&poured)));
                }
                let me_c = world.characters.get_mut(cid).unwrap();
                for (k, v) in &poured {
                    bag_take(&mut me_c.inventory, k, *v);
                }
                log.push(tick, "deposit", Some(&here), &[cid], format!("{me} pours out {}: the source here gives it to every craft and thirst at home, so none is stored while it runs.", content.bag_text(&poured)));
                if items.is_empty() {
                    start(world, cid, Action::Deposit { items: poured }, "pouring out water".into(), 1, why, Bag::new());
                    return Ok(());
                }
            }
            // Aki and Raivo "stored" honey-cured meat and hams already in, 16 times in session 687,
            // told it failed though done: what pack and home hold none of, and the stockpile holds, is in.
            let own = own_goods(world, &c);
            let held: Bag = items.keys().filter(|k| *k != COINS && own.get(*k).is_none_or(|n| *n == 0)).filter_map(|k| f.stockpile.get(k).filter(|n| **n > 0).map(|n| (k.clone(), *n))).collect();
            // Told it was done, Rufus, Pete and Mikey stored the same goods again 3-6 times a day (sessions 692-693):
            // a second time it fails, so three such leave the choice until tomorrow.
            let day_start = world.tick - hour_of(world.tick);
            let again = |b: &Bag| {
                let mut args = c.thoughts.iter().filter(|t| t.tick >= day_start && t.action.starts_with("deposit")).filter_map(|t| t.action.find("{\"items\"").map(|i| &t.action[i..]));
                args.any(|a| b.keys().any(|k| a.contains(&format!("\"{k}\"")) || a.contains(&format!("\"{}\"", content.item_name(k)))))
            };
            let done_again = |b: &Bag| format!("you carry none of {} and stored it earlier today: the stockpile holds it, and a craft here draws on it there; storing is done, do the next thing", content.bag_text(b));
            if !items.is_empty() && held.len() == items.len() && again(&held) {
                stored_done(world, content, cid, &held);
                return Err(done_again(&held));
            }
            if !items.is_empty() && held.len() == items.len() {
                log.push(tick, "deposit", Some(&here), &[cid], format!("{me} finds {} already in the stockpile: nothing more to store.", content.bag_text(&held)));
                start(world, cid, Action::Deposit { items: Bag::new() }, "storing".into(), 1, why, Bag::new());
                return Ok(());
            }
            // What one carries of it is stored; the rest is named, or the deed is already done.
            // Cerys stored parched grain she did not carry and her last 2 cooked fish 10 times,
            // told only that she kept 2 food (session 288): name what she has, or that she has none.
            let carried = carried_of(&c, items);
            let items = keep_back(&c, carried.clone());
            if items.is_empty() {
                if !char_has(&c, &carried) {
                    let have: Bag = carried.keys().map(|k| (k.clone(), if k == COINS { c.coins } else { c.inventory.get(k).copied().unwrap_or(0) })).collect();
                    return Err(format!("you carry {}: nothing of it to store", bag_text_coins(content, &have)));
                }
                return Err(format!("your last {KEEP_COINS} coins never leave your pack; store goods, or coins above that"));
            }
            let mut items = items;
            // Coins go into one's own chest, not the treasury, where only a council could spend them;
            // once the goods are in, so a store that refused them leaves the coins where they were (Oct 29 2026).
            let chest = items.get(COINS).copied().filter(|_| has_chest(world, content, &c));
            if chest.is_some() {
                items.remove(COINS);
            }
            if !items.is_empty() {
                store(world, content, cid, &c.faction, &items)?;
            }
            if let Some(n) = chest {
                let me_c = world.characters.get_mut(cid).unwrap();
                me_c.coins -= n;
                bag_add(&mut me_c.chest, COINS, n);
                log.push(tick, "stash", None, &[cid], format!("{me} puts away {n} coins in their chest."));
                if items.is_empty() {
                    start(world, cid, action, "storing goods".into(), 1, why, Bag::new());
                    return Ok(());
                }
            }
            stock_moved(world, cid, &items, true);
            log.push(tick, "deposit", Some(&here), &[cid], format!("{me} adds {} to the stockpile.", bag_text_coins(content, &items)));
            start(world, cid, action, "storing goods".into(), 1, why, Bag::new());
        }
        Action::Sell { items } => {
            caravan_open(world, content, &c, &here)?;
            let d = &content.caravan;
            if !d.buys_at(&here, tick) {
                return Err(format!("the boats buy nothing at {}: wary of a thieves' landing, they only sell; sell to folk who come here, from a stall or your pack, or carry it to the caravan at {} until {}",
                    world.place_name(&here), world.place_name(d.place_at(tick)), clock(tick + d.stays_hours - d.stay(tick).unwrap_or(0))));
            }
            bag_parse_check(content, &items)?;
            if items.contains_key(COINS) {
                return Err("coins are not wares".into());
            }
            // Brenna, carrying two of three wares asked, was told she carried none (session 580).
            let short: Bag = items.iter().filter(|(k, n)| c.inventory.get(*k).copied().unwrap_or(0) < **n).map(|(k, n)| (k.clone(), *n)).collect();
            if !short.is_empty() {
                let home: String = short.keys().filter_map(|k| home_holds(world, content, &c, k)).map(|h| format!("; {h}")).collect();
                return Err(format!("you do not carry {}{home}", content.bag_text(&short)));
            }
            let (mut sold, mut got) = (Bag::new(), 0);
            for (k, n) in &items {
                for _ in 0..*n {
                    let p = caravan_pays(world, content, k);
                    if p == 0 || world.caravan.purse < p {
                        break;
                    }
                    world.caravan.purse -= p;
                    bag_add(&mut world.caravan.bought, k, 1);
                    bag_add(&mut world.caravan.stock, k, 1);
                    bag_add(&mut sold, k, 1);
                    got += p;
                }
            }
            if let Some(k) = items.keys().find(|k| unique(content, k)).filter(|_| sold.is_empty()) {
                return Err(format!("the caravan will not carry {} out of the valley: it is one of a kind and stays here; sell or trade it to someone in the valley, or keep it", content.item_name(k)));
            }
            if sold.is_empty() {
                let buys = caravan_offers(world, content, &c);
                let buys = if buys.is_empty() { "nothing you carry".into() } else { buys };
                // Session 165: sellers came back to a spent purse 23 times; name who here could buy.
                let mut rich: Vec<_> = world.characters.values().filter(|o| o.place == here && o.id != cid && o.alive && o.coins >= 50).collect();
                rich.sort_by_key(|o| std::cmp::Reverse(o.coins));
                let rich: Vec<_> = rich.iter().take(3).map(|o| o.name.as_str()).collect();
                let rich = if rich.is_empty() { "; or".into() } else { format!("; {} here carry coins: offer them a trade, or", rich.join(", ")) };
                return Err(format!("the caravan will not pay for that (its purse holds {} coins); it would buy {buys}{rich} put it on a stall of your own", world.caravan.purse));
            }
            // Wares from a famed people fetch more: the caravan pays a share more for its renown.
            let pct = (world.renown(&c.faction, content) / crate::state::RENOWN_TRADE).min(crate::state::RENOWN_TRADE_MAX);
            let fame = (got * pct / 100).min(world.caravan.purse);
            world.caravan.purse -= fame;
            got += fame;
            let tax = levy(world, &here, cid, got, true);
            let seller = world.characters.get_mut(cid).unwrap();
            char_take(seller, &sold);
            seller.coins += got - tax.0;
            let rest = if sold == items { "" } else { " (it would take no more)" };
            let famed = if fame > 0 { format!(" ({fame} of them for their people's renown)") } else { String::new() };
            log.push(tick, "market", Some(&here), &[cid], format!("{me} sells {} to the caravan for {got} coins{famed}{}{rest}.", content.bag_text(&sold), tax.1));
            start(world, cid, action, "trading with the caravan".into(), 1, why, Bag::new());
        }
        Action::Buy { items, from } if from.is_empty() && here == content.caravan.port && !items.is_empty()
            && items.keys().all(|k| content.caravan.black.wares.contains(k))
            && !(caravan_here(world, content, &here) && bag_has(world.caravan.stock_at(content.caravan.boats_at(&here, tick)), &items))
            && !stalls_here(world, &c).iter().any(|(_, st, _)| items.keys().all(|k| st.goods.contains_key(&stall_key(content, &st.goods, k)))) => {
            // The black market: rare goods any hour at wild prices, and the deal may go bad.
            let d = &content.caravan.black;
            if c.lich {
                return Err("the smugglers scatter into the dark at the sight of a lich".into());
            }
            let day = day_of(tick);
            let items: Bag = content.fit(&c.inventory, &items.into_iter().map(|(k, n)| (k, n.min(d.most))).collect())?;
            let cost: u32 = items.iter().map(|(k, n)| d.asks(content, k, day) * n).sum();
            if c.coins < cost {
                return Err(format!("the black market asks {cost} coins today for {}, real coin only, and {}", content.bag_text(&items), purse_short(world, content, &c, c.coins)));
            }
            world.characters.get_mut(cid).unwrap().coins -= cost;
            let roll: f32 = rand::thread_rng().r#gen();
            if roll < d.knife {
                log.push(tick, "theft", Some(&here), &[cid], format!("{me}'s deal at the black market goes bad: the smugglers take {cost} coins and put a knife in them instead of {}.", content.bag_text(&items)));
                hurt(world, content, cid, d.harm.min(c.health - 5.0).max(0.0), "the black market's knives", log);
            } else {
                let got: Bag = if roll < d.knife + d.short { items.iter().map(|(k, n)| (k.clone(), n / 2)).filter(|x| x.1 > 0).collect() } else { items.clone() };
                let short = if got == items { String::new() } else if got.is_empty() { ", and finds the bundle stuffed with rags".into() } else { format!(", and finds only {} in the bundle", content.bag_text(&got)) };
                char_give(world.characters.get_mut(cid).unwrap(), &got);
                log.push(tick, "market", Some(&here), &[cid], format!("{me} buys {} at the black market for {cost} coins{short}.", content.bag_text(&items)));
            }
            start(world, cid, action, "dealing at the black market".into(), 1, why, Bag::new());
        }
        // "buy" with no seller named and no caravan here, or one without it: the stall here that has it.
        // Many buys of bread, spice or beeswax where the caravan stood went to it, which lacked
        // them, while a stall there had them: told "the caravan has only ... for sale" (w1, Oct 2026).
        Action::Buy { items, from } if from.is_empty() && (!caravan_here(world, content, &here) || c.lich
            || !bag_has(world.caravan.stock_at(content.caravan.boats_at(&here, tick)), &items)
                && stalls_here(world, &c).iter().any(|(_, st, _)| items.keys().all(|k| st.goods.contains_key(&stall_key(content, &st.goods, k))))) => {
            let Some(from) = stalls_here(world, &c).into_iter().find(|(_, st, _)| items.keys().all(|k| st.goods.contains_key(&stall_key(content, &st.goods, k)))).map(|(o, _, _)| o) else {
                return caravan_open(world, content, &c, &here);
            };
            return begin(world, content, cid, Action::Buy { items, from }, why, log);
        }
        Action::Buy { items, from } if !from.is_empty() => {
            bag_parse_check(content, &items)?;
            // A stall by a word of its name: 18 buys from Petra's "Lucky the" as "lucky" failed (session 260).
            let here_now = stalls_here(world, &c);
            let from = if here_now.iter().any(|(o, _, _)| *o == from) { from } else {
                here_now.iter().find(|(_, st, _)| st.name.split_whitespace().any(|w| norm(w) == from)).map_or(from, |(o, _, _)| o.clone())
            };
            // One may keep a stall here and cry wares from the pack too: the one that has it all.
            let mine: Vec<&(String, Stall, bool)> = here_now.iter().filter(|(o, _, _)| *o == from).collect();
            // Session 546: told "trade with Velora (carries 1 honeycomb)", Alban asked her stall for it 6 times,
            // and buyers asked Cerys's pack for bread after she lay down: say why their pack sells nothing.
            let owner = present(world, cid).into_iter().find(|o| o.id == from).map(|o| {
                if o.asleep && !o.wares.is_empty() {
                    return format!("; {} is asleep and sells from their pack again once awake", o.name);
                }
                let held: Bag = items.keys().filter(|k| !o.wares.contains_key(*k)).filter_map(|k| o.inventory.get(k).filter(|n| **n > 0).map(|n| (k.clone(), *n))).collect();
                if held.is_empty() { String::new() } else { format!("; {} carries {} but does not cry it: offer them a trade for it", o.name, content.bag_text(&held)) }
            }).unwrap_or_default();
            let (_, st, pack) = mine.iter().find(|(_, st, _)| items.keys().all(|k| st.goods.contains_key(&stall_key(content, &st.goods, k)))).or(mine.first()).copied()
                .ok_or(format!("{} keeps no stall here and cries no wares{owner}", world.char_name(&from)))?;
            let pack = *pack;
            let items: Bag = items.iter().map(|(k, n)| (stall_key(content, &st.goods, k), *n)).collect();
            if items.contains_key(COINS) || !items.keys().all(|k| st.goods.contains_key(k)) {
                // Five asked Ansel's Plank Sale for plank it no longer had, told only what it had (session 342).
                let mut s = format!("{} has only {}{owner}", st.name, stall_wares(content, st));
                for k in items.keys().filter(|k| *k != COINS && !st.goods.contains_key(*k)) {
                    let src = crate::view::missing_sources(world, content, &c, k);
                    if !src.is_empty() {
                        s += &format!("; {}: {}", content.item_name(k), src.iter().take(3).cloned().collect::<Vec<_>>().join(", "));
                    }
                }
                return Err(s);
            }
            // One buys what is left: Jaquki asked 14 of Tobias's 5 bread and got none (session 180).
            let items: Bag = items.iter().map(|(k, n)| (k.clone(), (*n).min(st.goods[k]))).collect();
            let items = content.fit(&c.inventory, &items)?;
            let cost: u32 = items.iter().map(|(k, n)| st.prices[k] * n).sum();
            let fake = false_coins(content, &c, cost);
            let faked: u32 = fake.values().sum();
            if c.coins + faked < cost {
                return Err(format!("that costs {cost} coins and {}", purse_short(world, content, &c, c.coins)));
            }
            let name = st.name.clone();
            let faked = pass_false_coins(world, cid, Some(&from), &fake, log)?;
            let mut tax = levy(world, &here, &from, cost - faked, false);
            let rent = rent(world, content, &here, &from, cost - faked - tax.0);
            tax = (tax.0 + rent.0, tax.1 + &rent.1);
            if pack {
                let seller = world.characters.get_mut(&from).unwrap();
                char_take(seller, &items);
                seller.coins += cost - faked - tax.0;
            } else {
                let st = world.stalls.get_mut(&from).unwrap();
                for (k, n) in &items {
                    bag_take(&mut st.goods, k, *n);
                }
                st.till += cost - faked - tax.0;
            }
            let buyer = world.characters.get_mut(cid).unwrap();
            buyer.coins -= cost - faked;
            char_give(buyer, &items);
            // What one buys is bought to keep: Mordekai's old cry of iron ingot at 12c sold Grist's
            // ingots back to Grist as fast as he bought them, three times (session 580).
            buyer.wares.retain(|k, _| !items.contains_key(k));
            let shown: Bag = items.iter().map(|(k, n)| (content.sold_as(k).to_string(), *n)).collect();
            log.push_data(tick, "market", Some(&here), &[cid, &from], format!("{me} buys {} at {name} for {cost} coins{}.", content.bag_text(&shown), tax.1), json!({"coins": cost, "tax": tax.0}));
            start(world, cid, action, "buying at a stall".into(), 1, why, Bag::new());
        }
        Action::Hawk { prices } => {
            // A price of 0 takes a ware off, so 0 is no empty amount here.
            let mut known = prices.clone();
            known.values_mut().for_each(|p| *p = 1);
            bag_parse_check(content, &known)?;
            if prices.contains_key(COINS) {
                return Err("coins are not wares".into());
            }
            // Only what one carries is cried; a price of 0 takes it off. Cerys, sold out, was told
            // she cried her bread already, 3 times (session 480): what is not carried is said first.
            // Cerys, Viihdyttäjä, Sherlock and Björn cried what stood on their stalls, 9 times (session 580).
            // Then Bob, Corvin and Velora cried what stood on their stalls where they stood, 11 times
            // (session 672): that cry reprices the stall.
            let mut prices = prices;
            let restall: Bag = world.stalls.get(cid).filter(|st| st.place == here).map(|st| prices.iter().filter(|(k, p)| **p > 0 && !c.inventory.contains_key(*k) && st.goods.contains_key(*k)).map(|(k, p)| (k.clone(), *p)).collect()).unwrap_or_default();
            if !restall.is_empty() {
                stall(world, content, cid, Bag::new(), restall.clone(), Bag::new(), String::new(), log)?;
                prices.retain(|k, _| !restall.contains_key(k));
                if prices.is_empty() {
                    start(world, cid, Action::Stall { put: Bag::new(), prices: restall, take: Bag::new(), name: String::new() }, "minding the stall".into(), 1, why, Bag::new());
                    return Ok(());
                }
            }
            let stalled: String = world.stalls.get(cid).map(|st| prices.keys().filter_map(|k| st.goods.get(k).map(|n| format!("; {} stands on your stall at {} ({}c, {n} left) and sells while you are away: change its price or take it off with the stall options, standing there", content.item_name(k), world.place_name(&st.place), st.prices.get(k).copied().unwrap_or(0)))).collect()).unwrap_or_default();
            let unheld: Vec<&String> = prices.iter().filter(|(k, p)| **p > 0 && !c.inventory.contains_key(*k)).map(|(k, _)| k).collect();
            if !unheld.is_empty() {
                let stored = store_holds(world, content, &c, unheld.iter().copied());
                let unheld: Vec<String> = unheld.iter().map(|k| content.item_name(k)).collect();
                return Err(format!("you carry no {}; you carry {}{stalled}{stored}", unheld.join(", "), goods_text(content, &c)));
            }
            // Gareth cried the same bread 8 times and Veyra her candles 4 (lab): it stands until changed.
            // Then crying them again was the most failed try of sessions 479-481 (22 times, Alban 6):
            // it is told why nothing sells.
            // Then Hester, Malachias, Grist and Velora cried uncried wares at 0, 11 times, to keep them
            // from sale (session 522): they are told those are kept already.
            if prices.values().all(|p| *p == 0) && prices.keys().all(|k| !c.wares.contains_key(k)) {
                return Err(format!("you cry none of those, so none is for sale: nothing you carry is sold unless you cry it, stall it or sell it, so they stay yours with no more doing; crying now: {}{stalled}", stall_wares(content, &tray(world, &c))));
            }
            let awake: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep).map(|o| world.masked(&c, o).map_or(o.name.clone(), |g| g.name.clone())).collect();
            let unsold = if awake.is_empty() { "nobody awake here to buy: take them where people are, or set them out on a stall".to_string() } else { format!("{} here have not bought at these prices: lower them, or take them where they are wanted", awake.join(", ")) };
            // Severine cried her spare arms at 1c and took them off at 0 by turns, 16 times, as
            // Adanneon his bones and Beard his daggers (session 582): a cry is no sale on the spot.
            let undone: Vec<String> = prices.iter().filter(|(k, p)| **p == 0 && c.mind.cried.get(*k).is_some_and(|&t| tick < t + 6)).map(|(k, _)| content.item_name(k)).collect();
            let prices: Bag = prices.into_iter().filter(|(k, p)| *p > 0 || !c.mind.cried.get(k).is_some_and(|&t| tick < t + 6)).collect();
            if prices.is_empty() {
                return Err(format!("you cried {} within the last few hours: a cry stands while you do other work and anyone who comes may buy, so leave it and do the next thing; {unsold}", undone.join(", ")));
            }
            if prices.iter().all(|(k, p)| c.wares.get(k).copied().unwrap_or(0) == *p) {
                let mut reason = unsold;
                // Björn cried linen at the Crossroads at the caravan's 5c, twice, for the caravan at
                // Ashford to buy (session 519), as Corvin Shadeblade his iron: it buys only where it stands.
                let d = &content.caravan;
                let pays: Vec<String> = prices.keys().map(|k| (content.item_name(k), caravan_pays(world, content, k))).filter(|(_, p)| *p > 0).map(|(n, p)| format!("{n} {p}c")).collect();
                if d.stay(tick).is_some() && d.place_at(tick) != c.place && d.buys_at(&c.place, tick) && world.caravan.purse >= CARAVAN_SPENT && !pays.is_empty() {
                    reason += &format!("; the caravan does not hear a cry: it buys ({}) only at {}, until {}: go there and sell to it", pays.join(", "), world.place_name(d.place_at(tick)), clock(tick + d.stays_hours - d.stay(tick).unwrap()));
                }
                // Crying them again is waiting for buyers (Cerys, Merrit and Alban 9 times in session 577,
                // each a failed try): one waits an hour, told why nothing sold.
                world.characters.get_mut(cid).unwrap().mind.today.push_back(format!("{:02}:00 You wait an hour for buyers, crying your wares as before: {reason}.", hour_of(tick)));
                start(world, cid, action, "waiting for buyers".into(), 1, why, Bag::new());
                return Ok(());
            }
            let me_ = world.characters.get_mut(cid).unwrap();
            for (k, p) in &prices {
                if *p == 0 {
                    me_.wares.remove(k);
                    me_.mind.cried.remove(k);
                } else {
                    me_.wares.insert(k.clone(), *p);
                    me_.mind.cried.insert(k.clone(), tick);
                }
            }
            let cried = tray(world, &world.characters[cid]);
            log.push(tick, "stall", Some(&here), &[cid], format!("{me} cries their wares: {}.", stall_wares(content, &cried)));
            start(world, cid, action, "crying wares".into(), 1, why, Bag::new());
        }
        Action::Stall { put, prices, take, name } => {
            stall(world, content, cid, put, prices, take, name, log)?;
            start(world, cid, action, "minding the stall".into(), 1, why, Bag::new());
        }
        Action::Buy { items, .. } => {
            caravan_open(world, content, &c, &here)?;
            bag_parse_check(content, &items)?;
            let port = content.caravan.boats_at(&here, tick);
            let stock = world.caravan.stock_at(port).clone();
            if items.contains_key(COINS) || !bag_has(&stock, &items) {
                // Ten asked it for bread, ale, charcoal or a sold-out ingot in session 600, told only
                // its wares: name where else the missing goods are to be had.
                let short: Vec<&String> = items.keys().filter(|k| *k != COINS && stock.get(*k).copied().unwrap_or(0) < items[*k]).collect();
                let ways: String = short.iter().map(|k| where_to_get(world, content, &c, k, true)).collect();
                if items.contains_key(COINS) {
                    return Err(format!("the caravan has only {} for sale{ways}", caravan_wares(content, &stock)));
                }
                // Raivo asked it four times for iron mail and arrows (session 834), each time told its
                // 150 wares and never that arrows were the one thing it lacked: name only what is short.
                let lack: Vec<String> = short.iter().map(|k| match stock.get(*k).copied().unwrap_or(0) {
                    0 => format!("no {}", content.item_name(k)),
                    n => format!("only {n} {}", content.item_name(k)),
                }).collect();
                let rest: Vec<String> = items.keys().filter(|k| !short.contains(k)).map(|k| format!("{} {}c", content.item_name(k), caravan_asks(content, k))).collect();
                let rest = if rest.is_empty() { String::new() } else { format!(" (it has {}: buy those alone)", rest.join(", ")) };
                return Err(format!("the caravan has {}{rest}{ways}", lack.join(", ")));
            }
            let items = content.fit(&c.inventory, &items)?;
            let cost: u32 = items.iter().map(|(k, n)| caravan_asks(content, k) * n).sum();
            let fake = false_coins(content, &c, cost);
            if c.coins + fake.values().sum::<u32>() < cost {
                return Err(format!("that costs {cost} coins and {}", purse_short(world, content, &c, c.coins)));
            }
            let faked = pass_false_coins(world, cid, None, &fake, log)?;
            for (k, n) in &items {
                bag_take(world.caravan.stock_at_mut(port), k, *n);
            }
            world.caravan.purse += cost - faked;
            let buyer = world.characters.get_mut(cid).unwrap();
            buyer.coins -= cost - faked;
            char_give(buyer, &items);
            log.push(tick, "market", Some(&here), &[cid], format!("{me} buys {} from the caravan for {cost} coins.", content.bag_text(&items)));
            start(world, cid, action, "trading with the caravan".into(), 1, why, Bag::new());
        }
        Action::Withdraw { items } => {
            withdraw(world, content, cid, items, log)?;
            start(world, cid, action, "taking goods".into(), 1, why, Bag::new());
        }
        Action::Order { item, count, pay, maker } => {
            if !content.items.contains_key(&item) {
                return Err(unknown_item(content, &item));
            }
            // An order runs to 50 at most: 439 planks for 2,499 coins is 50 for its share of the pay
            // (orders for 121 to 545 failed whole, session 176).
            let (count, pay) = if count > 50 { (50, (pay as u64 * 50 / count as u64).max(1) as u32) } else { (count, pay) };
            if count == 0 || pay == 0 {
                return Err("an order names 1-50 of an item and a pay of at least 1 coin".into());
            }
            // Aki posted three orders for the same 3 planks within two hours, then called them off one by one (lab).
            // A new order for an item already on order replaces it: Ansel asked Enna for the 6 iron ingots
            // he had ordered from Tobias, and 14 such re-orders failed in session 240.
            let old = world.orders.iter().find(|o| o.by == cid && o.item == item).cloned();
            if let Some(o) = &old {
                if o.ready {
                    return Err(format!("your {} {} wait for you at {}; collect them first", o.count, content.item_name(&item), world.place_name(&o.place)));
                }
                // Ordering it again is waiting for it (Björn and Seraphine 8 times in session 577): an hour waited.
                if (o.count, o.pay, &o.maker, &o.place) == (count, pay, &maker, &here) {
                    let id = o.id;
                    world.characters.get_mut(cid).unwrap().mind.today.push_back(format!("{:02}:00 You wait an hour on your order #{id}; it stands as it was.", hour_of(tick)));
                    start(world, cid, action, "waiting on an order".into(), 1, why, Bag::new());
                    return Ok(());
                }
            }
            let purse = c.coins + old.as_ref().map_or(0, |o| o.pay);
            if pay > purse {
                return Err(format!("the pay is held from your purse now, and {}", purse_short(world, content, &c, purse)));
            }
            // A maker may be a people: told "Ashford Folk [ashford] keeps 1 in store", Ted and Nick ordered
            // the Pact's gin-pole from "ashford" four times and were refused (session 864). Any of them fills it.
            let people = world.factions.contains_key(&maker);
            if maker == c.faction {
                return Err("your own people's store is yours to take from: withdraw it at home, or leave maker empty to post it on the board here".into());
            }
            if !maker.is_empty() && !people && (maker == cid || !world.characters.get(&maker).is_some_and(|m| m.alive)) {
                return Err(format!("'{maker}' is nobody living you could order from; leave maker empty to post it on the board here"));
            }
            if let Some(o) = &old {
                world.orders.retain(|x| x.id != o.id);
                world.characters.get_mut(cid).unwrap().coins += o.pay;
                log.push(tick, "order", Some(&here), &[cid], format!("{me} calls off order #{} for {} {}; the {} coins come back.", o.id, o.count, content.item_name(&o.item), o.pay));
            } else if world.orders.iter().filter(|o| o.by == cid).count() >= 3 {
                return Err("you have three orders open already; call one off or wait for it".into());
            }
            let id = world.new_id();
            world.characters.get_mut(cid).unwrap().coins -= pay;
            world.orders.push(WorkOrder { id, by: cid.into(), maker: maker.clone(), place: here.clone(), item: item.clone(), count, pay, tick, ready: false });
            let what = format!("{count} {}", content.item_name(&item));
            let text = if maker.is_empty() {
                format!("{me} posts order #{id} on the board at {}: {what} wanted, {pay} coins held for whoever brings them.", world.place_name(&here))
            } else {
                format!("{me} orders {what} from {} (#{id}), {pay} coins held until they come.", world.char_name(&maker))
            };
            let actors: &[&str] = if people { &[cid] } else { &[cid, &maker] };
            log.push(tick, "order", Some(&here), actors, text);
            start(world, cid, action, "placing an order".into(), 1, why, Bag::new());
        }
        Action::Deliver { order } => {
            let o = world.orders.iter().find(|o| o.id == order && !o.ready).cloned().ok_or(format!("there is no open order #{order}"))?;
            if o.by == cid || (!o.maker.is_empty() && o.maker != cid && o.maker != c.faction) {
                return Err(format!("order #{order} is not yours to fill"));
            }
            let orderer = world.characters.get(&o.by).filter(|b| b.alive).cloned().ok_or("the one who ordered it is gone")?;
            let by_hand = orderer.place == here && !travelling(&orderer);
            if !by_hand && o.place != here {
                return Err(format!("deliver it at {}, where it was ordered, or to {} in person", world.place_name(&o.place), orderer.name));
            }
            let goods = Bag::from([(o.item.clone(), o.count)]);
            if !char_take(world.characters.get_mut(cid).unwrap(), &goods) {
                return Err(format!("order #{order} wants {}; you carry {}", content.bag_text(&goods), c.inventory.get(&o.item).copied().unwrap_or(0)));
            }
            world.characters.get_mut(cid).unwrap().coins += o.pay;
            let what = content.bag_text(&goods);
            if by_hand {
                char_give(world.characters.get_mut(&o.by).unwrap(), &goods);
                world.orders.retain(|x| x.id != order);
                log.push(tick, "deliver", Some(&here), &[cid, &o.by], format!("{me} delivers {what} to {} for order #{order} and is paid {} coins.", orderer.name, o.pay));
            } else {
                world.orders.iter_mut().find(|x| x.id == order).unwrap().ready = true;
                log.push(tick, "deliver", Some(&here), &[cid, &o.by], format!("{me} leaves {what} at {} for {} (order #{order}) and is paid {} coins.", world.place_name(&here), orderer.name, o.pay));
            }
            // Debts are rare (3 repaid in 120 days of w1) and orders are filled every session.
            live(world, content, cid, "keep_word", log);
            start(world, cid, action, "delivering an order".into(), 1, why, Bag::new());
        }
        Action::Unorder { order } => {
            let o = world.orders.iter().find(|o| o.id == order && o.by == cid && !o.ready).cloned().ok_or(format!("you have no open order #{order}"))?;
            world.orders.retain(|x| x.id != order);
            world.characters.get_mut(cid).unwrap().coins += o.pay;
            log.push(tick, "order", Some(&here), &[cid], format!("{me} calls off order #{order} for {} {}; the {} coins come back.", o.count, content.item_name(&o.item), o.pay));
        }
        Action::Band { target, join, rally, leave } => {
            let mine = world.band_of(cid).map(|b| b.id);
            if leave {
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
                    log.push(tick, "band", Some(&here), &all, format!("{me} disbands their band against {}.", world.char_name(&b.target)));
                } else {
                    let lead = world.bands[i].leader.clone();
                    world.bands[i].members.retain(|m| m != cid);
                    let x = world.characters.get_mut(cid).unwrap();
                    if x.follows == lead {
                        x.follows.clear();
                    }
                    log.push(tick, "band", Some(&here), &[cid, &lead], format!("{me} leaves {}'s band.", world.char_name(&lead)));
                }
                return Ok(());
            }
            if rally {
                let Some(b) = mine.and_then(|id| world.bands.iter_mut().find(|b| b.id == id && b.leader == cid)) else { return Err("you lead no band".into()) };
                (b.rally, b.at) = (true, here.clone());
                let all: Vec<String> = std::iter::once(cid.to_string()).chain(b.members.iter().cloned()).collect();
                let all: Vec<&str> = all.iter().map(String::as_str).collect();
                log.push(tick, "band", Some(&here), &all, format!("{me} rallies their band to {}: every member comes.", world.place_name(&here)));
                return Ok(());
            }
            if mine.is_some() {
                return Err("you are in a band already; leave it first".into());
            }
            if join > 0 {
                let Some(b) = world.bands.iter().find(|b| b.id == join) else { return Err(format!("no band #{join}")) };
                let (lead, foe) = (b.leader.clone(), b.target.clone());
                if foe == cid || world.is_hostile(&world.characters[&lead].faction, &c.faction) {
                    return Err(format!("{}'s band is not for you", world.char_name(&lead)));
                }
                if !world.characters.get(&foe).is_some_and(|o| world.is_hostile(&o.faction, &c.faction)) {
                    return Err(format!("your people are not at war with {}", world.char_name(&foe)));
                }
                // A band's days run from its last new member or gathering: Raivo's broke up the day after
                // it gathered four, ten days from its raising (lab band).
                let b = world.bands.iter_mut().find(|b| b.id == join).unwrap();
                b.members.push(cid.to_string());
                b.since = tick;
                log.push(tick, "band", Some(&here), &[cid, &lead], format!("{me} joins {}'s band against {}.", world.char_name(&lead), world.char_name(&foe)));
                return Ok(());
            }
            let Some(o) = world.characters.get(&target).filter(|o| o.alive && world.is_hostile(&o.faction, &c.faction)) else {
                return Err(format!("'{target}' is no enemy of your people"));
            };
            if let Some(b) = world.bands.iter().find(|b| b.target == target) {
                return Err(format!("{} leads a band against them already: join #{}", world.char_name(&b.leader), b.id));
            }
            let name = o.name.clone();
            let id = world.new_id();
            world.bands.push(Band { id, leader: cid.to_string(), target: target.clone(), members: vec![], rally: false, at: String::new(), since: tick, march: 0 });
            log.push(tick, "band", Some(&here), &[cid, &target], format!("{me} raises a band against {name} (#{id}): anyone at war with them may join."));
        }
        Action::Follow { target } => {
            if held(world, &c) && !c.follows.is_empty() {
                return Err(held_why(world, &c));
            }
            if target.is_empty() {
                let was = std::mem::take(&mut world.characters.get_mut(cid).unwrap().follows);
                if was.is_empty() {
                    return Err("you go with nobody".into());
                }
                log.push(tick, "company", Some(&here), &[cid, &was], format!("{me} parts from {}'s company.", world.char_name(&was)));
                return Ok(());
            }
            let Some(o) = world.characters.get(&target).filter(|o| o.alive && o.place == here && o.id != cid) else {
                return Err(format!("'{target}' is not here; one goes with someone where they stand"));
            };
            if world.is_hostile(&o.faction, &c.faction) {
                return Err(format!("{} is of a people at war with yours", o.name));
            }
            // A ring of companies would wait on itself: go with whom they go with.
            let mut lead = target.clone();
            for _ in 0..8 {
                match world.characters.get(&lead).map(|x| x.follows.clone()).filter(|f| !f.is_empty()) {
                    Some(f) if f == cid => return Err(format!("{} goes with you; one of you leads", world.char_name(&target))),
                    Some(f) => lead = f,
                    None => break,
                }
            }
            let name = o.name.clone();
            world.characters.get_mut(cid).unwrap().follows = target.clone();
            log.push(tick, "company", Some(&here), &[cid, &target], format!("{me} goes with {name}: when they set off, {me} goes too, and stands with them in a fight."));
        }
        Action::Post { text, under } => {
            let text: String = text.trim().chars().take(300).collect();
            if text.is_empty() {
                return Err("the notice is empty".into());
            }
            if posted_today(world, cid) {
                return Err("you already posted a notice today; talk to people instead".into());
            }
            let forged = forged_hand(world, content, cid, &under)?;
            if let Some((seal, _)) = &forged {
                bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, seal, 1);
            }
            let id = world.new_id();
            let (by, hand) = forged.as_ref().map_or((cid.to_string(), String::new()), |f| (f.1.clone(), cid.to_string()));
            let byname = world.char_name(&by);
            let place = world.places.get_mut(&here).unwrap();
            place.notices.retain(|n| n.hand() != cid);
            place.notices.push(Notice { id, by, hand, tick, text: text.clone() });
            if place.notices.len() > 8 {
                place.notices.remove(0);
            }
            if forged.is_some() {
                // The board names whose seal it bears; only the forger knows whose hand it was.
                log.push(tick, "notice", Some(&here), &[], format!("A notice goes up under {byname}'s seal: \"{text}\""));
                log.push(tick, "notice", None, &[cid], format!("{me} pins a notice at {} under {byname}'s name and counterfeit seal.", world.places[&here].name));
            } else {
                log.push(tick, "notice", Some(&here), &[cid], format!("{me} posts a notice: \"{text}\""));
            }
            start(world, cid, action, "writing a notice".into(), 1, why, Bag::new());
        }
        Action::Rumor { text } => {
            let text: String = text.trim().chars().take(200).collect();
            if text.is_empty() {
                return Err("say what the rumour is".into());
            }
            if !talk_place(world, &here) {
                return Err("rumours go round at an inn or a crossroads, where people talk".into());
            }
            if world.places.values().flat_map(|p| &p.rumors).any(|r| r.by == cid && tick < r.tick + 24) {
                return Err("you spread a rumour today already; let it work".into());
            }
            let place = world.places.get_mut(&here).unwrap();
            place.rumors.push(Rumor { by: cid.to_string(), tick, text: text.clone() });
            if place.rumors.len() > 4 {
                place.rumors.remove(0);
            }
            // Those here hear it as talk; only the teller knows it was theirs.
            log.push(tick, "rumor", Some(&here), &[], format!("Word goes round {}: \"{text}\"", world.place_name(&here)));
            log.push(tick, "rumor", None, &[cid], format!("{me} sets a rumour going at {}: \"{text}\"", world.place_name(&here)));
            start(world, cid, action, "spreading word".into(), 1, why, Bag::new());
        }
        Action::Preach { faith, teaching } => {
            let name: String = faith.trim().trim_matches('"').chars().take(40).collect();
            if name.is_empty() {
                return Err("name the faith you preach".into());
            }
            let name = same_faith(world, &name).unwrap_or(name);
            let crowd: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep).map(|o| o.id.clone()).collect();
            let text = if !world.faiths.contains_key(&name) {
                let teaching: String = teaching.trim().chars().take(300).collect();
                if teaching.is_empty() {
                    return Err(format!("\"{name}\" is a new faith: give its teaching, what its believers hold and do"));
                }
                world.faiths.insert(name.clone(), Faith { teaching: teaching.clone(), prophet: cid.to_string(), since: tick, work: String::new() });
                format!("{me} founds a faith, {name}, and preaches it at {}: \"{teaching}\"", world.place_name(&here))
            } else if c.faith != name {
                format!("{me} takes up the faith of {name} at {}: \"{}\"", world.place_name(&here), world.faiths[&name].teaching)
            } else {
                // Words from the faith's elder set the work all its believers share, and are a sermon
                // too: Father Cain, elder, preached 8 times in session 825 and 7 only set the work,
                // with no offering and no soul won, while his goal was a living from sermons.
                let elder = !teaching.trim().is_empty() && crate::state::faith_elder(world, &name).as_deref() == Some(cid);
                if elder {
                    world.faiths.get_mut(&name).unwrap().work = teaching.trim().chars().take(200).collect();
                }
                // A sermon: believers here are heartened and give the preacher an offering, as tips to a player.
                let flock: Vec<String> = crowd.iter().filter(|o| world.characters[*o].faith == name).cloned().collect();
                if crowd.is_empty() {
                    return Err("nobody here is awake to hear you; preach where people gather".into());
                }
                // Incense carried is burned over them: one is spent, and it moves hearers and purses.
                let incense = c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k).filter(|d| d.incense > 0).map(|d| (k.clone(), d.incense))).max_by_key(|s| s.1);
                if let Some((k, _)) = &incense {
                    bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, k, 1);
                }
                let smoke = incense.as_ref().map_or(0, |s| s.1);
                let gift = 1 + skill_level(&c, "devotion") / 10 + smoke / 5;
                let mut alms = 0;
                for o in &flock {
                    let b = world.characters.get_mut(o).unwrap();
                    let give = if b.hunger >= 50.0 { 0 } else { gift.min(b.coins / 10) };
                    b.coins -= give;
                    alms += give;
                    b.boons.insert("vigour".into(), 12);
                    b.mind.relations.entry(cid.to_string()).or_default().shift(1);
                }
                world.characters.get_mut(cid).unwrap().coins += alms;
                let heard = if flock.is_empty() { String::new() } else { format!(" {} believers are heartened (tire at half pace for 12h) and give {alms} coins.", flock.len()) };
                // In a church a sermon wins souls; a faith's own prophet keeps to it. A wayside reliquary
                // carried wins them anywhere at half the odds: Father Cain wanted a saint's knucklebone
                // carried light across the mountain roads (session 907).
                let mut won = vec![];
                let kirk = church(world, content, &here);
                let wayside = c.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.wayside));
                if kirk.is_some() || wayside {
                    let pull = if kirk.is_some() { sway(world, content, &here) } else { 0.5 };
                    let mut rng = rand::thread_rng();
                    let open: Vec<String> = crowd.iter().filter(|o| world.characters[*o].faith != name && !world.faiths.values().any(|f| f.prophet == **o)).cloned().collect();
                    for o in &open {
                        if rng.gen_bool(((conversion_odds(&c, &world.characters[o]) + smoke as f64 / 100.0) * pull).min(0.9)) {
                            world.characters.get_mut(o).unwrap().faith = name.clone();
                            won.push(world.characters[o].name.clone());
                        }
                    }
                    if let Some(b) = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|x| Some(&x.id) == kirk.as_ref()) {
                        b.used = tick;
                    }
                }
                let won = if won.is_empty() { String::new() } else { format!(" Moved, {} take{} up {name}.", won.join(", "), if won.len() == 1 { "s" } else { "" }) };
                let won = match &incense { Some((k, _)) => format!(" The smoke of a {} hangs over them.{won}", content.item_name(k)), None => won };
                // Another believer's words are a sermon in their own voice; only the elder's set the common work.
                let words: String = teaching.trim().chars().take(300).collect();
                let words = if words.is_empty() { world.faiths[&name].teaching.clone() } else { words };
                let elder = if elder { " and sets its believers a common work" } else { "" };
                format!("{me} preaches {name} at {}{elder}: \"{words}\"{heard}{won}", world.place_name(&here))
            };
            let me_c = world.characters.get_mut(cid).unwrap();
            me_c.faith = name.clone();
            practice(tick, me_c, "devotion", 2.0);
            log.push(tick, "preach", Some(&here), &[cid], text);
            start(world, cid, Action::Preach { faith: name, teaching: String::new() }, "preaching".into(), 2, why, Bag::new());
        }
        Action::Sanctuary => {
            let b = church(world, content, &here).ok_or("there is no church here to take sanctuary in")?;
            if let Some(b) = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|x| x.id == b) {
                b.used = tick;
            }
            if !in_sanctuary(&c) {
                log.push(tick, "sanctuary", Some(&here), &[cid], format!("{me} takes sanctuary in the church at {}.", world.place_name(&here)));
            }
            start(world, cid, action, "in sanctuary".into(), SANCTUARY_HOURS, why, Bag::new());
        }
        Action::Disguise { name, people } => {
            let name: String = name.trim().chars().take(40).collect();
            if name.is_empty() {
                world.characters.get_mut(cid).unwrap().guise = None;
                log.masks.remove(cid);
                log.push(tick, "disguise", Some(&here), &[cid], format!("{} takes off a mask: it was {} all along.", me, c.name));
                return Ok(());
            }
            let mask = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.disguises)).ok_or("going masked wants a mask: a mummer's mask (sew_mummers_masks), a masquer's visor or a painter's greasepaint (mix_greasepaint)")?;
            if !people.is_empty() && !world.factions.contains_key(&people) {
                return Err(format!("'{people}' is no people of the valley; name one, or none to go as a stranger"));
            }
            let alias = format!("stranger{}", world.new_id());
            let mask = content.item_name(mask);
            let until = tick + GUISE_HOURS;
            world.characters.get_mut(cid).unwrap().guise = Some(Guise { name: name.clone(), alias: alias.clone(), faction: people, until });
            log.push(tick, "disguise", None, &[cid], format!("{} puts on a {mask} and goes as {name} until {}.", c.name, clock(until)));
            log.masks.insert(cid.to_string(), alias);
            start(world, cid, action, "putting on a mask".into(), 1, why, Bag::new());
        }
        Action::Send { to, text, under } => {
            let text: String = text.trim().chars().take(300).collect();
            if text.is_empty() {
                return Err("the message is empty".into());
            }
            let (bird, _, stored) = bird_at_hand(world, content, &c).ok_or("you carry no messenger bird, nor does your people's stockpile here; a farmer rears them (rear_pigeons at a farm)")?;
            // Two Rufus Slyshreads, one dead: a name means the living one.
            let name = world.characters.get(&to).map(|o| o.name.clone()).unwrap_or_default();
            let o = world.characters.values().find(|o| o.alive && o.id != cid && (o.id == to || o.name == name)).ok_or(format!("nobody living called {to} for a bird to find"))?;
            let (oid, oname) = (o.id.clone(), o.name.clone());
            // A sleuth's eye (investigation 10 over the forger's forgery) sees the hand is wrong.
            // A ledger of hands names the forger outright, as Mara Quill wished (session 919).
            let attests = o.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.attests));
            let spotted = attests || skill_level(o, "investigation") > skill_level(&c, "forgery") + 10;
            let forged = forged_hand(world, content, cid, &under)?;
            let from = if stored { &mut world.factions.get_mut(&c.faction).unwrap().stockpile } else { &mut world.characters.get_mut(cid).unwrap().inventory };
            bag_take(from, &bird, 1);
            // A letter of amends one carries goes tied to the leg with the message, as Aki wished (session 856).
            let letter = amends_carried(content, &c);
            // A ring goes on, a letter is read and spent.
            let token = letter.as_ref().filter(|l| content.items[*l].token);
            if let Some(l) = token {
                bag_add(&mut world.characters.get_mut(&oid).unwrap().inventory, l, 1);
            }
            let cap = if token.is_some() { TOKEN_TRUST } else { AMENDS_TRUST };
            let inv = &mut world.characters.get_mut(cid).unwrap().inventory;
            let bird = content.item_name(&bird);
            if let Some(l) = &letter {
                bag_take(inv, l, 1);
            }
            let tied = letter.as_ref().map_or(String::new(), |l| format!(" and a {} sealed in wax", content.item_name(l)));
            // No place: only the two of them hear of it.
            if let Some((seal, vid)) = forged {
                bag_take(inv, &seal, 1);
                let vname = world.char_name(&vid);
                let tell = if attests { format!(" Your ledger of hands knows the writing: it is {me}'s, under a counterfeit seal.") } else if spotted { " The hand and the seal are not quite theirs: someone forged it.".into() } else { String::new() };
                log.push(tick, "letter", None, &[&oid], format!("{vname}'s {bird} finds {oname}, a message tied to its leg{tied}: \"{text}\"{tell}"));
                log.push(tick, "letter", None, &[cid], format!("{me}'s {bird} finds {oname} with a message{tied} under {vname}'s name and counterfeit seal: \"{text}\""));
                if let Some(l) = letter.filter(|_| !spotted) {
                    make_amends(world, &vid, &oid, content.items[&l].amends, cap);
                }
            } else {
                log.push(tick, "letter", None, &[cid, &oid], format!("{me}'s {bird} finds {oname}, a message tied to its leg{tied}: \"{text}\""));
                if let Some(l) = letter {
                    make_amends(world, cid, &oid, content.items[&l].amends, cap);
                }
            }
            start(world, cid, Action::Send { to: oid, text, under: String::new() }, "sending a bird".into(), 1, why, Bag::new());
        }
        Action::Attack { target, stance, mercy, spell } => {
            roused(world, content, cid, &target, log);
            attack(world, content, cid, &target, &stance, &mercy, (0, false, 0), log)?;
            // A spell readied for the fight goes with the one who strikes.
            if let Some(a) = world.ambushes.last_mut().filter(|a| a.attacker == cid && !spell.is_empty()) {
                a.spell = spell.clone();
            }
            start(world, cid, action, "fighting".into(), 1, why, Bag::new());
        }
        Action::Backstab { target, mercy } => {
            if target.starts_with("creature:") || !is_present(world, cid, &target) {
                return Err(not_here(world, cid, &target));
            }
            let them = world.characters[&target].clone();
            if sworn(content, &c, &them.faction) {
                return Err("your people's creed forbids turning a blade on a brother".into());
            }
            let Some((_, power)) = blade(&c, content).filter(|_| skill_level(&c, "stealth") >= BACKSTAB_STEALTH) else {
                return Err(format!("a blow from hiding wants stealth {BACKSTAB_STEALTH} and a small blade (a dagger, a stiletto)"));
            };
            let them = if roused(world, content, cid, &target, log) { world.characters[&target].clone() } else { them };
            // Seen coming, it is an open attack; unseen, the first blow lands before they can act.
            let watchers = present(world, cid).iter().filter(|o| !o.asleep && o.id != target && !sworn(content, &c, &o.faction)).count();
            // No one awake to see, no one sees: the loop stopped on a sleeper stabbed in an empty room "seen" one time in ten.
            let risk = if watchers == 0 && them.asleep { 0.0 } else { (0.1 + 0.15 * watchers as f64 + if them.asleep { 0.0 } else { 0.35 }).min(0.9) } / hood(world, content, cid, log);
            let unseen = !rand::thread_rng().gen_bool(risk.clamp(0.0, 1.0));
            let sneak = if unseen { (1 + skill_level(&world.characters[cid], "stealth") / 3, them.asleep, power) } else { (0, false, 0) };
            attack(world, content, cid, &target, "bold", &mercy, sneak, log)?;
            start(world, cid, action, "fighting".into(), 1, why, Bag::new());
        }
        Action::Coat { item } => {
            if gear(&c, content).iter().all(|(k, _)| content.items[*k].kind != "weapon") {
                return Err("you carry no weapon to coat".into());
            }
            let doses: Vec<&String> = c.inventory.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.harm > 0 || d.fever || d.unbinds)).map(|(k, _)| k).collect();
            let dose = doses.iter().find(|k| **k == &item).or(doses.first()).map(|k| k.to_string()).ok_or("you carry no poison to coat a blade with")?;
            let me_c = world.characters.get_mut(cid).unwrap();
            bag_take(&mut me_c.inventory, &dose, 1);
            let hits = 3 + skill_level(me_c, "poisoning") / 5 + content.items[&dose].clings;
            me_c.coated = Some(Coat { item: dose.clone(), hits });
            practice(tick, me_c, "poisoning", 1.0);
            log.push(tick, "poison", None, &[cid], format!("{me} smears {} on their blade: the next {hits} blows that land carry it.", content.item_name(&dose)));
            start(world, cid, action, "coating a blade".into(), 1, why, Bag::new());
        }
        Action::Raid { want } => {
            raid(world, content, cid, &want, log)?;
            start(world, cid, action, "raiding".into(), 1, why, Bag::new());
        }
        Action::Steal { from, items } => {
            // A home is named by its #id, so its owner's people are looked up too.
            let home = home_target(world, content, &here, &from);
            let owner = home.and_then(|h| world.places[&here].buildings.iter().find(|b| b.id == h)?.owner.as_ref());
            let fid = owner.or(Some(&from)).and_then(|o| world.characters.get(o)).map_or(from.as_str(), |o| o.faction.as_str());
            if sworn(content, &c, fid) {
                return Err("your people's creed forbids robbing a brother or your own store; take from outsiders".into());
            }
            let again = steal_again(content, &c);
            if world.tick < again {
                return Err(format!("your nerve for stealing is spent; it returns at {}", clock(again)));
            }
            match home {
                Some(home) => burgle(world, content, cid, home, &items, log)?,
                None => pilfer(world, content, cid, &from, &items, log)?,
            }
            // Onlookers see only this. One caught and held keeps the gaol's rest (Oct 29 2026: it was overwritten).
            if world.characters[cid].gaoled <= world.tick {
                start(world, cid, action, "lingering".into(), 1, why, Bag::new());
            }
        }
        Action::Poison { ref target, ref item } => {
            slip_poison(world, content, cid, target, item, log)?;
            start(world, cid, action, "lingering".into(), 1, why, Bag::new());
        }
        Action::Fetter { ref target } => {
            let them = present(world, cid).into_iter().find(|o| o.id == *target).cloned().ok_or_else(|| not_here(world, cid, target))?;
            let name = them.name.clone();
            match fettered_by(world, &them).map(str::to_string) {
                Some(by) => {
                    let text = if by == cid {
                        format!("{me} strikes the fetters off {name}; they are free to go.")
                    } else {
                        let (k, _) = picks(&c, content).ok_or_else(|| format!("only {} who put them on, or someone with picks, can take {name}'s fetters off", world.char_name(&by)))?;
                        format!("{me} picks open the fetters {} put on {name} with {}; they are free to go.", world.char_name(&by), content.item_name(&k))
                    };
                    world.characters.get_mut(target).unwrap().fettered = None;
                    log.push(tick, "fetter", Some(&here), &[cid, target], text);
                }
                None => {
                    if !them.asleep && !senseless(&them) {
                        return Err(format!("{name} is awake and on their feet; fetters go on someone asleep or lying senseless"));
                    }
                    let (k, h) = binds(&c, content).ok_or("binding someone takes fetters or rope in your pack")?;
                    bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1);
                    world.characters.get_mut(target).unwrap().fettered = Some((tick + h, cid.to_string()));
                    log.push(tick, "fetter", Some(&here), &[cid, target], format!("{me} binds {name} in {} as they lie helpless: they cannot leave {} for {h}h unless {me} lets them go or someone with picks frees them.", content.item_name(&k), world.place_name(&here)));
                }
            }
            start(world, cid, action, "binding".into(), 1, why, Bag::new());
        }
        Action::Brand { ref target } => {
            let them = present(world, cid).into_iter().find(|o| o.id == *target).cloned().ok_or_else(|| not_here(world, cid, target))?;
            if !them.asleep && !senseless(&them) {
                return Err(format!("{} is awake and on their feet; a brand goes on someone asleep or lying senseless", them.name));
            }
            let k = branding(&c, content).ok_or("branding someone takes a branding iron in your pack")?;
            // The burn wakes a sleeper, who sees who held the iron.
            let t = world.characters.get_mut(target).unwrap();
            t.caught = tick;
            if t.asleep {
                (t.asleep, t.activity) = (false, None);
            }
            log.push(tick, "brand", Some(&here), &[cid, target], format!("{me} presses a hot {} to {} as they lie helpless; they wake marked, and all who meet them will take them for a caught thief for a week.", content.item_name(&k), them.name));
            if rand::thread_rng().gen_bool(content.items[&k].wear.clamp(0.0, 1.0) as f64) {
                bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1);
                log.push(tick, "broke", Some(&here), &[cid], format!("{me}'s {} cracks.", content.item_name(&k)));
            }
            start(world, cid, action, "branding".into(), 1, why, Bag::new());
        }
        Action::Command { order, place, item, count, kind } => {
            command(world, content, cid, order, place, item, count, kind, log)?;
            start(world, cid, action, "giving orders".into(), 1, why, Bag::new());
        }
        Action::Tend { who, wake } => {
            // The option names the tender "yourself" (Ivo in the test world was told no one by that name lives here).
            let who = if who.eq_ignore_ascii_case("yourself") { cid.to_string() } else { who };
            if who != cid && !is_present(world, cid, &who) {
                return Err(not_here(world, cid, &who));
            }
            // Drugged sleepers were robbed where friends stood by (sessions 444-445): salts wake them.
            // Only when waking was chosen: a healer with salts woke a hurt sleeper instead of dressing his wounds.
            if wake && who != cid && world.characters[&who].asleep {
                let salts = rousing(&c, content).ok_or("waking someone asleep takes smelling salts such as hartshorn from your pack")?;
                bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &salts, 1);
                let them = world.characters.get_mut(&who).unwrap();
                (them.asleep, them.activity) = (false, None);
                log.push(tick, "tend", Some(&here), &[cid, &who], format!("{me} holds {} under {}'s nose; they wake with a start.", content.item_name(&salts), world.char_name(&who)));
                start(world, cid, Action::Tend { who, wake }, "rousing a sleeper".into(), 1, why, Bag::new());
                return Ok(());
            }
            let health = world.characters[&who].health;
            if who != cid && world.characters[&who].fever.is_none() && health < 100.0 {
                let cure = remedy(&c, content).ok_or("dressing wounds takes a healing item from your pack")?;
                let gain = (content.items[&cure].heal as f32 * dressing(&c, content)).min(100.0 - health);
                let me_c = world.characters.get_mut(cid).unwrap();
                bag_take(&mut me_c.inventory, &cure, 1);
                practice(tick, me_c, &content.fever.skill, 1.0);
                wear(world, content, cid, Some(&content.fever.skill), log);
                world.characters.get_mut(&who).unwrap().health = health + gain;
                let text = format!("{me} dresses {}'s wounds with a {}: health {:.0} -> {:.0}.", world.char_name(&who), content.item_name(&cure), health, health + gain);
                log.push(tick, "tend", Some(&here), &[cid, &who], text);
                start(world, cid, Action::Tend { who, wake }, "dressing wounds".into(), 1, why, Bag::new());
                return Ok(());
            }
            if world.characters.get(&who).is_none_or(|p| p.fever.is_none()) {
                return Err(format!("{} has no fever", world.char_name(&who)));
            }
            let cure = remedy(&c, content).ok_or("tending a fever takes a healing item from your pack")?;
            let me_c = world.characters.get_mut(cid).unwrap();
            bag_take(&mut me_c.inventory, &cure, 1);
            practice(world.tick, me_c, &content.fever.skill, 1.0);
            let them = if who == cid { "their own".to_string() } else { format!("{}'s", world.char_name(&who)) };
            let what = content.item_name(&cure);
            let text = if rand::random::<f32>() < cure_odds(world, &c, content) {
                world.characters.get_mut(&who).unwrap().fever = None;
                format!("{me} tends {them} fever with a {what}, and it breaks.")
            } else {
                format!("{me} tends {them} fever with a {what}, but it holds.")
            };
            log.push(tick, "tend", Some(&here), &[cid, &who], text);
            start(world, cid, Action::Tend { who, wake }, "tending the sick".into(), 1, why, Bag::new());
        }
        Action::Recall { who } => {
            let d = world.characters.get(&who).filter(|d| d.spirit && d.faction == c.faction).cloned().ok_or("no spirit of your people waits to be called back by that name")?;
            if world.at_altar(&d) {
                return Err(format!("{}'s spirit waits at {}: lay coins on the altar there", d.name, world.place_name(&world.altar)));
            }
            if world.factions.get(&c.faction).is_none_or(|f| f.home != here) {
                return Err("a spirit waits at your people's home; go there to call it back".into());
            }
            let cost = world.recall_cost(&d);
            if !consume(world, cid, &cost) {
                return Err(format!("calling back {} takes {}, from your pack and the stockpile", d.name, bag_text_coins(content, &cost)));
            }
            rise(world, &who, &here);
            log.push(tick, "recall", Some(&here), &[cid, &who], format!("{} calls back the spirit of {}, who rises again at {} ({} spent).", c.name, d.name, world.place_name(&here), bag_text_coins(content, &cost)));
            start(world, cid, Action::Recall { who }, "calling back a spirit".into(), 2, why, Bag::new());
        }
        Action::Pray { who, coins } => {
            let d = world.characters.get(&who).filter(|d| world.at_altar(d)).cloned().ok_or("no spirit asked back waits at the altar by that name")?;
            if here != world.altar {
                return Err(format!("{}'s spirit waits at {}; go there to lay coins on the altar", d.name, world.place_name(&world.altar)));
            }
            let n = coins.min(c.coins).min(world.altar_price().saturating_sub(d.offered));
            if n == 0 {
                return Err("you have no coins to lay on the altar".into());
            }
            world.characters.get_mut(cid).unwrap().coins -= n;
            let offered = d.offered + n;
            world.characters.get_mut(&who).unwrap().offered = offered;
            let text = if offered >= world.altar_price() {
                rise(world, &who, &here);
                format!("{} lays {n} coins on the altar for {}, and the gods have had enough: {} rises from the stone at {}.", c.name, d.name, d.name, world.place_name(&here))
            } else {
                format!("{} lays {n} coins on the altar for {} ({offered} of {} given).", c.name, d.name, world.altar_price())
            };
            log.push(tick, "pray", Some(&here), &[cid, &who], text);
            start(world, cid, Action::Pray { who, coins: n }, "praying at the altar".into(), 1, why, Bag::new());
        }
        Action::Defect { to, oath } => {
            // Sworn in words or not at all: Rufus Slyshread chose option 22 with no args, writing that
            // forswearing his people "would cost me the Stair's trade, so I'll stay the thief I am", and
            // joined the Crimson Pact a second time (session 893).
            if oath.trim().is_empty() {
                let new = world.factions.get(&to).map_or(to.clone(), |f| f.name.clone());
                return Err(format!("changing sides is sworn in words: give \"oath\", what you swear to {new}; you stay with {}", world.factions[&c.faction].name));
            }
            defect(world, cid, &to, &oath, log)?;
            start(world, cid, Action::Defect { to, oath }, "taking new oaths".into(), 1, why, Bag::new());
        }
        Action::Rest { hours } => {
            let hours = hours.clamp(1, 4);
            start(world, cid, Action::Rest { hours }, if c.health < 100.0 { "resting" } else { "waiting" }.into(), hours as u64, why, Bag::new());
        }
        Action::Sleep { hours } => {
            if c.tired < 4.0 {
                return Err("you are not tired: you slept lately".into());
            }
            let hours = if hours == 0 { sleep_hours(world, content, &c).0 } else { hours.clamp(1, 12) };
            if let Some(b) = bed(world, content, &c).2.cloned() {
                pay_fee(world, content, cid, &b, log);
            }
            match drum(world, content, &c).filter(|d| d.2 >= bed(world, content, &c).0) {
                Some((who, id, _)) => wear(world, content, &who, Some(id), log),
                None => wear(world, content, cid, Some("sleep"), log),
            }
            start(world, cid, Action::Sleep { hours }, "asleep".into(), hours as u64, why, Bag::new());
            world.characters.get_mut(cid).unwrap().asleep = true;
        }
        Action::Repair { building, hours } => {
            repair(world, content, cid, building, hours, why, log)?;
        }
        Action::Mend { item } => {
            mend(world, content, cid, &item, why, log)?;
        }
        Action::Scrap { item } => {
            scrap(world, content, cid, &item, why, log)?;
        }
        Action::Manage { building, rule, fee, wage, price } => {
            manage(world, content, cid, building, rule, fee, wage, price, log)?;
        }
        Action::Acquire { building } => {
            acquire(world, content, cid, building, log)?;
        }
        Action::Tame { ref target } => {
            tame(world, content, cid, target, log)?;
            start(world, cid, action, "taming a beast".into(), 2, why, Bag::new());
        }
        Action::Stash { put, take } => {
            stash(world, content, cid, put, take, log)?;
            start(world, cid, action, "seeing to their home".into(), 1, why, Bag::new());
        }
        Action::Propose { motion, building, to, coins, faction, why: reason, rule, wage, law, ask, clauses, ref people } => {
            if people.is_empty() || *people == world.characters[cid].faction {
                propose(world, content, cid, motion, building, to, coins, faction, reason, rule, wage, law, ask, clauses.clone(), log)?;
            } else {
                regent(world, cid, people, |w, log| propose(w, content, cid, motion, building, to, coins, faction, reason, rule, wage, law, ask, clauses.clone(), log), log)?;
            }
            start(world, cid, action, "putting a motion to the council".into(), 1, why, Bag::new());
        }
        Action::Pickup { items } => {
            let ground = &mut world.places.get_mut(&here).unwrap().ground;
            let want = if items.is_empty() { ground.clone() } else { norm_bag(content, &items) };
            // A shortened name means the one thing on the ground that bears it: {"hive_frame": 48}
            // for 48 Mara's branded hive frames failed 9 times in session 504. Punctuation does not
            // count: "Rowena's tally board" failed 6 times on Rowena's tally board (session 513).
            let bare = |s: &str| s.to_lowercase().chars().filter(|ch| ch.is_alphanumeric()).collect::<String>();
            let want: Bag = want
                .into_iter()
                .map(|(k, v)| {
                    let short = bare(&content.item_name(&k));
                    let mut m = ground.keys().filter(|g| bare(&content.item_name(g)).contains(&short));
                    match (ground.contains_key(&k), m.next(), m.next()) {
                        (false, Some(g), None) => (g.clone(), v),
                        _ => (k, v),
                    }
                })
                .collect();
            let mut got = Bag::new();
            let mut room = content.room(&c.inventory);
            // A count of 0 means all there is: Garrick, starving, asked {"cooked fish": 0, "wheat": 0},
            // was told his pack (36 of 100) was full, and died of hunger that day (session 827).
            for (k, v) in &want {
                let w = if k == COINS { 0 } else { content.items.get(k).map_or(1, |d| d.weight) };
                let n = ground.get(k).copied().unwrap_or(0).min(if *v == 0 { u32::MAX } else { *v }).min(if w == 0 { u32::MAX } else { room / w });
                room -= n * w;
                bag_take(ground, k, n);
                bag_add(&mut got, k, n);
            }
            got.retain(|_, v| *v > 0);
            if got.is_empty() {
                return Err(if want.iter().any(|(k, _)| ground.get(k).is_some_and(|n| *n > 0)) { content.full(&c.inventory) } else { "nothing of that lies on the ground here".into() });
            }
            // A trap left out springs on the hand that lifts it: Rufus and Corvin spent 12 ideas over
            // sessions 694-695 on a coffer that curses whoever opens it, not one who reaches into a store.
            match spring(&mut got, content, spot_odds(&c)) {
                Some((k, Some(harm))) => {
                    for (g, n) in &got {
                        bag_add(ground, g, *n);
                    }
                    snared(world, content, cid, &k, harm, &format!("the goods lying at {}", world.place_name(&here)), &[], log);
                    start(world, cid, action, "picking things up".into(), 1, why, Bag::new());
                    return Ok(());
                }
                Some((k, None)) => bag_add(&mut got, &k, 1),
                None => {}
            }
            char_give(world.characters.get_mut(cid).unwrap(), &got);
            log.push(tick, "gathered", Some(&here), &[cid], format!("{me} picks up {} from the ground.", bag_text_coins(content, &got)));
            // A fortune carried off is talked of, as its laying was: the night names fortunes first.
            if got.iter().map(|(k, n)| n * if k == COINS { 1 } else { content.items.get(k).map_or(0, |d| d.value) }).sum::<u32>() >= 5000 {
                word_goes_round(world, &here);
            }
            start(world, cid, action, "picking things up".into(), 1, why, Bag::new());
        }
        Action::Drop { items } => {
            let items = norm_bag(content, &items);
            if items.is_empty() {
                return Err("name the goods to leave: items {\"<item>\": n}".into());
            }
            hand_out(world, content, cid, &items)?;
            let ground = &mut world.places.get_mut(&here).unwrap().ground;
            for (k, v) in &items {
                bag_add(ground, k, *v);
            }
            log.push(tick, "drop", Some(&here), &[cid], format!("{me} leaves {} on the ground at {}.", bag_text_coins(content, &items), world.place_name(&here)));
            start(world, cid, action, "leaving goods on the ground".into(), 1, why, Bag::new());
        }
        Action::Explore => {
            explore(world, content, cid, log)?;
            start(world, cid, action, "exploring".into(), 4, why, Bag::new());
        }
        Action::Raze { building } => {
            let n = norm(&building);
            let n = n.rsplit('#').next().unwrap_or(&n).to_string();
            let Some(b) = razable(world, &c).into_iter().find(|b| b.id.to_string() == n || norm(&b.kind) == n || content.buildings.get(&b.kind).is_some_and(|d| norm(&d.name) == n)).cloned() else {
                return Err(format!("no enemy {building} here can be burnt (it is theirs at home, or guarded, or not here)"));
            };
            let fid = b.faction.clone().unwrap();
            let def = &content.buildings[&b.kind];
            // What is left of it: half its materials, as much as one can carry; the rest lies here.
            let spoil = tear_down(world, content, &here, b.id, true);
            let took = content.cut(content.room(&c.inventory), &spoil);
            let ground = &mut world.places.get_mut(&here).unwrap().ground;
            for (k, v) in &took {
                bag_take(ground, k, *v);
            }
            char_give(world.characters.get_mut(cid).unwrap(), &took);
            for o in world.characters.values_mut().filter(|o| o.faction == fid) {
                o.mind.relations.entry(cid.to_string()).or_default().shift(-2);
            }
            let owners = world.factions[&fid].name.clone();
            log.push_data(tick, "raze", Some(&here), &[cid], format!("{me} burns down {owners}' {} at {}{}!", def.name, world.place_name(&here), if took.is_empty() { String::new() } else { format!(" and carries off {}", content.bag_text(&took)) }), json!({"news_for": fid}));
            start(world, cid, action, "burning a building".into(), 4, why, Bag::new());
        }
        Action::Free { who, bail } => {
            let t = world.characters.get(&who).filter(|t| t.alive && t.place == here && t.gaoled > tick).cloned().ok_or("nobody here is held in the gaol by that name")?;
            let (b, d) = gaol_at(world, content, &here).map(|(b, d)| (b.clone(), d.clone())).ok_or("there is no gaol here")?;
            if bail {
                if c.coins < t.bail {
                    return Err(format!("{}'s bail is {} coins; you have {}", t.name, t.bail, c.coins));
                }
                world.characters.get_mut(cid).unwrap().coins -= t.bail;
                if let Some(f) = b.faction.as_ref().and_then(|f| world.factions.get_mut(f)) {
                    f.treasury += t.bail;
                }
                unhold(world, &who);
                log.push(tick, "free", Some(&here), &[cid, &who], format!("{me} pays {} coins bail, and {} walks free from the {}.", t.bail, t.name, d.name));
            } else {
                picks(&c, content).ok_or("breaking someone out of the gaol takes lockpicks")?;
                if rand::thread_rng().gen_bool(pick_odds(&c, content, 0)) {
                    unhold(world, &who);
                    log.push(tick, "free", Some(&here), &[cid, &who], format!("{me} picks the lock of the {}, and {} slips out.", d.name, t.name));
                } else {
                    world.characters.get_mut(cid).unwrap().caught = tick;
                    let held = held_or_slipped(world, content, cid, 0, log);
                    log.push(tick, "steal", Some(&here), &[cid, &who], format!("{me} is caught at the lock of the {} trying to free {}, and all will know them as a thief for a week{held}!", d.name, t.name));
                    if world.characters[cid].gaoled > tick {
                        return Ok(());
                    }
                }
            }
            start(world, cid, action, "at the gaol".into(), 1, why, Bag::new());
        }
        Action::Arrest { who } => {
            let t = world.characters.get(&who).filter(|t| t.alive && t.place == here && t.gaoled <= tick && t.id != cid).cloned().ok_or("they are not here to seize")?;
            if in_sanctuary(&t) {
                return Err(format!("{} has taken sanctuary in the church: none may seize them there; wait until they come out", t.name));
            }
            let (b, _) = gaol_at(world, content, &here).ok_or("there is no gaol here to hold them in")?;
            let ours = b.faction.as_deref() == Some(c.faction.as_str());
            let captive = fettered_by(world, &t) == Some(cid);
            let Some(i) = world.clues.iter().position(|k| k.thief == who && !k.poison && k.solved_by.iter().any(|s| s == cid)) else {
                // A captive of a fight is held for ransom, in one's own people's gaol.
                if !captive {
                    return Err("you have worked out no theft of theirs (investigate one first)".into());
                }
                if !ours {
                    return Err(format!("{} stole nothing you worked out, so only your own people's gaol holds them for ransom; lead them to one, or bargain for their freedom", t.name));
                }
                let worth = gaol_at(world, content, &here).unwrap().1.captive;
                world.characters.get_mut(&who).unwrap().fettered = None;
                let held = hold(world, content, &who, worth, log).replacen(", and is put", ", putting them", 1);
                log.push(tick, "arrest", Some(&here), &[cid, &who], format!("{me} hands over their captive {}{held}.", t.name));
                start(world, cid, action, "handing over a captive".into(), 1, why, Bag::new());
                return Ok(());
            };
            let k = world.clues.remove(i);
            let what = format!("stealing {} from {}", bag_text_coins(content, &k.items), k.victim);
            world.characters.get_mut(&who).unwrap().caught = tick;
            world.characters.get_mut(&who).unwrap().fettered = None;
            let text = if !t.asleep && !captive && rand::thread_rng().gen_bool(slips_away(&t)) {
                format!("{me} names {} for {what} and tries to seize them, but they slip away; all will know them as a thief for a week.", t.name)
            } else {
                format!("{me} names {} for {what} and seizes them{}!", t.name, hold(world, content, &who, k.items.iter().map(|(i, n)| if i == COINS { *n } else { n * content.items.get(i).map_or(0, |d| d.value) }).sum(), log).replacen(", and is put", ", putting them", 1))
            };
            log.push(tick, "arrest", Some(&here), &[cid, &who], text);
            start(world, cid, action, "seizing a thief".into(), 1, why, Bag::new());
        }
        Action::Investigate => {
            let Some(i) = world.clues.iter().rposition(|k| traceable(world, assays(&c, content), &c, k)) else {
                if world.places[&here].lawless {
                    return Err(format!("no law reaches {}: what is stolen or slipped into a cup here leaves no trail; guard your pack, or settle it yourself", world.place_name(&here)));
                }
                return Err("no theft here this week is left for you to unravel (your own people's you know already; a poisoning's dregs want an assay case)".into());
            };
            let k = world.clues[i].clone();
            let thief = world.characters[&k.thief].clone();
            // A tool for investigation (a dark lantern) multiplies the odds and may burn out.
            let odds = ((0.35 + 0.06 * skill_level(&c, "investigation") as f64 - 0.04 * skill_level(&thief, "stealth") as f64) * tool_mult(&c, content, "investigation") as f64).clamp(0.1, 0.9);
            practice(tick, world.characters.get_mut(cid).unwrap(), "investigation", 2.0);
            wear(world, content, cid, Some("investigation"), log);
            let what = if k.poison {
                format!("the dregs of {} in {}'s food at {}", bag_text_coins(content, &k.items), k.victim, clock(k.tick))
            } else {
                format!("the {} taken from {} at {}", bag_text_coins(content, &k.items), k.victim, clock(k.tick))
            };
            let mut rng = rand::thread_rng();
            let text = if rng.gen_bool(odds) {
                world.clues[i].solved_by.push(cid.to_string());
                let found = if k.poison {
                    format!("{} slipped {} into {}'s food at {}", thief.name, bag_text_coins(content, &k.items), k.victim, clock(k.tick))
                } else if c.inventory.iter().any(|(i, n)| *n > 0 && content.items.get(i).is_some_and(|d| d.traces)) {
                    format!("{} stole {what}; {}", thief.name, trail(world, content, &thief, &k.items))
                } else {
                    format!("{} stole {what}", thief.name)
                };
                world.characters.get_mut(cid).unwrap().mind.knowledge.push(format!("{found} (I worked it out)."));
                format!("{me} works it out: {found}.")
            } else {
                let people = world.factions.get(&thief.faction).map_or("strangers".to_string(), |f| f.name.clone());
                let hint = match rng.gen_range(0..3) {
                    0 => format!("the trail leads toward {}", world.factions.get(&thief.faction).map_or("the wilds".to_string(), |f| world.place_name(&f.home))),
                    1 => format!("the thief is likely one of {people}"),
                    _ if cloak(&thief, content).is_some() => "the thief went hooded and cloaked".to_string(),
                    _ => format!("the thief was {}", if thief.species == "undead" { "cold-handed, one of the dead" } else { "of the living" }),
                };
                format!("{me} studies {what} and finds only a hint: {hint}.")
            };
            // Only the investigator learns it; what they do with it is theirs.
            log.push(tick, "investigate", None, &[cid], text);
            start(world, cid, action, "investigating".into(), 2, why, Bag::new());
        }
        Action::Pry { ref whom, ref about } => {
            let text = pry(world, content, cid, whom, about, log)?;
            log.push(tick, "pry", None, &[cid], text);
            start(world, cid, action, "asking around".into(), 2, why, Bag::new());
        }
        Action::Spy => {
            let text = spy(world, content, cid, log)?;
            log.push(tick, "pry", None, &[cid], text);
            start(world, cid, action, "spying".into(), 3, why, Bag::new());
        }
        Action::Perform { act, of, mock } => {
            let act: String = act.trim().chars().take(200).collect();
            if act.is_empty() {
                return Err("say what you perform".into());
            }
            // A ballad of oneself is a show like any other: tips and the crowd's liking, but the
            // valley's word of one rises only from another's song. Seraphine sang of herself 3 times
            // in session 711 and failed each time.
            let of = if of == cid { String::new() } else { of };
            if !of.is_empty() {
                if skill_level(&c, "performing") < BALLAD {
                    return Err(format!("a ballad that sways the valley wants performing {BALLAD}; perform for tips meanwhile"));
                }
                if !world.characters.contains_key(&of) {
                    return Err(format!("nobody called {of} is known; name whom the ballad is of"));
                }
            }
            let crowd: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep).map(|o| o.id.clone()).collect();
            let sailors = sailors(world, content, &here);
            if crowd.is_empty() && sailors == 0 {
                return Err("nobody here is awake to watch".into());
            }
            let lvl = skill_level(&c, "performing");
            // A flute or lute moves more of the crowd and fills the hat; a great hall carries it further.
            let horn = instrument(&c, content).map_or(1.0, |t| t.1 as f64);
            let sway = sway(world, content, &here);
            let odds = (0.5 + 0.05 * lvl as f64 + 0.1 * (horn - 1.0)).min(0.95);
            let mut rng = rand::thread_rng();
            let (mut liked, mut tips, mut cheered) = (0, 0, 0);
            for o in &crowd {
                if !rng.gen_bool(odds) {
                    continue;
                }
                liked += 1;
                let fan = world.characters.get_mut(o).unwrap();
                // A show gives visitors a reason to come and stay (the Brotherhood's proposal, session 680:
                // Velora's Golden Hour shows at the Stair moved only brothers, whose tips went round in a ring).
                if fan.faction != c.faction {
                    crate::sim::boon(fan, &Bag::from([("vigour".to_string(), cheer_hours(&c))]));
                    cheered += 1;
                }
                // A hungry fan tips nothing and no one more than a tenth of their purse: Viihdyttäjä Aki's
                // shows took Brother Malachias's last 16 coins while he bought bread (session 260).
                let spare = if fan.hunger >= 50.0 { 0 } else { fan.coins / 10 };
                let tip = spare.min(((1 + lvl / 10) as f64 * horn * sway).round() as u32);
                fan.coins -= tip;
                tips += tip;
                fan.mind.relations.entry(cid.to_string()).or_default().shift(1);
                if !of.is_empty() && *o != of {
                    fan.mind.relations.entry(of.clone()).or_default().shift(if mock { -1 } else { 1 });
                }
            }
            // Sailors ashore tip in coin from overseas, as a fed fan with a full purse would.
            let mut tars = 0;
            for _ in 0..sailors {
                if rng.gen_bool(odds) {
                    tars += 1;
                    tips += ((1 + lvl / 10) as f64 * horn * sway).round() as u32;
                }
            }
            liked += tars;
            let me_c = world.characters.get_mut(cid).unwrap();
            me_c.coins += tips;
            practice(tick, me_c, "performing", 2.0);
            if horn > 1.0 {
                wear(world, content, cid, Some("performing"), log);
            }
            let cheer = if cheered == 0 { String::new() } else { format!("; {cheered} visitors leave cheered (tire at half pace for {}h)", cheer_hours(&c)) };
            let tars = if sailors == 0 { String::new() } else { format!(" ({tars} of {sailors} sailors ashore)") };
            let took = if liked == 0 { "nobody is moved".to_string() } else { format!("{liked} of {}{tars} enjoy it and tip {tips} coins{cheer}", crowd.len() + sailors as usize) };
            if of.is_empty() {
                log.push(tick, "perform", Some(&here), &[cid], format!("{me} performs at {}: {act}. {took}.", world.place_name(&here)));
            } else {
                // The valley hears the name: Aki at performing 66 moves it by 4, 8 in a great hall.
                // A ballad sheet carries it further anywhere (Velora Goldsmile's idea, session 892).
                let sheet = broadside(&c, content);
                if let Some((k, _)) = &sheet {
                    bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, k, 1);
                }
                let far = sway + sheet.as_ref().map_or(0, |s| s.1) as f64;
                let by = if liked == 0 { 0 } else { ((1 + lvl / 20) as f64 * far).round() as i32 };
                let at = world.place_name(&here);
                let subject = world.characters.get_mut(&of).unwrap();
                subject.reputation += if mock { -by } else { by };
                let whose = subject.name.clone();
                let how = if mock { "mocking" } else { "praising" };
                if subject.place != here {
                    subject.mind.today.push_back(format!("{:02}:00 Word comes that {me} sang a ballad {how} you at {at}: \"{act}\".", hour_of(tick)));
                }
                let sheet = sheet.map_or(String::new(), |(k, _)| format!(" from a {}", content.item_name(&k)));
                log.push(tick, "perform", Some(&here), &[cid], format!("{me} sings a ballad {how} {whose}{sheet} at {at}: {act}. {took}{}.", if by > 0 { format!("; {whose}'s name {} by {by}", if mock { "falls" } else { "rises" }) } else { String::new() }));
            }
            start(world, cid, Action::Perform { act, of, mock }, "performing".into(), 2, why, Bag::new());
        }
        Action::Dice { stake } => {
            let Some((k, p)) = dice(&c, content) else { return Err("you carry no dice: carve_dice makes bone dice".into()) };
            let k = k.to_string();
            let stake = stake.clamp(1, 100);
            // Like a show's tips: the hungry do not play, and no one stakes more than a tenth of their purse.
            let players: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep && o.hunger < 50.0 && o.coins >= 10).map(|o| o.id.clone()).collect();
            let sailors = sailors(world, content, &here);
            if players.is_empty() && sailors == 0 {
                return Err("nobody here awake and fed has coins to stake".into());
            }
            let mut rng = rand::thread_rng();
            let (mut won, mut lines, mut spotted, mut lost) = (0i64, vec![], None, vec![]);
            // Sailors ashore stake up to 20 from overseas pay; their eye is a novice's (investigation 5).
            let (mut tars, mut tar_won) = (0, 0i64);
            for _ in 0..sailors {
                let bet = stake.min(20).min(world.characters[cid].coins);
                if bet == 0 {
                    break;
                }
                if p > 0.5 && spotted.is_none() && rng.gen_bool((0.15 / sly(&c)).min(0.9)) {
                    spotted = Some("a sailor".to_string());
                }
                let win = rng.gen_bool(p as f64);
                let me_c = world.characters.get_mut(cid).unwrap();
                if win { me_c.coins += bet } else { me_c.coins -= bet }
                tars += 1;
                tar_won += if win { bet as i64 } else { -(bet as i64) };
            }
            won += tar_won;
            if tars > 0 {
                // What a cheat took from the sailors is paid back from the same purse if caught.
                if tar_won > 0 {
                    lost.push((String::new(), tar_won as u32));
                }
                lines.push(format!("{tars} sailors {} {}", if tar_won >= 0 { "lose" } else { "win" }, tar_won.abs()));
            }
            for o in &players {
                let (bet, eye) = { let oc = &world.characters[o]; (stake.min(oc.coins / 10).min(world.characters[cid].coins), skill_level(oc, "investigation")) };
                if bet == 0 {
                    continue;
                }
                if p > 0.5 && spotted.is_none() && rng.gen_bool(((0.05 + 0.02 * eye as f64) / sly(&c)).min(0.9)) {
                    spotted = Some(world.char_name(o));
                }
                let win = rng.gen_bool(p as f64);
                let (from, to) = if win { (o.as_str(), cid) } else { (cid, o.as_str()) };
                world.characters.get_mut(from).unwrap().coins -= bet;
                world.characters.get_mut(to).unwrap().coins += bet;
                won += if win { bet as i64 } else { -(bet as i64) };
                if win {
                    lost.push((o.clone(), bet));
                }
                lines.push(format!("{} {} {bet}", world.char_name(o), if win { "loses" } else { "wins" }));
            }
            let what = content.item_name(&k);
            let text = match spotted {
                // Spotted loaded dice: what each lost is paid back, the dice are taken and the cheat is known.
                // Every player once got the whole stake, those who bet nothing or won too (Oct 29 2026).
                Some(eye) => {
                    let mut paid = 0;
                    for o in &players {
                        world.characters.get_mut(o).unwrap().mind.relations.entry(cid.to_string()).or_default().shift(-2);
                    }
                    for (o, bet) in &lost {
                        let t = world.characters.get_mut(cid).unwrap();
                        let bet = (*bet).min(t.coins);
                        t.coins -= bet;
                        paid += bet;
                        if let Some(o) = world.characters.get_mut(o) {
                            o.coins += bet;
                        }
                    }
                    let t = world.characters.get_mut(cid).unwrap();
                    bag_take(&mut t.inventory, &k, 1);
                    t.caught = tick;
                    format!("{eye} spots that {me}'s {what} are loaded ({}): {me} pays back {paid} coins, the dice are taken, and all will know them as a cheat for a week!", lines.join(", "))
                }
                None => {
                    if rng.gen_bool(content.items[&k].wear as f64) {
                        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1);
                    }
                    format!("{me} throws {what} with those at {}: {}; {me} is {} {} coins.", world.place_name(&here), lines.join(", "), if won >= 0 { "up" } else { "down" }, won.abs())
                }
            };
            log.push(tick, "dice", Some(&here), &[cid], text);
            start(world, cid, Action::Dice { stake }, "throwing dice".into(), 1, why, Bag::new());
        }
        Action::Cast { spell, target, text, about } => {
            cast(world, content, cid, &spell, &target, &text, &about, log)?;
            start(world, cid, action, "casting a spell".into(), 1, why, Bag::new());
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

/// Whose a building is and on what terms: "Aki's, for Ashford Folk only", "common to the Wardens, 2 coins a use", "worn 40%".
pub fn keeper_terms(world: &World, b: &Building) -> String {
    let terms = !b.rule.is_empty() || b.fee > 0;
    let whose = match (&b.owner, b.faction.as_ref().and_then(|f| world.factions.get(f))) {
        (Some(o), _) => format!("{}'s", world.char_name(o)),
        (None, Some(f)) if terms => format!("common to {}", f.name),
        _ => String::new(),
    };
    let rule = match b.rule.as_str() {
        "people" => format!(", for {} only", b.faction.as_ref().and_then(|f| world.factions.get(f)).map_or("its people".into(), |f| f.name.clone())),
        "owner" if b.owner.is_some() => ", for its owner only".into(),
        "owner" => ", for its people only".into(),
        _ => String::new(),
    };
    let fee = if b.fee > 0 { format!(", {} coins a use", b.fee) } else { String::new() };
    let worn = if b.worn() { format!(", worn {:.0}%", b.condition) } else { String::new() };
    format!("{whose}{rule}{fee}{worn}").trim_start_matches(", ").to_string()
}

/// "the Ashford Folk treasury", "The Grey Wardens' treasury".
fn treasury_of(people: &str) -> String {
    if people.starts_with("The ") { format!("{people}' treasury") } else { format!("the {people} treasury") }
}

/// "A guarding bone knight" at the head of a sentence.
fn cap_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// "the Ashford Folk council", "The Crimson Pact council" (not "The The Crimson Pact").
pub fn council_of(people: &str) -> String {
    if people.starts_with("The ") { format!("{people} council") } else { format!("the {people} council") }
}

/// "the Ashford Folk stockpile", "The Grey Wardens' stockpile".
fn stockpile_of(people: &str) -> String {
    if people.starts_with("The ") { format!("{people}' stockpile") } else { format!("the {people} stockpile") }
}

/// The fee for a use goes to the owner, or to its people's treasury when it is theirs in common.
fn pay_fee(world: &mut World, content: &Content, cid: &str, b: &Building, log: &mut Log) {
    let fee = b.fee_for(&world.characters[cid]).min(world.characters[cid].coins);
    if fee == 0 {
        return;
    }
    world.characters.get_mut(cid).unwrap().coins -= fee;
    let to = match (&b.owner, &b.faction) {
        (Some(o), _) if world.characters.get(o).is_some_and(|o| o.alive) => {
            world.characters.get_mut(o).unwrap().coins += fee;
            world.char_name(o)
        }
        (_, Some(f)) if world.factions.contains_key(f) => {
            world.factions.get_mut(f).unwrap().treasury += fee;
            treasury_of(&world.factions[f].name)
        }
        _ => "nobody".into(),
    };
    let (place, me) = (world.characters[cid].place.clone(), world.char_name(cid));
    log.push(world.tick, "fee", Some(&place), &[cid], format!("{me} pays {fee} coins to {to} to use the {} #{}.", content.building_name(&b.kind), b.id));
}

/// Lay the foundations of a building here, or join the work on one begun.
fn build(world: &mut World, content: &Content, cid: &str, building: String, owner: String, why: &str, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    // Ansel tried to found a 'table' and a 'ledger_table' five times, told to pick from a
    // night list his day view never showed (session 396).
    let Some(b) = content.buildings.get(&building).cloned() else {
        let ok: Vec<&str> = content.buildings.keys().filter(|id| build_blocker(world, content, &c, &here, id).is_none()).map(|s| s.as_str()).collect();
        return Err(if ok.is_empty() { format!("no building type '{building}', and you can found none here") }
            else { format!("no building type '{building}'; here you can found: {}", ok.join(", ")) });
    };
    if in_enemy_home(world, &c) {
        return Err("you cannot build in an enemy settlement".into());
    }
    // Built for one of its people, it is theirs; its materials then come from packs, not the common store.
    // Mordekai and Corvin built for "you", meaning themselves (session 243).
    let owner = if matches!(owner.as_str(), "you" | "me" | "myself" | "self") { cid.to_string() } else { owner };
    let owner = match world.characters.get(&owner) {
        _ if owner.is_empty() || b.common() => None,
        Some(o) if o.alive && o.faction == c.faction => Some(owner),
        _ => return Err(format!("'{owner}' is not one of your people; build for yourself, another of your people, or in common")),
    };
    // Two people deciding in the same hour would otherwise lay two foundations; one's own house
    // does not join another's (Bob's planks went into Alice's home).
    if let Some(site) = world.places[&here].sites.iter().find(|s| s.kind == building && s.upgrade.is_none() && s.faction.as_deref() == Some(&c.faction) && s.owner == owner).map(|s| s.id) {
        let hours = (b.work as u64).min(4);
        log.push(tick, "work", Some(&here), &[cid], format!("{me} joins the work on the {} already begun here.", b.name));
        start(world, cid, Action::Work { site, hours: hours as u32 }, format!("building a {}", b.name), hours, why, Bag::new());
        return Ok(());
    }
    if let Some(why) = build_blocker_for(world, content, &c, &here, &building, owner.as_deref()) {
        return Err(why);
    }
    // One construction waiting on materials at a time, or free foundations would fill every plot.
    if let Some(w) = own_waiting_site(world, &c, &here).filter(|_| !bag_has(&usable_bag(world, &c), &b.cost)) {
        return Err(format!("the {} #{} you laid here still wants {}; work on it or bring materials before laying another foundation without them",content.building_name(&w.kind), w.id, content.bag_text(&w.needed)));
    }
    if let Some(o) = owner.as_ref().filter(|_| b.stash > 0) {
        home_blocker(world, content, &world.characters[o])?;
    }
    lay_site(world, content, cid, why, log, &building, None, owner, &b.cost, b.work);
    Ok(())
}

/// Begin raising one of one's buildings here a level, or join the work on it.
fn upgrade(world: &mut World, content: &Content, cid: &str, building: u64, why: &str, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    if in_enemy_home(world, &c) {
        return Err("you cannot build in an enemy settlement".into());
    }
    let b = building_here(world, content, &here, building)?;
    let def = content.buildings[&b.kind].clone();
    if b.faction.as_deref() != Some(&c.faction) {
        return Err(format!("the {} #{building} is not your faction's", def.name));
    }
    if !def.levels() {
        return Err(format!("a {} does the same at every level", def.name));
    }
    if let Some(why) = foreign_ground(world, content, &here, &b.kind) {
        return Err(why);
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
    let lvl = skill_level(&c, "building");
    if lvl < def.min_skill {
        return Err(format!("upgrading a {} needs building level {} (yours {lvl})", def.name, def.min_skill));
    }
    lay_site(world, content, cid, why, log, &b.kind, Some(&b), b.owner.clone(), &World::upgrade_cost(&def, b.level), def.work * b.level);
    Ok(())
}

/// Set out, price or take back goods on one's stall here, or empty its till.
fn stall(world: &mut World, content: &Content, cid: &str, mut put: Bag, prices: Bag, mut take: Bag, name: String, log: &mut Log) -> Result<(), String> {
    // Keepers list every ware with 0 for "none of it" ({"put": {"bread": 0, "flour": 0}},
    // take {"linen": 0} beside put 12 linen): nine stalls failed so in session 183.
    put.retain(|_, v| *v > 0);
    take.retain(|_, v| *v > 0);
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    // Keepers ask for their till as take {"coins": n} (12 failures in session
    // 105): any such ask empties the till here into the purse.
    let wants_till = take.remove(COINS).is_some();
    let mut st = world.stalls.get(cid).cloned().unwrap_or_default();
    if wants_till && st.place != here {
        return Err("you keep no stall here to take coins from".into());
    }
    let till = if wants_till || st.place != here { std::mem::take(&mut st.till) } else { 0 };
    if wants_till && put.is_empty() && prices.is_empty() && take.is_empty() && name.trim().is_empty() {
        let owner = world.characters.get_mut(cid).unwrap();
        owner.coins += till;
        let text = format!("{me} takes up {till} coins from the till of {} (purse now {}).", st.name, owner.coins);
        world.stalls.insert(cid.to_string(), st);
        log.push(tick, "stall", Some(&here), &[cid], text);
        return Ok(());
    }
    // Velora priced a broken songbook 0 and was told an amount of 0 moves nothing (session 580).
    if let Some(k) = prices.iter().find(|(_, v)| **v == 0).map(|(k, _)| k) {
        return Err(format!("a price must be at least 1 coin; to stop selling {}, take it off the stall", content.item_name(k)));
    }
    for b in [&put, &prices, &take].into_iter().filter(|b| !b.is_empty()) {
        bag_parse_check(content, b)?;
        if b.contains_key(COINS) {
            return Err(format!("a stall sells goods, not coins; what buyers pay goes into your purse whenever you stand at your stall (you carry {} coins)", c.coins));
        }
    }
    if put.is_empty() && prices.is_empty() && take.is_empty() && name.trim().is_empty() {
        return Err("say what to put out (put), at what price (prices), or what to take back (take)".into());
    }
    if st.place != here && !st.goods.is_empty() {
        return Err(format!("your stall stands at {} with {} on it; take them back there first (one stall each)", world.place_name(&st.place), content.bag_text(&st.goods)));
    }
    // An empty stall elsewhere moves here; its owner pockets its till.
    st.place = here.clone();
    // Keepers restate their whole stall ("put 39 ale" with 41 already out and
    // none in the pack): put what they carry, take what it holds, and let
    // prices and name change; fail only for goods neither carried nor on it.
    let clamp = |b: &Bag, have: &Bag| -> Bag {
        b.iter().map(|(k, n)| (k.clone(), (*n).min(have.get(k).copied().unwrap_or(0)))).filter(|(_, n)| *n > 0).collect()
    };
    // Tobias carried bread home, out, onto the stall and back some 20 times a session (390):
    // a put draws on the pack, then on one's home here.
    let home = home_of(world, content, cid).filter(|(p, _)| *p == here).map(|(_, h)| (h.id, h.stash.clone()));
    // Aki stored 14 beeswax in Ashford's stockpile, then tried seven times to set it on his stall, barred
    // from taking it straight back out (session 855): at home a put draws last on one's people's stockpile,
    // for goods not yet on the stall (keepers restate what is out to change a price).
    let store = world.factions.get(&c.faction).filter(|f| f.home == here && tick >= c.barred)
        .map(|f| f.stockpile.iter().filter(|(k, _)| !st.goods.contains_key(*k)).map(|(k, n)| (k.clone(), *n)).collect::<Bag>());
    let mut have = c.inventory.clone();
    for (k, n) in home.iter().flat_map(|(_, s)| s).chain(store.iter().flatten()) {
        bag_add(&mut have, k, *n);
    }
    let (put_asked, put) = (put.clone(), clamp(&put, &have));
    let (take_asked, take) = (take.clone(), clamp(&take, &st.goods));
    // A take of goods not on it does not void a put: Jaquki's linen stayed in his pack five times (session 180).
    // Tobias asked ten times for bread his last stall call had already put back in his
    // pack, told only "your stall holds only ale" (session 276): say where it is.
    if !take_asked.is_empty() && take.is_empty() && put_asked.is_empty() {
        let held: Bag = take_asked.keys().filter_map(|k| c.inventory.get(k).filter(|n| **n > 0).map(|n| (k.clone(), *n))).collect();
        let pack = if held.is_empty() { String::new() } else { format!("; the {} you carry is in your pack already", content.bag_text(&held)) };
        return Err(format!("your stall holds only {}{pack}", stall_wares(content, &st)));
    }
    // A stall holds weight 300 like a cart, not everything: Mira's held 14,820 planks,
    // a store beyond any pack or stockpile, and the valley's gluts sat on stalls (w1, session 161).
    let room = STALL_HOLDS.saturating_sub(content.weight(&st.goods).saturating_sub(content.weight(&take)));
    let (carried, put) = (put.clone(), content.cut(room, &put));
    if !carried.is_empty() && put.is_empty() && take.is_empty() && prices.is_empty() {
        return Err(format!("your stall is full (it holds weight {STALL_HOLDS}); sell goods or take them back first"));
    }
    if !put_asked.is_empty() && put.is_empty() && !put_asked.keys().any(|k| st.goods.contains_key(k)) {
        return Err(format!("you do not carry {}{}{}", content.bag_text(&put_asked), if home.is_some() { " and your home here holds none" } else { "" }, store_holds(world, content, &c, put_asked.keys())));
    }
    let from_home: Bag = put.iter().map(|(k, n)| (k.clone(), n.saturating_sub(c.inventory.get(k).copied().unwrap_or(0)))).filter(|(_, n)| *n > 0).collect();
    st.prices.extend(prices);
    if let Some(k) = put.keys().find(|k| !st.prices.contains_key(*k)) {
        // Severine put wheat on her stall to keep it safe, 6 times in session 580.
        return Err(format!("a stall sells all it holds, so name a price for {}: prices {{\"{k}\": coins each}}; to keep goods unsold, put them in your home, your chest at your people's home or their stockpile", content.item_name(k)));
    }
    for (k, n) in &take {
        bag_take(&mut st.goods, k, *n);
    }
    for (k, n) in &put {
        bag_add(&mut st.goods, k, *n);
    }
    st.prices.retain(|k, _| st.goods.contains_key(k));
    if !name.trim().is_empty() {
        st.name = name.trim().chars().take(40).collect();
    }
    if st.name.is_empty() {
        st.name = format!("{me}'s stall");
    }
    let mut from_store = from_home.clone();
    if let Some((hid, stash)) = home.filter(|_| !from_home.is_empty()) {
        let h = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|b| b.id == hid).unwrap();
        for (k, n) in &from_home {
            let n = (*n).min(stash.get(k).copied().unwrap_or(0));
            bag_take(&mut h.stash, k, n);
            bag_take(&mut from_store, k, n);
        }
    }
    if let Some(f) = world.factions.get_mut(&c.faction).filter(|_| store.is_some()) {
        for (k, n) in &from_store {
            bag_take(&mut f.stockpile, k, *n);
        }
    }
    let owner = world.characters.get_mut(cid).unwrap();
    char_take(owner, &put.iter().map(|(k, n)| (k.clone(), n - from_home.get(k).copied().unwrap_or(0))).filter(|(_, n)| *n > 0).collect());
    char_give(owner, &take);
    owner.coins += till;
    let took = if take.is_empty() { String::new() } else { format!("takes {} back into the pack and ", content.bag_text(&take)) };
    let text = if st.goods.is_empty() {
        format!("{me} {took}clears {} at {}.", st.name, world.place_name(&here))
    } else {
        format!("{me} {took}keeps {} at {}: {}.", st.name, world.place_name(&here), stall_wares(content, &st))
    };
    world.stalls.insert(cid.to_string(), st);
    log.push(tick, "stall", Some(&here), &[cid], text);
    Ok(())
}

/// Takes out of `items` the goods put into the stockpile within six hours; food and drink may
/// come out, unless they were taken goods put back. Will and Nick put the same wheat in and
/// took it out again 27 times in session 651. Only as many as moved are held back: Pete stored
/// 20 planks and could not take out the 100 he meant to haul to his pit, and Nagash stored 30
/// bones and could not take 57 (session 690). What was taken may go back: Bob, Beard and Ted
/// failed ten times to return a fish, an ingot and bread they took and no longer meant to use
/// (session 747); the return then stays, so the loop still ends.
fn stock_back(world: &World, content: &Content, c: &Character, items: &mut Bag) -> Bag {
    let back = |k: &String| {
        let food = content.items.get(k).is_some_and(|d| d.hunger > 0 || d.thirst > 0);
        let m = c.mind.stocked.get(k).filter(|m| k != COINS && (!food || m.3) && m.1 && world.tick < m.0 + 6);
        m.map_or(0, |m| m.2)
    };
    let undone: Bag = items.iter().map(|(k, v)| (k.clone(), back(k).min(*v))).filter(|(_, n)| *n > 0).collect();
    for (k, n) in &undone {
        bag_take(items, k, *n);
    }
    undone
}

fn stock_moved(world: &mut World, cid: &str, items: &Bag, putting: bool) {
    let tick = world.tick;
    let m = &mut world.characters.get_mut(cid).unwrap().mind;
    m.stocked.retain(|_, m| tick < m.0 + 6);
    for (k, v) in items.iter().filter(|(k, _)| *k != COINS) {
        let returned = putting && m.stocked.get(k).is_some_and(|e| !e.1);
        let e = m.stocked.entry(k.clone()).or_default();
        let n = if e.1 == putting { e.2 } else { 0 };
        *e = Moved(tick, putting, n + v, returned || (putting && e.1 && e.3));
    }
}

/// Take goods (and, under a leader, coins) from one's people's stockpile.
fn withdraw(world: &mut World, content: &Content, cid: &str, items: Bag, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    bag_parse_check(content, &items)?;
    let alone = world.rules(&c);
    let f = world.factions.get_mut(&c.faction).ok_or("you have no faction")?;
    if f.home != here {
        return Err("the stockpile is at your home settlement".into());
    }
    if tick < c.barred {
        return Err(format!("your people bar you from their store until {} for the theft they caught you at", clock(c.barred)));
    }
    let coins = items.get(COINS).copied().unwrap_or(0);
    if coins > 0 && f.governance == "despot" && !c.leader {
        return Err("only your ruler spends the treasury".into());
    }
    if coins > 0 && f.governance != "despot" && !alone {
        return Err(format!("the treasury is spent only by council vote: propose a payment (motion pay, to, coins); the council meets at {}", next_council(world)));
    }
    if f.treasury < coins {
        return Err(format!("the treasury holds only {} coins", f.treasury));
    }
    // What the stockpile holds of what was asked is taken: Jory's twelve bandages stayed
    // in a store of 205 because it had no salve, and half of all withdrawals failed (session 158).
    let mut items = items;
    let undone = stock_back(world, content, &c, &mut items);
    if items.is_empty() {
        return Err(format!("you stored {} in the stockpile within the last few hours: leave it there; a craft here draws on the stockpile without taking it out", content.bag_text(&undone)));
    }
    // Jaquki took 1 bread an hour eight times and put the 7 back, Jack the same with cooked fish,
    // Pete his kit five times (session 783): what was taken and is still carried is not taken again.
    let taken = |k: &String| c.mind.stocked.get(k).filter(|m| !m.1 && tick < m.0 + 6 && c.inventory.get(k).copied().unwrap_or(0) >= m.2);
    if coins == 0 && items.keys().all(|k| taken(k).is_some()) {
        let at = items.keys().filter_map(|k| taken(k)).map(|m| m.0).max().unwrap_or(tick);
        stored_done(world, content, cid, &items);
        return Err(format!("you took {} from the stockpile at {}:00 already and carry it still: taking it again would take it twice; you eat and drink from your pack by yourself, and at home from the stockpile itself, so do the next thing", content.bag_text(&items), hour_of(at)));
    }
    let f = world.factions.get_mut(&c.faction).unwrap();
    let held = |k: &String| f.stockpile.get(k).copied().unwrap_or(0);
    let goods: Bag = items.iter().filter(|(k, _)| *k != COINS && held(k) > 0).map(|(k, v)| (k.clone(), (*v).min(held(k)))).collect();
    let none: Vec<String> = items.iter().filter(|(k, v)| *k != COINS && held(k) < **v).map(|(k, _)| content.item_name(k)).collect();
    if goods.is_empty() && coins == 0 {
        // Merrin asked an empty store for iron tools four times while Vel held 23 (session 402).
        let c = &world.characters[cid];
        let mut e = format!("the stockpile holds no {}: it must be gathered, made or bought first", none.join(", no "));
        for k in items.keys().filter(|k| *k != COINS) {
            e += &where_to_get(world, content, c, k, false);
        }
        return Err(e);
    }
    let goods = content.fit(&c.inventory, &goods)?;
    let mut items = goods.clone();
    if coins > 0 {
        items.insert(COINS.into(), coins);
    }
    f.treasury -= coins;
    for (k, v) in &goods {
        bag_take(&mut f.stockpile, k, *v);
    }
    char_give(world.characters.get_mut(cid).unwrap(), &items);
    stock_moved(world, cid, &goods, false);
    let short = if none.is_empty() { String::new() } else { format!(" (it had no more {})", none.join(", ")) };
    log.push(tick, "withdraw", Some(&here), &[cid], format!("{me} takes {} from the stockpile{short}.", bag_text_coins(content, &items)));
    Ok(())
}

/// Give the minions one commands a new order.
fn command(world: &mut World, content: &Content, cid: &str, order: String, place: String, item: String, count: u32, kind: String, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    if !can_command(world, &c) {
        return Err("you cannot command any minions".into());
    }
    // Petra and Cerys re-sent "idle" to four sellswords 13 times, each costing 12 coins a dawn,
    // since nothing let them go (session 201).
    if order == "dismiss" {
        let mut ids: Vec<u64> = world.creatures.iter().filter(|m| commands(world, &c, m) && (kind.is_empty() || m.kind == kind)).map(|m| m.id).collect();
        ids.truncate(if count == 0 { ids.len() } else { count as usize });
        world.creatures.retain(|m| !ids.contains(&m.id));
        log.push(tick, "command", Some(&here), &[cid], format!("{me} sends {} minions away; they owe and are owed nothing.", ids.len()));
        return Ok(());
    }
    if world.places.contains_key(&place) && matches!(order.as_str(), "gather" | "raid") && world.route(&here, &place, &c.id).is_none() {
        return Err(format!("no known road leads to {}", world.place_name(&place)));
    }
    let new = match order.as_str() {
        "gather" => {
            let p = world.places.get(&place).ok_or(format!("'{place}' is not a place"))?;
            if !p.resources.iter().any(|r| r.def.item == item) {
                let lacks = minion_wants(world, content, &c);
                let lacks = if lacks.is_empty() { String::new() } else { format!("; your people's stockpile lacks {}", lacks.join(", ")) };
                return Err(format!("there is no {item} at {}{lacks}", p.name));
            }
            // Mordekai sent his knights for bones four times while the stockpile held 105; each time they
            // stopped within the hour and he never learned why (session 315).
            if crate::creatures::stock_plenty(world, content, &c.faction, &item) {
                let held = world.factions.get(&c.faction).and_then(|f| f.stockpile.get(&item)).copied().unwrap_or(0);
                // Then Severine tried stone, bones, iron ore and wood at Grey Quarry, 6 times, with the stores
                // full of all but wood, which grows elsewhere (session 618): name what they could gather.
                let lacks = minion_wants(world, content, &c);
                let lacks = if lacks.is_empty() { "nothing it lacks grows within their reach".to_string() } else { format!("it lacks {}", lacks.join(", ")) };
                return Err(format!("your people's stockpile already holds {held} {item} (minions stop gathering at {}, or when it is full), so they would quit within the hour; {lacks}; or hold a road or raid", crate::creatures::STOCK_ENOUGH));
            }
            if p.resources.iter().filter(|r| r.def.item == item).map(|r| r.def.stock).sum::<f32>() < 1.0 {
                return Err(format!("{} has no {item} left to gather; an enemy stockpile may hold some", p.name));
            }
            // A hound does not quarry stone: each kind gathers only what it has the wits for.
            let skills: BTreeSet<&str> = p.resources.iter().filter(|r| r.def.item == item).map(|r| r.def.skill.as_str()).collect();
            let able = |m: &Creature| world.creature_kinds.get(&m.kind).is_none_or(|k| skills.iter().any(|s| k.can_gather(s)));
            let skill = skills.iter().copied().collect::<Vec<_>>().join(" or ");
            if !world.creatures.iter().any(|m| commands(world, &c, m) && (kind.is_empty() || m.kind == kind) && able(m)) {
                let can: Vec<String> = world.creatures.iter().filter(|m| commands(world, &c, m)).filter_map(|m| world.creature_kinds.get(&m.kind)).map(|k| format!("a {} {}", k.name, k.gathers.as_ref().map_or("gathers anything".into(), |g| if g.is_empty() { "gathers nothing".into() } else { format!("gathers only by {}", g.join(", ")) }))).collect::<BTreeSet<_>>().into_iter().collect();
                return Err(format!("none of your minions has the wits to gather {item} ({skill}): {}", can.join("; ")));
            }
            Order::Gather { place: place.clone(), item: item.clone() }
        }
        // The option says "guard (home, ...)", and Nella sent the place "home" (session 160).
        "guard" if place.is_empty() || place == "home" || world.factions.get(&c.faction).is_some_and(|f| f.home == place) => Order::Guard,
        "guard" => {
            if !world.places.contains_key(&place) {
                // Severine sent "the fields road" thrice (session 580): her secret holds roads.
                return Err(format!("'{place}' is not a place: name one by its id, as the travel option does; a road is held by holding a place on it outside a settlement"));
            }
            if world.factions.values().any(|f| f.home == place) {
                return Err(format!("{} is a settlement: raid it, or hold a place outside it", world.place_name(&place)));
            }
            Order::Hold { place: place.clone() }
        }
        "idle" => Order::Idle,
        // Nagash spent a session mending ossuaries and carrying stone himself while 28 minions stood guard.
        "mend" => Order::Mend,
        "raid" => {
            let target = world.factions.iter().find(|(_, f)| f.home == place).map(|(k, _)| k.clone());
            match target {
                Some(t) if world.is_hostile(&t, &c.faction) => Order::Raid { place: place.clone() },
                _ => return Err(format!("'{place}' is not an enemy settlement")),
            }
        }
        _ => return Err("order must be gather, guard, mend, raid, idle or dismiss".into()),
    };
    if let Some(to) = order_place(&new) {
        beyond_leash(world, content, &c, to)?;
    }
    // Idle minions take new orders first, so "1 to gather bones, 1 to gather
    // stone" assigns two different skeletons (bug seen in session 1). Then the largest
    // group gives: "8 to hold Grey Quarry" emptied Old Barrow, not the 18 on the East Road
    // Verge, and Severine swapped the two holds 7 times (session 459).
    let group = |o: &Order| world.creatures.iter().filter(|x| commands(world, &c, x) && &x.order == o).count();
    let mut ids: Vec<(bool, std::cmp::Reverse<usize>, u64)> = world
        .creatures
        .iter()
        // Minions already on this order are not taken again: "1 to hold Old Barrow"
        // took the quarry's guard, and Severine moved one skeleton back and forth 22 times (lab).
        .filter(|m| commands(world, &c, m) && m.order != new && (kind.is_empty() || m.kind == kind))
        .filter(|m| match &new {
            Order::Gather { place, item } => world.creature_kinds.get(&m.kind).is_none_or(|k| world.places[place].resources.iter().any(|r| &r.def.item == item && k.can_gather(&r.def.skill))),
            _ => true,
        })
        .map(|m| (m.order != Order::Idle, std::cmp::Reverse(group(&m.order)), m.id))
        .collect();
    if ids.is_empty() && !kind.is_empty() && !world.creatures.iter().any(|m| commands(world, &c, m) && m.kind == kind) {
        return Err(format!("you command no {kind}"));
    }
    // A count is how many in all should have the order: Severine's "7 to hold Old Barrow", with 7
    // there already, pulled the 7 off Ashford Fields, and she swapped the two holds 9 times (session 435).
    let have = world.creatures.iter().filter(|m| commands(world, &c, m) && m.order == new && (kind.is_empty() || m.kind == kind)).count();
    // Mordekai and Severine restated standing orders 30 times in sessions 470-473, and Nagash 55 times in
    // sessions 801-810, each refused, which dropped the deed planned next: a restated order stands, and says how to add.
    if have > 0 && if count == 0 { ids.is_empty() } else { have >= count as usize } {
        let more = if ids.is_empty() { String::new() } else { format!(" (count is the total: count {} adds one)", have + 1) };
        log.push(tick, "command", Some(&here), &[cid], format!("{me}'s orders stand: {have} minions already {}{more}.", order_text(world, content, &new)));
        return Ok(());
    }
    // Severine sent "3 to hold Old Barrow" five times with her one skeleton already there, the
    // other 13 being Mordekai's; the bare "already has that order" never said whose they were (session 207).
    if ids.is_empty() {
        let mut others: Vec<(String, usize)> = Vec::new();
        for m in world.creatures.iter().filter(|m| m.faction.as_deref() == Some(&c.faction) && !commands(world, &c, m)) {
            let o = m.owner.as_deref().and_then(|o| world.characters.get(o)).map_or("nobody".into(), |x| format!("{} [{}]", x.name, x.id));
            match others.iter_mut().find(|(n, _)| *n == o) {
                Some(e) => e.1 += 1,
                None => others.push((o, 1)),
            }
        }
        let theirs = if others.is_empty() {
            String::new()
        } else {
            let list: Vec<String> = others.iter().map(|(o, n)| format!("{n} answer to {o}")).collect();
            format!("; of your people's other minions {}: ask them, or raise or hire more of your own", list.join(", "))
        };
        return Err(format!("every minion you command already has that order: {}{theirs}", order_text(world, content, &new)));
    }
    ids.sort();
    let take = if count == 0 { ids.len() } else { count as usize - have };
    let chosen: Vec<u64> = ids.into_iter().take(take).map(|(_, _, id)| id).collect();
    // Severine sent nine skeletons (36) at the Crossroads and all fell in one hour (lab).
    if let Order::Raid { place } = &new {
        let fid = world.factions.iter().find(|(_, f)| &f.home == place).map(|(k, _)| k.clone()).unwrap_or_default();
        let atk: i32 = world.creatures.iter().filter(|m| chosen.contains(&m.id) || m.order == new).map(|m| world.minion_strength(m)).sum();
        let def = settlement_defense(world, content, &fid, place);
        if !raid_winnable(atk, def) {
            return Err(format!("{} minions (strength {atk}) cannot beat {}'s defense {def} even at their best; hold a place outside it instead", chosen.len(), world.place_name(place)));
        }
    }
    for m in world.creatures.iter_mut().filter(|m| chosen.contains(&m.id)) {
        m.order = new.clone();
    }
    let n = chosen.len();
    log.push(tick, "command", Some(&here), &[cid], format!("{me} orders {n} minions: {}.", order_text(world, content, &new)));
    Ok(())
}

/// A building's state an hour of repair mends (before skill and tools), and the share of its cost a full mending takes.
pub const REPAIR_PER_HOUR: f32 = 5.0;
pub const REPAIR_SHARE: f32 = 0.05;
/// What a building wears each day.
/// 1 a day wore the whole valley to nothing (Oct 26 2026: 146 of 166 buildings at 0, every station
/// at half): keeping 166 buildings sound took 33 builder-hours a day that nobody gave.
pub const WEAR_PER_DAY: f32 = 0.25;

/// What a building holds at least this many of is its bulk, which wears; fewer are fitted parts, which do not.
/// Each mending took one of every part, rounded up: a gaol's fetters, a stone pit's tools, a weir's rope
/// failed 17 repairs in 22 days, and an inn would have wanted paint and dice each time (Oct 27 2026).
pub const REPAIR_BULK: u32 = 20;

/// The materials mending a building `mended` points takes: a share of its bulk.
pub fn mend_need(content: &Content, b: &Building, mended: f32) -> Bag {
    content.buildings[&b.kind].cost.iter().filter(|(k, v)| k.as_str() != COINS && **v >= REPAIR_BULK).map(|(k, v)| (k.clone(), (*v as f32 * mended / 100.0 * REPAIR_SHARE).ceil() as u32)).filter(|(_, v)| *v > 0).collect()
}

/// Where a mending's materials come from: an owned building's from the pack, a common one's from the pack and the people's store here.
pub fn mend_stores(world: &World, c: &Character, b: &Building) -> Bag {
    if b.owner.is_some() { own_goods(world, c) } else { usable_bag(world, c) }
}

/// One's people's buildings here worn below 80%, with what an hour's mending takes and whether it is at hand, those ready first.
pub fn worn_here<'a>(world: &'a World, content: &Content, c: &Character) -> Vec<(&'a Building, Bag, bool)> {
    let hour = REPAIR_PER_HOUR * skill_mult(c, "building") * tool_mult(c, content, "building");
    let mut worn: Vec<(&Building, Bag, bool)> = world.places[&c.place].buildings.iter().filter(|b| b.condition < 80.0 && b.faction.as_deref() == Some(c.faction.as_str())).map(|b| {
        let need = mend_need(content, b, hour);
        let ready = covers(content, &mend_stores(world, c, b), &need);
        (b, need, ready)
    }).collect();
    worn.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.condition.total_cmp(&b.0.condition)));
    worn
}

/// A building here by id; if it stands elsewhere, say where.
/// Hester Rill tried four times from Ashford to repair her cart shed #19660 at The Crossroads, told only "no building here" (session 429).
fn building_here(world: &World, content: &Content, here: &str, id: u64) -> Result<Building, String> {
    if let Some(b) = world.places[here].buildings.iter().find(|b| b.id == id) {
        return Ok(b.clone());
    }
    let Some((pid, b)) = world.places.iter().find_map(|(pid, p)| p.buildings.iter().find(|b| b.id == id).map(|b| (pid, b))) else {
        return Err(format!("there is no building #{id}"));
    };
    let far = world.distances(here, "").get(pid).map_or(String::new(), |h| format!(", {h}h away"));
    Err(format!("the {} #{id} is at {}{far}, not here: go there to do that", content.building_name(&b.kind), world.place_name(pid)))
}

/// Mend one of one's people's buildings here; its keeper pays the wage, as far as their purse or treasury goes.
/// Mend a broken tool, weapon or armour at the station that makes it, for a quarter of what
/// making it takes and half the hours.
/// Whether one carries a kit that serves as this station where none stands (a camp kettle, a forge-kettle).
fn carries_kit(c: &Character, content: &Content, st: &str) -> bool {
    c.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.serves.as_deref() == Some(st)))
}

fn mend(world: &mut World, content: &Content, cid: &str, item: &str, why: &str, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let broken = format!("broken_{item}");
    // Stores held some 140 broken pieces while 7 were mended in ten sessions: only carried ones could be (session 630).
    if usable_bag(world, &c).get(&broken).copied().unwrap_or(0) == 0 {
        return Err(format!("neither you nor your store here holds a broken {}", content.item_name(item)));
    }
    let (r, need) = content.mend(item, &usable_bag(world, &c)).ok_or("that cannot be mended")?;
    if skill_level(&c, &r.skill) < r.min_skill / 2 {
        return Err(format!("mending a {} needs {} {}", content.item_name(item), r.skill, r.min_skill / 2));
    }
    let station = match &r.station {
        Some(st) if carries_kit(&c, content, st) => world.station_for(&c, st, content).cloned(),
        Some(st) => Some(world.station_for(&c, st, content).cloned().ok_or_else(|| format!("mending a {} needs a {st} here{}", content.item_name(item), station_where(world, content, &c, st)))?),
        None => None,
    };
    let lack = bag_missing(&usable_bag(world, &c), &need);
    if !lack.is_empty() {
        // Aki mended a queen's hive 6 times, told only "you lack 1 straw skep" (session 480).
        let ways: String = lack.keys().map(|k| where_to_get(world, content, &c, k, false)).collect();
        return Err(format!("mending a {} takes {}; you lack {}{ways}", content.item_name(item), content.bag_text(&need), content.bag_text(&lack)));
    }
    consume(world, cid, &need);
    consume(world, cid, &Bag::from([(broken, 1)]));
    let tick = world.tick;
    if let Some(b) = &station {
        pay_fee(world, content, cid, b, log);
        if let Some(b) = world.places.get_mut(&c.place).unwrap().buildings.iter_mut().find(|x| x.id == b.id) {
            b.used = tick;
        }
    }
    if let Some(kit) = r.station.as_ref().filter(|_| station.is_none()).and_then(|st| c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.serves.as_ref() == Some(st)))) {
        wear(world, content, cid, Some(kit.0), log);
    }
    let hours = r.hours.div_ceil(2).max(1);
    let me = world.characters.get_mut(cid).unwrap();
    bag_add(&mut me.inventory, item, 1);
    practice(tick, me, &r.skill, hours as f32);
    log.push(tick, "mend", Some(&c.place), &[cid], format!("{} mends a broken {} with {}.", c.name, content.item_name(item), content.bag_text(&need)));
    start(world, cid, Action::Mend { item: item.to_string() }, format!("mending a {}", content.item_name(item)), hours as u64, why, Bag::new());
    Ok(())
}

/// What breaking down a broken `item` gives, and the recipe whose station it takes: what mending
/// one costs, so two broken make one whole. 280 broken pieces lay in the stores (session 610).
fn scrap_yield<'a>(content: &'a Content, item: &str) -> Option<(&'a crate::content::RecipeDef, Bag)> {
    content.mend(item, &Bag::new()).map(|(r, mut b)| {
        b.remove(COINS);
        (r, b)
    })
}

/// Break a broken tool, weapon or armour, carried or in one's store here, into parts at the station that makes it.
fn scrap(world: &mut World, content: &Content, cid: &str, item: &str, why: &str, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let broken = format!("broken_{item}");
    if usable_bag(world, &c).get(&broken).copied().unwrap_or(0) == 0 {
        return Err(format!("neither you nor your store here holds a broken {}", content.item_name(item)));
    }
    let (r, parts) = scrap_yield(content, item).ok_or("that cannot be broken down")?;
    if let Some(st) = &r.station {
        let b = world.station_for(&c, st, content).cloned().ok_or_else(|| format!("breaking down a {} needs a {st} here{}", content.item_name(item), station_where(world, content, &c, st)))?;
        pay_fee(world, content, cid, &b, log);
    }
    consume(world, cid, &Bag::from([(broken, 1)]));
    let tick = world.tick;
    let me = world.characters.get_mut(cid).unwrap();
    for (k, v) in &parts {
        bag_add(&mut me.inventory, k, *v);
    }
    practice(tick, me, &r.skill, 1.0);
    log.push(tick, "mend", Some(&c.place), &[cid], format!("{} breaks down a broken {} for {}.", c.name, content.item_name(item), content.bag_text(&parts)));
    start(world, cid, Action::Scrap { item: item.to_string() }, format!("breaking down a {}", content.item_name(item)), 1, why, Bag::new());
    Ok(())
}

fn repair(world: &mut World, content: &Content, cid: &str, building: u64, hours: u32, why: &str, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let b = building_here(world, content, &here, building)?;
    let def = &content.buildings[&b.kind];
    if b.faction.as_deref() != Some(c.faction.as_str()) {
        return Err(format!("the {} #{building} is not your people's", def.name));
    }
    if b.condition >= 100.0 {
        return Err(format!("the {} #{building} is sound", def.name));
    }
    let speed = skill_mult(&c, "building") * tool_mult(&c, content, "building");
    let held = mend_stores(world, &c, &b);
    let usable = stood_for(content, &held);
    // Corvin Slate asked three times to mend his well 36 points with the 2 stone he had (session 417): mend what the materials at hand cover.
    let mut mended = (REPAIR_PER_HOUR * hours.clamp(1, 6) as f32 * speed).min(100.0 - b.condition);
    for (k, v) in def.cost.iter().filter(|(k, v)| k.as_str() != COINS && **v >= REPAIR_BULK) {
        mended = mended.min((*usable.get(k).unwrap_or(&0) as f32 / (*v as f32 * REPAIR_SHARE / 100.0)).floor());
    }
    let hours = ((mended / (REPAIR_PER_HOUR * speed)).ceil() as u32).clamp(1, 6);
    let need = mend_need(content, &b, mended);
    if mended < 1.0 || !covers(content, &held, &need) {
        let need = mend_need(content, &b, (REPAIR_PER_HOUR * speed).min(100.0 - b.condition));
        let mended = (REPAIR_PER_HOUR * speed).min(100.0 - b.condition);
        // Tobias Reed asked three times to mend his inn with 6 plank and no stone, told only it "takes 3 plank, 2 stone" (session 453): name what is short and where to get it.
        let short = bag_missing(&cover(content, &held, &need).1, &need);
        let stand: Vec<String> = short.keys().flat_map(|k| content.items.values().filter_map(move |d| d.stands_for.get(k).map(|n| format!("{} ({n} {})", d.name, content.item_name(k))))).collect();
        let stand = if stand.is_empty() { String::new() } else { format!("; or what stands for it: {}", stand.join(", ")) };
        let lack = if short.is_empty() { String::new() } else { format!("; you lack {}{}{stand}", content.bag_text(&short), short.keys().map(|k| where_to_get(world, content, &c, k, false)).collect::<String>()) };
        return Err(format!("mending the {} {:.0} points takes {}{}{lack}", def.name, mended, content.bag_text(&need), if b.owner.is_some() { " from your pack or home (it is its owner's, not your people's store)" } else { "" }));
    }
    let (need, spare) = mend_spend(content, &held, &need);
    consume(world, cid, &need);
    // Left at home in the people's store for a common building, else in the pack.
    let store = b.owner.is_none() && world.factions[&c.faction].home == here;
    for (k, n) in &spare {
        bag_add(if store { &mut world.factions.get_mut(&c.faction).unwrap().stockpile } else { &mut world.characters.get_mut(cid).unwrap().inventory }, k, *n);
    }
    let left = if spare.is_empty() { String::new() } else { format!(" ({} left over)", content.bag_text(&spare)) };
    let wage = b.repair_wage() * hours;
    let (paid, from) = match &b.owner {
        Some(o) if o == cid => (0, String::new()),
        Some(o) => {
            let k = world.characters.get_mut(o).map_or(0, |o| { let k = o.coins.min(wage); o.coins -= k; k });
            (k, world.char_name(o))
        }
        None => {
            let f = world.factions.get_mut(&c.faction).unwrap();
            let k = f.treasury.min(wage);
            f.treasury -= k;
            (k, treasury_of(&f.name))
        }
    };
    world.characters.get_mut(cid).unwrap().coins += paid;
    let b = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|b| b.id == building).unwrap();
    b.condition += mended;
    b.used = world.tick;
    let now = b.condition;
    practice(world.tick, world.characters.get_mut(cid).unwrap(), "building", hours as f32);
    wear(world, content, cid, Some("building"), log);
    let pay = if paid > 0 { format!("; {from} pays {paid} coins") } else { String::new() };
    let me = world.char_name(cid);
    log.push(world.tick, "repair", Some(&here), &[cid], format!("{me} repairs the {} #{building} at {} to {now:.0}% with {}{left}{pay}.", def.name, world.place_name(&here), content.bag_text(&need)));
    start(world, cid, Action::Repair { building, hours }, format!("repairing the {}", def.name), hours as u64, why, Bag::new());
    Ok(())
}

/// Set an own building's terms: who may use it, its fee, its repairers' wage, its price.
/// A lone ruler sets those of their people's common buildings; a council votes on them.
#[allow(clippy::too_many_arguments)]
fn manage(world: &mut World, content: &Content, cid: &str, building: u64, rule: Option<String>, fee: Option<u32>, wage: Option<u32>, price: Option<u32>, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let ruler = world.rules(&c);
    let Some(b) = world.places.values_mut().flat_map(|p| p.buildings.iter_mut()).find(|b| b.id == building) else { return Err(format!("there is no building #{building}")) };
    let name = content.building_name(&b.kind);
    let mine = b.owner.as_deref() == Some(cid) || b.owner.is_none() && ruler && b.faction.as_deref() == Some(c.faction.as_str());
    if !mine {
        return Err(format!("the {name} #{building} is not yours to manage; a common one's terms are the council's vote (propose terms)"));
    }
    let before = (b.rule.clone(), b.fee, b.wage, b.price);
    if let Some(r) = rule.map(|r| norm(&r)) {
        b.rule = match r.as_str() {
            "open" | "" | "anyone" => String::new(),
            "people" | "owner" => r,
            _ => return Err("rule is open, people (your people only) or owner (you alone)".into()),
        };
    }
    if let Some(f) = fee {
        b.fee = f;
    }
    if let Some(w) = wage {
        b.wage = w;
    }
    if let Some(p) = price {
        b.price = (p > 0).then_some(p);
    }
    let same = before == (b.rule.clone(), b.fee, b.wage, b.price);
    let b = world.places.values().flat_map(|p| &p.buildings).find(|b| b.id == building).unwrap();
    // Nick set his training yard open and free 18 times in session 807, told only "Nick the Neck's".
    let open = if b.rule.is_empty() && b.fee == 0 { ", open to anyone, free" } else { "" };
    let terms = format!("{}{open}", keeper_terms(world, b));
    if same {
        return Err(format!("the {name} #{building} stands on those terms already ({terms}, repairs paid {} an hour): nothing changes, so do the next thing", b.wage));
    }
    let sale = b.price.map_or(String::new(), |p| format!("; for sale at {p} coins"));
    log.push(world.tick, "manage", Some(&c.place), &[cid], format!("{} sets the terms of the {name} #{building}: {terms}, repairs paid {} an hour{sale}.", c.name, b.wage));
    Ok(())
}

/// Buy a building here that its owner (or a lone ruler) offers to its people.
fn acquire(world: &mut World, content: &Content, cid: &str, building: u64, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let b = building_here(world, content, &c.place, building)?;
    let name = content.building_name(&b.kind);
    // An empty home of one's people is one's own for the taking.
    if b.price.is_none() && b.owner.is_none() && b.faction.as_deref() == Some(c.faction.as_str()) && content.buildings[&b.kind].stash > 0 {
        home_blocker(world, content, &c)?;
        world.places.get_mut(&c.place).unwrap().buildings.iter_mut().find(|b| b.id == building).unwrap().owner = Some(cid.to_string());
        log.push(world.tick, "acquire", Some(&c.place), &[cid], format!("{} takes the empty {name} #{building} at {} as their own home.", c.name, world.place_name(&c.place)));
        return Ok(());
    }
    let Some(price) = b.price.filter(|_| b.faction.as_deref() == Some(c.faction.as_str()) && b.owner.as_deref() != Some(cid)) else {
        return Err(format!("the {name} #{building} is not for sale to you"));
    };
    if c.coins < price {
        return Err(format!("the {name} #{building} costs {price} coins and {}", purse_short(world, content, &c, c.coins)));
    }
    if content.buildings[&b.kind].stash > 0 {
        home_blocker(world, content, &c)?;
    }
    world.characters.get_mut(cid).unwrap().coins -= price;
    // The seller keeps what their home held: Bob would have bought Alice's 2000 coins with her house.
    let b = world.places.get_mut(&c.place).unwrap().buildings.iter_mut().find(|b| b.id == building).unwrap();
    let (owner, kept) = (b.owner.clone(), std::mem::take(&mut b.stash));
    (b.owner, b.price) = (Some(cid.to_string()), None);
    let seller = match owner.filter(|o| world.characters.get(o).is_some_and(|o| o.alive)) {
        Some(o) => {
            let s = world.characters.get_mut(&o).unwrap();
            s.coins += price;
            char_give(s, &kept);
            world.char_name(&o)
        }
        None => {
            let f = world.factions.get_mut(&c.faction).unwrap();
            f.treasury += price;
            for (k, v) in kept {
                if k == COINS { f.treasury += v } else { bag_add(&mut f.stockpile, &k, v) }
            }
            treasury_of(&f.name)
        }
    };
    log.push(world.tick, "acquire", Some(&c.place), &[cid], format!("{} buys the {name} #{building} at {} for {price} coins from {seller}.", c.name, world.place_name(&c.place)));
    Ok(())
}

/// One who leaves their people, or dies with no kin to come after them, gives back what they owned:
/// it is their people's in common again, and what their home held goes into their people's store.
pub fn release(world: &mut World, cid: &str) {
    let mut left: Vec<(Option<String>, Bag)> = vec![];
    if let Some(c) = world.characters.get_mut(cid) {
        left.push((Some(c.faction.clone()), std::mem::take(&mut c.chest)));
    }
    for b in world.places.values_mut().flat_map(|p| p.buildings.iter_mut()).filter(|b| b.owner.as_deref() == Some(cid)) {
        (b.owner, b.price) = (None, None);
        left.push((b.faction.clone(), std::mem::take(&mut b.stash)));
    }
    for (fid, bag) in left {
        if let Some(f) = fid.and_then(|f| world.factions.get_mut(&f)) {
            for (k, v) in bag {
                if k == COINS { f.treasury += v } else { bag_add(&mut f.stockpile, &k, v) }
            }
        }
    }
}

/// One's own home and where it stands.
pub fn home_of<'a>(world: &'a World, content: &Content, cid: &str) -> Option<(&'a str, &'a Building)> {
    world.places.iter().find_map(|(pid, p)| p.buildings.iter().find(|b| b.owner.as_deref() == Some(cid) && content.buildings.get(&b.kind).is_some_and(|d| d.stash > 0)).map(|b| (pid.as_str(), b)))
}

/// "your home #3970 at Ashford (here) holds 81 honeycomb: take it out", if it holds any.
/// Aki begged Mara and Jaquki for honeycomb seven times while 81 sat in their own home (session 324).
pub fn home_holds(world: &World, content: &Content, c: &Character, item: &str) -> Option<String> {
    let (pid, h) = home_of(world, content, &c.id)?;
    let n = h.stash.get(item).filter(|n| **n > 0)?;
    let at = if pid == c.place { "here".to_string() } else { world.distances(&c.place, &c.id).get(pid).map_or("far".into(), |h| format!("{h}h away")) };
    Some(format!("your home #{} at {} ({at}) holds {n} {}: take it out", h.id, world.place_name(pid), content.item_name(item)))
}

/// "; your people's stockpile here holds 88 plain plank altar: take out what you would sell", if it holds any.
/// Ted stored 88 altars he made, then cried and stalled them 10 times from an empty pack (session 843).
fn store_holds<'a>(world: &World, content: &Content, c: &Character, items: impl Iterator<Item = &'a String>) -> String {
    let Some(f) = world.factions.get(&c.faction).filter(|f| f.home == c.place) else { return String::new() };
    let held: Bag = items.filter_map(|k| f.stockpile.get(k).filter(|n| **n > 0).map(|n| (k.clone(), *n))).collect();
    if held.is_empty() { String::new() } else { format!("; your people's stockpile here holds {}: take out what you would sell", content.bag_text(&held)) }
}

/// "you have 5 coins", with where one's own coins wait: Corvin Slate failed to order 6 coins of charcoal
/// with 2127 at home, and six of eleven short orders had the coins at home (w1, session 336).
fn purse_short(world: &World, content: &Content, c: &Character, purse: u32) -> String {
    let chest = c.chest.get(COINS).filter(|_| !home_of(world, content, &c.id).is_some_and(|(p, _)| p == c.place)).map(|n| {
        let home = world.factions.get(&c.faction).map_or(String::new(), |f| world.place_name(&f.home));
        format!("your chest at {home} holds {n} coins: what you buy there it pays")
    });
    match home_holds(world, content, c, COINS).or(chest) {
        Some(h) => format!("you have {purse} coins; {h}"),
        None => format!("you have {purse} coins"),
    }
}

/// Why `c` may not have a home of their own: one each, and none where a people hold all in common.
fn home_blocker(world: &World, content: &Content, c: &Character) -> Result<(), String> {
    if content.creeds.get(&c.faction).is_some_and(|d| d.shared_goods) {
        return Err("your people hold everything in common: no brother has a home or stash of their own; the den is all of yours".into());
    }
    if let Some((pid, h)) = home_of(world, content, &c.id) {
        return Err(format!("{} already has a home, the {} #{} at {}: one each; to make one elsewhere, pull that one down there first", c.name, content.building_name(&h.kind), h.id, world.place_name(pid)));
    }
    // One going up counts as well.
    match world.places.iter().find_map(|(pid, p)| p.sites.iter().find(|s| s.owner.as_deref() == Some(c.id.as_str()) && content.buildings.get(&s.kind).is_some_and(|d| d.stash > 0)).map(|s| (pid, s))) {
        Some((pid, s)) => Err(format!("{}'s own {} #{} is going up at {}: one home each", c.name, content.building_name(&s.kind), s.id, world.place_name(pid))),
        None => Ok(()),
    }
}

/// Runs `f` with the coins of `cid`'s home in their purse when they stand at it; after, the purse
/// is as it was and the rest (less what was spent, plus what was earned) lies at home again.
/// Corvin took 200 coins out to spend and put the rest back, and Petra put each sale's few coins
/// away: 394 stash calls in sessions 469-473, 107 failed.
pub fn home_purse<T>(world: &mut World, cid: &str, f: impl FnOnce(&mut World) -> T) -> T {
    fn home<'a>(w: &'a mut World, cid: &str, place: &str, pick: impl Fn(&Building) -> bool) -> Option<&'a mut Building> {
        w.places.get_mut(place)?.buildings.iter_mut().find(|b| b.owner.as_deref() == Some(cid) && pick(b))
    }
    let place = world.characters[cid].place.clone();
    let Some(h) = home(world, cid, &place, |b| b.stash.contains_key(COINS)) else {
        // One's chest at one's people's home pays and is paid into likewise.
        let c = &world.characters[cid];
        if !(c.chest.contains_key(COINS) && world.factions.get(&c.faction).is_some_and(|f| f.home == place)) {
            return f(world);
        }
        let c = world.characters.get_mut(cid).unwrap();
        let purse = c.coins;
        c.coins += c.chest.remove(COINS).unwrap_or(0);
        let out = f(world);
        let c = world.characters.get_mut(cid).unwrap();
        let back = c.coins.saturating_sub(purse);
        c.coins -= back;
        if back > 0 {
            bag_add(&mut c.chest, COINS, back);
        }
        return out;
    };
    let (id, held) = (h.id, h.stash.remove(COINS).unwrap_or(0));
    let purse = world.characters[cid].coins;
    world.characters.get_mut(cid).unwrap().coins += held;
    let out = f(world);
    let c = world.characters.get_mut(cid).unwrap();
    let back = c.coins.saturating_sub(purse);
    c.coins -= back;
    match home(world, cid, &place, |b| b.id == id) {
        Some(h) => bag_add(&mut h.stash, COINS, back),
        None => world.characters.get_mut(cid).unwrap().coins += back,
    }
    out
}

/// At dawn a people with a forge at home arms its own there from its store: a weapon in the skill
/// one knows best, and armor one's might carries, each only when better than what one bears (that
/// goes back to the store). The Crimson Pact asked for it (session 627): stores held swords and
/// mail while its farmers fell to wights bare-handed.
pub fn armoury(world: &mut World, content: &Content, log: &mut Log) {
    let fids: Vec<String> = world.factions.iter().filter(|(_, f)| world.station_level(&f.home, "forge", content) > 0).map(|(id, _)| id.clone()).collect();
    for fid in fids {
        let home = world.factions[&fid].home.clone();
        let ids: Vec<String> = world.characters.values().filter(|c| c.alive && c.faction == fid && c.place == home).map(|c| c.id.clone()).collect();
        let mut given = Vec::new();
        for cid in &ids {
            let c = &world.characters[cid];
            let store = &world.factions[&fid].stockpile;
            let held = |kind: &'static str| store.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k.as_str())).filter(move |(_, i)| i.kind == kind && i.power > 0);
            let rank = |i: &crate::content::ItemDef| (skill_level(c, &i.arm), i.power);
            let mut swaps: Vec<(String, Option<String>)> = Vec::new();
            if let Some((k, i)) = held("weapon").max_by_key(|(_, i)| rank(i)) {
                let bears = weapons(c, content)[i.ranged as usize];
                if bears.is_none_or(|b| rank(&content.items[b]) < rank(i)) {
                    swaps.push((k.clone(), bears.map(String::from)));
                }
            }
            let carries = might(c, content) / MIGHT_PER_BULK;
            let worn = gear(c, content).into_iter().find(|g| content.items[g.0].kind == "armor");
            if let Some((k, i)) = held("armor").filter(|(_, i)| i.bulk <= carries).max_by_key(|(_, i)| i.power) {
                if worn.is_none_or(|w| w.1 < i.power) {
                    swaps.push((k.clone(), worn.map(|w| w.0.to_string())));
                }
            }
            let names: Vec<&str> = swaps.iter().map(|s| content.items[&s.0].name.as_str()).collect();
            if !names.is_empty() {
                given.push(format!("{} ({})", c.name, names.join(", ")));
            }
            for (new, old) in swaps {
                let f = world.factions.get_mut(&fid).unwrap();
                bag_take(&mut f.stockpile, &new, 1);
                let c = world.characters.get_mut(cid).unwrap();
                if let Some(old) = old.filter(|o| bag_take(&mut c.inventory, o, 1)) {
                    bag_add(&mut world.factions.get_mut(&fid).unwrap().stockpile, &old, 1);
                }
                bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, &new, 1);
            }
        }
        if !given.is_empty() {
            let actors: Vec<&str> = ids.iter().map(|s| s.as_str()).collect();
            let text = format!("{} arm their own at the forge of {} from their store: {}.", world.factions[&fid].name, world.place_name(&home), given.join("; "));
            log.push(world.tick, "armoury", Some(&home), &actors, text);
        }
    }
}

/// The hire one's people may make from the treasury: a recipe that hires a creature for coins.
pub fn guard_hire(content: &Content) -> Option<(&str, &RecipeDef)> {
    content.recipes.values().filter(|r| r.inputs.contains_key(COINS)).find_map(|r| r.creature.as_deref().map(|k| (k, r)))
}

/// Why a people cannot hire even one guard now, said exactly: Sherlock, the Wardens' last, passed
/// 49 hires told only "the treasury and stores cannot pay ... or there is no room", his treasury
/// full and his store without the 2 bread a sellsword asks (w1, Days 2770-2900).
fn hire_blocker(world: &World, content: &Content, fid: &str, kind: &str, r: &RecipeDef) -> Option<String> {
    let f = &world.factions[fid];
    // Chat note 65.1: Brotherhood councils voted 10 sellswords and got 1, told only "Only 1 could be
    // hired and kept", never that the inn's one bed was the limit.
    if world.minion_room(fid, content) == 0 {
        return Some(format!("no room for more minions ({} kept): {}", world.minion_count(fid), why_no_room(world, content, fid, None)));
    }
    let each = r.inputs[COINS];
    if f.treasury < each {
        return Some(format!("the treasury holds {} coins; a {kind} costs {each}", f.treasury));
    }
    let short: Vec<String> = r.inputs.iter().filter(|(k, _)| *k != COINS).filter_map(|(k, v)| {
        let has = f.stockpile.get(k).copied().unwrap_or(0);
        (has < *v).then(|| format!("{v} {} (it holds {has})", content.item_name(k)))
    }).collect();
    if !short.is_empty() {
        return Some(format!("a {kind} also takes from the stockpile {}: bring it there first", short.join(", ")));
    }
    let needs = crate::creatures::one_more_needs(world, fid, kind, each);
    if !crate::creatures::keeps_one_more(world, fid, kind, "", each) {
        return Some(format!("hiring one more {kind} would leave less than a month of your hired hands' keep: that needs {needs} coins, and the treasury and their masters hold {}", crate::creatures::keep_purse(world, fid, "")));
    }
    None
}

/// A people hires guards for its home from its treasury and stores, as many as it can pay and keep.
fn hire_guards(world: &mut World, content: &Content, fid: &str, count: u32) -> String {
    let Some((kind, r)) = guard_hire(content) else { return " But there is no one to hire.".into() };
    let home = world.factions[fid].home.clone();
    if let Some(st) = r.station.as_ref().filter(|st| world.station_level(&home, st, content) == 0) {
        return format!(" But there is no {st} at home to hire them at.");
    }
    let goods: Bag = r.inputs.iter().filter(|(k, _)| *k != COINS).map(|(k, v)| (k.clone(), *v)).collect();
    let mut hired = 0;
    // One the treasury could not keep a month would only leave at dawn.
    while hired < count && hire_blocker(world, content, fid, kind, r).is_none() {
        let f = world.factions.get_mut(fid).unwrap();
        f.treasury -= r.inputs[COINS];
        for (k, v) in &goods {
            bag_take(&mut f.stockpile, k, *v);
        }
        let id = world.new_id();
        world.creatures.push(Creature { order: Order::Guard, ..Creature::new(id, kind, Some(fid), &home) });
        hired += 1;
    }
    match hired {
        0 => format!(" But none is hired: {}.", hire_blocker(world, content, fid, kind, r).unwrap_or_default()),
        n if n < count => format!(" Only {n} {kind}(s) could be hired and kept ({}); they stand guard at {}.", hire_blocker(world, content, fid, kind, r).unwrap_or_default(), world.place_name(&home)),
        n => format!(" {n} {kind}(s) stand guard at {}.", world.place_name(&home)),
    }
}

/// ", the duty on sales to the caravan here (now N)" for a people whose home the caravan buys at.
fn duty_text(content: &Content, f: &Faction) -> String {
    let d = &content.caravan;
    if d.route.contains(&f.home) || (d.port == f.home && d.port_buys) {
        format!(", caravan duty {}", f.duty.unwrap_or(f.tax))
    } else {
        String::new()
    }
}

/// What a sale of `price` at `place` pays to the treasury of the people whose home it is, and
/// how the sale's line says so: their council sets the share (Ashford's treasury filled only
/// with coins its people stored and could not get back, Oct 25).
/// A seller away from their own home also pays their people's tithe on what is left.
/// A sale to the caravan pays their duty in place of the tax, once they set one.
fn levy(world: &mut World, place: &str, seller: &str, price: u32, caravan: bool) -> (u32, String) {
    let (mut taken, mut text) = (0, String::new());
    let fid = world.characters.get(seller).map(|c| c.faction.clone()).unwrap_or_default();
    let free: Vec<String> = world.factions.keys().filter(|h| world.free_trade(&fid, h)).cloned().collect();
    if let Some(f) = world.factions.iter_mut().find(|(h, f)| f.home == place && !free.contains(h)).map(|(_, f)| f) {
        let rate = if caravan { f.duty.unwrap_or(f.tax) } else { f.tax };
        taken = price * rate.min(100) / 100;
        f.treasury += taken;
        if taken > 0 {
            text = format!(", {taken} of them to the {} treasury", f.name);
        }
    }
    if let Some(f) = world.factions.get_mut(&fid).filter(|f| f.home != place && f.tithe > 0) {
        let tithe = (price - taken) * f.tithe.min(100) / 100;
        f.treasury += tithe;
        taken += tithe;
        if tithe > 0 {
            text += &format!(", {tithe} tithed to the {} treasury", f.name);
        }
    }
    (taken, text)
}

/// A market court's fee from a sale at its place, to its owner or, held in common, its people's
/// treasury; its owner's own sales pay none (the Brotherhood invented one 27 times in session 666).
fn rent(world: &mut World, content: &Content, place: &str, seller: &str, left: u32) -> (u32, String) {
    let Some(b) = world.places[place].buildings.iter().find(|b| b.fee > 0 && b.owner.as_deref() != Some(seller) && content.buildings.get(&b.kind).is_some_and(|d| d.rent)) else {
        return (0, String::new());
    };
    let (fee, name) = (b.fee.min(left), content.building_name(&b.kind));
    if let Some(o) = b.owner.clone().and_then(|o| world.characters.get_mut(&o)) {
        o.coins += fee;
        return (fee, format!(", {fee} rent to {}'s {name}", o.name));
    }
    match b.faction.clone().and_then(|f| world.factions.get_mut(&f)) {
        Some(f) => {
            f.treasury += fee;
            (fee, format!(", {fee} rent to the {} {name}", f.name))
        }
        None => (0, String::new()),
    }
}

/// Put away in one's home, or one's chest at one's people's home, or take out of it: only its owner opens it.
fn stash(world: &mut World, content: &Content, cid: &str, put: Bag, take: Bag, log: &mut Log) -> Result<(), String> {
    for bag in [&put, &take].into_iter().filter(|b| !b.is_empty()) {
        bag_parse_check(content, bag)?;
    }
    let c = world.characters[cid].clone();
    let home = home_of(world, content, cid).map(|(p, h)| (p.to_string(), h.clone()));
    // Session 705: a chest kept from before one's home there could never be opened again (Will's
    // thatch, Mikey's 20 wheat): Will carried 8 wheat between home and stockpile 25 times seeking it.
    let fold = home.as_ref().is_some_and(|(pid, _)| *pid == c.place) && world.factions.get(&c.faction).is_some_and(|f| f.home == c.place);
    let (at, stored, room, word) = match home {
        Some((pid, h)) if pid == c.place => {
            let mut stored = h.stash.clone();
            for (k, v) in c.chest.iter().filter(|_| fold) {
                bag_add(&mut stored, k, *v);
            }
            // Session 744: Malachias's chest (weight 99) folded into his home (184 of 200) made it
            // 283, and every take and put failed "that would make it 281": what is folded in stays.
            let room = (content.buildings[&h.kind].stash * h.level).max(content.weight(&stored));
            (Some((pid, h.id)), stored, room, "home")
        }
        _ if has_chest(world, content, &c) => (None, c.chest.clone(), CHEST, "chest"),
        Some((pid, _)) => return Err(format!("your home is at {}", world.place_name(&pid))),
        None => return Err("you have no home of your own: take an empty house of your people's, or build one for yourself".into()),
    };
    let put: Bag = put.into_iter().filter(|(_, v)| *v > 0).collect();
    let put = carried_of(&c, put);
    // Nella put her coins away, then tried twice more (lab): say they are home already.
    if !char_has(&c, &put) {
        let held = if stored.is_empty() { "nothing".to_string() } else { bag_text_coins(content, &stored) };
        let stored = put.iter().all(|(k, n)| stored.get(k).is_some_and(|s| s >= n));
        // Grist and Mordekai "put" 100 coins thrice to take them out for the caravan (session 534).
        let json = serde_json::to_string(&put).unwrap_or_default();
        // Nagash "put" his chest's bones 6 times and Beard his ingots 3 (session 801) to move them into
        // the stores, told to leave them there: only one's own deeds reach a chest, no minion's keep.
        let done = match world.factions.get(&c.faction) {
            Some(f) if stored && f.home == c.place => format!(", so they are put away already, for your own deeds alone: your people's crafts and minions' keep do not reach them; to move them into {}' stockpile, take {json} here, then store them there", f.name),
            _ if stored => format!(", so they are put away already: leave them there, or to carry them away say take {json} (not put)"),
            _ => String::new(),
        };
        return Err(format!("you do not carry {}; your {word} already holds {held}{done}", bag_text_coins(content, &put)));
    }
    let asked = take.clone();
    let take: Bag = take.iter().map(|(k, v)| (k.clone(), (*v).min(stored.get(k).copied().unwrap_or(0)))).filter(|(_, v)| *v > 0).collect();
    // Session 378: Elspeth carried 30 hive frames out and back in 14 times, Enna 444 coins:
    // what went in or out within six hours stays put. Food and drink may always come out, but
    // not straight back in: Gareth carried bread out and back ten hours running (session 408).
    let back = |k: &String, putting: bool| {
        (putting || content.items.get(k).is_none_or(|d| d.hunger == 0 && d.thirst == 0)) && c.mind.stashed.get(k).is_some_and(|&(t, p)| p != putting && world.tick < t + 6)
    };
    let undone: Bag = put.iter().filter(|(k, _)| back(k, true)).chain(take.iter().filter(|(k, _)| back(k, false))).map(|(k, v)| (k.clone(), *v)).collect();
    let put: Bag = put.into_iter().filter(|(k, _)| !undone.contains_key(k)).collect();
    let take: Bag = take.into_iter().filter(|(k, _)| !undone.contains_key(k)).collect();
    if put.is_empty() && take.is_empty() && !undone.is_empty() {
        // Viihdyttäjä took out coins to pay a fee 4 times in session 580: here they pay from home anyway.
        let coins = if undone.contains_key(COINS) { "; coins at home are spent as if carried while you stand here: give, buy or pay straight from it" } else { "" };
        return Err(format!("you moved {} the other way within the last few hours: leave it where it is and do the next thing{coins}", bag_text_coins(content, &undone)));
    }
    // Session 306: Lady Severine, pack and home both nearly full, failed 9 times: a put
    // over the home's room failed whole, a take into a full pack said "say what to take".
    let putting = !put.is_empty();
    let mut after = stored.clone();
    for (k, v) in &content.cut(content.room(&c.inventory) + content.weight(&put), &take) {
        bag_take(&mut after, k, *v);
    }
    let put = content.cut(room.saturating_sub(content.weight(&after)), &put);
    let full = !take.is_empty();
    let take = content.cut(content.room(&c.inventory) + content.weight(&put), &take);
    if put.is_empty() && take.is_empty() {
        let held = if stored.is_empty() { "nothing".to_string() } else { bag_text_coins(content, &stored) };
        if full {
            return Err(format!("your pack is full (weight {} of {}); your {word} holds {held} (weight {} of {room}): use, sell or give goods first", content.weight(&c.inventory), content.pack(&c.inventory), content.weight(&stored)));
        }
        // Tobias Reed put 35 stone three times into his home at weight 200 of 200 (session 339).
        if putting {
            let more = match &at {
                Some((_, id)) => format!("or upgrade #{id} for more room"),
                None => "or have a home of your own for more room; what you put in your people's store is theirs to use".into(),
            };
            return Err(format!("your {word} is full (weight {} of {room}; coins weigh nothing): sell, use or give what it holds ({held}), {more}", content.weight(&stored)));
        }
        // Elspeth asked her home for 23 stone five times while it lay on her own stall (session 411).
        // Session 580: Cerys "took" a tally she carried twice, meaning to take it home.
        let carried: Bag = asked.iter().filter(|(k, _)| c.inventory.contains_key(*k)).map(|(k, v)| (k.clone(), *v)).collect();
        let carried = if carried.is_empty() { String::new() } else { format!("; you carry {} already: to put it in say put {} (take brings things out)", bag_text_coins(content, &carried), serde_json::to_string(&carried).unwrap_or_default()) };
        let elsewhere: String = asked.keys().filter(|k| *k != COINS && !stored.contains_key(*k) && !c.inventory.contains_key(*k)).map(|k| where_to_get(world, content, &c, k, true)).collect();
        return Err(format!("your {word} holds none of that; it holds {held} (weight {} of {room}){carried}{elsewhere}", content.weight(&stored)));
    }
    let mut after = stored.clone();
    for (k, v) in &take {
        bag_take(&mut after, k, *v);
    }
    for (k, v) in &put {
        bag_add(&mut after, k, *v);
    }
    if content.weight(&after) > room {
        return Err(format!("your {word} holds weight {room}, and that would make it {}", content.weight(&after)));
    }
    let me = world.characters.get_mut(cid).unwrap();
    char_take(me, &put);
    char_give(me, &take);
    let tick = world.tick;
    me.mind.stashed.retain(|_, (t, _)| tick < *t + 6);
    me.mind.stashed.extend(put.keys().map(|k| (k.clone(), (tick, true))).chain(take.keys().map(|k| (k.clone(), (tick, false)))));
    match &at {
        Some((pid, id)) => {
            if fold {
                me.chest.clear();
            }
            world.places.get_mut(pid).unwrap().buildings.iter_mut().find(|b| b.id == *id).unwrap().stash = after
        }
        None => me.chest = after,
    }
    let what = [(&put, "puts away"), (&take, "takes out")].iter().filter(|(b, _)| !b.is_empty()).map(|(b, v)| format!("{v} {}", bag_text_coins(content, b))).collect::<Vec<_>>().join(" and ");
    let place = if at.is_some() { "at home" } else { "in their chest" };
    log.push(world.tick, "stash", None, &[cid], format!("{} {what} {place}.", c.name));
    Ok(())
}

/// Room in one's chest at one's people's home; coins weigh nothing.
pub const CHEST: u32 = 100;

/// Whether one keeps a chest here: at one's people's home, with no home of one's own here,
/// unless one's people hold all goods in common (the Brotherhood).
pub fn has_chest(world: &World, content: &Content, c: &Character) -> bool {
    world.factions.get(&c.faction).is_some_and(|f| f.home == c.place)
        && !content.creeds.get(&c.faction).is_some_and(|d| d.shared_goods)
        && !home_of(world, content, &c.id).is_some_and(|(p, _)| p == c.place)
}

/// How long a people's own creed may run.
pub const CREED: usize = 500;

/// A motion the voice beyond (a people's players) puts to its council in the name of one of their
/// characters, wherever they stand; why it cannot be put goes back to that people's news.
pub fn voice_motion(world: &mut World, content: &Content, cid: &str, v: &Value, log: &mut Log) {
    let Some(c) = world.characters.get(cid).filter(|c| c.alive) else { return };
    let (fid, place) = (c.faction.clone(), c.place.clone());
    let Some(home) = world.factions.get(&fid).map(|f| f.home.clone()) else { return };
    let mut v = v.clone();
    v["verb"] = json!("propose");
    let why = format!("the voice beyond: {}", v.get("why").and_then(|x| x.as_str()).unwrap_or(""));
    v["why"] = json!(why.trim_end_matches([' ', ':']));
    let result = match serde_json::from_value::<Action>(v).map(|a| normalize(world, content, a)) {
        Ok(Action::Propose { motion, building, to, coins, faction, why, rule, wage, law, ask, clauses, .. }) => {
            // The council meets at home; the voice is heard there wherever its speaker stands.
            world.characters.get_mut(cid).unwrap().place = home;
            let r = propose(world, content, cid, motion, building, to, coins, faction, why, rule, wage, law, ask, clauses, log);
            world.characters.get_mut(cid).unwrap().place = place;
            r
        }
        _ => Err("a motion names motion and its fields as the council's propose takes them".into()),
    };
    if let Err(why) = result {
        log.push_data(world.tick, "council", None, &[cid], format!("The voice's motion is not put: {why}."), json!({"news_for": fid}));
    }
}

/// A spouse speaks for a people none of whose folk is alive, as its lone ruler, until one rises:
/// for that while they stand among it, and what it decides it decides at once.
fn regent(world: &mut World, cid: &str, people: &str, act: impl FnOnce(&mut World, &mut Log) -> Result<(), String>, log: &mut Log) -> Result<(), String> {
    if world.regency(cid).as_deref() != Some(people) {
        let name = world.factions.get(people).map_or(people, |f| &f.name);
        return Err(format!("you speak for {name} only while none of its folk lives and one you are wed to waits to rise"));
    }
    let c = &world.characters[cid];
    let (own, led) = (c.faction.clone(), c.leader);
    let r = world.characters.get_mut(cid).unwrap();
    (r.faction, r.leader) = (people.to_string(), true);
    let result = act(world, log);
    // A union may have folded their own people into the one they spoke for (unite then made them its).
    if world.factions.contains_key(&own) {
        let r = world.characters.get_mut(cid).unwrap();
        (r.faction, r.leader) = (own, led);
    }
    result
}

/// Put a motion to one's council for its next meeting.
fn propose(world: &mut World, content: &Content, cid: &str, motion: String, building: u64, to: String, coins: u32, faction: String, reason: String, rule: String, wage: u32, law: String, ask: u32, clauses: Clauses, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    let f = world.factions.get(&c.faction).ok_or("you have no faction")?;
    let secret = motion == "pact";
    let motion = if secret { "ally".to_string() } else { motion };
    // Edric promised Sherlock for two days to withdraw his motion #28596 and had no way to (session 588).
    if motion == "withdraw" {
        let id = f.proposals.iter().find(|p| p.by == cid).ok_or("you have no motion waiting")?.id;
        let fid = c.faction.clone();
        world.factions.get_mut(&fid).unwrap().proposals.retain(|p| p.id != id);
        log.push_data(tick, "council", Some(&here), &[cid], format!("{me} withdraws motion #{id}."), json!({"news_for": fid}));
        return Ok(());
    }
    // A people makes its own laws: a council votes on them, a lone ruler decrees them.
    if motion == "law" || motion == "repeal" || motion == "creed" || motion == "aim" {
        if f.home != here {
            return Err(format!("laws, aims and creeds are made at {}", world.place_name(&f.home)));
        }
        let m = if motion == "creed" {
            let text: String = law.trim().chars().take(CREED).collect();
            if text.is_empty() {
                return Err(format!("write the creed itself (law), up to {CREED} characters: what your people live by and for"));
            }
            Motion::Creed { text }
        } else if motion == "aim" {
            let (replaces, words) = match law.trim().strip_prefix('#').map(|t| t.split_at(t.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(t.len()))) {
                Some((n, rest)) if !n.is_empty() => {
                    let n = n.parse::<usize>().ok().filter(|n| (1..=f.aims.len()).contains(n)).ok_or(format!("there is no aim #{n}; your people keep {}", f.aims.len()))?;
                    (Some(n), rest.trim_start_matches([':', '.', ' ']))
                }
                _ => (None, law.trim()),
            };
            let text: String = words.trim().chars().take(160).collect();
            if text.is_empty() {
                return Err("write the aim itself (law), in a sentence: what your people work toward together".into());
            }
            Motion::Aim { text, replaces }
        } else if motion == "law" {
            // "#3 ..." rewrites law 3: the Wardens filled their book with six near-alike gaol laws,
            // each a better wording of the last, since a law could only be added or struck.
            let (replaces, words) = match law.trim().strip_prefix('#').map(|t| t.split_at(t.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(t.len()))) {
                Some((n, rest)) if !n.is_empty() => {
                    let n = n.parse::<usize>().ok().filter(|n| (1..=f.laws.len()).contains(n)).ok_or(format!("there is no law #{n}; your people keep {}", f.laws.len()))?;
                    (Some(n), rest.trim_start_matches([':', '.', ' ']))
                }
                _ => (None, law.trim()),
            };
            let text: String = words.trim().chars().take(200).collect();
            if text.is_empty() {
                return Err("write the law itself (law), in a sentence".into());
            }
            if replaces.is_none() && f.laws.len() >= LAWS {
                return Err(format!("your people keep {LAWS} laws already; rewrite one (begin with its number, #2 ...) or repeal one"));
            }
            Motion::Law { text, replaces }
        } else {
            let n = law.trim().trim_start_matches('#').parse::<usize>().ok().filter(|n| (1..=f.laws.len()).contains(n)).ok_or(format!("name the law to strike by its number (law), 1-{}", f.laws.len()))?;
            Motion::Repeal { law: n }
        };
        let fid = c.faction.clone();
        if f.governance == "despot" || world.rules(&c) {
            if !world.rules(&c) {
                return Err("only your leader makes your people's laws, aims and creed".into());
            }
            let what = motion_text(world, content, &m);
            enact_law(world, &fid, &m);
            log.push_data(tick, "council", Some(&here), &[cid], format!("{me} decrees for {}: {what}.", { let n = &world.factions[&fid].name; if n.starts_with("The ") { n.clone() } else { format!("the {n}") } }), json!({"news_for": fid}));
            return Ok(());
        }
        if let Some(p) = f.proposals.iter().find(|p| p.by == cid) {
            return Err(format!("your motion #{} is still waiting for the council (withdraw it to put another)", p.id));
        }
        let (council, id) = (f.name.clone(), world.new_id());
        let reason: String = reason.trim().chars().take(200).collect();
        let text = format!("{me} puts a motion #{id} to {}: {} - \"{reason}\". The council votes at {}.", council_of(&council), motion_text(world, content, &m), next_council(world));
        world.factions.get_mut(&fid).unwrap().proposals.push(Proposal { id, by: cid.into(), motion: m, why: reason, tick, ballots: BTreeMap::new() });
        log.push_data(tick, "council", Some(&here), &[cid], text, json!({"news_for": fid}));
        return Ok(());
    }
    // A ruler (or a people of one) answers another people's offer or an ally's call alone, wherever
    // word reaches them; a council answers at its meeting.
    let despot = f.governance == "despot";
    let members = world.characters.values().filter(|o| o.alive && o.faction == c.faction).count() as u32;
    if motion == "accept" || motion == "refuse" {
        if !(world.rules(&c) || despot && c.leader) {
            return Err("your council answers offers and calls at its meeting: vote on them there".into());
        }
        let id = f.proposals.iter().find(|p| p.id == building && matches!(p.motion, Motion::Accept { .. } | Motion::JoinWar { .. })).ok_or("name the waiting offer or call by its number (building)")?.id;
        let vote = if motion == "accept" { (members, 0) } else { (0, members) };
        settle_motions(world, content, &c.faction.clone(), &BTreeMap::from([(id, vote)]), log);
        return Ok(());
    }
    let politics = matches!(motion.as_str(), "war" | "peace" | "ally" | "treaty" | "break" | "tax" | "tithe" | "duty" | "toll" | "guards");
    if despot && !(politics && c.leader) {
        return Err(if politics { "only your leader decides war, peace, alliances, the tax, the tithe, the toll and guards" } else { "your leader decides alone; there is no council to propose to" }.into());
    }
    if f.home != here {
        return Err(format!("motions are made at {}, where the council meets", world.place_name(&f.home)));
    }
    if let Some(p) = f.proposals.iter().find(|p| p.by == cid) {
        return Err(format!("your motion #{} is still waiting for the council (withdraw it to put another)", p.id));
    }
    // Session 135: Cerys put a 400-wheat reserve to a vote as "pay" seven times and
    // Brann a leader choice as "peace" with his own faction; no motion does either.
    let no_vote = "the council votes only on tearing down, paying out coins, the terms or sale of a common building, laws, aims, war and peace; it cannot set goods aside or choose a leader, so no vote is needed: do it yourself or agree it in talk, then get back to work";
    let common = |b: u64| world.places.values().flat_map(|p| &p.buildings).find(|x| x.id == b && x.owner.is_none() && x.faction.as_deref() == Some(c.faction.as_str())).cloned();
    // Session 567: Jaquki and Archeon put "shared use" of Archeon's own house to the council four
    // times; it was never the council's, and Jaquki already slept under it as one of its people.
    let not_common = |b: u64| match world.places.values().flat_map(|p| &p.buildings).find(|x| x.id == b && x.faction.as_deref() == Some(c.faction.as_str())) {
        Some(x) if x.owner.is_some() => {
            let owner = x.owner.as_deref().unwrap();
            let roof = if content.buildings.get(&x.kind).is_some_and(|d| d.housing > 0) { "; any of your people may already sleep under it as a roof of your people's, no leave needed" } else { "" };
            let who = if owner == cid { "yours: set its terms yourself (manage)".to_string() } else { format!("{}'s own: they set its terms (manage)", world.char_name(owner)) };
            format!("the {} #{b} is not your people's in common but {who}{roof}", content.building_name(&x.kind))
        }
        _ => format!("your people hold no building #{b} in common"),
    };
    let sites: Vec<(&String, &Site)> = world.places.iter().flat_map(|(at, p)| p.sites.iter().map(move |s| (at, s))).filter(|(_, s)| s.faction.as_deref() == Some(c.faction.as_str())).collect();
    // Session 597: Merrit named his hearth's site as building, not to, four times.
    let site = to.rsplit(|ch: char| !ch.is_ascii_digit()).next().and_then(|d| d.parse::<u64>().ok()).or(Some(building)).and_then(|id| sites.iter().find(|(_, s)| s.id == id));
    let motion = match motion.as_str() {
        "pay" if coins == 0 && !world.characters.contains_key(&to) && !to.contains(|ch: char| ch.is_ascii_digit()) => return Err(no_vote.into()),
        "war" | "peace" | "ally" | "treaty" | "break" if faction.is_empty() || faction == c.faction => return Err(no_vote.into()),
        "demolish" => {
            world.places[&here].buildings.iter().find(|b| b.id == building && b.faction.as_deref() == Some(&c.faction) && b.owner.is_none()).ok_or(format!("your faction holds no building #{building} here in common"))?;
            Motion::Demolish { building }
        }
        "terms" => {
            let b = common(building).ok_or_else(|| not_common(building))?;
            let rule = if rule == "open" { String::new() } else { rule };
            if !["", "people", "owner"].contains(&rule.as_str()) {
                return Err("rule is open, people (your people only) or owner (likewise, for a common building)".into());
            }
            Motion::Terms { building, rule, fee: coins, wage: if wage == 0 { b.wage } else { wage } }
        }
        "tax" => {
            if coins > 50 {
                return Err("name the tax (coins) in coins of a hundred, 0-50".into());
            }
            Motion::Tax { rate: coins }
        }
        "tithe" => {
            if coins > 50 {
                return Err("name the tithe (coins) in coins of a hundred, 0-50".into());
            }
            Motion::Tithe { rate: coins }
        }
        "duty" => {
            if duty_text(content, f).is_empty() {
                return Err(format!("the caravan never comes to {} to buy", world.place_name(&f.home)));
            }
            if coins > 80 {
                return Err("name the duty (coins) in coins of a hundred, 0-80".into());
            }
            Motion::Duty { rate: coins }
        }
        "toll" => {
            if coins > 50 {
                return Err("name the toll (coins) each outsider pays on coming into your home, 0-50".into());
            }
            Motion::Toll { coins }
        }
        "guards" => {
            let (kind, r) = guard_hire(content).ok_or("there is no one to hire")?;
            // The Brotherhood passed a guards motion 5-0 with no inn at the Stair, and it hired nobody (chat note 16.1).
            if let Some(st) = r.station.as_ref().filter(|st| world.station_level(&f.home, st, content) == 0) {
                let at = content.buildings.iter().find(|(_, d)| d.station.as_deref() == Some(st.as_str())).map_or(st.clone(), |(_, d)| d.name.clone());
                return Err(format!("{kind}s are hired at an {at}, and your people have none at {}: build one there first", world.place_name(&f.home)));
            }
            if coins == 0 || coins > 10 {
                return Err(format!("name how many {kind}s to hire (coins), 1-10; each costs {} from the treasury ({} coins) and stores", bag_text_coins(content, &r.inputs), f.treasury));
            }
            if let Some(why) = hire_blocker(world, content, &c.faction, kind, r) {
                return Err(why);
            }
            Motion::Guards { count: coins }
        }
        "sell" => {
            common(building).ok_or_else(|| not_common(building))?;
            if !world.characters.get(&to).is_some_and(|o| o.alive && o.faction == c.faction) || coins == 0 {
                return Err("name the buyer, one of your people (to), and the price (coins)".into());
            }
            Motion::Sell { building, to, coins }
        }
        "pay" => {
            if coins == 0 || coins > f.treasury {
                return Err(format!("the treasury holds {} coins: name at most that, or first give coins to {fid} (the treasury, not your chest)", f.treasury, fid = c.faction));
            }
            if let Some((_, s)) = site {
                Motion::Pay { to: format!("#{}", s.id), coins }
            } else if world.characters.get(&to).is_some_and(|o| o.alive) {
                Motion::Pay { to, coins }
            } else {
                let purses: Vec<String> = sites.iter().map(|(at, s)| format!("{} #{} at {}", content.building_name(&s.kind), s.id, world.place_name(at))).collect();
                let purses = if purses.is_empty() { String::new() } else { format!(", or into the purse of a construction of your people (to: its #id: {})", purses.join(", ")) };
                return Err(format!("{}; the treasury pays one of the living (to: their id){purses}", not_here(world, cid, &to)));
            }
        }
        "war" | "peace" | "ally" | "treaty" | "break" => {
            if !world.factions.contains_key(&faction) || faction == c.faction {
                return Err(format!("'{faction}' is not another faction"));
            }
            if motion == "break" && !f.allies.contains(&faction) && world.treaty(&c.faction, &faction).is_none() {
                return Err(format!("you have neither alliance nor treaty with {}", world.factions[&faction].name));
            }
            if let Some(why) = diplomacy_bar(world, &c.faction, &faction, &motion).or_else(|| clauses_bar(world, content, &c.faction, &faction, &clauses)) {
                return Err(why);
            }
            if secret && clauses.standing() {
                return Err("a secret alliance keeps no standing terms (daily, tribute, trade, terms): those are seen by all; swear them in an open treaty".into());
            }
            if motion == "treaty" && coins == 0 && ask == 0 && clauses.is_empty() {
                return Err("name what the treaty binds you to (clauses: daily, tribute, days, trade, cede, claim, goods, wants, terms, union) or coins paid or asked".into());
            }
            if clauses.union && motion != "treaty" {
                return Err("two peoples become one by a treaty (motion treaty, clauses {\"union\": true})".into());
            }
            if coins > f.treasury {
                return Err(format!("the treasury holds {} coins to pay them", f.treasury));
            }
            match motion.as_str() {
                "war" => Motion::War { faction },
                "peace" => Motion::Peace { faction, give: coins, ask, clauses },
                "ally" => Motion::Ally { faction, give: coins, ask, secret, clauses },
                "treaty" => Motion::Treaty { faction, give: coins, ask, clauses },
                _ => Motion::Break { faction },
            }
        }
        _ => return Err("motion must be demolish, pay, terms, sell, tax, guards, law, repeal, war, peace, ally, pact, treaty or break; building needs nobody's leave".into()),
    };
    let council = f.name.clone();
    let id = world.new_id();
    let reason: String = reason.trim().chars().take(200).collect();
    let fid = c.faction.clone();
    let alone = world.rules(&c) || despot;
    if !alone {
        let text = format!("{me} puts a motion #{id} to {}: {} - \"{reason}\". The council votes at {}.", council_of(&council), motion_text(world, content, &motion), next_council(world));
        log.push_data(tick, "council", Some(&here), &[cid], text, json!({"news_for": fid}));
    }
    world.factions.get_mut(&fid).unwrap().proposals.push(Proposal { id, by: cid.into(), motion, why: reason, tick, ballots: BTreeMap::new() });
    // A council of one, or a ruler, decides at once.
    if alone {
        settle_motions(world, content, &fid, &BTreeMap::from([(id, (members, 0))]), log);
    }
    Ok(())
}

/// Hidden roads from `place` that `who` does not know: those overgrown tracks betray, and the
/// way to a people's hidden home, which leaves none and is found only by luck on a search.
pub fn unknown_roads(world: &World, who: &str, place: &str) -> (Vec<String>, Vec<String>) {
    let unknown = world.roads_from(place).into_iter().filter(|p| !world.knows_way(who, p));
    unknown.partition(|p| !world.factions.values().any(|f| &f.home == p))
}

/// Search the wild country around here, eating supplies for the road.
fn explore(world: &mut World, content: &Content, cid: &str, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    let (unknown, homes) = unknown_roads(world, cid, &here);
    let left = finds_left(world, content, &here);
    let dowse = dowsable(world, content, &c, &here);
    if unknown.is_empty() && left == 0 && homes.is_empty() && untold_relic(world, content, &here).is_none() && !dowse {
        return Err(format!("the country around {} is charted; nothing more is hidden here", world.place_name(&here)));
    }
    // Supplies for the road: whatever food the explorer carries most of.
    let mut food = road_supplies(content, &c);
    food.sort_by(|a, b| b.1.cmp(&a.1));
    if food.iter().map(|(_, v)| v).sum::<u32>() < SUPPLIES {
        return Err(format!("exploring takes {SUPPLIES} food for the road (bread, fish, meat...); carry some first"));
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
    practice(world.tick, world.characters.get_mut(cid).unwrap(), "exploring", 4.0);
    let level = explore_level(&c, content, &world.places[&here].kind);
    wear(world, content, cid, Some("exploring"), log);
    let chance = 0.25 + 0.1 * level as f64;
    let relic = untold_relic(world, content, &here).is_some_and(|r| r.min_skill <= level);
    if unknown.is_empty() && (left > 0 || relic || dowse) && rand::thread_rng().gen_bool(chance.min(0.8)) {
        let text = find(world, content, &here, cid, &me, level);
        if left > 0 {
            world.places.get_mut(&here).unwrap().finds = Some(left - 1);
        }
        log.push(tick, "discovered", Some(&here), &[cid], text);
    } else if !unknown.is_empty() && rand::thread_rng().gen_bool(chance.min(0.8)) {
        let found = &unknown[0];
        world.places.get_mut(found).unwrap().known.push(cid.to_string());
        let p = &world.places[found];
        log.push(tick, "discovered", Some(&here), &[cid], format!("{me} finds a way from {} to a place they never knew: {}. {} Only they know the way, unless they tell it.", world.place_name(&here), p.name, p.description));
    } else if let Some(found) = homes.first().filter(|_| rand::thread_rng().gen_bool(chance.min(0.8) / 4.0)) {
        // Told where they stand, so its people learn their hideout is found, and by whom.
        world.places.get_mut(found).unwrap().known.push(cid.to_string());
        let people = world.factions.values().find(|f| &f.home == found).map_or(String::new(), |f| f.name.clone());
        let p = &world.places[found];
        log.push(tick, "discovered", Some(found), &[cid], format!("{me} follows a faint path from {} and comes out at {}, the hidden home of {people}: {} Only they know the way, unless they tell it.", world.place_name(&here), p.name, p.description));
    } else {
        log.push(tick, "explore", Some(&here), &[cid], format!("{me} searches the wild country beyond {} and finds only old tracks.", world.place_name(&here)));
    }
    Ok(())
}

fn order_place(o: &Order) -> Option<&String> {
    match o {
        Order::Gather { place, .. } | Order::Raid { place } | Order::Hold { place } => Some(place),
        Order::Idle | Order::Guard | Order::Mend => None,
    }
}

/// ", keeps 3 coins a day" for a minion that takes upkeep.
pub fn keep_text(world: &World, content: &Content, kind: &str) -> String {
    match world.creature_kinds.get(kind).filter(|d| !d.upkeep.is_empty()) {
        Some(d) => format!("; it takes {} each dawn and a fifth more for each other of its kind your people keep, or leaves", bag_text_coins(content, &d.upkeep)),
        None => String::new(),
    }
}

pub fn order_text(world: &World, content: &Content, o: &Order) -> String {
    match o {
        Order::Idle => "idle".into(),
        Order::Guard => "guard home".into(),
        Order::Gather { place, item } => format!("gather {} at {}", content.item_name(item), world.place_name(place)),
        Order::Raid { place } => format!("raid {}", world.place_name(place)),
        Order::Hold { place } => format!("hold {}", world.place_name(place)),
        Order::Mend => "mend worn buildings at home".into(),
    }
}

pub fn bag_text_coins(content: &Content, bag: &Bag) -> String {
    if bag.is_empty() {
        return "nothing".into();
    }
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
        live(world, content, from, "keep_word", log);
    }
}

/// How one fights, chosen with an attack.
pub const FOE_ARGS: &str = "target, stance (bold|steady|careful), mercy (spare|rob|kill|capture)";
pub const FIGHT_ARGS: &str = "stance (bold|steady|careful), mercy (spare|rob|kill|capture)";
pub const FOE_SPELL_ARGS: &str = "target, stance (bold|steady|careful), mercy (spare|rob|kill|capture), spell (optional, cast as the fight opens)";

/// The spells one can open a fight with now, said with what they burn and do.
pub fn fight_spells(content: &Content, c: &Character) -> Vec<String> {
    content.spells.iter().filter(|(_, d)| d.in_fight() && can_cast(content, c, d).is_ok()).map(|(id, d)| format!("{id} ({}: {})", content.bag_text(&d.reagents), d.note)).collect()
}

pub fn strength(c: &Character, content: &Content) -> i32 {
    let off = wielded(c, content).1;
    5 + 2 * arm_level(c, content) as i32 + gear(c, content).iter().filter(|g| Some(g.0) != off).map(|g| g.1).sum::<i32>() + (c.health / 25.0) as i32 + 2 * heart(c)
}

/// What a rite or a fighting meal adds to one's blows.
pub fn heart(c: &Character) -> i32 {
    c.heartened.map_or(0, |h| h.1) + c.boons.contains_key("fight") as i32
}

/// A wild beast is fought at once; a person or minions are fought within the hour, once the
/// one attacked has answered and others here have chosen sides (sim::fights).
/// A sleeper's trip-cord or chattering skull may wake them as someone steals up on them, so the
/// blow is not sure and they fight, run or yield: Rufus killed Archeon and Tamsin in their sleep
/// in session 529, with nothing a sleeper could carry against it.
fn roused(world: &mut World, content: &Content, cid: &str, target: &str, log: &mut Log) -> bool {
    let (tick, here) = (world.tick, world.characters[cid].place.clone());
    let Some(t) = world.characters.get_mut(target).filter(|t| t.asleep && t.place == here) else { return false };
    let best = t.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k)).filter(|(_, d)| d.wakes > 0.0).max_by(|a, b| a.1.wakes.total_cmp(&b.1.wakes));
    let Some((k, d)) = best.map(|(k, d)| (k.clone(), d)) else { return false };
    let mut rng = rand::thread_rng();
    if !rng.gen_bool(d.wakes.clamp(0.0, 1.0) as f64) {
        return false;
    }
    if d.wear <= 0.0 || rng.gen_bool(d.wear.clamp(0.0, 1.0) as f64) {
        bag_take(&mut t.inventory, &k, 1);
    }
    (t.asleep, t.activity) = (false, None);
    let place = t.place.clone();
    log.push(tick, "notice", Some(&place), &[target], format!("{}'s {} rattles in the dark: they wake as someone steals up on them.", t.name, d.name));
    true
}

fn attack(world: &mut World, content: &Content, cid: &str, target: &str, stance: &str, mercy: &str, sneak: (u32, bool, u32), log: &mut Log) -> Result<(), String> {
    let here = world.characters[cid].place.clone();
    let mut a = Ambush { place: here.clone(), victim: target.to_string(), attacker: cid.to_string(), stance: stance.to_string(), mercy: mercy.to_string(), sneak: sneak.0, sure: sneak.1, blade: sneak.2, ..Default::default() };
    if let Some(mid) = target.strip_prefix("creature:") {
        let mid: u64 = mid.parse().map_err(|_| "bad creature id")?;
        let m = world.creatures.iter().find(|m| m.id == mid && m.place == here).cloned().ok_or("that creature is not here")?;
        let Some(f) = m.faction.clone() else {
            crate::creatures::fight_wild(world, content, mid, cid, false, log);
            return Ok(());
        };
        a.faction = f;
    } else {
        if !is_present(world, cid, target) {
            return Err(not_here(world, cid, target));
        }
        // Velora and Corvin "robbed" Orren as he lay senseless six times in session 494, taking nothing:
        // each fight only kept him down 4h more.
        if senseless(&world.characters[target]) && mercy != "kill" && mercy != "capture" {
            return Err(format!("{} already lies senseless, beaten and robbed: another fight takes nothing more; kill them (mercy kill), capture them (mercy capture), bind them, or steal from their pack", world.characters[target].name));
        }
        if !world.is_hostile(&world.characters[cid].faction, &world.characters[target].faction) {
            world.characters.get_mut(cid).unwrap().reputation -= 5;
        }
        // Breaking sanctuary is a sacrilege everyone there sees, enemy or not.
        if in_sanctuary(&world.characters[target]) {
            let (me, them) = (world.char_name(cid), world.char_name(target));
            world.characters.get_mut(cid).unwrap().reputation -= 15;
            for w in world.characters.values_mut().filter(|w| w.alive && w.place == here && w.id != cid) {
                w.mind.relations.entry(cid.to_string()).or_default().shift(-5);
            }
            log.push(world.tick, "sanctuary", Some(&here), &[cid, target], format!("{me} breaks sanctuary, laying hands on {them} in the church at {}: all who see it hold it against them.", world.place_name(&here)));
        }
        if let Some(t) = world.characters.get_mut(target) {
            t.mind.relations.entry(cid.to_string()).or_default().shift(-3);
        }
    }
    world.ambushes.push(a);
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
    /// A sickness at the place: each of the living there takes a fever, unless a ward holds it off.
    #[serde(default)]
    pub fever: bool,
    /// Wild creatures set loose at the place: kind -> how many, at most 6.
    #[serde(default)]
    pub beasts: Bag,
    /// A blight across the valley: item -> share (0-1) that rots in every
    /// stockpile and stall, and all of it standing in the fields. Packs keep theirs.
    #[serde(default)]
    pub blight: BTreeMap<String, f32>,
    /// Goods left lying at the place for whoever gets there first: a wreck, a cache.
    #[serde(default)]
    pub ground: Bag,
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

pub fn world_event(world: &mut World, content: &Content, ev: &WorldEvent, log: &mut Log) -> Result<String, String> {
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
    if ev.harm > 0.0 || ev.fever {
        needs_place()?;
    }
    if !ev.beasts.is_empty() {
        needs_place()?;
        if let Some(k) = ev.beasts.keys().find(|k| !content.wild.contains_key(*k)) {
            return Err(format!("unknown beast {k}"));
        }
        if ev.beasts.values().sum::<u32>() > 6 {
            return Err("at most 6 beasts".into());
        }
    }
    if !ev.ground.is_empty() {
        needs_place()?;
        if let Some(k) = ev.ground.keys().find(|k| *k != COINS && !content.items.contains_key(*k)) {
            return Err(format!("unknown item {k}"));
        }
    }
    if let Some((k, _)) = ev.blight.iter().find(|(k, s)| !content.items.contains_key(*k) || !(0.0..=1.0).contains(*s)) {
        return Err(format!("blight needs a known item and a share 0-1: {k}"));
    }
    let mut text = text.to_string();
    let mut rotted: Vec<String> = Vec::new();
    let mut fields = false;
    for (k, share) in &ev.blight {
        let rot = |n: &mut u32| {
            let r = (*n as f32 * share).round() as u32;
            *n -= r;
            r
        };
        let mut lost = Bag::new();
        for f in world.factions.values_mut() {
            if let Some(n) = f.stockpile.get_mut(k) {
                let r = rot(n);
                if r > 0 {
                    bag_add(&mut lost, &f.name, r);
                }
            }
        }
        for s in world.stalls.values_mut() {
            if let Some(n) = s.goods.get_mut(k) {
                let r = rot(n);
                if r > 0 {
                    bag_add(&mut lost, &format!("{}'s stall", s.name), r);
                }
            }
        }
        // What rots away entirely leaves no entry: a stall of only that ware was listed, empty, as selling (Oct 29 2026).
        for f in world.factions.values_mut() {
            f.stockpile.retain(|_, n| *n > 0);
        }
        for s in world.stalls.values_mut() {
            s.goods.retain(|_, n| *n > 0);
        }
        for r in world.places.values_mut().flat_map(|p| p.resources.iter_mut()).filter(|r| &r.def.item == k) {
            r.def.stock = 0.0;
            fields = true;
        }
        let name = &content.items[k].name;
        rotted.extend(lost.iter().map(|(who, n)| format!("{who} {n} {name}")));
    }
    if !ev.blight.is_empty() {
        let lost = if rotted.is_empty() { "nothing".into() } else { rotted.join(", ") };
        text += &format!(" Rotted in store: {lost}{}.", if fields { "; what stood in the fields is gone" } else { "" });
    }
    if !ev.ground.is_empty() {
        let p = place.as_ref().unwrap();
        text += &format!(" Lying at {} for whoever comes first: {}.", world.place_name(p), bag_text_coins(content, &ev.ground));
        for (k, v) in &ev.ground {
            bag_add(&mut world.places.get_mut(p).unwrap().ground, k, *v);
        }
    }
    // The word goes wherever the way is known: 40 ashlar lay three sessions at the Kings'
    // Barrow, known to the one monk who heard it, while two peoples starved for stone (701).
    // What is left to gather goes with it: Mirelake's new bog iron, seen before it was there,
    // read as none to the Pact's smiths, 7h from any other ore (session 746).
    if let Some(p) = &place {
        word_goes_round(world, p);
    }
    let tick = world.tick;
    for (k, n) in &ev.beasts {
        for _ in 0..*n {
            let id = world.new_id();
            world.creatures.push(Creature::new(id, k, None, place.as_ref().unwrap()));
        }
    }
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
    if ev.fever {
        let p = place.as_ref().unwrap();
        let here: Vec<String> = world.characters.values().filter(|c| c.alive && &c.place == p && world.has_needs(c) && c.fever.is_none()).map(|c| c.id.clone()).collect();
        let sick: Vec<String> = here.into_iter().filter(|id| fall_ill(world, content, id, log)).collect();
        if !sick.is_empty() {
            text += &format!(" Taken by the fever: {}.", sick.iter().map(|id| world.char_name(id)).collect::<Vec<_>>().join(", "));
        }
    }
    log.push(tick, "world_event", place.as_deref(), &[], text.clone());
    if ev.harm > 0.0 {
        let p = place.as_ref().unwrap();
        let here: Vec<String> = world.characters.values().filter(|c| c.alive && &c.place == p).map(|c| c.id.clone()).collect();
        for id in here {
            hurt(world, content, &id, ev.harm.min(40.0), "hard times", log);
        }
    }
    world.news.push(News { tick, place, text: text.clone() });
    world.news.retain(|n| tick < n.tick + 24);
    Ok(text)
}

/// All who know the way to a place hear what lies and grows there now.
fn word_goes_round(world: &mut World, p: &str) {
    let mut stock = Bag::new();
    for r in world.places[p].resources.iter().filter(|r| r.def.stock >= 1.0) {
        bag_add(&mut stock, &r.def.item, r.def.stock.floor() as u32);
    }
    let (ground, now) = (world.places[p].ground.clone(), world.tick);
    let heard: Vec<String> = world.characters.values().filter(|c| c.alive && world.knows_way(&c.id, p)).map(|c| c.id.clone()).collect();
    for cid in heard {
        let s = world.characters.get_mut(&cid).unwrap().seen.entry(p.to_string()).or_default();
        (s.tick, s.ground, s.stock) = (now, ground.clone(), Some(stock.clone()));
    }
}

pub fn hurt(world: &mut World, content: &Content, cid: &str, dmg: f32, by: &str, log: &mut Log) {
    let tick = world.tick;
    let at = world.place_name(&world.characters[cid].place);
    let c = world.characters.get_mut(cid).unwrap();
    c.health -= dmg;
    if c.health <= 0.0 && c.alive {
        // Work cut off by death ends as a fight ends it, and drops with the rest: Edda, dead
        // halfway through sawing 20 wood, left 10 wood and no planks (review of Oct 23).
        interrupt(world, content, cid, log);
        let c = world.characters.get_mut(cid).unwrap();
        c.alive = false;
        c.health = 0.0;
        finish_practice(tick, c);
        c.activity = None;
        let inv = std::mem::take(&mut c.inventory);
        let coins = std::mem::take(&mut c.coins);
        let place = c.place.clone();
        let name = c.name.clone();
        let (leader, faction, wed) = (c.leader, c.faction.clone(), Some(c.spouse.clone()).filter(|s| !s.is_empty()));
        // A spouse at their side takes up what they carried, to keep or give back when they rise.
        let spouse = wed.filter(|s| world.characters.get(s).is_some_and(|o| o.alive && o.place == place && !travelling(o)));
        let heir = match spouse.as_ref().and_then(|s| world.characters.get_mut(s)) {
            Some(o) => {
                for (k, v) in inv {
                    bag_add(&mut o.inventory, &k, v);
                }
                o.coins += coins;
                format!("{} takes up their belongings", o.name)
            }
            None => {
                let ground = &mut world.places.get_mut(&place).unwrap().ground;
                for (k, v) in inv {
                    bag_add(ground, &k, v);
                }
                bag_add(ground, COINS, coins);
                format!("Their belongings lie on the ground at {}", world.places[&place].name)
            }
        };
        // A dead owner's stall stops selling: its goods and till lie where it stood.
        if let Some(st) = world.stalls.remove(cid) {
            let ground = &mut world.places.get_mut(&st.place).unwrap().ground;
            for (k, v) in st.goods {
                bag_add(ground, &k, v);
            }
            bag_add(ground, COINS, st.till);
        }
        // The undead do not end: the spirit goes home, where their people can call it back.
        // A player's character's waits at the altar until coins raise them; others are gone.
        let lich = world.characters[cid].lich;
        let undead = !lich && world.spirit_cost.get(&world.characters[cid].species).is_some_and(|b| !b.is_empty());
        let home = world.factions.get(&faction).map(|f| f.home.clone()).filter(|_| undead);
        let altar = !lich && !undead && world.characters[cid].player && world.altar_price() > 0 && world.places.contains_key(&world.altar);
        let spirit = match &home {
            Some(h) => format!(" Their spirit flees to {}, where their people can call it back.", world.place_name(h)),
            None if altar => format!(" Their spirit waits at {}: once {} coins lie on the altar they rise there.", world.place_name(&world.altar), world.altar_price()),
            None if lich => {
                let n = world.creatures.len();
                world.creatures.retain(|m| m.faction.as_deref() != Some(faction.as_str()) && m.owner.as_deref() != Some(cid));
                format!(" Nothing will raise them again, and the {} dead they held crumble to dust across the valley.", n - world.creatures.len())
            }
            None => String::new(),
        };
        let c = world.characters.get_mut(cid).unwrap();
        // A spirit keeps its crown: someone holds the faction meanwhile, and gives it back on the recall.
        c.leader = leader && home.is_some();
        c.spirit = home.is_some() || altar;
        c.died = tick;
        c.died_of = format!("{by} at {at}");
        world.contracts.retain(|k| k.debtor != cid && k.creditor != cid);
        if leader {
            world.pass_leadership(&faction);
        }
        // A player's character's goods go to their people at once; others' wait a week (sim's dawn).
        if world.characters[cid].player {
            release(world, cid);
        }
        log.push(tick, "death", Some(&place), &[cid], format!("{name} dies, killed by {by}. {heir}.{spirit}"));
    }
}

/// Whether the best roll of the attack beats the worst roll of the defense.
pub fn raid_winnable(atk: i32, def: i32) -> bool {
    atk + 20 > def + 1
}

/// A people's minions at `place` and not on their way elsewhere: they join a raid or a robbery.
fn at_hand<'a>(world: &'a World, faction: &str, place: &str) -> Vec<&'a Creature> {
    world.creatures.iter().filter(|m| m.place == place && m.busy_until <= world.tick && m.faction.as_deref() == Some(faction)).collect()
}

/// My people at `here` and not on the road, me left out: they join my raid as one heist.
fn crew(world: &World, me: &Character, here: &str) -> Vec<String> {
    crate::creatures::band(world, &me.faction, here).into_iter().filter(|b| *b != me.id).collect()
}

/// Both sides of a raid on the enemy settlement at `here`, before the dice (1-20 each):
/// the enemy faction, my attack, its defense, my minions there, its defenders.
pub fn raid_sides(world: &World, content: &Content, me: &Character, here: &str) -> Option<(String, i32, i32, Vec<u64>, Vec<String>)> {
    let fid = world.factions.iter().find(|(fid, f)| f.home == here && world.is_hostile(fid, &me.faction)).map(|(k, _)| k.clone())?;
    let mine = at_hand(world, &me.faction, here);
    // The Brotherhood asked to plan a heist (session 279): no thief alone could ever beat a store's defense.
    let atk = strength(me, content) + crate::creatures::band_strength(world, content, &crew(world, me, here)) + mine.iter().map(|m| world.minion_strength(m)).sum::<i32>();
    let defenders = crate::creatures::band(world, &fid, here);
    let guards: i32 = world.creatures.iter().filter(|m| m.place == here && m.faction.as_deref() == Some(&fid)).map(|m| world.minion_strength(m)).sum();
    let walls = 3 - if ladder(me, content).is_some() { 2 } else { 0 } - if firepot(me, content).is_some() { 1 } else { 0 };
    let rammed = ram(me, content).and(world.strongest_wall(here, content)).map_or(0, |(_, d)| d);
    let def = defenders.iter().map(|d| strength(&world.characters[d], content)).sum::<i32>() + guards + (world.defense_at(here, content) - rammed) * walls + world.banner(&fid, here, content);
    Some((fid, atk, def, mine.iter().map(|m| m.id).collect(), defenders))
}

/// What minions raiding the settlement of `fid` at `place` must beat, before the dice.
pub fn settlement_defense(world: &World, content: &Content, fid: &str, place: &str) -> i32 {
    let kin = |m: &Creature| world.minion_strength(m);
    world.characters.values().filter(|c| c.alive && c.place == place && c.faction == fid && !travelling(c)).map(|c| strength(c, content)).sum::<i32>()
        + world.creatures.iter().filter(|m| m.place == place && m.heading.is_none() && m.faction.as_deref() == Some(fid)).map(kin).sum::<i32>()
        + world.defense_at(place, content) * 3
        + world.banner(fid, place, content)
}

/// The strength of the minions `c` commands, all of them.
pub fn command_strength(world: &World, c: &Character) -> i32 {
    world.creatures.iter().filter(|m| commands(world, c, m)).map(|m| world.minion_strength(m)).sum()
}

/// A scaling ladder (or the like) the raider carries.
pub fn ladder(c: &Character, content: &Content) -> Option<String> {
    c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.scales)).cloned()
}

/// A battering ram (or the like) the raider carries.
pub fn ram(c: &Character, content: &Content) -> Option<String> {
    c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.rams)).map(|(k, _)| k.clone())
}

/// A wax firepot (or the like) the raider carries.
pub fn firepot(c: &Character, content: &Content) -> Option<String> {
    c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.burns)).map(|(k, _)| k.clone())
}

fn raid(world: &mut World, content: &Content, cid: &str, want: &Bag, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let me = world.characters[cid].clone();
    let here = me.place.clone();
    let (fid, atk, def, my_minions, defenders) = raid_sides(world, content, &me, &here).ok_or("this is not an enemy settlement")?;
    if tick < steal_again(content, &me) {
        return Err("you stole or raided too lately; your nerve has not come back".into());
    }
    let mut raiders = crew(world, &me, &here);
    raiders.push(cid.to_string());
    for r in &raiders {
        world.characters.get_mut(r).unwrap().stole = tick;
    }
    let mut rng = rand::thread_rng();
    let atk = atk + rng.gen_range(1..=20);
    let def = def + rng.gen_range(1..=20);
    let fname = world.factions[&fid].name.clone();
    if let Some(l) = ladder(&me, content) {
        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &l, 1);
        log.push(tick, "notice", Some(&here), &[cid], format!("{} throws a {} against the walls of {} and goes over.", me.name, content.item_name(&l), world.place_name(&here)));
    }
    if let Some(f) = firepot(&me, content) {
        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &f, 1);
        log.push(tick, "notice", Some(&here), &[cid], format!("{} hurls a {} over the walls of {}, and the gate burns.", me.name, content.item_name(&f), world.place_name(&here)));
    }
    if let Some(r) = ram(&me, content) {
        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &r, 1);
        if let Some(wall) = world.batter_wall(&here, content) {
            log.push(tick, "notice", Some(&here), &[cid], format!("{} drives a {} against {}: the {} comes down a level, and the ram splits.", me.name, content.item_name(&r), world.place_name(&here), wall));
        }
    }
    if atk > def {
        let carry = 8 * raiders.len() as u32 + my_minions.len() as u32 * 6;
        let mut stolen = steal(world, &fid, want, carry);
        // A twentieth of their treasury for each raider: the rich are worth the plotting.
        let f = world.factions.get_mut(&fid).unwrap();
        let coins = (f.treasury / 20 * raiders.len() as u32).min(f.treasury);
        f.treasury -= coins;
        bag_add(&mut stolen, COINS, coins);
        char_give(world.characters.get_mut(cid).unwrap(), &stolen);
        for d in &defenders {
            hurt(world, content, d, 6.0, &me.name, log);
        }
        let with = if raiders.len() > 1 { format!(" with {} of their people", raiders.len() - 1) } else { String::new() };
        log.push_data(
            tick,
            "raid",
            Some(&here),
            &[cid],
            format!("{}{with} raids {} and carries off {}!", me.name, fname, if stolen.is_empty() { "nothing of value".into() } else { bag_text_coins(content, &stolen) }),
            json!({"success": true, "attack": atk, "defense": def}),
        );
        // The Brotherhood asked to plunder the dead for their secrets (session 423):
        // a won raid turns up one raided person's secret aim, told only to the raiders.
        use rand::seq::SliceRandom;
        let hidden: Vec<(String, String)> = world.characters.values().filter(|c| c.alive && c.faction == fid && !c.secret.is_empty()).map(|c| (c.name.clone(), c.secret.clone())).collect();
        if let Some((who, secret)) = hidden.choose(&mut rng) {
            let ids: Vec<&str> = raiders.iter().map(String::as_str).collect();
            log.push(tick, "secret", None, &ids, format!("In the raid on {fname}, {} turns up papers that give away what {who} hides: {secret}", me.name));
        }
    } else {
        log.push_data(tick, "raid", Some(&here), &[cid], format!("{} tries to raid {} but is driven off.", me.name, fname), json!({"success": false, "attack": atk, "defense": def}));
        for r in &raiders {
            hurt(world, content, r, 15.0, &format!("the defenders of {fname}"), log);
        }
    }
    for c in world.characters.values_mut().filter(|c| c.faction == fid && c.alive) {
        c.mind.relations.entry(cid.to_string()).or_default().shift(-2);
    }
    Ok(())
}

/// Whether the caravan is at this place now.
pub fn caravan_here(world: &World, content: &Content, place: &str) -> bool {
    let d = &content.caravan;
    d.stay(world.tick).is_some() && (d.boats_at(place, world.tick) || d.place_at(world.tick) == place)
}

/// The sailors ashore at this place: the boats' crew at the port, while they are in.
pub fn sailors(world: &World, content: &Content, place: &str) -> u32 {
    let d = &content.caravan;
    if d.port == place && d.stay(world.tick).is_some() { d.crew } else { 0 }
}

fn caravan_open(world: &World, content: &Content, c: &Character, place: &str) -> Result<(), String> {
    let d = &content.caravan;
    // The traders flee a lich: Nagash never deals with them (the user's wish).
    if c.lich {
        return Err("the caravan's traders will not deal with a lich: they bolt their wagons at the sight of you".into());
    }
    if caravan_here(world, content, place) {
        Ok(())
    } else {
        Err(format!("there is no caravan here; it comes to {} on {}", world.place_name(d.place_now(world.tick)), clock(d.next(world.tick))))
    }
}

/// One of a kind: a relic of the tales, or a thing made for one hand alone. It stays in the valley.
pub fn unique(content: &Content, item: &str) -> bool {
    content.explore.relics.iter().any(|r| r.item == item) || content.items.get(item).is_some_and(|i| !i.only.is_empty())
}

/// What the caravan pays for one more of an item now: its value less one (water, wood and wheat
/// fetch nothing), halving every `depth` of it in its wagons; a material its full worth until
/// it holds `bulk` of it.
/// It buys no relic: Saint Aud's Staff, the Deepdelver's Lamp and the Grey Wanderer's Cloak left the
/// valley in its wagons for 300-odd coins each, and the tales lost them (the user, Oct 27 2026).
pub fn caravan_pays(world: &World, content: &Content, item: &str) -> u32 {
    if unique(content, item) {
        return 0;
    }
    let d = &content.caravan;
    let held = world.caravan.stock.get(item).copied().unwrap_or(0);
    let value = content.items.get(item).map_or(0, |i| i.value);
    if d.bulk > 0.0 && value > 1 && content.items[item].kind == "material" {
        return (value as f32 * 0.5f32.powf((held as f32 - d.bulk).max(0.0) / d.bulk)).round() as u32;
    }
    let v = value.saturating_sub(1) as f32;
    (v * 0.5f32.powf(held as f32 / d.depth)).round() as u32
}

/// Below this the caravan's purse is spent: in session 225 five sellers at a time chose
/// against a 5- or 13-coin purse, one got it and 15 sales failed.
pub const CARAVAN_SPENT: u32 = 20;

/// What in a pack the caravan would buy one of now, with its price: "bread 2c, hide 1c".
fn caravan_offers(world: &World, content: &Content, c: &Character) -> String {
    c.inventory.keys()
        .map(|k| (k, caravan_pays(world, content, k)))
        .filter(|(_, p)| *p > 0 && *p <= world.caravan.purse)
        .map(|(k, p)| format!("{} {p}c", content.item_name(k)))
        .collect::<Vec<_>>().join(", ")
}

/// What it asks: half again an item's value, from everyone alike.
pub fn caravan_asks(content: &Content, item: &str) -> u32 {
    (content.items[item].value * 3).div_ceil(2)
}

/// A stall's goods with their prices: "bread 3c (22 left)".
pub fn stall_wares(content: &Content, st: &Stall) -> String {
    if st.goods.is_empty() {
        return "nothing".into();
    }
    st.goods.iter().map(|(k, n)| format!("{} {}c ({n} left)", content.item_name(content.sold_as(k)), st.prices[k])).collect::<Vec<_>>().join(", ")
}

/// The `n` costliest kinds of ware in `stock`.
pub fn top_wares(content: &Content, stock: &Bag, n: usize) -> Bag {
    let mut w: Vec<(&String, &u32)> = stock.iter().collect();
    w.sort_by_key(|(k, _)| std::cmp::Reverse(content.items[*k].value));
    w.into_iter().take(n).map(|(k, n)| (k.clone(), *n)).collect()
}

pub fn caravan_wares(content: &Content, stock: &Bag) -> String {
    stock.iter().map(|(k, n)| format!("{} {}c ({n} left)", content.item_name(k), caravan_asks(content, k))).collect::<Vec<_>>().join(", ")
}

pub const STALL_HOLDS: u32 = 300;
/// Stealth one needs to strike from hiding.
pub const BACKSTAB_STEALTH: u32 = 10;

/// The best small blade one carries, and its power.
pub fn blade<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, u32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k.as_str())).filter(|(_, d)| d.kind == "weapon" && d.light).map(|(k, d)| (k.as_str(), d.power as u32)).max_by_key(|x| x.1)
}
pub const CLUE_DAYS: u64 = 7;
pub const PILFER_ITEMS: u32 = 4;
pub const PILFER_COINS: u32 = 10;

/// What one theft can carry off: 4 items or 10 coins, 10% more for each level of
/// stealing (learnt by stealing), times one's picks against a stockpile. Stealth
/// decides whether one is caught; stealing, how much one gets away with.
pub fn haul(c: &Character, content: &Content, n: u32) -> (u32, u32) {
    let lvl = hand(c, content);
    ((PILFER_ITEMS + PILFER_ITEMS * lvl / 10) * n, (PILFER_COINS + PILFER_COINS * lvl / 10) * n)
}

/// The deftest thief's gloves worn, and the levels of stealing they add.
fn gloves<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, u32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k.as_str())).filter(|(_, d)| d.deft > 0).map(|(k, d)| (k.as_str(), d.deft)).max_by_key(|g| g.1)
}

/// Stealing with gloves on: Alban Morina thought up quiet-lined gloves that hush metal
/// against stone without making a lockpick clumsy (session 691).
fn hand(c: &Character, content: &Content) -> u32 {
    skill_level(c, "stealing") + gloves(c, content).map_or(0, |g| g.1)
}

/// The best lockpicks (or the like) the thief carries, and how many handfuls
/// they open. Rufus and Adanneon carried slip-picks (x2) and false keys (x6)
/// and would rob with the slip-picks, first by name (session 367).
pub fn picks(c: &Character, content: &Content) -> Option<(String, u32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k).filter(|d| d.picks > 0).map(|d| (k.clone(), d.picks))).max_by_key(|p| p.1)
}

/// The strongest padlock a people keep in their stockpile.
pub fn lock(stockpile: &Bag, content: &Content) -> Option<String> {
    stockpile.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.locks)).max_by_key(|(k, _)| tumblers(content, k)).map(|(k, _)| k.clone())
}

fn tumblers(content: &Content, k: &str) -> u32 {
    content.items.get(k).map_or(0, |d| d.tumblers)
}

/// A coffer someone carries their coins in.
pub fn coffer(c: &Character, content: &Content) -> Option<String> {
    c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.coffer)).map(|(k, _)| k.clone())
}

/// The loudest bells strung on a store or a pack.
fn alarm(bag: &Bag, content: &Content) -> Option<(String, f64)> {
    bag.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k).filter(|d| d.alarm > 0.0).map(|d| (k.clone(), d.alarm as f64))).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Bells are sprung by every try; a watchdog only now and then falls to a thief
/// (the Wardens' store was bled unseen every session, 422-427).
fn spend_alarm(bag: &mut Bag, k: &str, content: &Content) {
    let wear = content.items[k].wear;
    if wear == 0.0 || rand::random::<f32>() < wear {
        bag_take(bag, k, 1);
    }
}

/// What of the reached-for goods a store or pack still holds once its bells and traps are spent:
/// a pack of nightshade and a spring trap gave the thief both while its owner lost neither.
fn still_held(items: &Bag, bag: &Bag) -> Bag {
    items.iter().map(|(k, v)| (k.clone(), if k == COINS { *v } else { (*v).min(bag.get(k).copied().unwrap_or(0)) })).filter(|(_, v)| *v > 0).collect()
}

/// What a thief finds in a store, home or pack: false spines and false bottoms hide its dearest
/// goods. Orren Voss sought a hiding place for his two account books four sessions running (session 544).
pub fn exposed(bag: &Bag, content: &Content) -> Bag {
    let mut room: u32 = bag.iter().filter_map(|(k, n)| content.items.get(k).map(|d| d.hides * n)).sum();
    let mut out = bag.clone();
    let mut dear: Vec<(&String, &u32)> = bag.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.hides == 0)).collect();
    dear.sort_by_key(|(k, _)| std::cmp::Reverse(content.items[*k].value));
    for (k, n) in dear {
        if room == 0 { break; }
        let h = (*n).min(room);
        bag_take(&mut out, k, h);
        room -= h;
    }
    out
}

/// The best cloak carried, for stealth.
fn cloak<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    tool(c, content, "stealth")
}

/// The best instrument carried, for performing.
fn instrument<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    tool(c, content, "performing")
}

/// How long a show cheers the visitors it moves: 2h, and 1h more for each 5 of performing, up to 12.
fn cheer_hours(c: &Character) -> u32 {
    (2 + skill_level(c, "performing") / 5).min(12)
}


/// The dice carried that win most often, and how often.
pub fn dice<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    c.inventory.keys().filter_map(|k| content.items.get_key_value(k)).filter(|(_, d)| d.dice > 0.0).map(|(k, d)| (k.as_str(), d.dice)).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// How many here are playing to a crowd: eyes on a show are off the purses.
fn shows(world: &World, cid: &str) -> usize {
    present(world, cid).iter().filter(|o| o.activity.as_ref().is_some_and(|a| matches!(a.action, Action::Perform { .. }))).count()
}

/// Stealth, learnt by stealing and slipping doses, divides the chance of
/// being caught: 1.5-fold at level 5, 2-fold at 10 (a players' proposal, session 171).
pub fn sly(c: &Character) -> f64 {
    1.0 + 0.1 * skill_level(c, "stealth") as f64
}

/// How much a cloak and one's stealth divide the chance of being caught; the
/// cloak frays with each use, the skill grows.
fn hood(world: &mut World, content: &Content, cid: &str, log: &mut Log) -> f64 {
    let tick = world.tick;
    let c = world.characters.get_mut(cid).unwrap();
    // The dark of night hides a thief half again as well.
    let s = sly(c) * if crate::sim::is_night(tick) { 1.5 } else { 1.0 };
    let s = s / clank(c, content);
    practice(tick, c, "stealth", 2.0);
    wear(world, content, cid, Some("deft"), log);
    let Some((_, w)) = cloak(&world.characters[cid], content) else { return s };
    wear(world, content, cid, Some("stealth"), log);
    s * w as f64
}

/// Unseen, the thief keeps the goods and the victim only learns they are
/// gone; seen, everyone here learns who tried.
fn pilfer(world: &mut World, content: &Content, cid: &str, from: &str, items: &Bag, log: &mut Log) -> Result<(), String> {
    bag_parse_check(content, items)?;
    let tick = world.tick;
    let me = world.characters[cid].name.clone();
    let here = world.characters[cid].place.clone();
    // A thief cannot see into a pack or a store, so they take what is there, up to what they reach
    // for: "Brann does not carry 7 wheat", "Björn does not carry 19 coins" failed 20 thefts (session 189).
    let empty = Bag::new();
    let open = exposed(match world.factions.get(from).filter(|f| f.home == here) {
        Some(f) => &f.stockpile,
        None => world.characters.get(from).map_or(&empty, |v| &v.inventory),
    }, content);
    let held = |k: &str| match world.factions.get(from).filter(|f| f.home == here) {
        Some(f) => if k == COINS { f.treasury } else { open.get(k).copied().unwrap_or(0) },
        None => world.characters.get(from).filter(|_| is_present(world, cid, from)).map_or(u32::MAX, |v| if k == COINS { v.coins } else { open.get(k).copied().unwrap_or(0) }),
    };
    let reach = items;
    let mut items: Bag = reach.iter().map(|(k, v)| (k.clone(), (*v).min(held(k)))).filter(|(_, v)| *v > 0).collect();
    if items.is_empty() && reach.values().any(|v| *v > 0) {
        // Having reached in, the thief grabs what is worth most there instead: told what lay there,
        // thieves still reached for the Wardens' empty treasury 9 times in session 471.
        let mut best: Vec<(&String, &u32)> = open.iter().filter(|(k, n)| **n > 0 && content.items.contains_key(*k)).collect();
        best.sort_by_key(|(k, _)| std::cmp::Reverse(content.items[*k].value));
        let mut room = haul(&world.characters[cid], content,1).0;
        for (k, n) in best {
            let n = (*n).min(room);
            if n == 0 { break; }
            items.insert(k.clone(), n);
            room -= n;
        }
        if items.is_empty() {
            return Err(format!("you reach for {} but find nothing worth taking there", bag_text_coins(content, reach)));
        }
    }
    let items = &items;
    let coins = items.get(COINS).copied().unwrap_or(0);
    let goods: Bag = items.iter().filter(|(k, v)| *k != COINS && **v > 0).map(|(k, v)| (k.clone(), *v)).collect();
    let count: u32 = goods.values().sum();
    let victim_faction = world.factions.get(from).filter(|f| f.home == here).map(|_| from.to_string());
    let coffer = world.characters.get(from).filter(|_| victim_faction.is_none() && coins > 0).and_then(|v| coffer(v, content));
    let picks = picks(&world.characters[cid], content).filter(|_| victim_faction.is_some() || coffer.is_some());
    // Picks open a stockpile's many handfuls; on a coffer they only open it.
    let n = picks.as_ref().filter(|_| victim_faction.is_some()).map_or(1, |p| p.1);
    let (most, purse) = haul(&world.characters[cid], content,n);
    if count + coins == 0 || count > most || coins > purse {
        return Err(format!("you can slip away with up to {most} items or {purse} coins"));
    }
    let (victim_name, victim_awake) = match &victim_faction {
        Some(fid) => {
            let f = &world.factions[fid];
            let the = if f.name.starts_with("The ") { "" } else { "the " };
            if world.hideout(fid, &here) {
                return Err(format!("{the}{} keep their take hidden in their hideout; you cannot find it", f.name));
            }
            if picks.is_none() && lock(&f.stockpile, content).is_some() {
                return Err(format!("{the}{} stockpile is padlocked; only lockpicks open it", f.name));
            }
            (format!("{the}{} stockpile", f.name), false)
        }
        None => {
            // Edda tried Ashford's store from the Crossroads 11 times (wild session 76).
            if let Some(f) = world.factions.get(from) {
                return Err(format!("{} is at {}, not here", stockpile_of(&f.name), world.place_name(&f.home)));
            }
            // Tobias reached for Petra's wood 8 times while she was at Greenwood (session 216): say where.
            if !is_present(world, cid, from) {
                return Err(if world.characters.contains_key(from) { not_here(world, cid, from) } else { format!("'{from}' is neither someone here nor a stockpile here") });
            }
            let v = &world.characters[from];
            if let (Some(k), None) = (&coffer, &picks) {
                return Err(format!("{}'s coins are locked in a {}; only lockpicks open it, or take goods instead", v.name, content.item_name(k)));
            }
            (v.name.clone(), !v.asleep)
        }
    };
    practice(tick, world.characters.get_mut(cid).unwrap(), "stealing", 2.0);
    // Lockpicks opened every lock they met: now a lock may hold.
    let locked = match &victim_faction {
        Some(fid) => lock(&world.factions[fid].stockpile, content),
        None => coffer.clone(),
    };
    if let Some(l) = &locked {
        let odds = pick_odds(&world.characters[cid], content, tumblers(content, l));
        if rand::random::<f64>() >= odds {
            world.characters.get_mut(cid).unwrap().stole = tick;
            log.push(tick, "steal", None, &[cid], format!("{me} works at the {} on {victim_name}, but it holds (your odds {:.0}%).", content.item_name(l), 100.0 * odds));
            return Ok(());
        }
    }
    let wary = spot_odds(&world.characters[cid]);
    // Bells ring with nobody watching, and reaching in springs them: Alban took 60 coins
    // from Vel's unwatched store with nothing to fear (session 265).
    let bag = match &victim_faction {
        Some(fid) => &mut world.factions.get_mut(fid).unwrap().stockpile,
        None => &mut world.characters.get_mut(from).unwrap().inventory,
    };
    let bells = alarm(bag, content);
    if let Some((k, _)) = &bells {
        spend_alarm(bag, k, content);
    }
    let sprung = spring(bag, content, wary);
    let disarmed = match sprung {
        Some((k, None)) => {
            char_give(world.characters.get_mut(cid).unwrap(), &Bag::from([(k.clone(), 1)]));
            format!(", spotting and taking the {} set there", content.item_name(&k))
        }
        Some((k, Some(harm))) => {
            let told: Vec<String> = match &victim_faction {
                Some(fid) => world.characters.values().filter(|o| &o.faction == fid).map(|o| o.id.clone()).collect(),
                None => vec![from.to_string()],
            };
            snared(world, content, cid, &k, harm, &victim_name, &told, log);
            return Ok(());
        }
        None => String::new(),
    };
    // A brother whose creed binds them looks away: Rufus caught Alban stealing from the Wardens (session 170).
    let me_c = &world.characters[cid];
    let watchers: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep && o.id != from && !sworn(content, me_c, &o.faction)).map(|o| o.id.clone()).collect();
    // Nobody awake, nobody to catch the thief: picking a catcher from no
    // watchers crashed session 37.
    let ring = bells.as_ref().map_or(0.0, |b| b.1);
    // A people's store is watched by its guards and towers too: the Brotherhood was caught 3 times
    // in about 136 tries, and Seraphine took 288 coins from Vel's store under 24 bone knights
    // (sessions 470-480). A minion guarding it counts as one awake (at most three), a watchtower
    // or lookout standing over it adds 0.1.
    let sentry = victim_faction.as_deref().filter(|fid| world.factions[*fid].home == here).and_then(|fid| {
        let guards = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid) && m.place == here && m.busy_until <= tick && (m.order == crate::state::Order::Guard || m.order == crate::state::Order::Hold { place: here.clone() })).count().min(3);
        let tower = world.places[&here].buildings.iter().any(|b| b.faction.as_deref() == Some(fid) && (b.kind == "watchtower" || b.kind == "lookout"));
        let kind = world.creatures.iter().find(|m| m.faction.as_deref() == Some(fid) && m.place == here && m.order == crate::state::Order::Guard).map_or("watchtower's watch".to_string(), |m| format!("guarding {}", m.kind.replace('_', " ")));
        (guards > 0 || tower).then(|| (0.15 * guards as f64 + if tower { 0.1 } else { 0.0 }, kind))
    });
    let watch = sentry.as_ref().map_or(0.0, |x| x.0);
    let risk = if watchers.is_empty() && !victim_awake && ring == 0.0 && watch == 0.0 { 0.0 } else { (0.1 + 0.15 * watchers.len() as f64 + if victim_awake { 0.35 } else { 0.0 } + ring + watch).min(0.9) };
    // A brother awake nearby keeps watch and draws eyes away: a job done together is safer.
    let lookouts = present(world, cid).iter().filter(|o| !o.asleep && o.id != from && sworn(content, me_c, &o.faction)).count();
    // A show halves the risk: a thief and a player can work a crowd together.
    let risk = risk / hood(world, content, cid, log) / (1.0 + 0.5 * lookouts as f64) / (1 + shows(world, cid)) as f64;
    world.characters.get_mut(cid).unwrap().stole = tick;
    let mut rng = rand::thread_rng();
    if rng.gen_bool(risk) {
        // Bells on a pack wake its owner; on a store with nobody near, the thief only flees.
        let woken = victim_awake || (bells.is_some() && victim_faction.is_none());
        if let (Some(fid), Some((k, _)), true, None) = (&victim_faction, &bells, watchers.is_empty() && !woken, &sentry) {
            log.push_data(tick, "theft", None, &[cid], format!("The {} on {victim_name} gives the alarm; whoever reached in slips off empty-handed and unseen.", content.item_name(k)), json!({"news_for": fid}));
            return Ok(());
        }
        // With nobody awake by the store, its guard or tower's watch is who catches them.
        let guard = sentry.as_ref().filter(|_| watchers.is_empty() && !woken).map(|x| format!("a {}", x.1));
        let catcher = match &guard {
            Some(_) => String::new(),
            None if woken && (watchers.is_empty() || rng.gen_bool(0.5)) => from.to_string(),
            None => watchers[rng.gen_range(0..watchers.len())].clone(),
        };
        let catcher_name = guard.clone().unwrap_or_else(|| world.char_name(&catcher));
        let seen_by: Vec<&str> = [cid, catcher.as_str()].into_iter().filter(|x| !x.is_empty()).collect();
        // Caught thieves had nothing to say for themselves (Corvin Shadeblade at the Wardens' store,
        // session 322): a forged warrant lets one bluff their way off, once.
        let t = world.characters.get_mut(cid).unwrap();
        if let Some(w) = t.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.excuses)).cloned() {
            bag_take(&mut t.inventory, &w, 1);
            log.push(tick, "steal", Some(&here), &seen_by, format!("{} catches {me} reaching into {victim_name}, but {me} shows a {} and walks off empty-handed, unpunished.", cap_first(&catcher_name), content.item_name(&w)));
            return Ok(());
        }
        let tools = match &picks {
            Some((k, _)) => {
                bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, k, 1);
                format!(" and takes the {} off them", content.item_name(k))
            }
            None => String::new(),
        };
        // Caught cost only trust, so stealing was free (w1, sessions 175-208): the thief pays
        // what they reached for, as far as their purse goes, and is known for a week.
        let worth = coins + goods.iter().map(|(k, v)| v * content.items.get(k).map_or(0, |d| d.value)).sum::<u32>();
        let t = world.characters.get_mut(cid).unwrap();
        let pay = worth.min(t.coins);
        t.coins -= pay;
        t.caught = tick;
        let own = victim_faction.as_deref() == Some(t.faction.as_str());
        if own {
            t.barred = tick + THIEF_WEEK;
        }
        match &victim_faction {
            Some(fid) => world.factions.get_mut(fid).unwrap().treasury += pay,
            None => world.characters.get_mut(from).unwrap().coins += pay,
        }
        let pays = if pay > 0 { format!("; they pay {pay} coins for it") } else { String::new() };
        let barred = if own { "; their own people bar them from the store for a week" } else { "" };
        let off = unmask(world, cid);
        let clanking = burden(&world.characters[cid], content).1.map_or(String::new(), |k| format!(" in clanking {}", content.item_name(k)));
        let held = held_or_slipped(world, content, cid, worth, log);
        log.push(tick, "steal", Some(&here), &seen_by, format!("{} catches {me}{clanking} trying to steal {} from {victim_name}{off}{tools}{pays}{barred}, and all will know them as a thief for a week{held}!", cap_first(&catcher_name), bag_text_coins(content, items)));
        let wronged: Vec<String> = match &victim_faction {
            Some(fid) => world.characters.values().filter(|c| &c.faction == fid).map(|c| c.id.clone()).collect(),
            None => vec![from.to_string()],
        };
        for id in wronged.iter().chain([&catcher]) {
            if id != cid && !id.is_empty() {
                world.characters.get_mut(id).unwrap().mind.relations.entry(cid.to_string()).or_default().shift(-2);
            }
        }
        return Ok(());
    }
    let items = &still_held(items, &exposed(match &victim_faction {
        Some(fid) => &world.factions[fid].stockpile,
        None => &world.characters[from].inventory,
    }, content));
    let mine = &world.characters[cid].faction;
    // Seraphine thrice meant to fold a sea-silk bird to leave after a theft (session 766): a calling
    // token carried is left in the take's place, and the valley hears of the thief by their mask's name.
    let token = world.characters[cid].inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.calling)).cloned();
    let card = match &token {
        Some(t) => Some(world.guise(&world.characters[cid]).map_or(format!("the thief of the {}", content.item_name(t)), |g| g.name.clone())),
        None => content.creeds.get(mine).filter(|d| d.calling_card).and_then(|_| world.factions.get(mine)).map(|f| format!("{}{}", if f.name.starts_with("The ") { "" } else { "the " }, f.name)),
    };
    let sign = match &token {
        Some(t) => format!("; a {} is left in its place", content.item_name(t)),
        None => card.as_ref().map_or(String::new(), |p| format!("; {p}'s mark is left in its place")),
    };
    if let Some(t) = &token {
        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, t, 1);
        match &victim_faction {
            Some(fid) => bag_add(&mut world.factions.get_mut(fid).unwrap().stockpile, t, 1),
            None => bag_add(&mut world.characters.get_mut(from).unwrap().inventory, t, 1),
        }
    }
    match &victim_faction {
        Some(fid) => {
            let f = world.factions.get_mut(fid).unwrap();
            f.treasury -= coins;
            // What the bells and traps left of the reach: two bells reached for, one rung, left the
            // other both in the thief's pack and in the store (review of Oct 23).
            for (k, v) in items.iter().filter(|(k, _)| *k != COINS) {
                bag_take(&mut f.stockpile, k, *v);
            }
            let forced = match lock(&f.stockpile, content) {
                Some(l) => {
                    bag_take(&mut f.stockpile, &l, 1);
                    format!(", its {} forced", content.item_name(&l))
                }
                // Nobody here kept a padlock (session 559): say what a smith could hang on the store.
                None => content.items.values().filter(|d| d.locks).max_by_key(|d| d.tumblers).map_or(String::new(), |d| format!("; a {} would have held all but the best thieves", d.name)),
            };
            // The robbed are told what would have kept watch, as a pack's owner is told of coffers.
            let dog = match &bells {
                None => content.items.values().filter(|d| d.alarm > 0.0 && d.wear > 0.0).min_by_key(|d| d.value).map_or(String::new(), |d| format!("; a {} chained at the store would have bayed", d.name)),
                Some(_) => String::new(),
            };
            log.push_data(tick, "theft", None, &[], format!("{} has gone missing from {victim_name}{forced}{sign}{dog}.", bag_text_coins(content, items)), json!({"news_for": fid}));
        }
        None => {
            let v = world.characters.get_mut(from).unwrap();
            char_take(v, items);
            let forced = match &coffer {
                Some(k) => {
                    bag_take(&mut v.inventory, k, 1);
                    format!(", their {} forced", content.item_name(k))
                }
                // The robbed are told what would have kept their coins: Tobias and Mordekai lost 18 at a time (session 187).
                None => match content.items.iter().find(|(_, d)| d.coffer).filter(|_| coins > 0) {
                    Some((_, d)) => format!("; a {} carried would have kept the coins", d.name),
                    None => String::new(),
                },
            };
            log.push(tick, "theft", None, &[from], format!("{victim_name} finds {} missing from their pack{forced}{sign}.", bag_text_coins(content, items)));
            if coins >= ROBBED {
                afflict(world, content, from, "robbed", log);
            }
        }
    }
    if let Some(p) = card {
        let text = format!("Word goes round {}: {p} has robbed {victim_name} of {}.", world.place_name(&here), bag_text_coins(content, items));
        world.news.retain(|n| tick < n.tick + 24);
        world.news.push(News { tick, place: Some(here.clone()), text });
    }
    char_give(world.characters.get_mut(cid).unwrap(), items);
    // Old Hesk named every Brotherhood thief at the Wardens' store and nothing came of it
    // (session 328): a dye-snare there bursts on whoever lifts from it, unless they spot it.
    let bag = match &victim_faction {
        Some(fid) => &mut world.factions.get_mut(fid).unwrap().stockpile,
        None => &mut world.characters.get_mut(from).unwrap().inventory,
    };
    if let Some(k) = bag.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.stains)).map(|(k, _)| k.clone()) {
        bag_take(bag, &k, 1);
        if rng.gen_bool(wary) {
            char_give(world.characters.get_mut(cid).unwrap(), &Bag::from([(k.clone(), 1)]));
            log.push(tick, "steal", None, &[cid], format!("{me} quietly takes {} from {victim_name}{disarmed}, spotting and pocketing the {} set there, unseen.", bag_text_coins(content, items), content.item_name(&k)));
        } else if let Some(s) = world.characters[cid].inventory.keys().find(|s| content.items.get(*s).is_some_and(|d| d.scrubs)).cloned() {
            bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &s, 1);
            log.push(tick, "steal", None, &[cid], format!("{me} quietly takes {} from {victim_name}{disarmed}; a {} bursts black over their hands, but their {} washes it off before anyone sees.", bag_text_coins(content, items), content.item_name(&k), content.item_name(&s)));
        } else {
            world.characters.get_mut(cid).unwrap().caught = tick;
            let wronged: Vec<String> = match &victim_faction {
                Some(fid) => world.characters.values().filter(|o| &o.faction == fid).map(|o| o.id.clone()).collect(),
                None => vec![from.to_string()],
            };
            for id in &wronged {
                world.characters.get_mut(id).unwrap().mind.relations.entry(cid.to_string()).or_default().shift(-2);
            }
            let news = json!({"news_for": victim_faction.clone().unwrap_or_default()});
            // Tobias Reed was stained lifting an ingot from Petra (session 430): say what washes it off.
            let soap = content.items.values().find(|d| d.scrubs).map(|d| format!(" (a {} carried would have washed it off)", d.name)).unwrap_or_default();
            log.push_data(tick, "steal", Some(&here), &[cid], format!("{me} takes {} from {victim_name} unseen, but a {} bursts black over their hands: all will know them as a thief for a week!{soap}", bag_text_coins(content, items), content.item_name(&k)), news);
        }
    } else {
        log.push(tick, "steal", None, &[cid], format!("{me} quietly takes {} from {victim_name}{disarmed}, unseen.", bag_text_coins(content, items)));
    }
    // Unseen is not untraceable: whoever investigates here within a week may work it out.
    world.clues.retain(|k| tick < k.tick + CLUE_DAYS * 24);
    if !world.places[&here].lawless {
        world.clues.push(Clue { tick, place: here, thief: cid.to_string(), victim: victim_name, items: items.clone(), poison: false, solved_by: vec![] });
    }
    Ok(())
}

/// The chance lockpicks open one lock: stealing and better picks raise it, a lock's tumblers lower it.
fn pick_odds(c: &Character, content: &Content, tumblers: u32) -> f64 {
    let hand = hand(c, content) + picks(c, content).map_or(0, |p| p.1);
    (0.4 + 0.05 * (hand as f64 - tumblers as f64)).clamp(0.05, 0.95)
}

/// The gaol kept at a place, its home people's first.
pub fn gaol_at<'a>(world: &'a World, content: &'a Content, place: &str) -> Option<(&'a Building, &'a crate::content::BuildingDef)> {
    let home = world.factions.iter().find(|(_, f)| f.home == place).map(|(k, _)| k.as_str());
    let mut gaols: Vec<_> = world.places.get(place)?.buildings.iter().filter(|b| b.faction.is_some())
        .filter_map(|b| content.buildings.get(&b.kind).filter(|d| d.gaol > 0).map(|d| (b, d))).collect();
    gaols.sort_by_key(|(b, _)| b.faction.as_deref() != home);
    gaols.into_iter().next()
}

/// The chance one caught slips away before they can be held.
fn slips_away(c: &Character) -> f64 {
    (0.1 + 0.02 * skill_level(c, "stealth") as f64).min(0.5)
}

/// Where a gaol stands, one caught stealing there is held unless they slip away: the words
/// that end the catch's line. Stealing cost only coins and a name for a week, and the
/// Brotherhood got away with 123 of 127 tries in ten sessions (w1, sessions 463-472).
fn held_or_slipped(world: &mut World, content: &Content, cid: &str, worth: u32, log: &mut Log) -> String {
    let place = world.characters[cid].place.clone();
    if gaol_at(world, content, &place).is_none() {
        return String::new();
    }
    if rand::thread_rng().gen_bool(slips_away(&world.characters[cid])) {
        return ", but slips away before they can be held".into();
    }
    hold(world, content, cid, worth, log)
}

/// Put one here in the gaol: they do nothing but wait (fed) until their time is up or someone
/// frees them. Their own people hear of it, so friends may come with bail or picks. The time
/// and the bail grow with the worth of what they reached for.
pub fn hold(world: &mut World, content: &Content, cid: &str, worth: u32, log: &mut Log) -> String {
    let tick = world.tick;
    let place = world.characters[cid].place.clone();
    if gaol_at(world, content, &place).is_none() {
        return String::new();
    }
    interrupt(world, content, cid, log);
    let (b, d) = gaol_at(world, content, &place).unwrap();
    let hours = (d.gaol + d.gaol_per_coin * worth as u64).min(d.gaol_max.max(d.gaol));
    let (name, bail, until) = (d.name.clone(), d.bail + d.bail_per_coin * worth, tick + hours);
    let keepers = world.factions.get(b.faction.as_deref().unwrap_or_default()).map_or(String::new(), |f| format!(" of {}", f.name));
    let c = world.characters.get_mut(cid).unwrap();
    c.inventory.retain(|k, _| !content.items.get(k).is_some_and(|d| d.files_bars));
    (c.gaoled, c.bail, c.steady) = (until, bail, None);
    c.activity = Some(Activity { action: Action::Rest { hours: hours as u32 }, label: format!("held in the {name} until {}", clock(until)), started: tick, ends: until, why: String::new(), pending: Bag::new(), spent: Bag::new(), practice: None, crew: false, crew_size: 0, mentor: false });
    let (who, fid) = (c.name.clone(), c.faction.clone());
    log.push_data(tick, "gaol", None, &[], format!("Word comes that {who} is held in the {name} at {} until {} (bail {bail} coins).", world.place_name(&place), clock(until)), json!({"news_for": fid}));
    format!(", and is put in the {name}{keepers} until {} (bail {bail} coins)", clock(until))
}

fn unhold(world: &mut World, who: &str) {
    let c = world.characters.get_mut(who).unwrap();
    (c.gaoled, c.activity) = (0, None);
}

/// One held who has been handed a file (baked in a loaf) files through the bars and slips out,
/// known as a gaol-breaker for a week.
pub fn file_out(world: &mut World, content: &Content, who: &str, log: &mut Log) {
    let c = &world.characters[who];
    let Some(k) = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.files_bars)).cloned() else { return };
    let (name, place) = (c.name.clone(), c.place.clone());
    let c = world.characters.get_mut(who).unwrap();
    bag_take(&mut c.inventory, &k, 1);
    c.caught = world.tick;
    unhold(world, who);
    log.push(world.tick, "free", Some(&place), &[who], format!("{name} breaks open a {} smuggled in to them, files through the bars and slips out of the gaol at {}!", content.item_name(&k), world.place_name(&place)));
}

/// The chance a thief spots a trap before reaching in: stealth raises it.
fn spot_odds(c: &Character) -> f64 {
    (0.1 + 0.05 * skill_level(c, "stealth") as f64).min(0.8)
}

/// A trap set in a store, a stash or a pack: it is used up either way, and springs (with its
/// harm) unless the thief spots it, who then takes it.
fn spring(bag: &mut Bag, content: &Content, spot: f64) -> Option<(String, Option<f32>)> {
    let (k, harm) = bag.iter().filter(|(_, n)| **n > 0).find_map(|(k, _)| content.items.get(k).filter(|d| d.trap > 0.0).map(|d| (k.clone(), d.trap)))?;
    bag_take(bag, &k, 1);
    Some((k, (rand::random::<f64>() >= spot).then_some(harm)))
}

/// A thief caught in a trap: hurt (never to death), nothing taken; the robbed learn a thief tried, not who.
fn snared(world: &mut World, content: &Content, cid: &str, trap: &str, harm: f32, victim: &str, told: &[String], log: &mut Log) {
    let tick = world.tick;
    let name = content.item_name(trap);
    let dmg = harm.min(world.characters[cid].health - 5.0).max(0.0);
    log.push(tick, "steal", None, &[cid], format!("{} reaches into {victim} and a {name} snaps shut on them; they flee hurt and empty-handed.", world.char_name(cid)));
    let told: Vec<&str> = told.iter().map(|s| s.as_str()).collect();
    log.push(tick, "theft", None, &told, format!("The {name} in {victim} has sprung on someone's hand; blood, but nothing taken."));
    hurt(world, content, cid, dmg, name.as_str(), log);
    let c = &world.characters[cid];
    if content.items[trap].curses && c.alive && world.has_needs(c) && c.fever.is_none() && fall_ill(world, content, cid, log) {
        log.push(tick, "fever", None, &[cid], format!("The curse of the {name} clings to {}: a fever takes them.", world.char_name(cid)));
    }
}

/// A poisoned gift opened: unspotted, it hurts (never to death), may fever, and is spent; the one
/// handed it knows who gave it. Spotted, they keep it shut.
fn opened(world: &mut World, content: &Content, cid: &str, k: &str, harm: f32, from: &str, log: &mut Log) {
    let tick = world.tick;
    let (name, who, me) = (content.item_name(k), world.char_name(from), world.char_name(cid));
    let health = world.characters[cid].health;
    if rand::random::<f64>() < spot_odds(&world.characters[cid]) {
        log.push(tick, "poison", None, &[cid], format!("{me} finds a hidden latch under the lid of the {name} from {who} and keeps it shut."));
        return;
    }
    bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, k, 1);
    log.push(tick, "poison", None, &[cid, from], format!("{me} opens the {name} from {who}; poison springs from the lid into their face."));
    hurt(world, content, cid, harm.min(health - 5.0).max(0.0), name.as_str(), log);
    let c = &world.characters[cid];
    if content.items[k].curses && c.alive && world.has_needs(c) && c.fever.is_none() && fall_ill(world, content, cid, log) {
        log.push(tick, "fever", None, &[cid], format!("The poison of the {name} clings to {me}: a fever takes them."));
    }
}

/// The best tamer's gear carried (a rope halter, a muzzle and lead).
fn halter<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(id, _)| content.items.get_key_value(id.as_str()))
        .filter(|(_, i)| i.tames > 0.0).map(|(id, i)| (id.as_str(), i.tames)).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// A building stands: whose it is trusts each who helped raise it, a people each helper of
/// another people, and every hand's name grows. Of 86 constructions in w1 sessions 780-820, 26
/// went up by one pair of hands, and helpers of another people worked on a handful.
fn thank_hands(chars: &mut BTreeMap<String, Character>, s: &crate::state::Site, hands: &[&str]) {
    for h in hands {
        let Some(their) = chars.get(*h).map(|x| x.faction.clone()) else { continue };
        for o in chars.values_mut().filter(|o| o.alive && o.id != *h) {
            if s.owner.as_deref() == Some(o.id.as_str()) || (s.owner.is_none() && s.faction.as_deref() == Some(o.faction.as_str()) && o.faction != their) {
                o.mind.relations.entry(h.to_string()).or_default().shift(1);
            }
        }
        if let Some(x) = chars.get_mut(*h) {
            x.reputation += 1;
        }
    }
}

/// The land's catch here a trap left on the ground draws from: the food its first skill gathers.
fn trap_catch(content: &Content, place: &crate::state::Place, d: &crate::content::ItemDef) -> Option<usize> {
    let skill = d.skills.first()?;
    place.resources.iter().position(|r| r.building.is_none() && &r.def.skill == skill && r.def.stock >= 1.0 && content.items.get(&r.def.item).is_some_and(|i| i.kind.contains("food")))
}

/// Dawn at the traps: each left on the ground draws its catch from the land beside it. Fishers
/// sat out whole days at a weir; a trap fishes while they sleep, and anyone may empty it.
pub fn fill_traps(world: &mut World, content: &Content, log: &mut Log) {
    for (pid, p) in world.places.iter_mut() {
        let traps: Vec<(String, u32)> = p.ground.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.fills > 0)).map(|(k, n)| (k.clone(), *n)).collect();
        let mut caught = Bag::new();
        for (k, n) in traps {
            let Some(i) = trap_catch(content, p, &content.items[&k]) else { continue };
            let r = &mut p.resources[i];
            let got = (content.items[&k].fills * n).min(r.def.stock.floor() as u32);
            r.def.stock -= got as f32;
            bag_add(&mut caught, &r.def.item, got);
        }
        for (k, v) in caught.iter().filter(|(_, v)| **v > 0) {
            bag_add(&mut p.ground, k, *v);
        }
        if caught.values().any(|v| *v > 0) {
            log.push(world.tick, "gathered", Some(pid), &[], format!("The traps left at {} hold {} at dawn.", p.name, content.bag_text(&caught)));
        }
    }
}

/// The bait in one's pack a beast takes: its own first, then the others it takes.
pub fn bait_of<'a>(c: &Character, t: &'a crate::content::TameDef) -> Option<&'a Bag> {
    std::iter::once(&t.bait).chain(&t.or).find(|b| char_has(c, b))
}

/// Even odds four levels of husbandry above what a beast asks, more with tamer's gear; never sure,
/// never hopeless. Old Dirty Bastard, out for a bear, tried 'craft tame_bear' (session 637).
pub fn tame_odds(c: &Character, content: &Content, need: u32) -> f64 {
    let gear = halter(c, content).map_or(0.0, |h| h.1 as f64);
    ((0.26 + 0.06 * skill_level(c, "husbandry") as f64 - 0.06 * need as f64).clamp(0.05, 0.9) + gear).min(0.95)
}

/// Win a wild beast over with bait. It becomes one's minion, if one's people have room for
/// it, or livestock led home in one's pack; failing, it takes the bait and mauls the tamer
/// (never to death).
fn tame(world: &mut World, content: &Content, cid: &str, target: &str, log: &mut Log) -> Result<(), String> {
    let (tick, c) = (world.tick, world.characters[cid].clone());
    let id: u64 = target.strip_prefix("creature:").and_then(|s| s.parse().ok()).ok_or("name the beast by its #id")?;
    let m = world.creatures.iter().find(|m| m.id == id && m.place == c.place && m.faction.is_none() && m.heading.is_none()).cloned().ok_or("there is no such wild beast here")?;
    let w = content.wild.get(&m.kind).ok_or("there is no such wild beast here")?.clone();
    let t = w.tame.clone().ok_or(format!("a {} cannot be tamed", w.name))?;
    let stock = content.items.get(&t.into).filter(|d| d.herd.is_some());
    if stock.is_none() && world.minion_room(&c.faction, content) == 0 {
        return Err(format!("your people have no room for a tamed beast; {}", why_no_room(world, content, &c.faction, Some(&c.species))));
    }
    let bait = bait_of(&c, &t).ok_or(format!("taming a {} takes {} as bait", w.name, t.bait_text(content)))?.clone();
    let me = world.characters.get_mut(cid).unwrap();
    char_take(me, &bait);
    // A hard beast teaches more: at 2 a try, a drake's even odds took 180 tries and 1,080 raw meat.
    practice(tick, me, "husbandry", 2.0 + t.skill as f32);
    wear(world, content, cid, Some("tame"), log);
    if rand::random::<f64>() < tame_odds(&c, content, t.skill) {
        world.creatures.retain(|x| x.id != id);
        if let Some(d) = stock {
            char_give(world.characters.get_mut(cid).unwrap(), &Bag::from([(t.into.clone(), 1)]));
            log.push(tick, "tame", Some(&c.place), &[cid], format!("{} wins the {} #{id} over with {}: they lead it on a rope now, a {} for {}'s pens.", c.name, w.name, content.bag_text(&bait), d.name, world.factions.get(&c.faction).map_or(String::new(), |f| f.name.clone())));
            return Ok(());
        }
        world.creatures.push(Creature { owner: Some(cid.to_string()), health: m.health, ..Creature::new(id, &t.into, Some(&c.faction), &c.place) });
        let into = world.creature_kinds.get(&t.into).map_or(t.into.clone(), |k| k.name.clone());
        log.push(tick, "tame", Some(&c.place), &[cid], format!("{} wins the {} #{id} over with {}: it follows them now, a {into} of {}.", c.name, w.name, content.bag_text(&bait), world.factions.get(&c.faction).map_or(String::new(), |f| f.name.clone())));
    } else {
        let dmg = (w.strength as f32 * 1.5).min(c.health - 5.0).max(0.0);
        log.push(tick, "tame", Some(&c.place), &[cid], format!("{} tries to tame the {} #{id}; it takes the bait and turns on them.", c.name, w.name));
        hurt(world, content, cid, dmg, &w.name, log);
    }
    Ok(())
}

/// A home here named as "#584" or "house #584" (an id reads as "creature:584" by then), that someone owns.
fn home_target(world: &World, content: &Content, here: &str, from: &str) -> Option<u64> {
    let id: u64 = from.rsplit(|ch: char| !ch.is_ascii_digit()).next()?.parse().ok()?;
    world.places[here].buildings.iter().find(|b| b.id == id && b.owner.is_some() && content.buildings.get(&b.kind).is_some_and(|d| d.stash > 0)).map(|b| b.id)
}

/// Break into a home with lockpicks and take from its stash.
fn burgle(world: &mut World, content: &Content, cid: &str, home: u64, reach: &Bag, log: &mut Log) -> Result<(), String> {
    bag_parse_check(content, reach)?;
    let (tick, c) = (world.tick, world.characters[cid].clone());
    let here = c.place.clone();
    let h = world.places[&here].buildings.iter().find(|b| b.id == home).cloned().unwrap();
    let owner = h.owner.clone().unwrap();
    let victim = format!("{}'s home", world.char_name(&owner));
    if owner == cid {
        return Err("it is your own home: put things away or take them out instead".into());
    }
    // A hideout hides its people's homes as it hides their store (Oct 29 2026: outsiders burgled them by #id).
    if world.characters.get(&owner).is_some_and(|o| o.faction != c.faction && world.hideout(&o.faction, &here)) {
        return Err(format!("you find no home #{home} here"));
    }
    let Some((k, n)) = picks(&c, content) else {
        return Err(format!("{victim} is locked; only lockpicks open it"));
    };
    // A home is dark from outside: one finds out what is in it only by breaking in. Marta Voss reached
    // into Tobias Reed's home 6 times for an account book it never held, each time told only "none" (session 438).
    let open = exposed(&h.stash, content);
    let items: Bag = reach.iter().map(|(k, v)| (k.clone(), (*v).min(open.get(k).copied().unwrap_or(0)))).filter(|(_, v)| *v > 0).collect();
    let coins = items.get(COINS).copied().unwrap_or(0);
    let count: u32 = items.iter().filter(|(k, _)| *k != COINS).map(|(_, v)| v).sum();
    let (most, purse) = haul(&c, content, n);
    if count > most || coins > purse {
        return Err(format!("you can slip away with up to {most} items or {purse} coins"));
    }
    practice(tick, world.characters.get_mut(cid).unwrap(), "stealing", 2.0);
    world.characters.get_mut(cid).unwrap().stole = tick;
    // Its door's lock, and a padlock inside if one is kept there.
    let inner = lock(&h.stash, content);
    if rand::random::<f64>() >= pick_odds(&c, content, 0) || inner.is_some_and(|l| rand::random::<f64>() >= pick_odds(&c, content, tumblers(content, &l))) {
        log.push(tick, "steal", None, &[cid], format!("{} works at the lock on {victim}, but it holds.", c.name));
        return Ok(());
    }
    let b = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|b| b.id == home).unwrap();
    let bells = alarm(&b.stash, content);
    if let Some((k, _)) = &bells {
        spend_alarm(&mut b.stash, k, content);
    }
    let disarmed = match spring(&mut b.stash, content, spot_odds(&c)) {
        Some((k, None)) => {
            char_give(world.characters.get_mut(cid).unwrap(), &Bag::from([(k.clone(), 1)]));
            format!(", spotting and taking the {} set there", content.item_name(&k))
        }
        Some((k, Some(harm))) => {
            snared(world, content, cid, &k, harm, &victim, std::slice::from_ref(&owner), log);
            return Ok(());
        }
        None => String::new(),
    };
    let watchers: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep && !sworn(content, &c, &o.faction)).map(|o| o.id.clone()).collect();
    let ring = bells.as_ref().map_or(0.0, |b| b.1);
    let risk = if watchers.is_empty() && ring == 0.0 { 0.0 } else { (0.1 + 0.15 * watchers.len() as f64 + if watchers.contains(&owner) { 0.35 } else { 0.0 } + ring).min(0.9) };
    let risk = risk / hood(world, content, cid, log) / (1 + shows(world, cid)) as f64;
    let mut rng = rand::thread_rng();
    if rng.gen_bool(risk) {
        // Bells with nobody near: the thief only flees.
        if watchers.is_empty() {
            log.push(tick, "theft", None, &[&owner], format!("The {} gives the alarm at {victim}; whoever reached in slips off empty-handed and unseen.", bells.as_ref().map_or(String::new(), |b| content.item_name(&b.0))));
            return Ok(());
        }
        let catcher = if watchers.contains(&owner) { owner.clone() } else { watchers[rng.gen_range(0..watchers.len())].clone() };
        let worth = coins + items.iter().map(|(k, v)| v * content.items.get(k).map_or(0, |d| d.value)).sum::<u32>();
        let t = world.characters.get_mut(cid).unwrap();
        bag_take(&mut t.inventory, &k, 1);
        let pay = worth.min(t.coins);
        (t.coins, t.caught) = (t.coins - pay, tick);
        world.characters.get_mut(&owner).unwrap().coins += pay;
        for id in [&owner, &catcher] {
            if id != cid {
                world.characters.get_mut(id).unwrap().mind.relations.entry(cid.to_string()).or_default().shift(-2);
            }
        }
        let (me, off) = (world.char_name(cid), unmask(world, cid));
        let held = held_or_slipped(world, content, cid, worth, log);
        log.push(tick, "steal", Some(&here), &[cid, &catcher], format!("{} catches {me} breaking into {victim} for {}{off} and takes the {} off them; they pay {pay} coins for it, and all will know them as a thief for a week{held}!", world.char_name(&catcher), bag_text_coins(content, &items), content.item_name(&k)));
        return Ok(());
    }
    let stash = &exposed(&world.places[&here].buildings.iter().find(|b| b.id == home).unwrap().stash, content);
    let items = still_held(&items, stash);
    if items.is_empty() {
        let inside = if stash.is_empty() { "nothing".to_string() } else { bag_text_coins(content, stash) };
        log.push(tick, "theft", None, &[&owner], format!("{} finds the lock on their home picked, though nothing is gone.", world.char_name(&owner)));
        log.push(tick, "steal", None, &[cid], format!("{} slips into {victim}{disarmed} unseen, looking for {}, but finds none; inside lie {inside}.", c.name, bag_text_coins(content, reach)));
        return Ok(());
    }
    let b = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|b| b.id == home).unwrap();
    for (k, v) in &items {
        bag_take(&mut b.stash, k, *v);
    }
    char_give(world.characters.get_mut(cid).unwrap(), &items);
    log.push(tick, "theft", None, &[&owner], format!("{} finds {} missing from their home, its lock picked.", world.char_name(&owner), bag_text_coins(content, &items)));
    if items.get(COINS).is_some_and(|n| *n >= ROBBED) {
        afflict(world, content, &owner, "robbed", log);
    }
    log.push(tick, "steal", None, &[cid], format!("{} quietly takes {} from {victim}{disarmed}, unseen.", c.name, bag_text_coins(content, &items)));
    world.clues.retain(|k| tick < k.tick + CLUE_DAYS * 24);
    if !world.places[&here].lawless {
        world.clues.push(Clue { tick, place: here, thief: cid.to_string(), victim, items, poison: false, solved_by: vec![] });
    }
    Ok(())
}

/// How long no wild dead rise where a requiem laid them.
const HALLOWED_HOURS: u64 = 7 * 24;

/// A rite's work on those at the caster's place.
fn rite_done(world: &mut World, content: &Content, cid: &str, rite: &crate::content::RiteDef, log: &mut Log) {
    let (tick, c) = (world.tick, world.characters[cid].clone());
    let mut told = vec![];
    let (power, of) = if c.species == "undead" { ("dread", "of the dead") } else { ("holy", "of the faithful") };
    if rite.empower > 0 {
        let mut n = 0;
        for m in world.creatures.iter_mut().filter(|m| m.place == c.place && m.heading.is_none() && m.faction.as_deref() == Some(&c.faction)) {
            (m.empower, m.empowered_until, n) = (rite.empower, tick + rite.hours, n + 1);
        }
        told.push(format!("{n} of their minions here swell with {power} power"));
    }
    // Viihdyttäjä Aki (performing 60), Velora (45) and Hester (40) had nothing past the cradle-song (35).
    if rite.hearten > 0 {
        let mut names = vec![];
        for o in world.characters.values_mut().filter(|o| o.alive && !o.asleep && o.place == c.place && o.faction == c.faction) {
            o.heartened = Some((tick + rite.hours, rite.hearten));
            names.push(o.name.clone());
        }
        told.push(format!("{} take heart: {:+} to hit and on every blow for {}h", names.join(", "), rite.hearten, rite.hours));
    }
    if rite.mend > 0.0 {
        for o in world.characters.values_mut().filter(|o| o.alive && o.place == c.place && o.faction == c.faction) {
            o.health = (o.health + rite.mend).min(100.0);
        }
        for m in world.creatures.iter_mut().filter(|m| m.place == c.place && m.faction.as_deref() == Some(&c.faction)) {
            m.health = 30.0;
        }
        told.push("their people's wounds and broken bones knit".into());
    }
    if rite.curse {
        let foes: Vec<String> = world.characters.values().filter(|o| o.alive && o.place == c.place && world.is_hostile(&o.faction, &c.faction) && world.has_needs(o) && o.fever.is_none()).map(|o| o.id.clone()).collect();
        let sick: Vec<&String> = foes.iter().filter(|id| fall_ill(world, content, id, log)).collect();
        let sick: Vec<String> = sick.iter().map(|id| world.char_name(id)).collect();
        told.push(if sick.is_empty() { "the curse finds no one to sicken".into() } else { format!("{} burn with a sudden fever", sick.join(", ")) });
    }
    // A minstrel's lullaby, the singer's own carouse: a thief's partner sings while the thief works.
    if rite.lull > 0 {
        let (mut heard, mut deaf) = (vec![], vec![]);
        for o in present(world, cid).iter().filter(|o| !o.asleep && o.gaoled <= world.tick) {
            match o.inventory.iter().find(|(k, n)| !rite.unheard && **n > 0 && content.items.get(*k).is_some_and(|d| d.stops_ears)) {
                Some((k, _)) => deaf.push((o.id.clone(), k.clone())),
                None => heard.push(o.id.clone()),
            }
        }
        for (g, k) in &deaf {
            bag_take(&mut world.characters.get_mut(g).unwrap().inventory, k, 1);
        }
        if !deaf.is_empty() {
            told.push(format!("{} hear nothing through wax in their ears", deaf.iter().map(|(g, _)| world.char_name(g)).collect::<Vec<_>>().join(", ")));
        }
        for g in &heard {
            complete(world, content, g, log);
            start(world, g, Action::Rest { hours: rite.lull as u32 }, "asleep".into(), rite.lull, "", Bag::new());
            world.characters.get_mut(g).unwrap().asleep = true;
        }
        let names: Vec<String> = heard.iter().map(|g| world.char_name(g)).collect();
        told.push(if names.is_empty() { "no one is awake to hear it".into() } else { format!("{} drift off to sleep for {}h", names.join(", "), rite.lull) });
    }
    // Malachias and Ysolde meant to put bones beyond Mordekai's summons, and only fought his skeletons and lost (session 373).
    // The wild dead too, none stronger than the singer's devotion nor a lord keeping its relic, and
    // no more rise here for a week: five travellers fell to them on the roads in session 865.
    if rite.lay > 0 {
        let lvl = skill_level(&c, "devotion") as i32;
        let mut dead: Vec<(i32, u64, u32)> = world.creatures.iter()
            .filter(|m| m.place == c.place && m.heading.is_none())
            .filter_map(|m| match &m.faction {
                Some(f) if *f != c.faction => world.creature_kinds.get(&m.kind).filter(|k| k.undead).map(|k| (k.strength, m.id, 0)),
                None => content.wild.get(&m.kind).filter(|d| d.species == "undead" && !d.keeps && d.seeks.is_none() && d.strength <= lvl).map(|d| (d.strength, m.id, d.loot.get("bones").copied().unwrap_or(1).max(1))),
                _ => None,
            })
            .collect();
        dead.sort();
        dead.truncate(rite.lay as usize);
        for (_, id, bones) in &dead {
            if *bones > 0 {
                bag_add(&mut world.places.get_mut(&c.place).unwrap().ground, "bones", *bones);
            }
            crate::creatures::fall(world, *id);
        }
        if dead.iter().any(|d| d.2 > 0) {
            world.places.get_mut(&c.place).unwrap().hallowed = tick + HALLOWED_HOURS;
        }
        told.push(if dead.is_empty() { format!("no dead here are weak enough to lay (other peoples' undead minions, or wild dead of strength up to your devotion {lvl})") } else { format!("{} of the dead crumble where they stand, their bones left on the ground for burial{}", dead.len(), if dead.iter().any(|d| d.2 > 0) { "; no wild dead rise here for 7 days" } else { "" }) });
    }
    // A hunter's bait, or a schemer's: wolves and trolls brought onto a rival's walls.
    if rite.lure > 0 {
        let mut near: Vec<(u64, u64)> = world.creatures.iter()
            .filter(|m| m.faction.is_none() && m.heading.is_none() && m.place != c.place && content.wild.get(&m.kind).is_some_and(|d| d.carrion))
            .filter_map(|m| world.route(&m.place, &c.place, "").filter(|(h, _)| *h <= rite.lure).map(|(h, _)| (h, m.id)))
            .collect();
        near.sort();
        near.truncate(2);
        let mut names = vec![];
        for (h, id) in &near {
            let m = world.creatures.iter_mut().find(|m| m.id == *id).unwrap();
            (m.heading, m.busy_until) = (Some(c.place.clone()), tick + h.max(&1));
            names.push(content.wild[&m.kind].name.clone());
        }
        told.push(match near.last() {
            Some((h, _)) => format!("{} catch the reek and will be here within {}h", names.join(" and "), h.max(&1)),
            None => format!("no carrion-eating beast within {}h of road catches the reek", rite.lure),
        });
    }
    // Lady Severine means to choke the living by holding the fields their grain comes from (session
    // 589), and nothing could spoil a crop; the Brotherhood and Vel sat on 470 grave-rot powder.
    if rite.blight > 0.0 {
        let mut lost = Bag::new();
        for r in world.places.get_mut(&c.place).unwrap().resources.iter_mut().filter(|r| r.def.skill == "farming") {
            let n = (r.def.stock * rite.blight).floor();
            r.def.stock -= n;
            *lost.entry(r.def.item.clone()).or_default() += n as u32;
        }
        lost.retain(|_, n| *n > 0);
        told.push(if lost.is_empty() { "no crop stands here to blight".into() } else { format!("{} blacken and rot where they stand in the fields", content.bag_text(&lost)) });
    }
    // A master beekeeper's swarm clears a store's watchers or a rival's crafters for a while: Jaquki
    // (66), Aki (62) and Brenna (52) had no beekeeping past tier 40, and Vel sat on 206 hive frames.
    if rite.sting > 0.0 {
        use rand::seq::SliceRandom;
        let mut rng = rand::thread_rng();
        let (mut fled, mut veiled) = (vec![], vec![]);
        let hit: Vec<(String, bool)> = present(world, cid).iter()
            .filter(|o| !o.asleep && o.faction != c.faction && o.species != "undead" && o.gaoled <= tick && o.fettered.as_ref().is_none_or(|f| f.0 <= tick))
            .filter(|o| !o.activity.as_ref().is_some_and(|a| a.label == crate::combat::SENSELESS_LABEL))
            .map(|o| (o.id.clone(), o.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.veils))))
            .collect();
        for (o, veil) in hit {
            if veil {
                veiled.push(world.char_name(&o));
                continue;
            }
            let to = world.neighbors(&c.place, &o).choose(&mut rng).map(|p| (p.clone(), world.place_name(p)));
            let p = world.characters.get_mut(&o).unwrap();
            p.health = (p.health - rite.sting).max(1.0);
            if let Some((to, name)) = to {
                // Cut off as a fight cuts work off: dropped, a craft's spent inputs and a gather's held units were lost (Oct 29 2026).
                interrupt(world, content, &o, log);
                let p = world.characters.get_mut(&o).unwrap();
                (p.place, p.activity) = (to, None);
                fled.push(format!("{} to {name}", p.name));
            }
        }
        if !veiled.is_empty() {
            told.push(format!("{} stand unstung in their veils", veiled.join(", ")));
        }
        told.push(if fled.is_empty() { "no one is there to sting".into() } else { format!("stung, {} run", fled.join(", ")) });
    }
    // Ted the slave, undead and devout, wished the dead could lend their hands to shelter freely
    // (session 847), while 33 of Ashford's 37 buildings stood at 0% with no builder among its two.
    if rite.renew > 0.0 {
        let mut n = 0;
        for b in world.places.get_mut(&c.place).unwrap().buildings.iter_mut().filter(|b| b.condition < 100.0) {
            (b.condition, b.used, n) = ((b.condition + rite.renew).min(100.0), tick, n + 1);
        }
        told.push(format!("{n} buildings here are mended {:.0} points by willing dead hands, unpaid", rite.renew));
    }
    // Will the Farmer stood at farming 55, past every farming recipe (45), while a blight could rot a
    // field and nothing could bring it back, and the Library's Athenaeum stood with its wheat bare (session 886).
    if rite.quicken > 0.0 {
        let mut grown = Bag::new();
        for r in world.places.get_mut(&c.place).unwrap().resources.iter_mut().filter(|r| r.def.skill == "farming") {
            let n = rite.quicken.min(r.def.max - r.def.stock).max(0.0).floor();
            *grown.entry(r.def.item.clone()).or_default() += n as u32;
            r.def.stock += n;
        }
        grown.retain(|_, n| *n > 0);
        told.push(format!("{} spring up green in the fields", content.bag_text(&grown)));
    }
    let what = if rite.quicken > 0.0 { "quickens the furrows".to_string() } else if rite.renew > 0.0 { "lends the hands of the dead".to_string() } else if rite.hearten > 0 { "sings a battle hymn".to_string() } else if rite.blight > 0.0 { "sows a blight".to_string() } else if rite.sting > 0.0 { "looses a war swarm".to_string() } else if rite.lure > 0 { "spreads a carrion reek".to_string() } else if rite.unheard { "kindles a sleeping light".to_string() } else if rite.lull > 0 && !rite.curse { "sings a lullaby".to_string() } else { format!("works a rite {of}") };
    log.push(tick, "rite", Some(&c.place), &[cid], format!("{} {what} at {}: {}.", c.name, world.place_name(&c.place), told.join("; ")));
}

/// Who of `fid` here, awake, trusts `c` enough to take them in.
fn backers(world: &World, c: &Character, fid: &str) -> Vec<String> {
    present(world, &c.id).iter().filter(|o| o.faction == fid && !o.asleep && o.mind.relations.get(&c.id).is_some_and(|r| r.trust >= 3)).map(|o| o.name.clone()).collect()
}

/// Sister Ysolde, undead, lived among Ashford's folk while sworn to Vel
/// (w1, Day 633): one may change sides openly, at the new people's home, if
/// one of them vouches. The old people learn of it and trust the turncoat less.
fn defect(world: &mut World, cid: &str, to: &str, oath: &str, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let f = world.factions.get(to).filter(|f| f.home == c.place && to != c.faction).ok_or("you can join a people only at their home, among them")?;
    let new = f.name.clone();
    if backers(world, &c, to).is_empty() {
        return Err(format!("none of {new} here trusts you enough to take you in (trust 3); win one of them first"));
    }
    let old = c.faction.clone();
    let old_name = world.factions[&old].name.clone();
    // A turncoat keeps the way to the hidden home they left.
    let home = world.factions[&old].home.clone();
    if world.places[&home].hidden {
        world.places.get_mut(&home).unwrap().known.push(cid.to_string());
    }
    // The chest stays at the home they leave, with the people there: released after the change it went to the new one (Oct 29 2026).
    release(world, cid);
    let r = world.characters.get_mut(cid).unwrap();
    (r.faction, r.leader) = (to.to_string(), false);
    if c.leader {
        world.pass_leadership(&old);
    }
    // Minions and buildings keep to the house that raised them.
    for m in world.creatures.iter_mut().filter(|m| m.owner.as_deref() == Some(cid)) {
        m.owner = None;
    }
    for o in world.characters.values_mut().filter(|o| o.faction == old) {
        o.mind.relations.entry(cid.to_string()).or_default().shift(-5);
    }
    let text = format!("{} forswears {old_name} and is taken in by {new}, swearing: \"{}\"", c.name, crate::view::clip(oath.trim(), 160));
    let tick = world.tick;
    log.push(tick, "defect", Some(&c.place), &[cid], text.clone());
    world.news.push(News { tick, place: Some(c.place.clone()), text });
    // The last of a people may go too, and it ends: Sherlock, the last Warden, was told to join
    // others and was refused three times, "nobody to forswear" (lab, Oct 26).
    world.end_if_none_left(&old);
    Ok(())
}

/// Unseen, the victim only falls sick and the death, if it comes, names the
/// poison, not the poisoner; seen, the victim and the onlooker learn who.
/// A sleeping draught puts them to sleep instead.
fn slip_poison(world: &mut World, content: &Content, cid: &str, target: &str, item: &str, log: &mut Log) -> Result<(), String> {
    let c = &world.characters[cid];
    let doses: Vec<&String> = c.inventory.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.harm > 0 || d.sleep > 0 || d.fever || d.loosens > 0)).map(|(k, _)| k).collect();
    let dose = doses.iter().find(|k| k.as_str() == item).or(doses.first()).map(|k| k.to_string()).ok_or("you carry no poison or draught")?;
    if !is_present(world, cid, target) {
        return Err(format!("'{target}' is not here"));
    }
    // The Brotherhood asked for a way to rob the dead, whom no draught touched (session 584).
    let stills = content.items[&dose].stills;
    if stills == world.has_needs(&world.characters[target]) {
        return Err(if stills { format!("only the dead lie still for a {}; drug the living with a draught", content.item_name(&dose)) } else { format!("{} is undead and eats nothing: there is no food to slip it into; a corpse-candle lit before them stills the dead", world.characters[target].name) });
    }
    let them = &world.characters[target];
    if sworn(content, c, &them.faction) {
        return Err("your people's creed forbids poisoning or drugging a brother; dose an outsider".into());
    }
    if them.asleep {
        return Err(format!("{} is asleep and eats nothing now: rob or bind them instead of wasting a dose", them.name));
    }
    let (tick, me, here) = (world.tick, c.name.clone(), c.place.clone());
    let (what, harm, sleep) = (content.items[&dose].name.clone(), content.items[&dose].harm, content.items[&dose].sleep);
    bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &dose, 1);
    // A practised poisoner works a dose in deftly and makes it bite harder.
    let skill = 1.0 + 0.05 * skill_level(&world.characters[cid], "poisoning") as f64;
    practice(tick, world.characters.get_mut(cid).unwrap(), "poisoning", 2.0);
    let harm = (harm as f64 * skill).round() as i32;
    let victim = world.characters[target].name.clone();
    let watchers: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep && o.id != target).map(|o| o.id.clone()).collect();
    let risk = (0.1 * watchers.len() as f64).min(0.6) / hood(world, content, cid, log) / skill;
    let mut rng = rand::thread_rng();
    if !watchers.is_empty() && rng.gen_bool(risk) {
        let catcher = watchers[rng.gen_range(0..watchers.len())].clone();
        let off = unmask(world, cid);
        log.push(tick, "poison", Some(&here), &[cid, &catcher], format!("{} catches {me} slipping {what} into {victim}'s food{off}!", world.char_name(&catcher)));
        for id in [target, catcher.as_str()] {
            world.characters.get_mut(id).unwrap().mind.relations.entry(cid.to_string()).or_default().shift(-3);
        }
        return Ok(());
    }
    // Unseen, it leaves dregs in the food that an assay case can read within a week.
    world.clues.retain(|k| tick < k.tick + CLUE_DAYS * 24);
    if !world.places[&here].lawless {
        world.clues.push(Clue { tick, place: here.clone(), thief: cid.to_string(), victim: victim.clone(), items: Bag::from([(dose.clone(), 1)]), poison: true, solved_by: vec![] });
    }
    // The victim tastes it and knows someone tried; the poisoner learns the dose was wasted.
    if let Some(w) = world.characters[target].inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.wards_poison)).cloned().filter(|_| !stills) {
        bag_take(&mut world.characters.get_mut(target).unwrap().inventory, &w, 1);
        log.push(tick, "poison", Some(&here), &[target], format!("{victim}'s food tastes bitter, but their {} turns whatever was in it.", content.item_name(&w)));
        log.push(tick, "poison", None, &[cid], format!("{me} slips {what} into {victim}'s food, unseen, but their {} turns it.", content.item_name(&w)));
        return Ok(());
    }
    if !stills && virtue_of(content, &world.characters[target]).is_some_and(|v| v.clear_head) {
        log.push(tick, "poison", Some(&here), &[target], format!("{victim}'s food tastes wrong, and their clear head sets it aside."));
        log.push(tick, "poison", None, &[cid], format!("{me} slips {what} into {victim}'s food, unseen, but they taste it and set it aside."));
        return Ok(());
    }
    if sleep > 0 {
        // Work in hand wraps up as at nightfall; they wake when the sleep ends.
        complete(world, content, target, log);
        start(world, target, Action::Rest { hours: sleep as u32 }, "asleep".into(), sleep, "", Bag::new());
        world.characters.get_mut(target).unwrap().asleep = true;
        if stills {
            log.push(tick, "poison", Some(&here), &[target], format!("A corpse-candle's light falls on {victim}, and they lie down still as in their grave."));
            log.push(tick, "poison", None, &[cid], format!("{me} lights {what} before {victim}, unseen; they will lie still {sleep}h: rob or bind them now."));
            return Ok(());
        }
        log.push(tick, "poison", Some(&here), &[target], format!("{victim} grows drowsy after eating and falls fast asleep."));
        log.push(tick, "poison", None, &[cid], format!("{me} slips {what} into {victim}'s food, unseen; they will sleep {sleep}h."));
        return Ok(());
    }
    let loosens = content.items[&dose].loosens;
    if loosens > 0 {
        world.characters.get_mut(target).unwrap().loose_until = tick + loosens;
        log.push(tick, "poison", Some(&here), &[target], format!("{victim} grows merry and talkative after drinking."));
        log.push(tick, "poison", None, &[cid], format!("{me} slips {what} into {victim}'s cup, unseen; for {loosens}h their tongue runs loose: pry into them now."));
        return Ok(());
    }
    if content.items[&dose].fever {
        log.push(tick, "poison", None, &[cid], format!("{me} slips {what} into {victim}'s food, unseen."));
        let t = &world.characters[target];
        if world.has_needs(t) && t.fever.is_none() && fall_ill(world, content, target, log) {
            log.push(tick, "fever", Some(&here), &[target], format!("{victim} turns hot and shivering after eating: a fever takes hold."));
        }
        return Ok(());
    }
    // Orren took three doses in three hours and blamed the honeycomb, crafting on till he died (session 570).
    let mut wards: Vec<&str> = content.items.values().filter(|d| d.wards_poison).map(|d| d.name.as_str()).collect();
    wards.sort();
    log.push(tick, "poison", None, &[target], format!("{victim} turns pale and sick after eating: someone here slipped poison into it (-{harm} health), and more may follow while they stay: leave this place, or carry {} to turn the next dose.", wards.join(" or ")));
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

/// Credit elapsed work once before completing or discarding an activity.
pub fn finish_practice(tick: u64, c: &mut Character) {
    let Some(act) = c.activity.as_mut() else { return };
    let Some(skill) = act.practice.take() else { return };
    let hours = act.ends.min(tick) - act.started;
    let learn = learning(act.crew_size.max(act.crew as u32), act.mentor);
    if hours > 0 {
        practice(tick, c, &skill, hours as f32 * learn);
    }
}

/// The toll an outsider pays, from their purse as far as it goes, on coming into a people's home
/// that set one, and how their arrival says so (chat note 61.1).
fn pay_toll(world: &mut World, cid: &str, to: &str) -> String {
    let mine = world.characters[cid].faction.clone();
    let free: Vec<String> = world.factions.keys().filter(|h| world.free_trade(&mine, h)).cloned().collect();
    let c = world.characters.get_mut(cid).unwrap();
    let Some(f) = world.factions.iter_mut().find(|(id, f)| f.home == to && f.toll > 0 && **id != c.faction && !free.contains(id)).map(|(_, f)| f) else {
        return String::new();
    };
    let paid = f.toll.min(c.coins);
    c.coins -= paid;
    f.treasury += paid;
    if paid == f.toll { format!(" and pays the {} their toll of {paid} coins", f.name) } else { format!(" and pays the {} {paid} of their {}-coin toll, all they carry", f.name, f.toll) }
}

/// Finish an activity whose time is up.
pub fn complete(world: &mut World, content: &Content, cid: &str, log: &mut Log) {
    let tick = world.tick;
    let Some(c) = world.characters.get_mut(cid) else { return };
    finish_practice(tick, c);
    let Some(act) = c.activity.take() else { return };
    let name = world.characters[cid].name.clone();
    let here = world.characters[cid].place.clone();
    match &act.action {
        Action::Move { to } => {
            world.characters.get_mut(cid).unwrap().place = to.clone();
            let toll = pay_toll(world, cid, to);
            log.push(tick, "arrive", Some(to), &[cid], format!("{name} arrives at {}{toll}.", world.place_name(to)));
        }
        Action::Gather { item, at, .. } => {
            // Gathering cut short yields a share; the rest stays in the ground.
            let planned = act.pending.get(item).copied().unwrap_or(0);
            let share = (act.ends.min(tick) - act.started) as f32 / (act.ends - act.started).max(1) as f32;
            let got = ((planned as f32 * share).round() as u32).min(planned);
            if let Some(r) = world.places.get_mut(&here).and_then(|p| p.resources.iter_mut().find(|r| &r.def.item == item && r.building == *at)) {
                r.def.stock += (planned - got) as f32;
            }
            // Who draws water drinks their fill first: Cerys drew water "to drink" at thirst 43 six
            // times in session 213, then poured it out unwanted, her thirst no lower.
            let mut drunk = 0;
            if let Some(d) = content.items.get(item).filter(|d| d.drawn && d.thirst > 0 && world.has_needs(&world.characters[cid])) {
                let c = world.characters.get_mut(cid).unwrap();
                drunk = ((c.thirst / d.thirst as f32).ceil() as u32).min(got);
                c.thirst = (c.thirst - (drunk * d.thirst as u32) as f32).max(0.0);
            }
            let got = got - drunk;
            // What the pack cannot hold goes to the gatherer's people's store.
            let kept = got.min(pack_room_for(content, &world.characters[cid], item));
            let faction = world.characters[cid].faction.clone();
            let sent = match world.factions.get_mut(&faction) {
                Some(f) if kept < got => {
                    bag_add(&mut f.stockpile, item, got - kept);
                    format!("; {} go to {}'s store", got - kept, f.name)
                }
                _ => String::new(),
            };
            bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, item, if sent.is_empty() { got } else { kept });
            // A master's eye turns up what others pass by.
            let hours = act.ends.min(tick) - act.started;
            let skill = world.places[&here].resources.iter().find(|r| &r.def.item == item && r.building == *at).map(|r| r.def.skill.clone()).unwrap_or_default();
            let mut rng = rand::thread_rng();
            let found: Vec<String> = finds(content, &world.characters[cid], item, &skill).filter(|(_, p)| rng.gen_bool((1.0 - (1.0 - *p as f64).powi(hours as i32)).clamp(0.0, 1.0))).map(|(k, _)| k.clone()).collect();
            let c = world.characters.get_mut(cid).unwrap();
            for k in &found {
                bag_add(&mut c.inventory, k, 1);
            }
            let found = if found.is_empty() { String::new() } else { format!(", and turns up {}", found.iter().map(|k| format!("a {}", content.item_name(k))).collect::<Vec<_>>().join(" and ")) };
            let drank = if drunk > 0 { " drinks their fill and" } else { "" };
            let beside = if act.crew { " beside others at the same work" } else { "" };
            log.push(tick, "gathered", Some(&here), &[cid], format!("{name}{drank} gathers {got} {}{beside}{sent}{found}.", content.item_name(item)));
        }
        Action::Craft { recipe, times } => {
            // Crafting cut short (e.g. by nightfall) makes only the finished batches; the rest's inputs come back.
            let share = (act.ends.min(tick) - act.started) as f32 / (act.ends - act.started).max(1) as f32;
            let done = ((*times as f32 * share + 0.01).floor() as u32).min(*times);
            let spent = &act.spent;
            let c = world.characters.get_mut(cid).unwrap();
            char_give(c, &spent.iter().map(|(k, v)| (k.clone(), v / times * (times - done))).collect());
            if done > 0 {
                world.made.insert(recipe.clone(), tick);
            }
            if let Some(kind) = content.recipes.get(recipe).and_then(|r| r.creature.as_ref()) {
                let faction = world.characters[cid].faction.clone();
                for _ in 0..done {
                    let id = world.new_id();
                    world.creatures.push(Creature { owner: Some(cid.to_string()), ..Creature::new(id, kind, Some(&faction), &here) });
                }
                let how = if spent.contains_key(COINS) { "hires" } else { "raises" };
                log.push(tick, "raised", Some(&here), &[cid], format!("{name} {how} {done} {kind}(s); they take orders from {name}."));
            } else if let Some(rite) = content.recipes.get(recipe).and_then(|r| r.rite.as_ref()).filter(|_| done > 0) {
                rite_done(world, content, cid, rite, log);

            } else if content.recipes.get(recipe).is_some_and(|r| r.feast) {
                if done > 0 {
                    let guests: Vec<String> = present(world, cid).iter().map(|o| o.id.clone()).collect();
                    for g in &guests {
                        let o = world.characters.get_mut(g).unwrap();
                        (o.hunger, o.thirst) = (0.0, 0.0);
                        crate::sim::boon(o, &content.recipes[recipe].boons);
                        let r = o.mind.relations.entry(cid.to_string()).or_default();
                        r.shift(2 * done as i32);
                    }
                    // A revel with a door: the guests pay to come in, twice over in a great hall
                    // (the Brotherhood's quarterly festival, proposed in session 749).
                    let door = (content.recipes[recipe].admission as f64 * sway(world, content, &here)).round() as u32;
                    let mut took = 0;
                    for g in guests.iter().filter(|_| door > 0) {
                        let o = world.characters.get_mut(g).unwrap();
                        let paid = o.coins.min(door);
                        o.coins -= paid;
                        took += paid;
                    }
                    world.characters.get_mut(cid).unwrap().coins += took;
                    let names: Vec<String> = guests.iter().map(|g| world.char_name(g)).collect();
                    let mut who = if names.is_empty() { "no one comes to eat it".into() } else { format!("{} eat and drink their fill and think better of {name}", names.join(", ")) };
                    if took > 0 {
                        who += &format!(", paying {took} coins at the door");
                    }
                    // A carouse: the guests brawl in good fun, grow closer, and sleep off the drink
                    // while a sober host does as they please. The Brotherhood asked for it in session 237.
                    let drunk = content.recipes[recipe].drunk;
                    if drunk > 0 && !guests.is_empty() {
                        // The gaol's rest is kept: a carouse or lullaby once ended it (Oct 29 2026).
                        for g in &guests {
                            if world.characters[g].gaoled > tick {
                                continue;
                            }
                            complete(world, content, g, log);
                            start(world, g, Action::Rest { hours: drunk as u32 }, "asleep".into(), drunk, "", Bag::new());
                            let o = world.characters.get_mut(g).unwrap();
                            (o.asleep, o.health) = (true, (o.health - 5.0).max(1.0));
                            for h in guests.iter().filter(|h| *h != g) {
                                let r = o.mind.relations.entry(h.clone()).or_default();
                                r.shift(1);
                            }
                        }
                        who += &format!("; they drink deep, brawl in good fun and fall asleep drunk for {drunk}h");
                    }
                    // A masque pours the smugglers' doctored arrack: 149 stood idle in the Brotherhood's store (session 784).
                    let loosens = content.recipes[recipe].loosens;
                    if loosens > 0 && !guests.is_empty() {
                        for g in &guests {
                            world.characters.get_mut(g).unwrap().loose_until = tick + loosens;
                        }
                        who += &format!(", and their tongues run loose {loosens}h");
                    }
                    let ids: Vec<&str> = std::iter::once(cid).chain(guests.iter().map(|g| g.as_str())).collect();
                    log.push(tick, "feast", Some(&here), &ids, format!("{name} lays a feast at {}: {who}.", world.place_name(&here)));
                }
            } else if done > 0 {
                let mut made = Bag::new();
                for (k, v) in &act.pending {
                    bag_add(&mut made, k, v / times * done);
                }
                // Sown: the crop stands in the field for anyone who may gather there (Aki tried
                // three times in session 448 to sow wheat into Tidewood's bare farm).
                let field = content.recipes.get(recipe).filter(|r| r.sows).and_then(|r| sown_field(world, content, &world.characters[cid], r, false));
                if made.is_empty() {
                    let skill = content.recipes.get(recipe).map_or("", |r| r.skill.as_str());
                    log.push(tick, "crafted", Some(&here), &[cid], format!("{name} drills at {} ({skill}).", world.place_name(&here)));
                } else if let Some(i) = field {
                    let f = &mut world.places.get_mut(&here).unwrap().resources[i];
                    f.def.stock += made.values().sum::<u32>() as f32;
                    f.sown = tick;
                    log.push(tick, "crafted", Some(&here), &[cid], format!("{name} sows {} in the field to gather.", content.bag_text(&made)));
                } else if content.recipes.get(recipe).is_some_and(|r| r.sows) {
                    // Two sowing one field at once: the second's crop went into their pack as 12
                    // carried wheat (review of Oct 23). The seed comes back instead.
                    let back: Bag = act.spent.iter().map(|(k, v)| (k.clone(), v / times * done)).collect();
                    char_give(world.characters.get_mut(cid).unwrap(), &back);
                    log.push(tick, "crafted", Some(&here), &[cid], format!("{name} finds no field left to sow at {} today and keeps the seed.", world.place_name(&here)));
                } else {
                    // What the pack cannot hold goes into one's home, if one crafts there.
                    let c = &world.characters[cid];
                    let fit = content.cut(content.room(&c.inventory), &made);
                    let rest: Bag = made.iter().map(|(k, v)| (k.clone(), v - fit.get(k).copied().unwrap_or(0))).filter(|(_, v)| *v > 0).collect();
                    let (mut stored, home, all) = (Bag::new(), home_room(world, content, c), content.bag_text(&made));
                    if let Some((id, room)) = home {
                        stored = content.cut(room, &rest);
                        let h = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|b| b.id == id).unwrap();
                        for (k, v) in &stored {
                            bag_add(&mut h.stash, k, *v);
                            bag_take(&mut made, k, *v);
                        }
                    }
                    char_give(world.characters.get_mut(cid).unwrap(), &made);
                    let home = if stored.is_empty() { String::new() } else { format!("; {} go into their home, the pack being full", content.bag_text(&stored)) };
                    let beside = if act.crew { " beside others at the same work" } else { "" };
                    log.push(tick, "crafted", Some(&here), &[cid], format!("{name} makes {all}{home}{beside}."));
                }
            }
        }
        Action::Work { site, .. } => {
            // Work cut short (e.g. by nightfall) counts only the hours actually spent.
            let hours = (act.ends.min(tick) - act.started).max(1) as f32;
            let c = &world.characters[cid];
            let crew = crew_count(world, cid, "building");
            let speed = skill_mult(c, "building") * tool_mult(c, content, "building") * vigour(content, c) * if crew > 0 { CREW } else { 1.0 };
            let book = treatise(world, content, c, "building");
            let learn = learning(crew, book.is_some() || mentored(world, cid, "building"));
            practice(world.tick, world.characters.get_mut(cid).unwrap(), "building", hours * learn);
            wear(world, content, cid, Some("building"), log);
            if let Some((b, false)) = book {
                wear(world, content, cid, Some(b), log);
            }
            // Nella, 6,823 coins at home, would not lift a stone on Sherlock's gaol without "a definite
            // wage" (session 480): a construction's purse pays whoever works on it.
            if let Some(s) = world.places.get_mut(&here).unwrap().sites.iter_mut().find(|s| s.id == *site && s.purse > 0) {
                let paid = (SITE_WAGE * hours as u32).min(s.purse);
                s.purse -= paid;
                world.characters.get_mut(cid).unwrap().coins += paid;
            }
            let place = world.places.get_mut(&here).unwrap();
            if let Some(s) = place.sites.iter_mut().find(|s| s.id == *site) {
                s.work_done = (s.work_done + hours * speed).min(s.work_allowed().max(s.work_done));
                if s.work_done >= s.work_needed && s.needed.is_empty() {
                    let s = s.clone();
                    place.sites.retain(|x| x.id != s.id);
                    // What is left in its purse goes to whose it now is.
                    match (&s.owner, s.faction.as_ref().and_then(|f| world.factions.get_mut(f))) {
                        (Some(o), _) => if let Some(o) = world.characters.get_mut(o) { o.coins += s.purse },
                        (None, Some(f)) => f.treasury += s.purse,
                        _ => {}
                    }
                    let def = &content.buildings[&s.kind];
                    // Liora kept "completing" oven #8574 for four nights after Petra finished it (session 204): everyone who put in hears, by its number.
                    let hands: Vec<&str> = std::iter::once(cid).chain(s.hands.iter().map(|h| h.as_str()).filter(|h| *h != cid)).collect();
                    thank_hands(&mut world.characters, &s, &hands);
                    if let Some(bid) = s.upgrade {
                        let Some(b) = place.buildings.iter_mut().find(|b| b.id == bid) else { return };
                        let scale = (b.level + 1) as f32 / b.level as f32;
                        b.level += 1;
                        let lvl = b.level;
                        if let Some(r) = place.resources.iter_mut().find(|r| r.building == Some(bid)) {
                            r.def.max *= scale;
                            r.def.regen_per_day *= scale;
                        }
                        log.push_data(tick, "built", Some(&here), &hands, format!("The {} #{bid} at {} is upgraded to level {lvl}: construction #{} is done, it wants nothing more. ({name} completed the work.)", def.name, world.place_name(&here), s.id), json!({"building": s.kind}));
                        return;
                    }
                    // It replaces one's own people's old one, not a neighbour's palisade.
                    if let Some(old) = &def.replaces {
                        place.buildings.retain(|b| &b.kind != old || b.faction != s.faction);
                    }
                    place.buildings.push(Building { id: s.id, kind: s.kind.clone(), faction: s.faction.clone(), owner: s.owner.clone().filter(|_| !def.common()), ..Default::default() });
                    if let Some(r) = &def.resource {
                        let mut r = r.clone();
                        r.stock = r.max / 2.0;
                        place.resources.push(Resource { def: r, building: Some(s.id), found: false, used: 0, sown: 0 });
                    }
                    log.push_data(tick, "built", Some(&here), &hands, format!("The {} #{} at {} is finished! ({name} completed the work.)", def.name, s.id, world.place_name(&here)), json!({"building": s.kind}));
                    // An upgrade under way on the replaced wall is given back, not lost on completion.
                    if def.replaces.is_some() {
                        world.orphaned_upgrades(&here, content);
                    }
                } else {
                    log.push(tick, "work", Some(&here), &[cid], format!("{name} works on the {} ({:.0}/{:.0}).", s.kind, s.work_done, s.work_needed));
                }
            }
        }
        Action::Rest { .. } => {
            let hours = act.ends.min(tick) - act.started;
            let c = &world.characters[cid];
            let bore = litter(world, content, c).filter(|_| c.health < 100.0 && c.fever.is_none() && hours > 0);
            let c = world.characters.get_mut(cid).unwrap();
            if c.fever.is_none() {
                c.health = (c.health + (3.0 + bore.as_ref().map_or(0.0, |l| l.2)) * hours as f32).min(100.0);
            }
            // A drugged sleeper wakes.
            c.asleep = false;
            if let Some((holder, _, _)) = bore {
                wear(world, content, &holder, Some("litter"), log);
            }
        }
        Action::Sleep { .. } => world.characters.get_mut(cid).unwrap().asleep = false,
        _ => {}
    }
}

/// The rare things `c` is master enough to turn up while gathering `item` by `skill`, with their chance an hour.
fn finds<'a>(content: &'a Content, c: &Character, item: &str, skill: &str) -> impl Iterator<Item = (&'a String, f32)> {
    let lvl = skill_level(c, skill);
    content.items.iter().filter_map(move |(k, d)| {
        d.found.as_ref().filter(|f| lvl >= f.min_skill && f.with.iter().any(|w| w == item) && (f.tool.is_empty() || c.inventory.get(&f.tool).is_some_and(|n| *n > 0))).map(|f| (k, f.chance))
    })
}

/// Gathering and crafting here.
fn work_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let place = &world.places[&c.place];
    let usable = usable_bag(world, c);
    // Gathering takes from the fullest source of an item here, so one option per item.
    let mut listed = vec![];
    let mut fullest: Vec<&Resource> = place.resources.iter().filter(|r| r.def.stock >= 1.0).collect();
    fullest.sort_by(|a, b| b.def.stock.total_cmp(&a.def.stock));
    for r in fullest {
        let keeper = r.building.and_then(|id| place.buildings.iter().find(|b| b.id == id));
        if listed.contains(&&r.def.item) || keeper.is_some_and(|b| !b.open_to(c) || b.fee_for(c) > c.coins) {
            continue;
        }
        // Bennet, undead at the Athenaeum, drew its well's water 5 times in session 921 though the well feeds
        // every craft there; his pack full, parching failed 3 times and the store refused it. At home a drawn
        // source is offered only to one who thirsts and carries none, to fill for the road.
        if world.drawn_at_home(&c.faction, &r.def.item, content) && world.factions[&c.faction].home == c.place && (!world.has_needs(c) || c.inventory.get(&r.def.item).is_some_and(|n| *n > 0)) {
            continue;
        }
        listed.push(&r.def.item);
        // Velora, starving at the Blackthorn by night, tired and unskilled, got 0 boar meat in 2h, so
        // the meat her food hint named was never offered; she cut wood 5 times and died (session 495).
        // A slow source is offered over the fewest hours that yield something.
        let room = gather_room(world, content, c, &r.def.item);
        let Some((h, y)) = (2..=6).map(|h| (h, gather_yield(c, content, r, h, pace(world, content, c)).min(room))).find(|(_, y)| *y > 0) else { continue };
        // Wells and farms carry no source text; name the building instead.
        let from = match keeper {
            Some(b) => format!("{} #{}", content.buildings[&b.kind].name, b.id),
            None => r.def.source.clone(),
        };
        out.push(Choice {
            label: format!(
                "gather {} from {} ({} left; {} per {h}h{}{})",
                content.item_name(&r.def.item), from, r.def.stock.floor(), y, match keeper.map_or(0, |b| b.fee_for(c)) {
                    0 => String::new(),
                    fee => format!("; {fee} coins to its keeper"),
                },
                match finds(content, c, &r.def.item, &r.def.skill).map(|(k, _)| content.item_name(k)).collect::<Vec<_>>() {
                    f if f.is_empty() => String::new(),
                    f => format!("; your hand may turn up {}", f.join(" or ")),
                }
            ),
            template: json!({"verb":"gather","item":r.def.item,"hours":h,"at":r.building}),
            args: "hours 1-6",
        });
    }
    // A workshop town offered Mara 22 recipes in a 39-line list (w1, session 69). Those
    // that touch her pack, best skills, goals or needs get a full line; the rest one line of names.
    // A trade's skills it barely knows go by id: a builder and carpenter had 37 full lines, glazing,
    // painting and pottery among them at nothing (second_hand, Oct 30 2026).
    let top: Vec<&String> = c.professions.iter().filter_map(|p| content.professions.get(p)).flat_map(|d| {
        let best = d.skills.iter().max_by_key(|k| (skill_level(c, k), std::cmp::Reverse(d.skills.iter().position(|x| x == *k))));
        d.skills.iter().filter(move |k| skill_level(c, k) >= 10 || Some(*k) == best)
    }).collect();
    let top = if c.professions.is_empty() { top_skills(c) } else { top };
    let aims = aims(c);
    let mut others = vec![];
    let mut drills = vec![];
    for (rid, r) in &content.recipes {
        if craft_blocker(world, content, c, rid).is_some() || struck(world, c, &format!("craft {rid}")) {
            continue;
        }
        let max = r.inputs.iter().map(|(k, v)| usable.get(k).copied().unwrap_or(0) / v).min().unwrap_or(5);
        // The yard's drills share a line, those short of arrows or stones too: a drill missing its
        // inputs once left no line at all, and Old Dirty Bastard slept instead (Day 2612).
        if r.drill() {
            let cost = if r.inputs.is_empty() { String::new() } else if max == 0 { format!(" needs {}, none at hand", content.bag_text(&r.inputs)) } else { format!(" takes {}", content.bag_text(&r.inputs)) };
            drills.push(format!("{rid} ({} {}{cost})", r.skill, skill_level(c, &r.skill)));
            continue;
        }
        if max == 0 {
            continue;
        }
        let meets_need = r.outputs.keys().filter_map(|k| content.items.get(k)).any(|d| (c.hunger >= 50.0 && d.kind == "food") || (c.thirst >= 50.0 && d.thirst > 0));
        // Carrying the inputs no longer earns a line: nine full crafts a prompt (session 466)
        // drew people off their trades; the rest are counted below and made by id.
        let relevant = r.creature.is_some()
            || r.feast
            || r.rite.is_some()
            || top.contains(&&r.skill)
            || meets_need
            || r.outputs.keys().any(|k| aims.contains(k.as_str()) || aims.contains(&content.item_name(k).to_lowercase()));
        if !relevant {
            others.push(rid.as_str());
            continue;
        }
        let out_text = match &r.creature {
            Some(k) => format!("a {k} (strength {}; you command it{}; ordered to guard home, it fights beside your people there and watches your store)", world.creature_kinds.get(k).map_or(3, |d| d.strength), keep_text(world, content, k)),
            None if r.feast && r.drunk > 0 => format!("a carouse for the {} others here: they {}eat and drink their fill, trust you and each other more, and sleep it off {}h while you stay sober{}", present(world, &c.id).len(), if r.admission > 0 { format!("pay you {} coins each at the door, ", (r.admission as f64 * sway(world, content, &c.place)).round()) } else { String::new() }, r.drunk, if r.loosens > 0 { format!("; for {}h after, prying into them hardly fails", r.loosens) } else { String::new() }),
            None if r.feast => format!("a feast for the {} others here: they {}eat and drink their fill and trust you more{}", present(world, &c.id).len(), if r.admission > 0 { format!("pay you {} coins each at the door, ", (r.admission as f64 * sway(world, content, &c.place)).round()) } else { String::new() }, if r.boons.is_empty() { String::new() } else { format!(", then: {}", crate::content::boons_text(&r.boons)) }),
            None if r.rite.is_some() => r.rite.as_ref().unwrap().text(),
            None if r.sows => format!("{} standing in the field here to gather", content.bag_text(&r.outputs)),
            None => content.bag_text(&r.outputs),
        };
        let at = r.station.as_ref().and_then(|st| world.station_for(c, st, content));
        let hours = (10.0 * r.hours as f32 / at.map_or(1.0, |b| b.power())).round() / 10.0;
        let fee = at.map_or(0, |b| b.fee_for(c));
        let fee = if fee > 0 { format!(", {fee} coins to use the {}", content.building_name(&at.unwrap().kind)) } else { String::new() };
        out.push(Choice {
            label: format!(
                "craft {rid}: {} -> {} ({hours}h each{fee}, max {})",
                content.bag_text(&r.inputs), out_text + &r.outputs.keys().map(|k| content.item_use(k) + &unwielded(c, content, k)).collect::<String>(), max.min(5)
            ),
            template: json!({"verb":"craft","recipe":rid,"times":1}),
            args: "times",
        });
    }
    if !drills.is_empty() {
        out.push(Choice {
            label: format!("drill, 2h each, nothing made but practice: {}", drills.join(", ")),
            template: json!({"verb":"craft","recipe":"","times":1}),
            args: "recipe, times",
        });
    }
    // Every other recipe by id ran to 1,500 characters for Mordekai (session 466): the night
    // catalog names them, and the day only says that more can be made.
    if !others.is_empty() {
        out.push(Choice {
            label: format!("craft another recipe by its id ({} more can be made here now from what you can reach)", others.len()),
            template: json!({"verb":"craft","recipe":"","times":1}),
            args: "recipe, times",
        });
    }
}

/// A warning for a building whose yield a place already has as freely: Bloodbriar's well stood
/// beside a spring as good, everyone drew from the spring, and the well fell to ruin unused (chat note 4.1).
pub fn spare_yield(world: &World, content: &Content, place: &str, kind: &str) -> String {
    let Some((d, r)) = content.buildings.get(kind).and_then(|d| Some((d, d.resource.as_ref()?))) else { return String::new() };
    match world.places[place].resources.iter().find(|x| x.def.item == r.item && x.def.regen_per_day >= r.regen_per_day) {
        Some(x) => format!(" - NOTE: {} here already gives {} ({} a day); a {} beside it would stand unused and fall to ruin", if x.def.source.is_empty() { "a source".to_string() } else { x.def.source.clone() }, content.item_name(&r.item), x.def.regen_per_day, d.name),
        None => String::new(),
    }
}

/// Building, upgrading, tearing down and council motions here, and work on sites.
fn build_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let cid = c.id.as_str();
    // No builder raises their own, not their people's.
    let mine = set_aside(content, c, "build").is_some().then_some(cid);
    let place = &world.places[&c.place];
    let usable = usable_bag(world, c);
    let hostile_home = in_enemy_home(world, c);
    if !hostile_home {
        for (bid, b) in &content.buildings {
            let cost = b.cost.clone();
            // One that would stand unused beside as good a yield was offered with a warning and
            // never built (0 of 1,700 shown, w1 sessions 740-746): it is not offered.
            if bag_has(&usable, &cost) && build_blocker_for(world, content, c, &c.place, bid, mine).is_none() && spare_yield(world, content, &c.place, bid).is_empty() {
                // Session 2 built a second oven right after the first was finished.
                let existing = place.buildings.iter().filter(|x| &x.kind == bid).count();
                let mut note = if existing > 0 { format!(" - NOTE: {existing} already stand here") } else { String::new() };
                if b.minion_capacity > 0 && world.minion_capacity(&c.faction, content) == world.minion_limit(&c.faction) {
                    note += " - NOTE: houses no more minions, your people keep all they can";
                }
                out.push(match mine {
                    Some(me) => Choice {
                        label: format!("build your own {} here ({}; {} work hours){note}", b.name, content.bag_text(&cost), b.work),
                        template: json!({"verb":"build","building":bid,"owner":me}),
                        args: "",
                    },
                    None => Choice {
                        label: format!("build a {} here ({}; {} work hours){note}", b.name, content.bag_text(&cost), b.work),
                        template: json!({"verb":"build","building":bid}),
                        args: "owner (optional: you or another of your people; else in common)",
                    },
                });
            }
        }
        // Short of materials, a foundation still costs nothing: they come as people work on it.
        let waiting = own_waiting_site(world, c, &c.place).is_some();
        let short = content.buildings.iter().any(|(id, b)| !bag_has(&usable, &b.cost) && build_blocker_for(world, content, c, &c.place, id, mine).is_none());
        if short && !waiting {
            // On the dead's own ground the examples are theirs.
            let ground = world.species_grounds.iter().find(|(_, g)| g.contains(&place.kind)).map_or(String::new(), |(s, _)| {
                format!("; only the {s}'s own rise here: {}", content.buildings.iter().filter(|(_, b)| b.species == [s.to_string()]).map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(", "))
            });
            out.push(Choice {
                // Sessions 577-580: Jaquki laid four wells meant for Bloodbriar, at Ashford, Old Barrow and the Red Hand Warcamp.
                label: format!("lay the foundations of a building here at {}, though its materials are not at hand (free now; the work puts them in as they come; it stands where you lay it, so to build elsewhere go there first{ground})", world.place_name(&c.place)),
                template: match mine { Some(me) => json!({"verb":"build","building":"","owner":me}), None => json!({"verb":"build","building":""}) },
                args: if mine.is_some() { "building (a building id: house, well, oven...), your own" } else { "building (a building id: house, well, oven...), owner (optional: you or another of your people; else in common)" },
            });
        }
        // Alike buildings share one entry, "well #121 #125": with the plan gone every one is offered.
        let mut ups: BTreeMap<&str, u32> = BTreeMap::new();
        for b in place.buildings.iter().filter(|b| b.faction.as_deref() == Some(&c.faction) && b.level < MAX_LEVEL && content.buildings.get(&b.kind).is_some_and(|d| d.levels()) && foreign_ground(world, content, &c.place, &b.kind).is_none()) {
            *ups.entry(&content.buildings[&b.kind].name).or_default() += 1;
        }
        if !ups.is_empty() {
            let ups: Vec<String> = ups.iter().map(|(n, k)| if *k > 1 { format!("{n} x{k}") } else { n.to_string() }).collect();
            out.push(Choice {
                label: format!("upgrade one of your buildings here below level {MAX_LEVEL}: {} (no plot; level n yields, holds plots, costs and takes n times)", ups.join(", ")),
                template: json!({"verb":"upgrade","building":0}),
                args: "building (its kind; the lowest level goes first)",
            });
        }
    }
    // In session 285 Aki, who laid nothing, tried 4 times to "abandon" a house to put timber into
    // one, and his "house" fell on a finished house: the option names the foundations one laid.
    let laid: Vec<String> = place.sites.iter().filter(|s| s.started_by == c.id).map(|s| format!("{} #{}", content.building_name(&s.kind), s.id)).collect();
    if place.buildings.iter().any(|b| b.faction.as_deref() == Some(&c.faction)) {
        let label = match world.factions.get(&c.faction).map(|f| f.governance.as_str()) {
            _ if world.rules(c) => Some("tear down one of your faction's buildings here (half its cost comes back; frees its plot, but a wall takes its plots with it), or abandon an unfinished foundation by its #id".to_string()),
            Some("despot") => None,
            _ if !laid.is_empty() => Some(format!("abandon an unfinished foundation you laid, its materials lost: {}", laid.join(", "))),
            _ => None,
        };
        if let Some(label) = label {
            out.push(Choice { label, template: json!({"verb":"demolish","building":0}), args: "building (its kind, or a foundation's #id)" });
        }
    }
    // Jaquki's home stayed at Ashford when the Pact moved to Bloodbriar, and one each barred a new
    // one there; no option ever said one may pull down one's own (sessions 580-589).
    if let Some(h) = home_of(world, content, &c.id).filter(|(pid, _)| *pid == c.place && !world.rules(c)).map(|(_, h)| h) {
        out.push(Choice {
            label: format!("pull down your own {} #{} (2h; its coins go into your purse, its goods onto the ground here; then you may make a home elsewhere)", content.building_name(&h.kind), h.id),
            template: json!({"verb":"demolish","building":h.id}),
            args: "building (#id)",
        });
    }
    // Idle buildings are anyone's to pull down: nobody needs them, and their plots and materials go back to use.
    let spare: Vec<String> = place.buildings.iter().filter_map(|b| idle(world, content, &c.place, b).map(|why| format!("{} #{} ({}'s; {why})", content.building_name(&b.kind), b.id, b.faction.as_deref().and_then(|f| world.factions.get(f)).map_or("nobody", |f| f.name.as_str())))).take(4).collect();
    if !spare.is_empty() {
        out.push(Choice {
            label: format!("pull down an idle building here and carry off half its materials (2h; anyone may; its plot is freed; another people's think less of you for it): {}", spare.join(", ")),
            template: json!({"verb":"demolish","building":0}),
            args: "building (#id)",
        });
    }
    // Wear: one's people's buildings here mendable with what is at hand, and who pays for the mending.
    // Bennet, Garrick and Vaelith chose buildings listed "not at hand: bring it" some 45 times in
    // sessions 896-900 and never fetched stone: the rest go to the day's goal lines (view).
    let hour = REPAIR_PER_HOUR * skill_mult(c, "building") * tool_mult(c, content, "building");
    let worn: Vec<(&Building, Bag, bool)> = worn_here(world, content, c).into_iter().filter(|w| w.2).collect();
    if !worn.is_empty() {
        // Alike ones go together: four houses each told their wage and cost made it 669 characters (w1 session 740).
        let mut alike: Vec<(String, Vec<String>)> = Vec::new();
        for (b, need, _) in worn.iter().take(5) {
            let payer = match &b.owner {
                Some(o) if o == cid => "yours".to_string(),
                Some(o) => format!("{} pays {}c/h", world.char_name(o), b.wage),
                None => format!("the treasury pays {}c/h", b.repair_wage()),
            };
            let terms = format!("{payer}; an hour takes {}", content.bag_text(need));
            let kind = content.building_name(&b.kind);
            let one = format!("#{} {:.0}%", b.id, b.condition);
            match alike.iter_mut().find(|(t, ids)| *t == terms && ids[0].starts_with(&format!("{kind} #"))) {
                Some((_, ids)) => ids.push(one),
                None => alike.push((terms, vec![format!("{kind} {one}")])),
            }
        }
        let list: Vec<String> = alike.iter().map(|(t, ids)| format!("{} ({t})", ids.join(", "))).collect();
        out.push(Choice {
            label: format!("repair a building here: {} (an hour mends about {hour:.0} points)", list.join("; ")),
            template: json!({"verb":"repair","building":worn[0].0.id,"hours":2}),
            args: "building (#id), hours 1-6",
        });
    }
    // Broken gear one carries, or that one's trade makes in one's home or store here, mended where what makes it stands.
    let have = usable_bag(world, c);
    let top = top_skills(c);
    let mut stored = 0;
    for item in have.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| k.strip_prefix("broken_")) {
        let Some((r, need)) = content.mend(item, &have) else { continue };
        let carried = c.inventory.contains_key(&format!("broken_{item}"));
        // Offered with what it takes at hand: in a lab on a local model 13 of 126 failed
        // tries were mends without the hide, linen or dagger it takes.
        if !bag_has(&have, &need) || skill_level(c, &r.skill) < r.min_skill / 2 || !(carried || top.contains(&&r.skill) && stored < 2) {
            continue;
        }
        stored += usize::from(!carried);
        let at = r.station.as_ref().map_or(String::new(), |st| match world.station_for(c, st, content) {
            Some(_) => format!(" at the {st} here"),
            None if carries_kit(c, content, st) => format!(" at your carried {st}"),
            None => format!(" at a {st}{}", station_where(world, content, c, st)),
        });
        out.push(Choice {
            label: format!("mend {} broken {} ({}h, {} {}+; takes {}{at})", if carried { "your" } else { "a stored" }, content.item_name(item), r.hours.div_ceil(2).max(1), r.skill, r.min_skill / 2, content.bag_text(&need)),
            template: json!({"verb":"mend","item":item}),
            args: "item",
        });
    }
    // Broken gear one carries, or that one's trade makes in the store here, broken down where it is made.
    let mut parts: Vec<(bool, String)> = have.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| k.strip_prefix("broken_")).filter_map(|item| {
        let (r, _) = scrap_yield(content, item)?;
        let carried = c.inventory.contains_key(&format!("broken_{item}"));
        let fits = (carried || top.contains(&&r.skill)) && r.station.as_ref().is_none_or(|st| world.station_for(c, st, content).is_some());
        fits.then(|| (!carried, item.to_string()))
    }).collect();
    parts.sort();
    if !parts.is_empty() {
        out.push(Choice {
            // Each one's parts ran to 124 characters a prompt for 0.2% of picks (w1 sessions 740-746): its name will do.
            label: format!("break broken gear down for parts (1h): {}", parts.iter().take(3).map(|p| content.item_name(&p.1)).collect::<Vec<_>>().join(", ")),
            template: json!({"verb":"scrap","item":parts[0].1}),
            args: "item",
        });
    }
    let ruler = world.rules(&c);
    // A lone ruler sets the terms of their people's common buildings where they stand.
    let mut mine: Vec<&Building> = world.places.values().flat_map(|p| &p.buildings).filter(|b| b.owner.as_deref() == Some(cid)).collect();
    if ruler {
        mine.extend(place.buildings.iter().filter(|b| b.owner.is_none() && b.faction.as_deref() == Some(c.faction.as_str()) && content.buildings.get(&b.kind).is_some_and(|d| d.station.is_some() || d.resource.is_some())));
    }
    if !mine.is_empty() {
        let list: Vec<String> = mine.iter().take(6).map(|b| format!("{} #{}", content.building_name(&b.kind), b.id)).collect();
        out.push(Choice {
            label: format!("set the terms of a building you hold: {}", list.join(", ")),
            template: json!({"verb":"manage","building":mine[0].id}),
            args: "building, rule (open|people|owner), fee, wage, price",
        });
    }
    if has_chest(world, content, c) {
        let held = if c.chest.is_empty() { "nothing".to_string() } else { bag_text_coins(content, &c.chest) };
        out.push(Choice {
            label: format!("put goods or coins in your own chest here, or take them out (used here as if carried; holds {held}, weight {} of {CHEST}; you carry {} coins)", content.weight(&c.chest), world.characters[&c.id].coins),
            template: json!({"verb":"stash","put":{},"take":{}}),
            args: "put {\"<item>\": n, \"coins\": n}, take {\"<item>\": n, \"coins\": n}",
        });
    }
    // A home of one's own: Liora put her own wheat into the common store seven times "to keep
    // it from Edda" (session 111), having nowhere else to keep it.
    match home_of(world, content, cid) {
        Some((pid, h)) if pid == c.place => {
            let room = content.buildings[&h.kind].stash * h.level;
            // A full home is offered for taking out: Tobias, Lyra and others put goods into a
            // full one again and again (7 times in sessions 405-410).
            // Corvin Slate put stone into his home at 399 of 400 three times (session 534): full
            // is when nothing one carries fits.
            let left = room.saturating_sub(content.weight(&h.stash));
            let full = left == 0 || !c.inventory.is_empty() && c.inventory.keys().all(|k| content.items.get(k).map_or(1, |d| d.weight) > left);
            let (what, args) = if full {
                (format!("take goods or coins out of your home #{} (it is full, weight {} of {room}: no more goods fit, only coins)", h.id, content.weight(&h.stash)), "take {\"<item>\": n, \"coins\": n}, put {\"coins\": n}")
            } else {
                (format!("put goods or coins away in your home #{}, or take them out", h.id), "put {\"<item>\": n, \"coins\": n}, take {\"<item>\": n, \"coins\": n}")
            };
            out.push(Choice {
                // Jaquki, purse empty, tried to put away coins already home 8 times in session 357: say what one carries.
                label: format!("{what} (used here as if carried; you carry {} coins; weight {}{})", world.characters[cid].coins, content.weight(&h.stash), if full { String::new() } else { format!(" of {room}") }),
                template: json!({"verb":"stash","put":{},"take":{}}),
                args,
            });
        }
        Some(_) => {}
        None if home_blocker(world, content, c).is_ok() => {
            let empty: Vec<String> = place.buildings.iter().filter(|b| b.owner.is_none() && b.price.is_none() && b.faction.as_deref() == Some(c.faction.as_str()) && content.buildings.get(&b.kind).is_some_and(|d| d.stash > 0)).take(3).map(|b| format!("{} #{}", content.building_name(&b.kind), b.id)).collect();
            if !empty.is_empty() {
                out.push(Choice {
                    label: format!("take an empty home of your people's here as your own (free; one each): keep goods and coins in it that only you open; {}", empty.join(", ")),
                    template: json!({"verb":"acquire","building":0}),
                    args: "building (#id)",
                });
            }
        }
        None => {}
    }
    for b in place.buildings.iter().filter(|b| b.price.is_some() && b.faction.as_deref() == Some(c.faction.as_str()) && b.owner.as_deref() != Some(cid)) {
        let price = b.price.unwrap();
        if c.coins >= price {
            out.push(Choice {
                label: format!("buy the {} #{} for {price} coins ({}): yours to use, keep and charge for", content.building_name(&b.kind), b.id, keeper_terms(world, b)),
                template: json!({"verb":"acquire","building":b.id}),
                args: "",
            });
        }
    }
    // Guards are offered only where they can be hired: an inn at home (chat note 16.1).
    // ...and only while a bed is free: the Brotherhood, told "guards may be hired" with its inn's one
    // bed taken, proposed guards five times in session 795 and was refused each time.
    let hire = |f: &Faction| world.minion_room(&c.faction, content) > 0 && guard_hire(content).is_some_and(|(_, r)| r.station.as_ref().is_none_or(|st| world.station_level(&f.home, st, content) > 0));
    if let Some(f) = world.factions.get(&c.faction).filter(|f| f.governance != "despot" && f.home == c.place) {
        if !f.proposals.iter().any(|p| p.by == cid) {
            let when = if world.rules(c) { "as your people's only living member you decide it at once".to_string() } else { format!("vote at {}", next_council(world)) };
            out.push(Choice {
                // What each motion does is the night's to tell: told here it ran to 1,350 characters
                // for one pick in a hundred (w1 sessions 740-746).
                label: format!("propose a council motion ({when}; treasury {} coins, tax {}{}, tithe {}, toll {}, laws {} of {LAWS}, aims {} of {AIMS}{})", f.treasury, f.tax, duty_text(content, f), f.tithe, f.toll, f.laws.len(), f.aims.len(), if hire(f) { "; guards may be hired" } else { "" }),
                template: json!({"verb":"propose","motion":"","why":""}),
                args: "motion (demolish|pay|guards|tax|tithe|duty|toll|terms|sell|law|repeal|aim|creed|war|peace|ally|pact|treaty|break), building (#id) or to (a person, or a construction's #id to fill its purse) + coins or faction, why; guards: coins (how many, 1-10); tax, tithe: coins (in a hundred, 0-50); duty: coins (0-80); toll: coins (each outsider pays on coming here, 0-50); terms: building, rule (open|people), coins (fee a use), wage (repair pay an hour); sell: building, to, coins; law: law (its words; begin with #N to rewrite law N); repeal: law (its number); aim: law (its words; begin with #N to rewrite aim N); creed: law (the creed's words, up to 500 characters); peace, ally, pact (an alliance no other people hears of): faction, coins (paid them from the treasury), ask (coins asked of theirs); treaty, peace, ally: clauses {daily (coins a day paid them), tribute (a day asked of them), days, trade (true), cede, claim (place ids given, asked), goods, wants ({\"<item>\": n} from our store, asked of theirs), terms (promises, words), seal (a notary people), union (true: the two become one people, the smaller folding into the larger)}",
            });
        }
    }
    if let Some(p) = world.factions.get(&c.faction).filter(|f| f.governance != "despot").and_then(|f| f.proposals.iter().find(|p| p.by == cid)) {
        out.push(Choice {
            label: format!("withdraw your motion #{} ({}) before the council votes", p.id, motion_text(world, content, &p.motion)),
            template: json!({"verb":"propose","motion":"withdraw"}),
            args: "",
        });
    }
    // A ruler decides war and peace alone, and answers offers and calls wherever word reaches them.
    if let Some(f) = world.factions.get(&c.faction).filter(|f| f.governance == "despot" && c.leader || world.rules(c)) {
        if f.governance == "despot" && f.home == c.place {
            out.push(Choice {
                label: format!("declare war, offer peace, a treaty or an alliance, open or secret (their council answers), break an alliance or treaty, {}or set the tax on sales here (now {} in a hundred) , the tithe on your people's sales elsewhere (now {}) or the toll each outsider pays on coming here (now {}): you decide alone (treasury {} coins)", if hire(f) { "hire guards for home from the treasury, " } else { "" }, f.tax, f.tithe, f.toll, f.treasury),
                template: json!({"verb":"propose","motion":"","faction":"","why":""}),
                args: "motion (war|peace|ally|pact|treaty|break|guards|tax|tithe|toll), faction, why; peace, ally, pact (an alliance no other people hears of): coins (paid them from the treasury), ask (coins asked of theirs); treaty, peace, ally: clauses {daily (coins a day paid them), tribute (a day asked of them), days, trade (true), cede, claim (place ids given, asked), goods, wants ({\"<item>\": n} from our store, asked of theirs), terms (promises, words), seal (a notary people), union (true: the two become one people, the smaller folding into the larger)}; guards: coins (how many, 1-10); tax, tithe: coins (in a hundred, 0-50); toll: coins (0-50)",
            });
        }
        for p in f.proposals.iter().filter(|p| matches!(p.motion, Motion::Accept { .. } | Motion::JoinWar { .. })) {
            out.push(Choice {
                label: format!("answer #{}: {} (accept or refuse)", p.id, motion_text(world, content, &p.motion)),
                template: json!({"verb":"propose","motion":"accept","building":p.id}),
                args: "motion (accept|refuse)",
            });
        }
    }
    // A spouse speaks for a people none of whose folk lives, till one rises (`regent`).
    if let Some((fid, f)) = world.regency(&c.id).and_then(|p| world.factions.get_key_value(&p)) {
        let wed = world.characters.values().find(|o| o.faction == *fid && o.spouse == c.id).map_or("", |o| o.name.as_str());
        if f.home == c.place {
            out.push(Choice {
                label: format!("speak for {} as {wed}'s spouse while none of them lives: offer a treaty in its name (a union folds the smaller people into the larger with its folk, store, lands and home), peace or an alliance; you decide alone (its treasury {} coins)", f.name, f.treasury),
                template: json!({"verb":"propose","people":fid,"motion":"treaty","faction":"","why":""}),
                args: "motion (treaty|peace|ally|break), faction, clauses as any treaty's, why",
            });
        }
        for p in f.proposals.iter().filter(|p| matches!(p.motion, Motion::Accept { .. } | Motion::JoinWar { .. })) {
            out.push(Choice {
                label: format!("answer for {} #{}: {} (accept or refuse)", f.name, p.id, motion_text(world, content, &p.motion)),
                template: json!({"verb":"propose","people":fid,"motion":"accept","building":p.id}),
                args: "motion (accept|refuse)",
            });
        }
    }
    if let Some(f) = world.factions.get(&c.faction).filter(|f| f.governance == "despot" && f.home == c.place && c.leader) {
        out.push(Choice {
            label: format!("decree or rewrite a law for your people and land ({} of {LAWS}), strike one off, set or rewrite an aim your people work toward together ({} of {AIMS}; a new one past them drops the oldest), or write your people's creed", f.laws.len(), f.aims.len()),
            template: json!({"verb":"propose","motion":"law","law":""}),
            args: "motion (law|repeal|aim|creed), law (its words, #N first to rewrite law or aim N; the number to strike; or the creed up to 500 characters), why",
        });
    }
    for s in &place.sites {
        let name = content.building_name(&s.kind);
        if !s.needed.is_empty() {
            // A building of one's own takes only what one carries, as `bring` does: Mordekai's
            // ossuary was offered the House's 166 ashlar and nine works failed (session 246).
            let own = own_goods(world, c);
            let have = cover(content, if own_site(content, s) { &own } else { &usable }, &s.needed).0;
            let stored = if own_site(content, s) && have.is_empty() { cover(content, &usable, &s.needed).0 } else { Bag::new() };
            let capped = have.is_empty() && s.work_done + 0.01 >= s.work_allowed();
            if capped && stored.is_empty() {
                continue;
            }
            // Offered work on Tilda's house that only the stores' plank could feed, she and
            // Hester worked it seven times for nothing (session 465): offer the withdraw itself.
            if capped {
                out.push(Choice {
                    label: format!("take {} from your people's stores for the {name} #{} ({:.0}/{:.0} work done; it still wants {}; no more work until it is carried in)", content.bag_text(&stored), s.id, s.work_done, s.work_needed, content.bag_text(&s.needed)),
                    template: json!({"verb":"withdraw","items":stored}),
                    args: "items {\"<item>\": n}",
                });
                continue;
            }
            let brings = if !have.is_empty() {
                format!("; working puts in your {}", content.bag_text(&have))
            } else if !stored.is_empty() {
                format!("; it is {}'s own, so it takes only what is carried: withdraw {} from your people's stores first", world.char_name(s.owner.as_ref().unwrap()), content.bag_text(&stored))
            } else {
                String::new()
            };
            let paid = purse_text(s);
            out.push(Choice {
                label: format!("work on the {name} construction #{} ({:.0}/{:.0} work done{}; it still wants {}{brings}{paid})", s.id, s.work_done, s.work_needed, site_whose(world, c, s), content.bag_text(&s.needed)),
                template: json!({"verb":"work","site":s.id,"hours":3}),
                args: "hours 1-6",
            });
            continue;
        }
        out.push(Choice {
            label: format!(
                "work on the {} construction ({:.0}/{:.0} work done{}{})",
                content.building_name(&s.kind), s.work_done, s.work_needed, site_whose(world, c, s), purse_text(s)
            ),
            template: json!({"verb":"work","site":s.id,"hours":3}),
            args: "hours 1-6",
        });
    }
}

/// Talking, giving and trading: with those here, the stockpile, the caravan and stalls; the ground and the board.
fn trade_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let cid = c.id.as_str();
    let place = &world.places[&c.place];
    // The rich may pay for a building rather than lay its stones themselves.
    if c.coins >= 100 && !place.sites.is_empty() {
        let sites: Vec<String> = place.sites.iter().map(|s| format!("{} #{}{}{}", content.building_name(&s.kind), s.id, site_whose(world, c, s), if s.purse > 0 { format!(" (purse {})", s.purse) } else { String::new() })).collect();
        out.push(Choice {
            label: format!("put coins in a construction's purse ({}): it pays whoever works on it {SITE_WAGE} an hour and the going price for what they bring, the rest to whose it will be", sites.join(", ")),
            template: json!({"verb":"give","to":format!("#{}", place.sites[0].id),"items":{"coins":0}}),
            args: "to (#site id), items {\"coins\": n}",
        });
    }
    let top = top_skills(c);
    let aims = aims(c);
    let others = present(world, cid);
    // A sleeper hears no talk and answers no offer (Slimey Jaimie and Adanneon were offered trades asleep).
    let talkable: Vec<&str> = others.iter().filter(|o| !o.asleep && can_talk(world, c, o)).map(|o| o.id.as_str()).collect();
    if !talkable.is_empty() {
        out.push(Choice {
            label: format!("talk with someone here (deals, oaths; your charisma: performing {}): {}", skill_level(c, "performing"), whom(&talkable, others.len())),
            template: json!({"verb":"talk","to":talkable[0],"about":""}),
            args: "to, about",
        });
    }
    // Going with someone, for those whose plan or goals name one of the friendly here; and parting.
    let said: String = format!("{} {}", c.mind.plan, c.mind.goals.iter().map(|g| g.text.as_str()).collect::<Vec<_>>().join(" ")).to_lowercase();
    let said: BTreeSet<&str> = said.split(|ch: char| !ch.is_alphanumeric()).collect();
    let named = |o: &Character| o.name.split_whitespace().map(str::to_lowercase).filter(|w| w.len() >= 4).chain([o.id.trim_end_matches('_').to_string()]).any(|w| said.contains(w.as_str()));
    band_choices(world, content, c, out);
    // Ted switched between Archeon and Nick, who went with Archeon, seven times in 48 hours (lab
    // muster): one in a company is offered only parting, and none who go with oneself.
    if world.band_of(&c.id).is_none() && c.follows.is_empty() {
        let mates: Vec<&str> = others.iter().filter(|o| o.follows != c.id && !world.is_hostile(&o.faction, &c.faction) && named(o)).map(|o| o.id.as_str()).collect();
        if !mates.is_empty() {
            out.push(Choice {
                label: format!("go with someone here as their company: you set off when they do and stand with them in a fight, till you set off alone: {}", mates.join(", ")),
                template: json!({"verb":"follow","target":""}),
                args: "target",
            });
        }
    } else if world.band_of(&c.id).is_none() && !held(world, c) {
        out.push(Choice {
            label: format!("part from {}'s company (setting off alone parts you too)", world.char_name(&c.follows)),
            template: json!({"verb":"follow","target":""}),
            args: "",
        });
    }
    // Mara and Aki agreed a paid queen-rearing lesson, Severine and Grist the mending
    // rite, through sessions 312-318, and nothing let one teach.
    // Jaquki (performing 29) tried three times to teach Aki (34), and 7 of 29 lessons failed
    // so in session 327, the option naming every pupil and none of their levels.
    // Grouped by what they could learn: the same four skills after each of thirteen names (session 466).
    // One's three best trade skills by level: in trade order Archeon, a weaver at 32, was shown
    // "building 18, glazing 3, painting 0" (session 586).
    let mut best3 = top.clone();
    best3.sort_by_key(|k| std::cmp::Reverse(skill_level(c, k)));
    best3.truncate(3);
    let mut pupils: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for o in others.iter().filter(|o| !o.asleep) {
        let lead: Vec<&str> = best3.iter().filter(|k| skill_level(c, k) > skill_level(o, k)).map(|k| k.as_str()).collect();
        if !lead.is_empty() {
            pupils.entry(lead.join(", ")).or_default().push(&o.id);
        }
    }
    if let Some(first) = pupils.values().next().map(|v| v[0]).filter(|_| done_today(world, c, "teach") < 2) {
        let best: Vec<String> = best3.iter().map(|k| format!("{k} {}", skill_level(c, k))).collect();
        out.push(Choice {
            label: format!("teach someone awake here (2h; your {}): {}", best.join(", "), whom(&pupils.values().flatten().copied().collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>(), others.len())),
            template: json!({"verb":"teach","to":first,"skill":""}),
            args: "to, skill",
        });
    }
    let givable: Vec<&str> = others.iter().map(|o| o.id.as_str()).collect();
    let stockpile_here = world.factions.iter().find(|(_, f)| f.home == c.place);
    if !givable.is_empty() {
        out.push(Choice {
            // Most failed gives went to someone elsewhere (27 in sessions 172-174): name who is here.
            // Thieves at the Crossroads gave to "brotherhood_of_thieves" 17 times, told "a faction id here"
            // and reading their own (sessions 475-480): name the one whose store this is.
            // What one carries stands under YOU; repeated here it made this the second longest
            // option (357 characters a prompt, session 552).
            // Handyman Pete of the Pact gave 12 stone "into the common store" at Ashford: it was
            // Ashford Folk's, and he hunted for it at Bloodbriar after (session 915): a gift says so.
            label: format!("give items or coins to someone here ({}{})", whom(&givable, others.len()), stockpile_here.map_or(String::new(), |(fid, f)| format!("; or {fid}: into {}{}", stockpile_of(&f.name), if *fid == c.faction { ", coins into its treasury" } else { ", a gift: theirs, not your people's" }))),
            template: json!({"verb":"give","to":"","items":{}}),
            // Away from home, Mordekai gave planks to "house_of_vel" 6 times in 8 (lab, Day 98).
            args: "to, items {\"<item>\": n, \"coins\": n}",
        });
    }
    // Asking goods on credit was picked 0.1% of the times it was shown and no offer was taken in
    // a hundred sessions (w1 640-746), 128 characters a prompt: the day no longer offers it.
    // With it gone no offer was made in w1's last 20 sessions, across peoples or within, while
    // stores overflowed: a trade paid at once is offered beside one who carries what one's goals
    // lack (what others carry is seen, as a need's sources say; what they lack is their own).
    let mine = goal_short(world, content, c);
    let deals: Vec<String> = others.iter().filter(|o| !o.asleep).filter_map(|o| {
        let has: Vec<String> = mine.keys().filter_map(|k| o.inventory.get(k).filter(|n| **n > 0).map(|n| format!("{n} {}", content.item_name(k)))).collect();
        (!has.is_empty()).then(|| format!("{} ({})", o.id, has.join(", ")))
    }).collect();
    if !deals.is_empty() {
        out.push(Choice {
            label: format!("offer a trade for what your goals lack, your goods or coins for theirs, settled at once if they agree: {}", deals.join(", ")),
            template: json!({"verb":"offer","to":"","give":{},"want":{}}),
            args: "to, give, want (each {\"<item>\": n, \"coins\": n})",
        });
    }
    if let Some(f) = world.factions.get(&c.faction) {
        if f.home == c.place {
            let the = if f.name.starts_with("The ") { "" } else { "the " };
            // A full pack or stockpile is said, and what cannot be done is not offered.
            let room = world.stock_capacity(&c.faction, content).saturating_sub(world.stock_held(&c.faction, content));
            let pack = content.room(&c.inventory);
            // "your stockpile" read as a private store: in session 111 Liora put her
            // own winter wheat in it seven times "to keep it from Edda".
            if !c.inventory.is_empty() && room > 0 {
                out.push(Choice {
                    label: format!("deposit items into {the}{} stockpile (you may store any of what you carry; room {room})", f.name),
                    template: json!({"verb":"deposit","items":{}}),
                    args: "items {\"<item>\": n}",
                });
            }
            let purse = if world.rules(c) && f.treasury > 0 { format!("; you alone may take coins from its treasury of {}", f.treasury) } else { String::new() };
            if (!f.stockpile.is_empty() || !purse.is_empty()) && pack > 0 && world.tick >= c.barred {
                out.push(Choice {
                    label: format!("take items from {the}{} stockpile (pack room {pack}{purse})", f.name),
                    template: json!({"verb":"withdraw","items":{}}),
                    args: "items {\"<item>\": n}",
                });
            }
        }
    }
    if caravan_here(world, content, &c.place) && !c.lich {
        let pays = caravan_offers(world, content, c);
        if !pays.is_empty() && world.caravan.purse >= CARAVAN_SPENT && content.caravan.buys_at(&c.place, world.tick) {
            out.push(Choice {
                label: format!("sell to the caravan for coin (each: {pays}; each one sold lowers its price; its purse holds {} coins)", world.caravan.purse),
                template: json!({"verb":"sell","items":{}}),
                args: "items {\"<item>\": n}",
            });
        }
        let port = content.caravan.boats_at(&c.place, world.tick);
        let stock = world.caravan.stock_at(port);
        if !stock.is_empty() && content.room(&c.inventory) > 0 {
            // Hester's wares sat on her stall, so nothing offered to sell them: she took this for
            // selling and bought 885 coins of the caravan's wares, selling them back for 469 (session 520).
            let stall = match world.stalls.get(&c.id) {
                Some(st) if pays.is_empty() && st.place == c.place && !st.goods.is_empty() => "; this does not sell: the caravan buys nothing off your stall, only from your pack, so take wares back off the stall to sell them to it",
                _ => "",
            };
            out.push(Choice {
                label: {
                    // The boats' few overseas wares are why one comes to the cove: name them all.
                    let (shown, rest): (Bag, Bag) = stock.iter().map(|(k, n)| (k.clone(), *n)).partition(|(k, _)| port || wanted(content, &aims, &top, k));
                    let rest = if rest.is_empty() { String::new() } else { format!(" and {} other wares (name any)", rest.len()) };
                    format!("buy from the caravan (you have {} coins){stall}: {}{rest}", c.coins, caravan_wares(content, &shown))
                },
                template: json!({"verb":"buy","items":{}}),
                args: "items {\"<item>\": n}",
            });
        }
    }
    let black = &content.caravan.black;
    if c.place == content.caravan.port && !black.wares.is_empty() && !c.lich && content.room(&c.inventory) > 0 {
        let day = day_of(world.tick);
        let wares: Vec<String> = black.wares.iter().map(|k| format!("{} {}c", content.item_name(k), black.asks(content, k, day))).collect();
        out.push(Choice {
            label: format!("buy at the black market (you have {} coins; up to {} each; today: {})", c.coins, black.most, wares.join(", ")),
            template: json!({"verb":"buy","items":{}}),
            args: "items {\"<item>\": n}",
        });
    }
    // Each ware once, at its cheapest here: every stall and pack listed apart ran to 314 characters
    // a prompt, 9 stalls of the same spice and silk at the Stair (w1 sessions 740-746).
    // Hesk's stall alone listed seven wares; only what one's work or aims want is named.
    let mut best: BTreeMap<&str, (u32, &str, u32)> = BTreeMap::new();
    let sellers = stalls_here(world, c);
    for (o, st, _) in &sellers {
        for (k, n) in st.goods.iter().filter(|(k, _)| wanted(content, &aims, &top, content.sold_as(k))) {
            let p = st.prices[k];
            let e = best.entry(content.sold_as(k)).or_insert((p, o.as_str(), *n));
            if p < e.0 {
                *e = (p, o.as_str(), *n);
            }
        }
    }
    // What one cannot pay for is named apart, so it is known where it is sold (sessions 238-242: 70 buys failed on the purse).
    let (can, dear): (Vec<_>, Vec<_>) = best.iter().partition(|(_, (p, _, _))| *p <= c.coins);
    let mut wares: Vec<String> = can.iter().map(|(k, (p, o, n))| format!("{} {p}c from {o} ({n} left)", content.item_name(k))).collect();
    if !dear.is_empty() {
        wares.push(format!("beyond your purse: {}", dear.iter().map(|(k, (p, o, _))| format!("{} {p}c from {o}", content.item_name(k))).collect::<Vec<_>>().join(", ")));
    }
    if !wares.is_empty() && c.coins > 0 && content.room(&c.inventory) > 0 {
        out.push(Choice {
            label: format!("buy here (you have {} coins): {}", c.coins, wares.join(", ")),
            template: json!({"verb":"buy","from":"","items":{}}),
            args: "from (owner id), items {\"<item>\": n}",
        });
    }
    // Four offers in five were turned down, each a model's answer (sessions 469-473): wares one
    // cries are bought at once wherever one stands, as from a stall.
    if !c.inventory.is_empty() {
        // Re-crying the same prices was the most failed try in w1 and in labs (17-21 a session):
        // "to keep the offer active". Once wares are cried the option is to change them.
        // What one carries is in YOU: repeated here it made this the longest option but one (368
        // characters a prompt, session 531), and wares sold out read "crying now: nothing".
        let cried = tray(world, c);
        let label = if cried.goods.is_empty() {
            "cry prices on goods you carry: anyone here, now or later, may buy them".to_string()
        } else {
            format!("change the prices you cry (now: {}; they stand; unsold means too dear)", stall_wares(content, &cried))
        };
        out.push(Choice {
            label,
            template: json!({"verb":"hawk","prices":{}}),
            args: "prices {\"<item>\": coins each, 0 = off}",
        });
    }
    // One stall each: one with goods elsewhere must be cleared there first.
    let mine = world.stalls.get(&c.id).filter(|st| !st.goods.is_empty());
    let home_here = home_of(world, content, &c.id).is_some_and(|(p, h)| p == c.place && !h.stash.is_empty());
    if mine.map_or(!c.inventory.is_empty() || home_here, |st| st.place == c.place) {
        // Wild session 72: a pre-filled put rode along on every take or price call.
        out.push(Choice {
            label: "keep your one stall here (sells while you are away)".to_string(),
            template: json!({"verb":"stall"}),
            args: "put {\"<item>\": n}, prices {\"<item>\": coins}, take {\"<item>\": n}, name",
        });
    }
    if !place.ground.is_empty() && (content.room(&c.inventory) > 0 || place.ground.contains_key(COINS)) {
        // Dead characters' belongings lay on the ground for good: nothing could lift them (balance study).
        out.push(Choice {
            label: format!("pick up what lies on the ground here (your pack has room for weight {}): {}", content.room(&c.inventory), bag_text_coins(content, &place.ground)),
            template: json!({"verb":"pickup","items":{}}),
            args: "items {\"<item>\": n} (empty: all)",
        });
    }
    if let Some((k, d)) = c.inventory.iter().filter(|(_, n)| **n > 0).find_map(|(k, _)| content.items.get(k).filter(|d| d.fills > 0 && trap_catch(content, place, d).is_some()).map(|d| (k, d))) {
        let catch = &place.resources[trap_catch(content, place, d).unwrap()].def.item;
        out.push(Choice {
            label: format!("set your {} here (left on the ground, it draws up to {} {} a dawn beside it; anyone here may lift the catch, or the trap)", d.name, d.fills, content.item_name(catch)),
            template: json!({"verb":"drop","items":{k: 1}}),
            args: "items {\"<item>\": n}",
        });
    }
    if let Some((_, d)) = c.inventory.iter().filter(|(_, n)| **n > 0).find_map(|(k, _)| content.items.get(k).filter(|d| d.trap > 0.0).map(|d| (k, d))) {
        out.push(Choice {
            label: format!("leave goods on the ground here for anyone to take (a {} among them springs on whoever lifts it unspotted; word of it may draw them)", d.name),
            template: json!({"verb":"drop","items":{}}),
            args: "items {\"<item>\": n}",
        });
    }
    let seals = c.inventory.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.forges)).map(|(_, n)| *n).sum::<u32>();
    let forge = if seals > 0 { format!("; as: someone living, to write it under their name and seal (spends a counterfeit seal, you have {seals})") } else { String::new() };
    if !posted_today(world, cid) {
        out.push(Choice {
            label: format!("post a notice on the {} board (one a day){forge}", place.name),
            template: if seals > 0 { json!({"verb":"post","text":"","as":""}) } else { json!({"verb":"post","text":""}) },
            args: "text",
        });
    }
    if let Some((bird, n, stored)) = bird_at_hand(world, content, c) {
        let have = if stored { format!("your people's stockpile here has {n}") } else { format!("you have {n}") };
        let tied = amends_carried(content, c).map_or(String::new(), |l| format!("; your {} goes tied with it", content.item_name(&l)));
        out.push(Choice {
            label: format!("send a message by {} to anyone in the valley, wherever they are; only they read it, and an offer to one away goes sealed by it ({have}){forge}{tied}", content.item_name(&bird)),
            template: if seals > 0 { json!({"verb":"send","to":"","text":"","as":""}) } else { json!({"verb":"send","to":"","text":""}) },
            args: "to (a person), text",
        });
    }
}

/// A messenger bird in the pack, else in one's people's stockpile here (true): no one carried one in
/// session 702 while Ashford's stockpile held 158 pigeons and Mikey crafted "send_bird" four times by the Pact's 6.
fn bird_at_hand(world: &World, content: &Content, c: &Character) -> Option<(String, u32, bool)> {
    let bird = |bag: &Bag| bag.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.sends)).map(|(k, n)| (k.clone(), *n));
    if let Some((k, n)) = bird(&c.inventory) {
        return Some((k, n, false));
    }
    world.factions.get(&c.faction).filter(|f| f.home == c.place).and_then(|f| bird(&f.stockpile)).map(|(k, n)| (k, n, true))
}

/// Enemies one's goals or plan name, or the strongest of an enemy people they name ("smash Vel's dead").
pub fn named_foes<'a>(world: &'a World, content: &Content, c: &Character) -> Vec<&'a Character> {
    let text = format!("{} {}", c.mind.goals.iter().map(|g| g.text.as_str()).collect::<Vec<_>>().join(" "), c.mind.plan).to_lowercase();
    let said: BTreeSet<&str> = text.split(|ch: char| !ch.is_alphanumeric()).collect();
    let named = |o: &Character| o.name.split_whitespace().map(str::to_lowercase).filter(|w| w.len() >= 4 && !["lord", "lady", "brother", "sister"].contains(&w.as_str())).chain([o.id.trim_end_matches('_').to_string()]).any(|w| said.contains(w.as_str()));
    let foes = world.characters.values().filter(|o| o.alive && o.id != c.id && world.is_hostile(&o.faction, &c.faction));
    let mut picked: Vec<&Character> = foes.clone().filter(|o| named(o)).collect();
    for fid in world.factions.keys().filter(|f| world.is_hostile(f, &c.faction) && said.contains(f.as_str())) {
        if let Some(o) = foes.clone().filter(|o| o.faction == *fid).max_by_key(|o| strength(o, content)) {
            if !picked.iter().any(|p| p.id == o.id) {
                picked.push(o);
            }
        }
    }
    picked.truncate(2);
    picked
}

/// Ted, Nick, Raivo and Gareth met again and again to "agree on a definite departure" against
/// Vel and never marched; one with a whisper to lead set a meeting and went at once (labs muster,
/// muster-lead): a band has one leader who decides, and the rest come when called.
fn band_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    match world.band_of(&c.id) {
        Some(b) if b.leader == c.id => {
            let away = b.members.iter().filter(|m| world.characters[*m].place != c.place).count();
            if !b.members.is_empty() && !b.rally && world.tick >= b.march {
                out.push(Choice { label: format!("rally your band: {away} of its {} away come to you here; gathered, they go where you set off for a day", b.members.len()), template: json!({"verb":"band","rally":true}), args: "" });
            }
            out.push(Choice { label: "disband your band".into(), template: json!({"verb":"band","leave":true}), args: "" });
        }
        Some(b) => out.push(Choice { label: format!("leave {}'s band", world.char_name(&b.leader)), template: json!({"verb":"band","leave":true}), args: "" }),
        None => {
            let open: Vec<String> = world.bands.iter().filter(|b| b.target != c.id && !world.is_hostile(&world.characters[&b.leader].faction, &c.faction) && world.characters.get(&b.target).is_some_and(|o| world.is_hostile(&o.faction, &c.faction))).map(|b| format!("#{} {}'s against {} ({} strong)", b.id, b.leader, b.target, b.members.len() + 1)).collect();
            if !open.is_empty() {
                // What a band does is the night's to tell (107 characters a prompt, 0.2% picked, w1 sessions 740-746).
                out.push(Choice { label: format!("join a band, wherever its leader is: {}", open.join(", ")), template: json!({"verb":"band","join":0}), args: "join (its #)" });
            }
            let foes: Vec<&str> = named_foes(world, content, c).into_iter().filter(|o| !world.bands.iter().any(|b| b.target == o.id)).map(|o| o.id.as_str()).collect();
            if !foes.is_empty() {
                out.push(Choice { label: format!("raise a band against an enemy and lead it: anyone at war with them may join, and you alone decide when it gathers and where it goes: {}", foes.join(", ")), template: json!({"verb":"band","target":""}), args: "target" });
            }
        }
    }
}

/// Fights to pick here: enemies, beasts and enemy minions.
fn fight_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let others = present(world, &c.id);
    // One option for every enemy here: ten Ashford folk made ten long options for Severine (lab).
    // Grouped by the odds, by id (the people here are named above): "0%: cerys_, corvin, enna".
    let (mut odds, mut down): (BTreeMap<String, Vec<&str>>, Vec<&str>) = (BTreeMap::new(), vec![]);
    let (mut together, mut allies): (BTreeMap<String, Vec<&str>>, Vec<&str>) = (BTreeMap::new(), vec![]);
    // A masked one is an enemy only if the people they pass as are.
    for o in others.iter().filter(|o| world.is_hostile(world.masked(c, o).map_or(&o.faction, |g| &g.faction), &c.faction)) {
        if senseless(o) {
            down.push(&o.id);
            continue;
        }
        // Guards join on their people's side at once; the people here may, if they choose.
        let side = |fid: &str, first: &Character, s: usize, also: &[&Character]| -> Vec<crate::combat::Fighter> {
            std::iter::once(first).chain(also.iter().copied()).map(|x| crate::combat::person(x, content, s, "steady", "")).chain(crate::combat::guards(world, content, fid, &c.place, s)).collect()
        };
        let p = crate::combat::percent(crate::combat::chance(&[side(&c.faction, c, 0, &[]), side(&o.faction, o, 1, &[])].concat()));
        odds.entry(p.trim_start_matches("about ").to_string()).or_default().push(&o.id);
        // Hester, Aki, Orla and Gareth stood at Ashford against Corvin, Rufus and Alban, each told
        // only their own odds alone (lab captive2).
        let able = |f: &str| -> Vec<&Character> { others.iter().filter(|x| x.faction == f && x.id != o.id && !x.asleep && !senseless(x) && !travelling(x)).copied().collect() };
        // Any of the living at war with them may join, not only one's own people: Raivo (Ashford),
        // Sherlock (Wardens) and four of the Pact stood at the Crossroads against Nagash, each
        // counting only their own (session 682).
        let mine: Vec<&Character> = others.iter().filter(|x| x.id != o.id && !x.asleep && !senseless(x) && !travelling(x) && (x.faction == c.faction || (world.is_hostile(&x.faction, &o.faction) && !world.is_hostile(&x.faction, &c.faction)))).copied().collect();
        let theirs = able(&o.faction);
        if !mine.is_empty() {
            let p = crate::combat::percent(crate::combat::chance(&[side(&c.faction, c, 0, &mine), side(&o.faction, o, 1, &theirs)].concat()));
            together.entry(p.trim_start_matches("about ").to_string()).or_default().push(&o.id);
            allies = mine.iter().map(|x| x.id.as_str()).collect();
        }
    }
    let foes: Vec<String> = odds.iter().map(|(p, ids)| format!("{p}: {}", ids.join(", "))).collect();
    let band = if together.is_empty() { String::new() } else { format!("; if {} here join you, against all of their people here: {}", allies.join(", "), together.iter().map(|(p, ids)| format!("{p}: {}", ids.join(", "))).collect::<Vec<_>>().join("; ")) };
    // Veyra stood at Ashford beside Alban, whose thefts she had worked out, sure to win, and never
    // fought (lab captive): a thief one knows of here is named, and what capture would do.
    let thieves: Vec<&str> = others.iter().filter(|o| !senseless(o) && world.is_hostile(&o.faction, &c.faction) && world.clues.iter().any(|k| k.thief == o.id && !k.poison && k.solved_by.contains(&c.id))).map(|o| o.id.as_str()).collect();
    let caught = if thieves.is_empty() { String::new() } else { format!("; {} stole from you: capture leads them to any gaol", thieves.join(", ")) };
    if !foes.is_empty() {
        let spells = fight_spells(content, c);
        let open = if spells.is_empty() { String::new() } else { format!("; you may open with a spell: {}", spells.join(", ")) };
        out.push(Choice {
            label: format!("attack an enemy here; you alone{} would win against {}{band} {caught}{open}", if crate::combat::guards(world, content, &c.faction, &c.place, 0).is_empty() { "" } else { " (with your people's guards here)" }, foes.join("; ")),
            template: json!({"verb":"attack","target":"","stance":"steady","mercy":"rob"}),
            args: if spells.is_empty() { FOE_ARGS } else { FOE_SPELL_ARGS },
        });
    }
    // Severine tried to rob Gareth, lying senseless and robbed, three times in w1 session 504: the
    // one attack option listed him and came with mercy "rob" filled in.
    if !down.is_empty() {
        out.push(Choice {
            label: format!("finish an enemy lying senseless here, already beaten and robbed: {}", down.join(", ")),
            template: json!({"verb":"attack","target":"","stance":"steady","mercy":"capture"}),
            args: "target, mercy (kill | capture; capture binds them and leads them with you to a gaol)",
        });
    }
    let band = crate::creatures::band(world, &c.faction, &c.place);
    let people = |ids: &[String]| -> Vec<crate::combat::Fighter> { ids.iter().map(|b| crate::combat::person(&world.characters[b], content, 0, "steady", "")).collect() };
    let company = match band.len() {
        0 | 1 => "alone".to_string(),
        n => format!("with {} of yours here", n - 1),
    };
    // One option per kind and owner: twenty skeletons made twenty options (session 46).
    let here: Vec<&Creature> = world.creatures.iter().filter(|m| m.place == c.place && m.busy_until <= world.tick).collect();
    for (i, m) in here.iter().enumerate() {
        if here[..i].iter().any(|o| o.kind == m.kind && o.faction == m.faction) {
            continue;
        }
        let n = here.iter().filter(|o| o.kind == m.kind && o.faction == m.faction).count();
        let more = if n > 1 { format!(" ({n} here)") } else { String::new() };
        if let Some(d) = content.wild.get(&m.kind).filter(|_| m.faction.is_none()) {
            // A beast with the bait in one's pack and room for it at home may be won over instead.
            let stock = |t: &crate::content::TameDef| content.items.get(&t.into).filter(|i| i.herd.is_some()).map(|i| i.name.clone());
            if let Some(t) = d.tame.as_ref().filter(|t| bait_of(c, t).is_some() && (stock(t).is_some() || world.minion_room(&c.faction, content) > 0)) {
                let does = match stock(t) {
                    Some(name) => format!("a {name} you lead home to your people's pens"),
                    None => world.creature_kinds.get(&t.into).map_or(String::new(), |k| format!("it fights, guards and holds for you{}, carries nothing, and eats {} a dawn", k.gathers.as_ref().filter(|g| !g.is_empty()).map_or(String::new(), |g| format!(" and gathers by {}", g.join(", "))), content.bag_text(&k.upkeep))),
                };
                out.push(Choice {
                    label: format!("tame the {} #{} with {} as bait (2h; your husbandry {}: about {:.0}%; failing, it mauls you; tamed, {does})", d.name, m.id, content.bag_text(bait_of(c, t).unwrap()), skill_level(c, "husbandry"), 100.0 * tame_odds(c, content, t.skill)),
                    template: json!({"verb":"tame","target":format!("creature:{}", m.id)}),
                    args: "",
                });
            }
            let (verb, what) = if d.aggressive { ("fight", "dangerous") } else { ("hunt", "game") };
            out.push(Choice {
                label: format!("{verb} the {} #{}{more} ({what}; {company}: win {}; it drops {}{})", d.name, m.id, crate::combat::percent(crate::combat::chance(&[people(&band), vec![crate::combat::creature(world, content, m, 1)]].concat())), content.bag_text(&crate::creatures::drops(content, m)), crate::creatures::drops_text(content, &m.kind)),
                template: json!({"verb":"attack","target":format!("creature:{}", m.id)}),
                args: "",
            });
        }
        if let Some(f) = m.faction.as_deref().filter(|f| world.is_hostile(f, &c.faction)) {
            let holders = crate::creatures::holders(world, f, &c.place);
            let foes: Vec<&Creature> = if holders.contains(&m.id) { here.iter().copied().filter(|x| holders.contains(&x.id)).collect() } else { vec![*m] };
            let foes: Vec<crate::combat::Fighter> = foes.iter().map(|x| crate::combat::creature(world, content, x, 1)).collect();
            let p = crate::combat::chance(&[people(&[c.id.clone()]), foes.clone()].concat());
            let odds = if foes.len() > 1 { format!(" (they hold this place and fight together; you alone win {}, others here may join you)", crate::combat::percent(p)) } else { format!(" (you alone win {})", crate::combat::percent(p)) };
            out.push(Choice {
                label: format!("attack the enemy {} #{}{more}{odds}", m.kind, m.id),
                template: json!({"verb":"attack","target":format!("creature:{}", m.id),"stance":"steady","mercy":"rob"}),
                args: FIGHT_ARGS,
            });
        }
    }
}

/// Stealing, poisoning and raiding here.
fn crime_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let others = present(world, &c.id);
    let stockpile_here = world.factions.values().any(|f| f.home == c.place);
    // A people whose creed forbids it never rob each other or their own store (the Brotherhood of Thieves).
    let locked = |f: &Faction| picks(c, content).is_none() && lock(&f.stockpile, content).is_some();
    let stores: Vec<(&String, &Faction)> = world.factions.iter().filter(|(fid, f)| f.home == c.place && !sworn(content, c, fid) && !world.hideout(fid, &c.place)).collect();
    // A padlocked store is not a target without lockpicks: listed as one, Slimey,
    // Alban and Adanneon tried the Wardens' padlock 12 times (session 252).
    let from: Vec<String> = others.iter().filter(|o| !sworn(content, c, &o.faction)).map(|o| if picks(c, content).is_none() && coffer(o, content).is_some() { format!("{} (coins in a coffer: lockpicks only)", o.id) } else { o.id.clone() })
        .chain(stores.iter().filter(|(_, f)| !locked(f)).map(|(fid, _)| fid.to_string()))
        .collect();
    let mut padlocked: Vec<String> = stores.iter().filter(|(_, f)| locked(f)).map(|(_, f)| stockpile_of(&f.name)).collect();
    // Others' homes here open to lockpicks only.
    let homes: Vec<(u64, String)> = world.places[&c.place].buildings.iter()
        .filter(|b| content.buildings.get(&b.kind).is_some_and(|d| d.stash > 0))
        .filter_map(|b| Some((b.id, world.characters.get(b.owner.as_deref()?)?)))
        .filter(|(_, o)| o.id != c.id && !sworn(content, c, &o.faction) && (o.faction == c.faction || !world.hideout(&o.faction, &c.place)))
        .map(|(id, o)| (id, format!("{}'s home", o.name))).collect();
    let mut from = from;
    match picks(c, content) {
        Some(_) => from.extend(homes.iter().map(|(id, n)| format!("#{id} ({n})"))),
        // Every home's owner named made the steal option the longest one (400 characters, session 531).
        None if homes.len() == 1 => padlocked.push(homes[0].1.clone()),
        None if !homes.is_empty() => padlocked.push(format!("the {} homes here", homes.len())),
        None => {}
    }
    // Not offered at all until the nerve returns; in the first lab run Wren emptied a treasury in five straight hours.
    if world.tick >= steal_again(content, c) && !from.is_empty() {
        let picked = match picks(c, content).filter(|_| stockpile_here) {
            Some((k, n)) => {
                let (i, m) = haul(c, content, n);
                format!("; with your {} up to {i} items or {m} coins from the stockpile, lost if caught", content.item_name(&k))
            }
            None => String::new(),
        };
        let picked = match picks(c, content) {
            Some(_) => format!("{picked}; your picks open a padlock {:.0}% of the time", 100.0 * pick_odds(c, content, 0)),
            None => picked,
        };
        let watched: Vec<String> = world.factions.iter().filter(|(fid, f)| f.home == c.place && **fid != c.faction).filter(|(fid, _)| {
            world.creatures.iter().any(|m| m.faction.as_deref() == Some(fid.as_str()) && m.place == c.place && (m.order == crate::state::Order::Guard || m.order == crate::state::Order::Hold { place: c.place.clone() }))
                || world.places[&c.place].buildings.iter().any(|b| b.faction.as_deref() == Some(fid.as_str()) && (b.kind == "watchtower" || b.kind == "lookout"))
        }).map(|(_, f)| stockpile_of(&f.name)).collect();
        let picked = if watched.is_empty() { picked } else { format!("{picked}; {} is watched by guards or a tower, awake or not", watched.join(" and ")) };
        let picked = if padlocked.is_empty() { picked } else { format!("{picked}; padlocked, only lockpicks open them: {}", padlocked.join(", ")) };
        // Thieves named the absent (18 times) and stockpiles elsewhere (11) in sessions 163-165.
        out.push(Choice {
            // How often and how one is caught is the night's to tell (253 characters a prompt, 0.3% picked, w1 sessions 740-746).
            label: format!("steal up to {} items or {} coins here from {}{}", haul(c, content, 1).0, haul(c, content, 1).1, from.join(", "), if picked.is_empty() { String::new() } else { format!(" ({})", picked.trim_start_matches("; ")) }),
            template: json!({"verb":"steal","from":"","items":{}}),
            args: "from (character or faction id, or a home's #id), items {\"<item>\": n, \"coins\": n}",
        });
    }
    // In sessions 440-441 the Brotherhood drugged its own Velora 14 times, then could not rob her.
    let marks: Vec<&str> = others.iter().filter(|o| world.has_needs(o) && !o.asleep && !sworn(content, c, &o.faction)).map(|o| o.id.as_str()).collect();
    let eaters = !marks.is_empty();
    let marks = marks.join(", ");
    // The template names the poison: without it the first dose in the pack was used, and a sleeping draught sorts before it.
    if let Some(k) = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.harm > 0)).filter(|_| eaters) {
        out.push(Choice {
            label: format!("slip poison into the food of someone here ({marks}) (if unseen, they only fall sick; each onlooker awake may catch you)"),
            template: json!({"verb":"poison","target":"","item":k}),
            args: "target (character id), item",
        });
    }
    let dead: Vec<&str> = others.iter().filter(|o| !world.has_needs(o) && !o.asleep && !sworn(content, c, &o.faction)).map(|o| o.id.as_str()).collect();
    if let Some(k) = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.stills)).filter(|_| !dead.is_empty()) {
        out.push(Choice {
            label: format!("still one of the dead here ({}) with {} (they lie {}h seeing nothing; then rob or bind them)", dead.join(", "), content.item_name(k), content.items[k].sleep),
            template: json!({"verb":"poison","target":"","item":k}),
            args: "target (character id), item",
        });
    }
    if let Some(k) = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.sleep > 0 && !d.stills)).filter(|_| eaters) {
        let d = &content.items[k];
        out.push(Choice {
            label: format!("drug someone here ({marks}) with {} (they sleep {}h, seeing nothing; then steal from them or their stockpile with fewer eyes awake)", d.name, d.sleep),
            template: json!({"verb":"poison","target":"","item":k}),
            args: "target (character id), item",
        });
    }
    if let Some(k) = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.fever)).filter(|_| eaters) {
        out.push(Choice {
            label: format!("sicken someone here ({marks}) with {} (fever for {}h, -{} health an hour until someone tends it; spreads to those sleeping beside them; a fever ward keeps it off)", content.item_name(k), content.fever.hours, content.fever.harm),
            template: json!({"verb":"poison","target":"","item":k}),
            args: "target (character id), item",
        });
    }
    if let Some(k) = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.loosens > 0)).filter(|_| eaters) {
        out.push(Choice {
            label: format!("loosen the tongue of someone here ({marks}) with {} (for {}h prying into them hardly fails, is never caught and finds more)", content.item_name(k), content.items[k].loosens),
            template: json!({"verb":"poison","target":"","item":k}),
            args: "target (character id), item",
        });
    }
    let helpless: Vec<&str> = others.iter().filter(|o| (o.asleep || senseless(o)) && fettered_by(world, o).is_none()).map(|o| o.id.as_str()).collect();
    if let Some((k, h)) = binds(c, content).filter(|_| !helpless.is_empty()) {
        out.push(Choice {
            label: format!("bind someone here asleep or senseless ({}) in your {}: they cannot travel for {h}h unless you strike them off or someone with picks frees them; name your price for their freedom", helpless.join(", "), content.item_name(&k)),
            template: json!({"verb":"fetter","target":""}),
            args: "target (character id)",
        });
    }
    let lying: Vec<&str> = others.iter().filter(|o| o.asleep || senseless(o)).map(|o| o.id.as_str()).collect();
    if let Some(k) = branding(c, content).filter(|_| !lying.is_empty()) {
        out.push(Choice {
            label: format!("brand someone here asleep or senseless ({}) with your {}: all who meet them take them for a caught thief for a week, guilty or not; the burn wakes a sleeper", lying.join(", "), content.item_name(&k)),
            template: json!({"verb":"brand","target":""}),
            args: "target (character id)",
        });
    }
    // The gaol here: free those held in it, or bring in a thief one has worked out.
    if let Some((_, d)) = gaol_at(world, content, &c.place) {
        let held: Vec<String> = others.iter().filter(|o| o.gaoled > world.tick).map(|o| format!("{} until {}, bail {}", o.id, clock(o.gaoled), o.bail)).collect();
        let lockpicks = picks(c, content).is_some();
        if !held.is_empty() {
            let brk = if lockpicks { format!("; or (bail false) break them out with your lockpicks, your odds {:.0}%, caught at it and you may be held instead", 100.0 * pick_odds(c, content, 0)) } else { String::new() };
            out.push(Choice {
                label: format!("free someone held in the {} ({}): pay their bail to its people (you have {} coins){brk}", d.name, held.join("; "), c.coins),
                template: json!({"verb":"free","who":"","bail":true}),
                args: "who (character id), bail (true or false)",
            });
        }
        let wanted: Vec<&str> = others.iter().filter(|o| o.gaoled <= world.tick && world.clues.iter().any(|k| k.thief == o.id && !k.poison && k.solved_by.contains(&c.id))).map(|o| o.id.as_str()).collect();
        if !wanted.is_empty() {
            out.push(Choice {
                label: format!("seize a thief you have worked out ({}) and put them in the {}, for longer the more they took; awake and unbound, they may slip away", wanted.join(", "), d.name),
                template: json!({"verb":"arrest","who":""}),
                args: "who (character id)",
            });
        }
        let led: Vec<String> = captives(world, &c.id).into_iter().filter(|o| !wanted.contains(&o.as_str())).collect();
        if !led.is_empty() && gaol_at(world, content, &c.place).is_some_and(|(b, _)| b.faction.as_deref() == Some(c.faction.as_str())) {
            out.push(Choice {
                label: format!("put your captive ({}) in your people's {} for ransom: their people or anyone may pay the bail to your people", led.join(", "), d.name),
                template: json!({"verb":"arrest","who":""}),
                args: "who (character id)",
            });
        }
    }
    let bound: Vec<&str> = others.iter().filter(|o| fettered_by(world, o).is_some_and(|by| by == c.id || picks(c, content).is_some())).map(|o| o.id.as_str()).collect();
    if !bound.is_empty() {
        out.push(Choice {
            label: format!("take the fetters off someone here ({}): your own you strike off, another's you pick", bound.join(", ")),
            template: json!({"verb":"fetter","target":""}),
            args: "target (character id)",
        });
    }
    // Severine raided Ashford seven times at ~25 against ~120 though the odds
    // were on the option (lab, Day 241): a raid no roll can win is not offered.
    if let Some((_, atk, def, _, _)) = raid_sides(world, content, c, &c.place).filter(|(_, a, d, _, _)| raid_winnable(*a, *d) && world.tick >= steal_again(content, c)) {
        // Mordekai raided Ashford seven times at ~25 against ~210 and died of it
        // (w1, tick 3308): the odds and the wound must be on the option.
        let mut over = ladder(c, content).into_iter().chain(firepot(c, content)).map(|l| format!(" (your {} takes you past their walls and is used up)", content.item_name(&l))).collect::<String>();
        if let Some(r) = ram(c, content).filter(|_| world.strongest_wall(&c.place, content).is_some()) {
            over += &format!(" (your {} batters their strongest wall a level down, win or lose, and splits)", content.item_name(&r));
        }
        out.push(Choice {
            label: format!("raid this settlement's stockpile with your people here: your side {atk} vs their defense {def}{over}, each +1-20; higher wins 8 goods, a twentieth of their treasury a raider and one of their people's secrets, lower costs each raider 15 health; then no theft for a while"),
            template: json!({"verb":"raid","want":{}}),
            args: "want {\"<item>\": n} (optional)",
        });
    }
}

/// Orders for the minions one commands.
fn command_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    if can_command(world, c) {
        // Severine re-sent the same hold eight times, Raivo six (sessions 163-165): say what they do now.
        let mut now: BTreeMap<String, u32> = BTreeMap::new();
        for m in world.creatures.iter().filter(|m| commands(world, c, m)) {
            *now.entry(format!("{} {}", world.creature_kinds.get(&m.kind).map_or(&m.kind, |k| &k.name), order_text(world, content, &m.order))).or_default() += 1;
        }
        let now: Vec<String> = now.iter().map(|(k, n)| format!("{n} {k}")).collect();
        let kinds: Vec<_> = world.creatures.iter().filter(|m| commands(world, c, m)).filter_map(|m| world.creature_kinds.get(&m.kind)).collect();
        let wits: Vec<String> = kinds.iter().filter_map(|k| k.gathers.as_ref().filter(|g| !g.is_empty()).map(|g| format!("{} {}", k.name, g.join(", ")))).collect::<BTreeSet<_>>().into_iter().collect();
        // Old Dirty Bastard sent a tamed boar and bear to gather wheat three times (session 726)
        // under "gather (...the wits for: tamed boar )": beasts gather nothing, so gather is not offered.
        let gather = if kinds.iter().all(|k| k.gathers.as_ref().is_some_and(|g| g.is_empty())) {
            String::new()
        } else if wits.is_empty() {
            "gather (place+item), ".into()
        } else {
            format!("gather (place+item; each only what it has the wits for: {}), ", wits.join("; "))
        };
        out.push(Choice {
            // Mordekai re-sent standing orders "so as not to waste the hour" (10-15 failures a session).
            label: format!("command your minions (now: {}; orders stand): {gather}guard (place), mend (your people's worn buildings at home, from the stockpile), raid (enemy home), idle, dismiss", now.join("; ")),
            template: json!({"verb":"command","order":"","place":"","item":"","count":0}),
            args: if world.creatures.iter().filter(|m| commands(world, c, m)).map(|m| &m.kind).collect::<BTreeSet<_>>().len() > 1 { "order, place, item, count (0 = all), kind" } else { "order, place, item, count (0 = all)" },
        });
    }
}

/// Where to travel, and the wild country to explore.
fn travel_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let place = &world.places[&c.place];
    let aims = aims(c);
    let hours = world.distances(&c.place, &c.id);
    let mut dests: Vec<(u64, String)> = world
        .places
        .keys()
        .filter(|p| **p != c.place)
        .filter_map(|p| hours.get(p).map(|&h| (ride_hours(world, content, c, h), p.clone())))
        .collect();
    dests.sort();
    if !dests.is_empty() {
        // Raivo, the one who hunts the dead, walked Old Barrow and the Kings' Barrow
        // empty while a ghoul, drowned, trolls and an ashen sat unfought (session 159).
        let mine = strength(c, content);
        // The Kings' Reckoner sat on 3650 coins an hour from Ashford, told to every people, and nobody
        // went (sessions 530-532): too strong for one, it was not listed, and its hoard was never named.
        let hoarder = |m: &Creature| m.faction.is_none() && content.wild.get(&m.kind).is_some_and(|d| d.hoards && d.aggressive);
        let beasts = |p: &str| {
            let mut b: BTreeMap<(bool, String), u32> = BTreeMap::new();
            for m in world.creatures.iter().filter(|m| m.place == p && m.faction.is_none()) {
                let risky = |d: &crate::content::WildDef| crate::creatures::odds(mine, d.strength) == "risky";
                if let Some(d) = content.wild.get(&m.kind).filter(|d| d.aggressive && (d.hoards || !risky(d))) {
                    let band = if risky(d) { ", too strong for one, for a band" } else { "" };
                    let hoard = m.carrying.get(COINS).filter(|_| d.hoards).map_or(String::new(), |n| format!(" hoarding {n} coins{band}"));
                    *b.entry((d.species == c.species, format!("{}{hoard}", d.name))).or_default() += 1;
                }
            }
            b
        };
        let fight = |p: &str| {
            let (theirs, foes): (Vec<_>, Vec<_>) = beasts(p).into_iter().map(|((kin, k), n)| (kin, format!("{n} {k}"))).partition(|x| x.0);
            let list = |v: Vec<(bool, String)>| v.into_iter().map(|x| x.1).collect::<Vec<_>>().join(", ");
            match (foes.is_empty(), theirs.is_empty()) {
                (true, true) => String::new(),
                (false, true) => format!(" ({} to fight)", list(foes)),
                (true, false) => format!(" ({}: your kind, they leave you be)", list(theirs)),
                (false, false) => format!(" ({} to fight; {}: your kind)", list(foes), list(theirs)),
            }
        };
        let hunts: Vec<&String> = dests.iter().map(|(_, p)| p).filter(|p| !beasts(p).is_empty()).take(3).collect();
        // Hester at Ashford saw all 27 places to 12h away every hour. The nearest,
        // those her plan or goals name, or the nearest beasts to fight are listed. What lies on the
        // ground is known by going there (every pile in the valley stood here, 900 characters, after
        // the ruins of session 484); the need lines name the piles one saw.
        let (near, far): (Vec<_>, Vec<_>) = dests.iter().enumerate().partition(|(i, (_, p))| {
            *i < 8 || hunts.contains(&p) || world.creatures.iter().any(|m| m.place == **p && hoarder(m)) || aims.contains(p.as_str()) || aims.contains(&world.place_name(p).to_lowercase())
        });
        let held = |p: &str| crate::creatures::held_against(world, c, p).map_or(String::new(), |(n, f)| format!(" ({n} of {f} hold it against you)"));
        let list: Vec<String> = near.iter().map(|(_, (h, p))| format!("{} {h}h{}{}", world.place_name(p), fight(p), held(p))).collect();
        let far = if far.is_empty() { String::new() } else { format!(", or {} places farther (name any)", far.len()) };
        // Björn set off 6h to Old Barrow at hunger 69 with no food, was beaten down there and starved (session 241).
        // Vaelith, robbed of their water at hunger 46, saw no warning and set off 22h with neither (session 914).
        let warn = if let Some((hours, what)) = want_in(world, content, c, 24.0) {
            // Enna Holt, starving with bread 2h off, was told a fall on the road leaves little to
            // live on; she rested four times, slept and died (session 481).
            if hours < 6.0 { format!(" (you carry no {what} and are starving: get {what} here or go to the nearest now; waiting or sleeping without it kills you)") } else { format!(" (WARNING: you carry no {what}; you will be starving in about {hours:.0}h awake, and a fall on the road leaves you little to live on; take some first)") }
        } else {
            String::new()
        };
        out.push(Choice {
            label: format!("travel to {}{far}{warn}", list.join(", ")),
            template: json!({"verb":"move","to":""}),
            args: "to",
        });
    }
    // Raivo tried to explore Old Barrow three times with no food for the road (lab).
    let supplied = road_supplies(content, c).iter().map(|(_, n)| n).sum::<u32>() >= SUPPLIES;
    if supplied && !unknown_roads(world, &c.id, &c.place).0.is_empty() {
        out.push(Choice {
            label: format!("explore the wild beyond {} (4h, {SUPPLIES} food)", place.name),
            template: json!({"verb":"explore"}),
            args: "",
        });
    } else if supplied && (finds_left(world, content, &c.place) > 0 || untold_relic(world, content, &c.place).is_some()) {
        out.push(Choice {
            label: format!(
                "explore the country around {} (4h; takes {SUPPLIES} food for the road; {} finds still hidden here: {}a shorter road, a vein or a lost cache; your exploring {} with your kit finds rarer things the higher it is; a wayfinder's kit, chart or lodestone needle adds to it{})",
                place.name,
                finds_left(world, content, &c.place),
                untold_relic(world, content, &c.place).map_or(String::new(), |r| {
                    let skill = if r.min_skill > explore_level(c, content, &place.kind) { format!(", found only by an explorer of level {}", r.min_skill) } else { String::new() };
                    format!("tales say {}{}{skill}; ", r.tale, content.item_use(&r.item))
                }),
                explore_level(c, content, &place.kind),
                if RUIN_KINDS.contains(&place.kind.as_str()) { ", and here a ruin-reader's lens" } else { "" }
            ),
            template: json!({"verb":"explore"}),
            args: "",
        });
    }
}

/// Blows from hiding, poisoned blades, burning enemy buildings, and tracing thieves.
fn covert_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let others = present(world, &c.id);
    // Lies with no teller and faces that are not theirs: the valley believed everything it was shown.
    if talk_place(world, &c.place) && !world.places.values().flat_map(|p| &p.rumors).any(|r| r.by == c.id && world.tick < r.tick + 24) {
        out.push(Choice {
            label: "spread a rumour here, true or false, about anyone (1h; heard here for two days, not as yours)".into(),
            template: json!({"verb":"rumor","text":""}),
            args: "text",
        });
    }
    match (world.guise(c), c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.disguises))) {
        (Some(g), _) => out.push(Choice {
            label: format!("take off your mask (you go as {} until {}; taking it off shows all here who you are)", g.name, clock(g.until)),
            template: json!({"verb":"disguise","name":""}),
            args: "",
        }),
        (None, Some(k)) => out.push(Choice {
            label: format!("put on your {} and go as someone else for {GUISE_HOURS}h: others see the name and people you choose, not yours, and what you do is told under it (a sharp eye may see through it)", content.item_name(k)),
            template: json!({"verb":"disguise","name":"","people":""}),
            args: "name (who you pass as: any name, even a real one), people (a faction id, or none for a stranger)",
        }),
        _ => {}
    }
    // A blade from the shadows: unseen, the first blow lands before the one attacked can act.
    // Only enemies and those one bears a grudge against (trust -2 or less), and only with a weapon in hand.
    // A practised hand (stealth 10) with a small blade: the stab is a thief's art, not everyone's.
    let armed = skill_level(c, "stealth") >= BACKSTAB_STEALTH && blade(c, content).is_some();
    let grudge = |o: &Character| world.is_hostile(&o.faction, &c.faction) || c.mind.relations.get(&o.id).is_some_and(|r| r.trust <= -2);
    let marks: Vec<String> = others.iter().filter(|o| !sworn(content, c, &o.faction) && grudge(o) && !senseless(o)).map(|o| o.id.clone()).collect();
    if armed && !marks.is_empty() {
        let stealth = skill_level(c, "stealth");
        // Liora drew on Brann twice in a full Ashford and was seen both times (lab): say who would see.
        let eyes = others.iter().filter(|o| !o.asleep && !sworn(content, c, &o.faction)).count();
        out.push(Choice {
            label: format!("strike unseen at someone here: {} (if no one awake sees you coming, your first blow lands before they can act, +{}d6; on a sleeper it cannot miss; {eyes} awake here could see you, so a quiet place or the night is surer; your stealth {stealth}; seen, it is an open fight)", marks.join(", "), 1 + stealth / 3),
            template: json!({"verb":"backstab","target":"","mercy":"rob"}),
            args: "target, mercy (spare|rob|kill|capture)",
        });
    }
    // Rufus and Corvin kept a last blow of gravebane, which the living leave unspent, and so were never
    // offered the wyrm-gall they carried: Rufus tried "coat_wyrm_gall" and the like as recipes 4 times
    // (session 750). A coat on the blade is wiped for another poison.
    let on = c.coated.as_ref().map(|k| k.item.as_str());
    let poisons: Vec<&String> = c.inventory.iter().filter(|(k, n)| **n > 0 && on != Some(k.as_str()) && content.items.get(*k).is_some_and(|d| d.harm > 0 || d.fever || d.unbinds)).map(|(k, _)| k).collect();
    if !poisons.is_empty() && gear(c, content).iter().any(|(k, _)| content.items[*k].kind == "weapon") {
        // Chat note 45.1: gravebane was labelled 1d6 on every blow; it deals 2d6, to the dead only.
        let grave: Vec<String> = poisons.iter().filter(|k| content.items[**k].unbinds).map(|k| content.item_name(k)).collect();
        let grave = if grave.is_empty() { String::new() } else { format!(", {} 2d6 on the dead only", grave.join(", ")) };
        let strong: Vec<String> = poisons.iter().map(|k| &content.items[*k]).filter(|d| d.harm >= 50).map(|d| if d.clings > 0 { format!("{} 2d6 and {} blows more", d.name, d.clings) } else { format!("{} 2d6", d.name) }).collect();
        let grave = if strong.is_empty() { grave } else { format!(", {}{grave}", strong.join(", ")) };
        let wipe = c.coated.as_ref().map(|k| format!("; wipes the {} on it", content.item_name(&k.item))).unwrap_or_default();
        out.push(Choice {
            label: format!("coat your weapon with poison: {} (1h; the next {} blows that land carry it, 1d6 more each{grave}{wipe}; your poisoning {})", poisons.iter().map(|k| content.item_name(k)).collect::<Vec<_>>().join(", "), 3 + skill_level(c, "poisoning") / 5, skill_level(c, "poisoning")),
            template: json!({"verb":"coat","item":""}),
            args: "item",
        });
    }
    // An enemy's building away from its home, with none of its people or guards here, can be burnt down:
    // Vel spread 80 buildings over 14 places at no risk (w1).
    let burnable = razable(world, c);
    if !burnable.is_empty() {
        let list: std::collections::BTreeSet<String> = burnable.iter().map(|b| format!("{} ({})", content.building_name(&b.kind), world.factions.get(b.faction.as_deref().unwrap_or("")).map_or("", |f| f.name.as_str()))).collect();
        let list: Vec<String> = list.into_iter().collect();
        out.push(Choice {
            label: format!("burn down an enemy building here, none of its people or guards standing by: {} (4h; you carry off what you can of it; its owners will hear)", list.join(", ")),
            template: json!({"verb":"raze","building":""}),
            args: "building (its kind)",
        });
    }
    // A theft nobody saw left nothing to find: an investigator works out who did it.
    // Session 382: Gareth was drugged asleep four times and nobody could ever say by whom.
    let case = assays(c, content);
    let open = world.clues.iter().filter(|k| traceable(world, case, c, k)).count();
    let dregs = if case { 0 } else { world.clues.iter().filter(|k| k.poison && traceable(world, true, c, k)).count() };
    out.push(Choice {
        label: format!("pry into the affairs of someone here, their home, or the dead (2h; investigation {}{})", skill_level(c, "investigation"),
            ear(c, content).map_or(String::new(), |e| format!(", your {} +{:.0}%", content.item_name(e.0), e.1 * 100.0))),
        template: json!({"verb":"pry","whom":"","about":""}),
        args: "whom, about (a few words)",
    });
    if let Some((fid, f)) = world.factions.iter().find(|(id, f)| f.home == c.place && **id != c.faction) {
        let eyes = others.iter().filter(|o| o.faction == *fid && !o.asleep).count();
        out.push(Choice {
            label: format!("spy on {}: their plans, guards, aims and fattest home purses (3h; stealth {}, investigation {}; {eyes} awake here could catch you)", f.name, skill_level(c, "stealth"), skill_level(c, "investigation")),
            template: json!({"verb":"spy"}),
            args: "",
        });
    }
    if open > 0 {
        let unread = if dregs > 0 { format!("; {dregs} poisoning{} here left dregs only a poisoner's assay case (fit_assay_case, investigation 30) reads", if dregs > 1 { "s" } else { "" }) } else { String::new() };
        // Mara, robbed twice, was offered "the 1 unseen theft" 119 times in 20 w1 sessions and never
        // took it: a bare count named nothing of hers. The latest few name what went from whom.
        let named: Vec<String> = world.clues.iter().rev().filter(|k| traceable(world, case, c, k)).take(2)
            .map(|k| {
                let whom = if k.victim == c.name { "you".to_string() } else { k.victim.clone() };
                if k.poison { format!("slipped {} into {whom}'s food", bag_text_coins(content, &k.items)) } else { format!("took {} from {whom}", bag_text_coins(content, &k.items)) }
            }).collect();
        out.push(Choice {
            label: format!("investigate who {}{} here this week (2h; your investigation {}{}; a stealthy thief is harder to trace; what you learn is yours to tell, sell or keep{unread})", named.join("; "), if open > 2 { format!(" and {} more", open - 2) } else { String::new() }, skill_level(c, "investigation"),
                tool(c, content, "investigation").map_or(", a smith's dark lantern would help".to_string(), |t| format!(", your {} x{}", content.item_name(t.0), t.1))),
            template: json!({"verb":"investigate"}),
            args: "",
        });
    }
}

/// Prying into someone's affairs finds what they hold true themselves: the lines of their own
/// story, beliefs, memories, secret and feelings that touch the words asked about. Orren hunted
/// "Marta's writing under the shed board" through 6 crafts, a steal of no item and 10 attacks, and
/// Cerys suspected Petra of poisoning her father for 53 days with no way to learn more (sessions 467-481).
/// The one pried on, if awake here, may notice; nothing found answers the question too.
/// Words too common to tell one line from another.
const STOPWORDS: [&str; 24] = ["the", "and", "for", "with", "about", "their", "they", "them", "what", "where", "when", "who", "whom", "which", "that", "this", "from", "have", "has", "had", "any", "his", "her", "was"];

fn pry(world: &mut World, content: &Content, cid: &str, whom: &str, about: &str, log: &mut Log) -> Result<String, String> {
    // Veyra pried into "the dead" for Hesk's casebook and Brenna into "the thieves' den" for Elspeth's
    // belongings, 7 times for nothing (session 564): naming no one means the dead one named in the asking.
    let asked: Vec<String> = about.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).map(str::to_string).collect();
    let dead = || world.characters.values().filter(|o| !o.alive && o.id != cid);
    let whom = match world.characters.get(whom).filter(|o| o.id != cid) {
        Some(o) => o.id.clone(),
        None => dead().find(|o| o.name.to_lowercase().split_whitespace().any(|w| w.len() > 3 && asked.iter().any(|a| a == w))).map(|o| o.id.clone()).ok_or_else(|| {
            let names: Vec<String> = dead().map(|o| format!("{} [{}]", o.name, o.id)).collect();
            format!("name whose affairs to pry into by id: someone here, one whose home is here, or one of the dead ({})", names.join(", "))
        })?,
    };
    let whom = whom.as_str();
    let o = world.characters[whom].clone();
    let c = world.characters[cid].clone();
    let home_here = home_of(world, content, whom).is_some_and(|(pid, _)| pid == c.place);
    // One at their people's hideout is not found there, nor their home (Oct 29 2026: pried by id).
    let hidden = o.faction != c.faction && world.hideout(&o.faction, &c.place);
    if o.alive && (hidden || o.place != c.place && !home_here) {
        return Err(format!("{} is not here and has no home here; pry where they are or live, or into the affairs of the dead anywhere", o.name));
    }
    let words: Vec<String> = about.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.len() > 2 && !STOPWORDS.contains(w)).map(str::to_string).collect();
    if words.is_empty() {
        return Err("say what you want to learn of them (a few words: a deed, a person, a thing)".into());
    }
    let m = &o.mind;
    // A loose tongue babbles to anyone and never notices the asking; it gives away even a secret kept in cipher.
    let loose = o.loose_until > world.tick || o.drunk > 0;
    let ciphered = !loose && o.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.ciphers));
    let secret = if ciphered { String::new() } else { o.secret.clone() };
    let mut lines: Vec<String> = [secret, m.story.clone()].into_iter().chain(m.knowledge.iter().cloned()).chain(m.memories.iter().rev().take(12).map(|x| x.text.clone())).collect();
    lines.extend(m.relations.iter().map(|(w, r)| format!("of {}: {}", world.char_name(w), r.note)));
    // A secret alliance is held in its people's minds, and a loose tongue or a sharp ear gets it out.
    let shut = !loose && sealed(world, content, &o.faction, &o.inventory, &c);
    let mut sworn: Vec<(String, String)> = world.factions.get(&o.faction).filter(|_| !shut).map_or(vec![], |f| f.secret.iter().map(|x| (pact_key(&o.faction, x), format!("{} are secretly sworn allies of {}.", f.name, people_name(world, x)))).collect());
    // So is a secret marriage, and it is found out the same way.
    if o.wed_secret && !o.spouse.is_empty() && !shut {
        sworn.push((wed_key(whom, &o.spouse), format!("{} is secretly married to {}, wed as spouses.", o.name, world.char_name(&o.spouse))));
    }
    lines.extend(sworn.iter().map(|p| p.1.clone()));
    // What they saw lying about the valley: a pile is found out by asking of the place or the goods.
    let piles: Vec<(&String, &Seen, String)> = o.seen.iter().filter(|(_, s)| !s.ground.is_empty() || !s.stalls.is_empty()).map(|(pid, s)| (pid, s, format!("They saw at {}.", crate::view::seen_text(world, content, pid, s, false)))).collect();
    lines.extend(piles.iter().map(|p| p.2.clone()));
    let mut hits: Vec<(usize, String)> = lines.iter().flat_map(|l| l.split_inclusive(['.', '!', '?', ';'])).map(|x| x.trim().to_string())
        .map(|x| (words.iter().filter(|w| x.to_lowercase().contains(w.as_str())).count(), x)).filter(|(n, _)| *n > 0).collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    hits.dedup_by(|a, b| a.1 == b.1);
    let heard = ear(&c, content).map_or(0.0, |e| e.1 as f64) + insight(world, content, &c.faction);
    let odds = if loose { 0.95 } else { ((0.35 + 0.06 * skill_level(&c, "investigation") as f64 + 0.03 * skill_level(&c, "stealth") as f64 - 0.04 * skill_level(&o, "stealth") as f64).clamp(0.15, 0.9) + heard).min(0.95) };
    practice(world.tick, world.characters.get_mut(cid).unwrap(), "investigation", 2.0);
    wear(world, content, cid, Some("pry"), log);
    // As each sees the other: a masked one is pried on, or caught prying, by their guise.
    let them = world.masked(&c, &o).map_or(o.name.clone(), |g| g.name.clone());
    let (me, seen) = (c.name.clone(), world.masked(&o, &c).map_or(c.name.clone(), |g| g.name.clone()));
    if !rand::thread_rng().gen_bool(odds) {
        if o.alive && o.place == c.place && !o.asleep && !loose {
            log.push(world.tick, "pry", None, &[whom], format!("{} catches {seen} prying into their affairs, asking about \"{}\".", o.name, about.chars().take(80).collect::<String>()));
            return Ok(format!("{me} pries into {them}'s affairs about \"{about}\", and {them} catches them at it."));
        }
        return Ok(format!("{me} pries into {them}'s affairs about \"{about}\" but learns nothing yet."));
    }
    if hits.is_empty() {
        return Ok(format!("{me} pries into {them}'s affairs about \"{about}\": nothing of it among their things, their words or what they keep in mind."));
    }
    // Veyra pried into dead Rufus four times in a row for the same lines (lab): what one knows already is not found again.
    let known: Vec<&String> = c.mind.knowledge.iter().chain(c.intel.iter().map(|i| &i.text)).collect();
    let found: Vec<String> = hits.into_iter().map(|h| h.1.chars().take(240).collect::<String>()).filter(|l| !known.iter().any(|k| k.contains(l.as_str()))).take(if loose { 3 } else { 2 }).collect();
    if found.is_empty() {
        return Ok(format!("{me} pries into {them}'s affairs about \"{about}\" and finds nothing more than they know already."));
    }
    for (pid, s, _) in piles.iter().filter(|p| found.iter().any(|l| p.2.contains(l.as_str()))) {
        world.learn(cid, pid, s);
    }
    let pacts = sworn.into_iter().filter(|p| found.iter().any(|l| l.contains(&p.1))).map(|p| p.0).collect();
    world.note(cid, Intel { tick: world.tick, about: whom.to_string(), text: format!("{them}'s own mind: \"{}\"", found.join(" ... ")), pacts, from: None }, false, content);
    Ok(format!("{me} pries into {them}'s affairs and learns what they hold: \"{}\"", found.join(" ... ")))
}

/// A people's secret alliances and weddings are in cipher while a sealed cipher case lies in their
/// store, unless the one reading carries a cipher wheel: Corvin Thorne of the Library wanted a cipher
/// case for a spymaster (session 889), while Ashford and the Brotherhood kept a secret pact any pry could find.
/// So are one's own while they carry a reply-sealed letter case (`own`, their pack): Seraphine Voss wanted
/// marriages and bargains kept in the hand of those who made them, not in any archive's (session 910).
fn sealed(world: &World, content: &Content, fid: &str, own: &Bag, reader: &Character) -> bool {
    let has = |b: &Bag, f: fn(&crate::content::ItemDef) -> bool| b.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(f));
    (has(own, |d| d.seals) || world.factions.get(fid).is_some_and(|f| has(&f.stockpile, |d| d.seals))) && !has(&reader.inventory, |d| d.ciphers)
}

/// How much likelier a people's archive makes their prying and spying.
fn insight(world: &World, content: &Content, fid: &str) -> f64 {
    world.works(fid, content).map(|d| d.insight).fold(0.0, f64::max)
}

/// A spy mission at another people's home learns what their stockpile there does not show: what
/// their people mean to do today and where they are, their guards, aims and fattest home purses. The Brotherhood asked for spy missions to learn
/// the state of affairs that is not common knowledge (session 748). Their own awake may catch it.
fn spy(world: &mut World, content: &Content, cid: &str, log: &mut Log) -> Result<String, String> {
    let c = world.characters[cid].clone();
    let Some((fid, f)) = world.factions.iter().find(|(id, f)| f.home == c.place && **id != c.faction).map(|(id, f)| (id.clone(), f.clone())) else {
        return Err("spy where another people lives: their stores and council are at their home".into());
    };
    // Those hidden in a hideout watch too: they see everyone (Oct 29 2026: they never caught a spy).
    let eyes: Vec<Character> = world.characters.values().filter(|o| o.alive && o.place == c.place && !travelling(o) && o.faction == fid && !o.asleep).cloned().collect();
    let sharp = eyes.iter().map(|o| skill_level(o, "investigation")).max().unwrap_or(0);
    let odds = ((0.5 + 0.03 * (skill_level(&c, "stealth") + skill_level(&c, "investigation")) as f64 - 0.08 * eyes.len() as f64 - 0.02 * sharp as f64).clamp(0.15, 0.9) + insight(world, content, &c.faction)).min(0.95);
    practice(world.tick, world.characters.get_mut(cid).unwrap(), "stealth", 2.0);
    practice(world.tick, world.characters.get_mut(cid).unwrap(), "investigation", 1.0);
    let me = c.name.clone();
    if !rand::thread_rng().gen_bool(odds) {
        if let Some(o) = eyes.first() {
            let seen = world.masked(o, &c).map_or(c.name.clone(), |g| g.name.clone());
            log.push(world.tick, "pry", None, &[o.id.as_str()], format!("{} catches {seen} spying on {}'s stores and council.", o.name, f.name));
            return Ok(format!("{me} spies on {} and {} catches them at it.", f.name, o.name));
        }
        return Ok(format!("{me} spies on {} but learns little yet: doors shut, nobody talks.", f.name));
    }
    // What standing at their home does not show already: where their people and guards are, what
    // each means to do today, and whose home holds the most coin.
    let guards = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid.as_str())).count();
    let home = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid.as_str()) && m.place == f.home).count();
    let folk: Vec<&Character> = world.characters.values().filter(|o| o.alive && o.faction == fid).collect();
    let short = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    let plans: Vec<String> = folk.iter().take(6).map(|o| {
        let at = if o.place == f.home { String::new() } else { format!(" (at {})", world.place_name(&o.place)) };
        format!("{}{at}: {}", o.name, if o.mind.plan.is_empty() { "no plan".into() } else { short(&o.mind.plan, 90) })
    }).collect();
    let mut purses: Vec<(String, u32)> = folk.iter().filter_map(|o| home_of(world, content, &o.id).map(|(_, h)| (o.name.clone(), h.stash.get(COINS).copied().unwrap_or(0)))).filter(|p| p.1 > 0).collect();
    purses.sort_by_key(|p| std::cmp::Reverse(p.1));
    let purses: Vec<String> = purses.iter().take(3).map(|(n, k)| format!("{n}'s home {k}")).collect();
    let aims: Vec<&str> = f.aims.iter().map(|a| a.text.as_str()).collect();
    // Their secret alliances and the offers before their council first: a told report is cut short.
    let shut = sealed(world, content, &fid, &Bag::new(), &c);
    let sworn: Vec<&str> = f.secret.iter().filter(|_| !shut).map(|x| people_name(world, x)).collect();
    let offers: Vec<String> = f.proposals.iter().filter(|p| matches!(p.motion, Motion::Accept { .. } | Motion::JoinWar { .. })).map(|p| motion_text(world, content, &p.motion)).collect();
    let text = format!("{}, spied on {}: {}{}{guards} guards and minions, {home} at home; coins in homes: {}; aims: {}; their plans: {}.",
        f.name, clock(world.tick),
        if sworn.is_empty() { String::new() } else { format!("secretly sworn allies of {}; ", sworn.join(", ")) },
        if offers.is_empty() { String::new() } else { format!("before their council: {}; ", offers.join("; ")) },
        if purses.is_empty() { "none".into() } else { purses.join(", ") },
        if aims.is_empty() { "none".into() } else { short(&aims.join("; "), 160) }, plans.join("; "));
    let pacts = f.secret.iter().filter(|_| !shut).map(|x| pact_key(&fid, x)).collect();
    world.note(cid, Intel { tick: world.tick, about: fid.clone(), text: text.clone(), pacts, from: None }, true, content);
    Ok(format!("{me} spies unseen on {text}"))
}

/// A theft here this week that this person may still unravel: not their own people's (they know that work,
/// and Rufus traced his brother Alban 13 times for nothing), nor one they have solved.
/// Where a worked-out theft's goods lie now, read by a master's tracing glass: Sherlock and Gareth
/// named Corvin and Bob for Wardens' goods (session 786) but none could say where the take went.
fn trail(world: &World, content: &Content, thief: &Character, items: &Bag) -> String {
    let home = home_of(world, content, &thief.id);
    let (mut pack, mut kept) = (Bag::new(), Bag::new());
    for (i, n) in items {
        let p = (if i == COINS { thief.coins } else { thief.inventory.get(i).copied().unwrap_or(0) }).min(*n);
        let h = home.and_then(|(_, b)| b.stash.get(i).copied()).unwrap_or(0).min(n - p);
        if p > 0 {
            pack.insert(i.clone(), p);
        }
        if h > 0 {
            kept.insert(i.clone(), h);
        }
    }
    let mut out = Vec::new();
    if !pack.is_empty() {
        out.push(format!("they still carry {} (now at {})", bag_text_coins(content, &pack), world.place_name(&thief.place)));
    }
    if let Some((pid, b)) = home.filter(|_| !kept.is_empty()) {
        out.push(format!("their home #{} at {} holds {}", b.id, world.place_name(pid), bag_text_coins(content, &kept)));
    }
    if out.is_empty() { "the glass finds none of it left with them: spent, sold or passed on".into() } else { format!("the glass traces the take: {}", out.join("; ")) }
}

fn assays(c: &Character, content: &Content) -> bool {
    c.inventory.iter().any(|(i, n)| *n > 0 && content.items.get(i).is_some_and(|d| d.assays))
}

/// An unseen theft from one's own pack or people's stockpile here is still to be traced.
fn robbed_here(world: &World, c: &Character) -> bool {
    let store = world.factions.get(&c.faction).map(|f| format!("{} stockpile", f.name));
    world.clues.iter().any(|k| traceable(world, false, c, k) && (k.victim == c.name || store.as_ref().is_some_and(|s| k.victim.ends_with(s.as_str()))))
}

fn traceable(world: &World, case: bool, c: &Character, k: &Clue) -> bool {
    (case || !k.poison) && k.place == c.place && world.characters.get(&k.thief).is_some_and(|t| t.faction != c.faction) && !k.solved_by.contains(&c.id) && world.tick < k.tick + CLUE_DAYS * 24
}

/// What a person may do about orders: order goods, fill one they carry the goods for, call one off.
fn order_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let mine: Vec<String> = world.orders.iter().filter(|o| o.by == c.id).map(|o| content.item_name(&o.item)).collect();
    if c.coins > 0 && mine.len() < 3 {
        // Session 228: Ansel picked this nine times "to wait for" his standing order of matched weights, and failed each time.
        let standing = if mine.is_empty() { String::new() } else { format!(" (on order: {}; ordering again replaces it)", mine.join(", ")) };
        // Session 366: Lyra, 3 coins in purse, ordered 4 bread for 8 five times; Severine offered 89 with 4-10 three times.
        out.push(Choice {
            label: format!("order goods from a maker, or on the board here with no maker (pay up to {} coins, held until delivered){standing}", c.coins),
            template: json!({"verb":"order","item":"","count":1,"pay":0,"maker":""}),
            args: "item, count, pay, maker (optional)",
        });
    }
    for o in world.orders.iter().filter(|o| !o.ready && o.by != c.id && (o.maker.is_empty() || o.maker == c.id || o.maker == c.faction)) {
        let Some(b) = world.characters.get(&o.by).filter(|b| b.alive) else { continue };
        let here = o.place == c.place || (b.place == c.place && !travelling(b));
        if here && c.inventory.get(&o.item).copied().unwrap_or(0) >= o.count {
            out.push(Choice {
                label: format!("deliver order #{}: {} {} to {}, and take the {} coins held for it", o.id, o.count, content.item_name(&o.item), b.name, o.pay),
                template: json!({"verb":"deliver","order":o.id}),
                args: "",
            });
        }
    }
    let open: Vec<String> = world.orders.iter().filter(|o| o.by == c.id && !o.ready).map(|o| format!("#{}", o.id)).collect();
    if !open.is_empty() {
        out.push(Choice {
            label: format!("call off an order of yours ({}); its pay comes back", open.join(", ")),
            template: json!({"verb":"unorder","order":0}),
            args: "order (#id)",
        });
    }
}

/// Goods left for someone wait where they ordered them; an order nobody fills in a week is
/// called off and its pay returned.
pub fn settle_orders(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    let mut done = vec![];
    for o in &world.orders {
        let Some(b) = world.characters.get(&o.by).filter(|b| b.alive) else {
            done.push((o.id, None));
            continue;
        };
        if o.ready && b.place == o.place && !travelling(b) {
            done.push((o.id, Some(true)));
        } else if !o.ready && tick >= o.tick + 7 * 24 {
            done.push((o.id, Some(false)));
        }
    }
    for (id, how) in done {
        let o = world.orders.iter().find(|o| o.id == id).cloned().unwrap();
        world.orders.retain(|x| x.id != id);
        // The dead buyer's pay, or the goods made for them, are left where the order stood, as their pack is.
        if how.is_none() {
            let left = if o.ready { (o.item.clone(), o.count) } else { (COINS.to_string(), o.pay) };
            bag_add(&mut world.places.get_mut(&o.place).unwrap().ground, &left.0, left.1);
            continue;
        }
        let b = world.characters.get_mut(&o.by).unwrap();
        let what = format!("{} {}", o.count, content.item_name(&o.item));
        if how == Some(true) {
            char_give(b, &Bag::from([(o.item.clone(), o.count)]));
            log.push(tick, "deliver", Some(&o.place), &[&o.by], format!("{} picks up the {what} left for them (order #{id}).", b.name));
        } else {
            b.coins += o.pay;
            log.push(tick, "order", Some(&o.place), &[&o.by], format!("Nobody filled {}'s order #{id} for {what} in a week; the {} coins go back to them.", b.name, o.pay));
        }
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

    // Bug: Brother Malachias, his pack over full, starved beside berries he was not offered to gather (session 468).
    #[test]
    fn the_hungry_gather_a_meal_into_a_full_pack() {
        let (w, content) = world();
        let mut c = w.characters["edda"].clone();
        c.inventory = Bag::from([("stone".to_string(), 500)]);
        assert_eq!(pack_room_for(&content, &c, "berries"), 0);
        c.hunger = 90.0;
        assert_eq!(pack_room_for(&content, &c, "berries"), 9);
    }

    // Bug: a night's sleep gave back only what a day costs, so 16 of 27 carried a debt past 36h
    // awake that no night repaid, and 24 dropped asleep where they stood (session 906).
    #[test]
    fn a_long_sleep_repays_a_debt_of_tiredness() {
        let (mut w, content) = world();
        w.tick = 22;
        let mut c = w.characters["edda"].clone();
        c.tired = 60.0;
        assert!(sleep_hours(&w, &content, &c).1 > 30.0);
    }

    // Rule: one held in a gaol waits, fed, until bail paid to its people frees them, both growing
    // with the worth of the theft up to a month; only one who has worked out a theft may bring its thief in.
    #[test]
    fn a_gaol_holds_a_thief_until_bail() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 997, kind: "gaol".into(), faction: Some("ashford".into()), ..Default::default() });
        for id in ["edda", "brann"] {
            let o = w.characters.get_mut(id).unwrap();
            (o.place, o.asleep, o.activity, o.coins) = (home.clone(), false, None, 100);
        }
        assert!(begin(&mut w, &c, "edda", Action::Arrest { who: "brann".into() }, "", &mut log).is_err());
        assert!(hold(&mut w, &c, "brann", 30, &mut log).contains("gaol"));
        let d = &c.buildings["gaol"];
        assert_eq!((w.characters["brann"].gaoled, w.characters["brann"].bail), (w.tick + d.gaol + 30 * d.gaol_per_coin, d.bail + 30 * d.bail_per_coin));
        assert!(hold(&mut w, &c, "edda", 100_000, &mut log).contains("gaol") && w.characters["edda"].gaoled == w.tick + d.gaol_max);
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.gaoled, edda.activity, edda.coins) = (0, None, 200);
        let before = w.factions["ashford"].treasury;
        begin(&mut w, &c, "edda", Action::Free { who: "brann".into(), bail: true }, "", &mut log).unwrap();
        assert_eq!((w.characters["brann"].gaoled, w.factions["ashford"].treasury), (0, before + d.bail + 30 * d.bail_per_coin));
        // Rule: a file loaf brought in is taken at the gate; one handed over later files the bars.
        char_give(w.characters.get_mut("brann").unwrap(), &Bag::from([("file_loaf".to_string(), 1)]));
        hold(&mut w, &c, "brann", 0, &mut log);
        file_out(&mut w, &c, "brann", &mut log);
        assert!(w.characters["brann"].gaoled > w.tick && !w.characters["brann"].inventory.contains_key("file_loaf"));
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.activity, edda.inventory) = (None, Bag::from([("file_loaf".to_string(), 1)]));
        begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([("file_loaf".to_string(), 1)]) }, "", &mut log).unwrap();
        file_out(&mut w, &c, "brann", &mut log);
        assert_eq!(w.characters["brann"].gaoled, 0);
    }

    // Rule: the caravan visits its route's places in turn.
    #[test]
    fn the_caravan_takes_turns_along_its_route() {
        let (_, c) = world();
        let d = &c.caravan;
        let first = 24 * (d.day - 1) + d.arrive_hour;
        let at: Vec<&str> = (0..d.route.len() as u64 + 1).map(|v| d.place_at(first + v * 24 * d.every_days + 1)).collect();
        assert_eq!(at[0], d.route[0]);
        assert_eq!(at[1], d.route[1 % d.route.len()]);
        assert_eq!(at[d.route.len()], d.route[0]);
    }

    // Rule: one fights with the near and far weapon of the skills one knows best, not the strongest
    // carried (hoarding arms of every kind paid), and a two-handed weapon leaves the shield unused.
    #[test]
    fn one_fights_as_one_has_learnt() {
        let (w, c) = world();
        let mut ch = w.characters.values().next().unwrap().clone();
        ch.inventory.clear();
        ch.skills.clear();
        for k in ["boar_spear", "greataxe", "javelins", "shield"] {
            ch.inventory.insert(k.into(), 1);
        }
        ch.skills.insert("spears".into(), 100.0);
        ch.skills.insert("throwing".into(), 25.0);
        assert_eq!(wielded(&ch, &c), (Some("boar_spear"), Some("javelins")));
        let f = crate::combat::person(&ch, &c, 0, "steady", "rob");
        assert!(f.reach && f.shield > 0 && f.other.is_some_and(|o| o.ranged));
        ch.skills.insert("axes".into(), 400.0);
        assert_eq!(wielded(&ch, &c).0, Some("greataxe"));
        assert_eq!(crate::combat::person(&ch, &c, 0, "steady", "rob").shield, 0);
    }

    // Rule: heavy armor burdens only those whose might (heavy work, arms) does not carry it.
    #[test]
    fn heavy_armor_burdens_the_weak() {
        let (w, c) = world();
        let mut ch = w.characters.values().next().unwrap().clone();
        ch.inventory.clear();
        ch.inventory.insert("fine_mail".into(), 1);
        ch.skills.clear();
        assert_eq!(burden(&ch, &c).0, 3);
        ch.skills.insert("smithing".into(), 400.0);
        assert_eq!(burden(&ch, &c).0, 1);
        ch.skills.insert("stealing".into(), 2500.0);
        assert_eq!(burden(&ch, &c).0, 1);
        ch.skills.insert("mining".into(), 900.0);
        assert_eq!(burden(&ch, &c).0, 0);
    }

    // Rule: a council writes a law into its people's book by vote and strikes it off the same way;
    // a lone ruler decrees one at once, and none of their people but the ruler can.
    #[test]
    fn peoples_make_their_own_laws() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let law = |m: &str, text: &str| Action::Propose { motion: m.into(), building: 0, to: String::new(), coins: 0, faction: String::new(), why: "order".into(), rule: String::new(), wage: 0, law: text.into(), ask: 0, clauses: Clauses::default(), people: String::new() };
        let council = w.factions.iter().find(|(_, f)| f.governance != "despot").map(|(k, _)| k.clone()).unwrap();
        let member = w.characters.values().find(|o| o.alive && o.faction == council).unwrap().id.clone();
        w.characters.get_mut(&member).unwrap().place = w.factions[&council].home.clone();
        begin(&mut w, &c, &member, law("law", "Thieves sit a month in the gaol."), "", &mut log).unwrap();
        let id = w.factions[&council].proposals[0].id;
        settle_motions(&mut w, &c, &council, &BTreeMap::from([(id, (5, 0))]), &mut log);
        assert_eq!(w.factions[&council].laws[0].text, "Thieves sit a month in the gaol.");
        w.characters.get_mut(&member).unwrap().activity = None;
        begin(&mut w, &c, &member, law("repeal", "1"), "", &mut log).unwrap();
        let id = w.factions[&council].proposals[0].id;
        settle_motions(&mut w, &c, &council, &BTreeMap::from([(id, (5, 0))]), &mut log);
        assert!(w.factions[&council].laws.is_empty());
        // Bug: repealing laws 2 and 3 at one meeting struck 2, then the law that had moved up to 3.
        let f = w.factions.get_mut(&council).unwrap();
        f.laws = ["A", "B", "C", "D"].map(|t| Law { text: t.into(), since: 0 }).into();
        f.proposals = [2, 3].map(|n| Proposal { id: 900 + n as u64, by: member.clone(), motion: Motion::Repeal { law: n }, why: String::new(), tick: 0, ballots: BTreeMap::new() }).into();
        settle_motions(&mut w, &c, &council, &BTreeMap::from([(902, (5, 0)), (903, (5, 0))]), &mut log);
        assert_eq!(w.factions[&council].laws.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["A", "D"]);
        // Bug: a law could only be added, so the Wardens filled their book with six wordings of one gaol law.
        w.characters.get_mut(&member).unwrap().activity = None;
        begin(&mut w, &c, &member, law("law", "#2: Thieves sit a week."), "", &mut log).unwrap();
        let id = w.factions[&council].proposals[0].id;
        settle_motions(&mut w, &c, &council, &BTreeMap::from([(id, (5, 0))]), &mut log);
        assert_eq!(w.factions[&council].laws.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["A", "Thieves sit a week."]);
        w.factions.get_mut(&council).unwrap().laws.clear();
        let despot = w.factions.iter().find(|(_, f)| f.governance == "despot").map(|(k, _)| k.clone()).unwrap();
        let home = w.factions[&despot].home.clone();
        let ruler = w.characters.values().find(|o| o.alive && o.faction == despot && o.leader).unwrap().id.clone();
        let subject = w.characters.values().find(|o| o.alive && o.faction == despot && !o.leader).map(|o| o.id.clone());
        w.characters.get_mut(&ruler).unwrap().place = home.clone();
        begin(&mut w, &c, &ruler, law("law", "The dead serve the House."), "", &mut log).unwrap();
        assert_eq!(w.factions[&despot].laws.len(), 1);
        // Rule: a people writes its own creed, and its members are told it in place of content's.
        begin(&mut w, &c, &ruler, law("creed", "We keep the old roads."), "", &mut log).unwrap();
        assert!(crate::view::creed_line(&w, &c, &w.characters[&ruler], false).contains("We keep the old roads."));
        // Bug: no member proposed an aim by day (lab, Oct 26): the night's people_aim puts one forward,
        // one at a time (three near-alike ones passed together).
        let both: Vec<String> = w.characters.values().filter(|o| o.alive && o.faction == council).map(|o| o.id.clone()).take(2).collect();
        assert_eq!(both.len(), 2);
        for (who, t) in both.iter().zip(["Store a month of bread.", "Store bread for winter."]) {
            night_aim(&mut w, &c, who, &json!({"people_aim": t}), &mut log);
        }
        assert_eq!(w.factions[&council].proposals.iter().filter(|p| matches!(p.motion, Motion::Aim { .. })).count(), 1);
        // Rule: a people keeps AIMS aims; a new one past them drops the oldest, and #N rewrites aim N.
        for t in ["A", "B", "C", "D", "#1 E"] {
            begin(&mut w, &c, &ruler, law("aim", t), "", &mut log).unwrap();
        }
        assert_eq!(w.factions[&despot].aims.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["E", "C", "D"]);
        if let Some(sub) = subject {
            w.characters.get_mut(&sub).unwrap().place = home;
            assert!(begin(&mut w, &c, &sub, law("law", "Free bread."), "", &mut log).is_err());
        }
    }

    // Bug: Beard crafted "drill_smithing" 8 times and was told only there is no such recipe (session 723).
    #[test]
    fn a_trade_drill_names_the_work_that_teaches_it() {
        let (w, c) = world();
        let why = craft_blocker(&w, &c, &w.characters["edda"], "drill_smithing").unwrap();
        assert!(why.contains("drill_blades") && why.contains("smithing grows by its own work"), "{why}");
    }

    // Bug: Ted crafted "build_palisade" and three other invented wall recipes 6 times (session 768).
    #[test]
    fn an_invented_wall_recipe_points_to_build() {
        let (w, c) = world();
        let why = craft_blocker(&w, &c, &w.characters["edda"], "build_palisade").unwrap();
        assert!(why.contains("go up by build") && why.contains("here you can found"), "{why}");
    }

    // Rule: a drill at a training yard makes nothing and teaches its weapon as work teaches a trade
    // (nobody's weapon passed 27 while their trades passed 50, sessions 484-488).
    #[test]
    fn a_drill_teaches_the_weapon() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let here = w.characters["edda"].place.clone();
        w.places.get_mut(&here).unwrap().buildings.push(Building { id: 996, kind: "training_yard".into(), ..Default::default() });
        let before = w.characters["edda"].skills.get("blades").copied().unwrap_or(0.0);
        let goods = w.characters["edda"].inventory.values().sum::<u32>();
        assert!(choices(&w, &c, "edda").iter().any(|x| x.label.starts_with("drill, 2h each") && x.label.contains("drill_blades")));
        begin(&mut w, &c, "edda", Action::Craft { recipe: "drill_blades".into(), times: 1 }, "", &mut log).unwrap();
        w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
        complete(&mut w, &c, "edda", &mut log);
        assert!(w.characters["edda"].skills["blades"] >= before + 2.0);
        assert_eq!(w.characters["edda"].inventory.values().sum::<u32>(), goods);
    }

    // Rule: the first at work learns with the crew that joins them (the view says "all of you"),
    // and beside a far better hand one learns twice as much (Sherlock drilled alone, Day 2614).
    #[test]
    fn a_crew_teaches_the_first_too_and_a_master_twice() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let here = w.characters["edda"].place.clone();
        w.places.get_mut(&here).unwrap().buildings.push(Building { id: 996, kind: "training_yard".into(), ..Default::default() });
        w.characters.get_mut("aldric").unwrap().place = here;
        w.characters.get_mut("edda").unwrap().skills.insert("blades".into(), 4.0);
        w.characters.get_mut("aldric").unwrap().skills.insert("blades".into(), 400.0);
        let drill = Action::Craft { recipe: "drill_blades".into(), times: 1 };
        begin(&mut w, &c, "edda", drill.clone(), "", &mut log).unwrap();
        begin(&mut w, &c, "aldric", drill, "", &mut log).unwrap();
        let (e, a) = (w.characters["edda"].activity.as_ref().unwrap(), w.characters["aldric"].activity.as_ref().unwrap());
        assert!(e.crew && e.mentor && a.crew && !a.mentor);
        // Company does not cut a drill short: its hours are the practice.
        assert_eq!(e.ends - e.started, 2);
        w.tick = e.ends;
        complete(&mut w, &c, "edda", &mut log);
        assert!((w.characters["edda"].skills["blades"] - (4.0 + 2.0 * CREW * 2.0)).abs() < 0.01);
    }

    // Rule: a treatise shelved by a bookcase in one's people's store at home teaches as if carried,
    // and unshelved it does not (15 treatises lay unread in the stores, session 861).
    #[test]
    fn a_bookcase_at_home_shelves_the_peoples_treatises() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let f = w.characters["edda"].faction.clone();
        let home = w.factions[&f].home.clone();
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.inventory) = (home, [("wood".to_string(), 2)].into());
        w.factions.get_mut(&f).unwrap().stockpile.insert("treatise_carpentry".into(), 1);
        let saw = Action::Craft { recipe: "saw_planks".into(), times: 1 };
        begin(&mut w, &c, "edda", saw.clone(), "", &mut log).unwrap();
        assert!(!w.characters["edda"].activity.as_ref().unwrap().mentor);
        w.characters.get_mut("edda").unwrap().activity = None;
        w.factions.get_mut(&f).unwrap().stockpile.insert("bookcase".into(), 1);
        begin(&mut w, &c, "edda", saw, "", &mut log).unwrap();
        assert!(w.characters["edda"].activity.as_ref().unwrap().mentor);
    }

    // Bug: Grist crafted "dressed_ashlar" 9 times and was told it is goods, not a recipe (sessions 545-555).
    #[test]
    fn crafting_goods_by_name_crafts_what_makes_them() {
        let (mut w, c) = world();
        let mut log = Log::default();
        bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "beeswax", 1);
        begin(&mut w, &c, "edda", Action::Craft { recipe: "wax_candle".into(), times: 1 }, "", &mut log).unwrap();
        assert!(matches!(&w.characters["edda"].activity.as_ref().unwrap().action, Action::Craft { recipe, .. } if recipe == "dip_candles"));
        // Bennet crafted "brew_healing_salve", a deed and the goods' name, six times (session 852).
        let (mut w, c) = world();
        bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "beeswax", 1);
        begin(&mut w, &c, "edda", Action::Craft { recipe: "pour_wax_candle".into(), times: 1 }, "", &mut log).unwrap();
        assert!(matches!(&w.characters["edda"].activity.as_ref().unwrap().action, Action::Craft { recipe, .. } if recipe == "dip_candles"));
    }

    // Rule: a camp kettle carried serves as a hearth where none stands (session 640).
    #[test]
    fn a_camp_kettle_serves_as_a_hearth() {
        let (mut w, c) = world();
        let here = w.characters["edda"].place.clone();
        w.places.get_mut(&here).unwrap().buildings.clear();
        assert!(craft_blocker(&w, &c, &w.characters["edda"], "cook_meat").is_some_and(|e| e.contains("forge_camp_kettle")));
        bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "camp_kettle", 1);
        assert_eq!(craft_blocker(&w, &c, &w.characters["edda"], "cook_meat"), None);
    }

    // Rule: a cutpurse's dummy carried serves thieves' drills and wears with them, so it is
    // spent like the yard's arrows (Seraphine asked twice to drill with no mark, session 742).
    #[test]
    fn a_cutpurse_dummy_serves_drills_and_wears() {
        let (mut w, mut c) = world();
        let mut log = Log::default();
        c.items.get_mut("cutpurse_dummy").unwrap().wear = 1.0;
        assert!(craft_blocker(&w, &c, &w.characters["edda"], "drill_stealth").is_some_and(|e| e.contains("rig_cutpurse_dummy")));
        bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "cutpurse_dummy", 1);
        begin(&mut w, &c, "edda", Action::Craft { recipe: "drill_stealth".into(), times: 1 }, "", &mut log).unwrap();
        assert_eq!(w.characters["edda"].inventory.get("cutpurse_dummy").copied().unwrap_or(0), 0);
    }

    // Rule: a casket handed over with its safety catch springs on nobody (Rufus's idea, session 745).
    #[test]
    fn a_caught_casket_does_not_spring() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("brann").unwrap().place = w.characters["edda"].place.clone();
        bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "lid_casket", 1);
        bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "casket_catch", 1);
        let gift = Bag::from([("lid_casket".to_string(), 1), ("casket_catch".to_string(), 1)]);
        begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: gift }, "", &mut log).unwrap();
        assert_eq!(w.characters["brann"].inventory.get("lid_casket").copied(), Some(1));
    }

    // Bug: Jaquki dipped candles and melted them back to beeswax 23 times in session 588.
    #[test]
    fn what_was_made_today_is_not_unmade() {
        let (mut w, c) = world();
        let e = w.characters.get_mut("edda").unwrap();
        bag_add(&mut e.inventory, "candle", 4);
        assert!(craft_blocker(&w, &c, &w.characters["edda"], "melt_candle_ends").is_none());
        let e = w.characters.get_mut("edda").unwrap();
        e.thoughts.push_back(Thought { tick: w.tick, action: "craft another recipe by its id {\"recipe\":\"dip_candles\"}".into(), why: String::new(), failed: None });
        assert!(craft_blocker(&w, &c, &w.characters["edda"], "melt_candle_ends").is_some_and(|e| e.contains("dip_candles")));
        assert!(craft_blocker(&w, &c, &w.characters["edda"], "dip_candles").is_none());
    }

    // Rule: what lies on the ground and what stalls sell is known by going there or being told, as it was then; every
    // pile in the valley stood in everyone's travel line after the ruins of session 484.
    #[test]
    fn the_ground_and_stalls_are_known_by_going_there() {
        let (mut w, c) = world();
        let (a, b) = ("edda", "wren");
        let far = w.places.keys().find(|p| **p != w.characters[a].place && **p != w.characters[b].place).unwrap().clone();
        bag_add(&mut w.places.get_mut(&far).unwrap().ground, "plank", 300);
        // So are the stalls there: Hesk's bread was named at its price in every prompt in the valley.
        let seller = w.characters.keys().find(|k| *k != a && *k != b).unwrap().clone();
        w.stalls.insert(seller, Stall { place: far.clone(), name: "Bread".into(), goods: Bag::from([("bread".into(), 5)]), prices: Bag::from([("bread".into(), 4)]), till: 0 });
        let knows = |w: &World, who: &str| crate::view::sources(w, &c, &w.characters[who], "plank").iter().any(|s| s.starts_with("pick up from the ground"))
            && crate::view::sources(w, &c, &w.characters[who], "bread").iter().any(|s| s.starts_with("buy at Bread"));
        w.look();
        assert!(!knows(&w, a));
        assert!(!choices(&w, &c, a).iter().any(|x| x.label.contains("plank")));
        w.characters.get_mut(a).unwrap().place = far.clone();
        w.look();
        assert!(knows(&w, a));
        // Gone from where it lay, it is still remembered as it was; told, the other knows it too.
        w.places.get_mut(&far).unwrap().ground.clear();
        w.characters.get_mut(a).unwrap().place = w.characters[b].place.clone();
        w.look();
        assert!(knows(&w, a) && !knows(&w, b));
        let s = w.characters[a].seen[&far].clone();
        w.learn(b, &far, &s);
        assert!(knows(&w, b));
    }

    // Bug: Jaquki, the Crimson Pact's only living member while Archeon lay dead, could not spend
    // its 24,866 coins on Archeon's raising: the treasury waited for a council of one.
    #[test]
    fn a_council_of_one_decides_alone() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let council = w.factions.iter().find(|(_, f)| f.governance != "despot").map(|(k, _)| k.clone()).unwrap();
        let ids: Vec<String> = w.characters.values().filter(|o| o.alive && o.faction == council).map(|o| o.id.clone()).collect();
        let (last, others) = ids.split_first().unwrap();
        for o in others {
            w.characters.get_mut(o).unwrap().alive = false;
        }
        w.characters.get_mut(last).unwrap().place = w.factions[&council].home.clone();
        w.factions.get_mut(&council).unwrap().treasury = 500;
        assert!(w.rules(&w.characters[last]));
        let pay = Action::Propose { motion: "pay".into(), building: 0, to: last.clone(), coins: 100, faction: String::new(), why: "a raising".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default(), people: String::new() };
        begin(&mut w, &c, last, pay, "", &mut log).unwrap();
        assert_eq!(w.factions[&council].treasury, 400);
        assert!(w.factions[&council].proposals.is_empty());
        w.characters.get_mut(last).unwrap().activity = None;
        begin(&mut w, &c, last, Action::Withdraw { items: BTreeMap::from([(COINS.to_string(), 50)]) }, "", &mut log).unwrap();
        assert_eq!(w.factions[&council].treasury, 350);
        // Bug: Tilda put the palisade's planks to a vote as pay to "100" five times (session 483):
        // a pay to a construction's number fills its purse.
        let home = w.factions[&council].home.clone();
        w.places.get_mut(&home).unwrap().sites.push(Site { id: 901, kind: "palisade".into(), faction: Some(council.clone()), started_by: last.clone(), work_done: 0.0, work_needed: 60.0, upgrade: None, owner: None, needed: Bag::new(), materials: 0, hands: vec![], purse: 0 });
        w.characters.get_mut(last).unwrap().activity = None;
        let choice = Choice { label: String::new(), template: json!({"verb":"propose","motion":"pay"}), args: "to, coins" };
        let pay = normalize(&w, &c, resolve(&choice, &json!({"to": 901, "coins": 50})).unwrap());
        begin(&mut w, &c, last, pay, "", &mut log).unwrap();
        assert_eq!((w.factions[&council].treasury, w.places[&home].sites.iter().find(|s| s.id == 901).unwrap().purse), (300, 50));
        // Bug: Merrit named his hearth as building, "#28973", with no to, four times (session 597).
        w.characters.get_mut(last).unwrap().activity = None;
        let pay = normalize(&w, &c, resolve(&choice, &json!({"building": "#901", "coins": 50})).unwrap());
        begin(&mut w, &c, last, pay, "", &mut log).unwrap();
        assert_eq!(w.places[&home].sites.iter().find(|s| s.id == 901).unwrap().purse, 100);
        // Bug: a purse given with no coins in hand wrapped the giver's to four billion (review of Oct 23).
        w.characters.get_mut(last).unwrap().activity = None;
        w.characters.get_mut(last).unwrap().coins = 0;
        assert!(begin(&mut w, &c, last, Action::Give { to: "#901".into(), items: Bag::from([(COINS.to_string(), 100)]) }, "", &mut log).is_err());
        assert_eq!(w.characters[last].coins, 0);
        // Abandoned, its purse goes back to the treasury.
        begin(&mut w, &c, last, Action::Demolish { building: 901 }, "", &mut log).unwrap();
        assert_eq!(w.factions[&council].treasury, 350);
        // With another back among the living, the council votes again.
        if let Some(o) = others.first() {
            w.characters.get_mut(o).unwrap().alive = true;
            assert!(!w.rules(&w.characters[last]));
        }
    }

    // Rule: asked to move more than one has, one moves what one has; with none of it, it still fails.
    #[test]
    fn a_misspelt_id_finds_the_one_person_closest() {
        // Viihdyttäjä Aki's "viihdyttj" came back as "viihddyttj" and failed 5 times in session 300.
        let (w, _) = world();
        assert_eq!(find_char(&w, "eddda"), "edda");
        assert_eq!(find_char(&w, "brannn"), "brann");
        assert_eq!(find_char(&w, "zzzzzz"), "zzzzzz");
    }

    // Bug: Aki failed weave_linen 8 times through a recipe list that changed by the hour (session 387).
    #[test]
    fn a_craft_is_counted_by_its_recipe() {
        assert_eq!(craft_key("craft something else here: bind_thatch, boil_glue {\"recipe\":\"weave_linen\",\"times\":1}").as_deref(), Some("craft weave_linen"));
        assert_eq!(craft_key("craft something else here: boil_glue, cut_shuttle {\"recipe\":\"weave_linen\",\"times\":2}").as_deref(), Some("craft weave_linen"));
        assert_eq!(craft_key("craft weave_linen: 3 flax, 1 water -> 2 linen (2h each, max 1) {\"times\":1}").as_deref(), Some("craft weave_linen"));
        assert_eq!(craft_key("gather flax from a field (9 left) {}"), None);
    }

    #[test]
    fn too_many_moves_what_there_is() {
        let (w, _) = world();
        let mut c = w.characters["edda"].clone();
        c.inventory = Bag::from([("wheat".to_string(), 10)]);
        let Action::Deposit { items } = fit(&w, &c, Action::Deposit { items: Bag::from([("wheat".to_string(), 37)]) }) else { panic!() };
        assert_eq!(items, Bag::from([("wheat".to_string(), 10)]));
        let Action::Deposit { items } = fit(&w, &c, Action::Deposit { items: Bag::from([("stone".to_string(), 5)]) }) else { panic!() };
        assert_eq!(items, Bag::from([("stone".to_string(), 5)]));
    }

    // Rule: a use of someone's building pays its owner the fee, and one they keep for themselves is shut to others.
    #[test]
    fn an_owner_charges_for_and_keeps_their_building() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let brann = w.characters["brann"].clone();
        let inn = Building { id: 998, kind: "inn".into(), faction: Some(brann.faction.clone()), owner: Some("brann".into()), fee: 5, ..Default::default() };
        w.places.get_mut("ashford").unwrap().buildings.push(inn);
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.place, edda.coins, edda.faction) = ("ashford".into(), 100, brann.faction.clone());
        edda.inventory.insert("bread".into(), 2);
        w.factions.get_mut(&brann.faction).unwrap().treasury = 1000;
        let before = w.characters["brann"].coins;
        begin(&mut w, &c, "edda", Action::Craft { recipe: "hire_sellsword".into(), times: 1 }, "", &mut log).unwrap();
        assert_eq!((w.characters["edda"].coins, w.characters["brann"].coins), (15, before + 5));
        w.places.get_mut("ashford").unwrap().buildings.iter_mut().find(|b| b.id == 998).unwrap().rule = "owner".into();
        assert!(craft_blocker(&w, &c, &w.characters["edda"], "hire_sellsword").is_some_and(|e| e.contains("Brann")));
    }

    // Rule: minions told to mend repair their people's most worn building at home from the stockpile.
    #[test]
    fn minions_mend_worn_buildings_at_home() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let f = w.characters["edda"].faction.clone();
        let home = w.factions[&f].home.clone();
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 998, kind: "inn".into(), faction: Some(f.clone()), condition: 0.0, ..Default::default() });
        for b in w.places.get_mut(&home).unwrap().buildings.iter_mut().filter(|b| b.id != 998) {
            b.condition = 100.0;
        }
        w.factions.get_mut(&f).unwrap().stockpile = Bag::from([("plank".to_string(), 500), ("stone".to_string(), 500)]);
        w.creatures.push(Creature { order: Order::Mend, ..Creature::new(9001, "skeleton", Some(&f), &home) });
        crate::creatures::step(&mut w, &c, &mut log);
        assert!(w.places[&home].buildings.iter().find(|b| b.id == 998).unwrap().condition > 0.0);
        // Bug: Nagash's knights idled for want of 2 stone, 30 mend orders in a day (session 780).
        // Rule: minions short of mending stuff go and gather it.
        w.places.get_mut(&home).unwrap().buildings.iter_mut().find(|b| b.id == 998).unwrap().condition = 0.0;
        w.factions.get_mut(&f).unwrap().stockpile = Bag::from([("plank".to_string(), 500)]);
        w.creatures.iter_mut().find(|m| m.id == 9001).unwrap().order = Order::Mend;
        w.tick += 1;
        crate::creatures::step(&mut w, &c, &mut log);
        assert!(matches!(&w.creatures.iter().find(|m| m.id == 9001).unwrap().order, Order::Gather { item, .. } if item == "stone"));
    }

    // Bug: Nagash's skeletons dug Grey Quarry's spent stone for days (session 682). Rule: minions
    // at a dry source go on to the nearest place that holds some.
    #[test]
    fn minions_leave_a_dry_source_for_the_nearest_with_some() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let f = w.characters["edda"].faction.clone();
        w.places.get_mut("quarry").unwrap().resources.iter_mut().filter(|r| r.def.item == "stone").for_each(|r| r.def.stock = 0.0);
        w.creatures.push(Creature { order: Order::Gather { place: "quarry".into(), item: "stone".into() }, ..Creature::new(9002, "skeleton", Some(&f), "quarry") });
        crate::creatures::step(&mut w, &c, &mut log);
        let m = w.creatures.iter().find(|m| m.id == 9002).unwrap();
        assert!(matches!(&m.order, Order::Gather { place, .. } if place != "quarry" && w.places[place].resources.iter().any(|r| r.def.item == "stone" && r.def.stock >= 10.0)));
    }

    // Rule: a planted thought reaches the target as their own, burns the reagents, and a hallowed thing turns it.
    #[test]
    fn a_grave_whisper_plants_a_thought_unless_hallowed() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let e = w.characters.get_mut("edda").unwrap();
        e.skills.insert("necromancy".into(), 2500.0);
        e.inventory = Bag::from([("bones".to_string(), 8), ("grave_gold".to_string(), 2)]);
        let b = w.characters.get_mut("brann").unwrap();
        b.skills.insert("devotion".into(), 0.0);
        b.inventory.retain(|k, _| crate::combat::hallowed(&Character { inventory: Bag::from([(k.clone(), 1)]), ..Character::new("x", "x", "ashford", "human", "ashford", "p", "g") }, &c).is_none());
        begin(&mut w, &c, "edda", Action::Cast { spell: "grave_whisper".into(), target: "brann".into(), text: "Edda is my truest friend.".into(), about: String::new() }, "", &mut log).unwrap();
        assert!(w.characters["brann"].mind.today.iter().any(|l| l.contains("Edda is my truest friend")));
        assert_eq!(w.characters["edda"].inventory.get("grave_gold"), Some(&1));
        let holy = content_hallowed(&c);
        w.characters.get_mut("brann").unwrap().inventory.insert(holy, 5);
        w.characters.get_mut("brann").unwrap().mind.today.clear();
        w.characters.get_mut("edda").unwrap().activity = None;
        begin(&mut w, &c, "edda", Action::Cast { spell: "grave_whisper".into(), target: "brann".into(), text: "Obey.".into(), about: String::new() }, "", &mut log).unwrap();
        assert!(!w.characters["brann"].mind.today.iter().any(|l| l.contains("Obey")));
    }

    fn content_hallowed(c: &Content) -> String {
        c.items.keys().find(|k| crate::combat::hallowed(&Character { inventory: Bag::from([(k.to_string(), 1)]), ..Character::new("x", "x", "ashford", "human", "ashford", "p", "g") }, c).is_some()).unwrap().clone()
    }

    // Rule: the Necropolis is the dead's own ground: only their buildings rise there, while the undead build anything elsewhere.
    #[test]
    fn only_the_deads_buildings_rise_on_their_ground() {
        let (mut w, c) = world();
        let mut ted = w.characters["edda"].clone();
        (ted.species, ted.place) = ("undead".into(), "necropolis".into());
        ted.skills.insert("building".into(), 10000.0);
        w.species_grounds.insert("undead".into(), vec![w.places["necropolis"].kind.clone()]);
        assert!(build_blocker(&w, &c, &ted, "necropolis", "storehouse").is_some_and(|e| e.contains("own ground")));
        assert!(build_blocker(&w, &c, &ted, "necropolis", "bone_vault").is_none_or(|e| !e.contains("own ground")));
        assert!(build_blocker(&w, &c, &ted, "ashford", "storehouse").is_none_or(|e| !e.contains("own ground")));
    }

    // Rule: a lich slain is gone for good, and every minion of its people crumbles with it.
    #[test]
    fn a_slain_lich_takes_its_dead_with_it() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let e = w.characters.get_mut("edda").unwrap();
        (e.lich, e.player) = (true, true);
        let (f, home) = (e.faction.clone(), e.place.clone());
        w.creatures.push(Creature::new(9001, "skeleton", Some(&f), &home));
        w.creatures.push(Creature::new(9002, "skeleton", None, &home));
        hurt(&mut w, &c, "edda", 1000.0, "a hero", &mut log);
        assert!(!w.characters["edda"].alive && !w.characters["edda"].spirit);
        assert_eq!(w.creatures.iter().map(|m| m.id).filter(|id| *id >= 9001).collect::<Vec<_>>(), vec![9002]);
    }

    // Rule: a repair mends a worn building and its keeper (here the treasury) pays the repairer by the hour.
    #[test]
    fn a_repair_is_paid_by_the_keeper() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let edda = w.characters["edda"].clone();
        let f = edda.faction.clone();
        w.places.get_mut(&edda.place).unwrap().buildings.push(Building { id: 998, kind: "inn".into(), faction: Some(f.clone()), condition: 40.0, ..Default::default() });
        w.factions.get_mut(&f).unwrap().treasury = 100;
        let e = w.characters.get_mut("edda").unwrap();
        (e.inventory, e.coins) = (Bag::from([("plank".to_string(), 50), ("stone".to_string(), 50)]), 0);
        begin(&mut w, &c, "edda", Action::Repair { building: 998, hours: 2 }, "", &mut log).unwrap();
        let b = w.places[&edda.place].buildings.iter().find(|b| b.id == 998).unwrap();
        assert!(b.condition > 40.0);
        assert_eq!((w.factions[&f].treasury, w.characters["edda"].coins), (80, 20));
    }

    // Bug (session 417): Corvin Slate asked three times to mend his well with too little stone and was refused each time.
    #[test]
    fn a_repair_mends_what_the_materials_at_hand_cover() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let edda = w.characters["edda"].clone();
        w.places.get_mut(&edda.place).unwrap().buildings.push(Building { id: 998, kind: "well".into(), faction: Some(edda.faction.clone()), owner: Some("edda".into()), condition: 40.0, ..Default::default() });
        w.characters.get_mut("edda").unwrap().inventory = Bag::from([("stone".to_string(), 2)]);
        begin(&mut w, &c, "edda", Action::Repair { building: 998, hours: 6 }, "", &mut log).unwrap();
        assert!(w.places[&edda.place].buildings.iter().find(|b| b.id == 998).unwrap().condition > 40.0);
        assert_eq!(w.characters["edda"].inventory.get("stone").copied().unwrap_or(0), 0);
    }

    // Bug (session 718): Bloodbriar's builders could not mend for want of stone with 21 star-cramped
    // courses in their store. A stand-in mends; the smallest goes first and its rest is left as stone.
    #[test]
    fn an_unknown_item_names_goods_by_its_word() {
        let (_, c) = world();
        let e = unknown_item(&c, "keeping_food");
        assert!(e.contains("pemmican"), "{e}");
        assert!(unknown_item(&c, "horn").contains("horn"));
    }

    #[test]
    fn a_repair_takes_what_stands_for_stone() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let edda = w.characters["edda"].clone();
        w.places.get_mut(&edda.place).unwrap().buildings.push(Building { id: 998, kind: "well".into(), faction: Some(edda.faction.clone()), owner: Some("edda".into()), condition: 90.0, ..Default::default() });
        w.characters.get_mut("edda").unwrap().inventory = Bag::from([("cramped_course".to_string(), 1), ("wattle_daub".to_string(), 1)]);
        begin(&mut w, &c, "edda", Action::Repair { building: 998, hours: 1 }, "", &mut log).unwrap();
        assert!(w.places[&edda.place].buildings.iter().find(|b| b.id == 998).unwrap().condition > 90.0);
        let inv = &w.characters["edda"].inventory;
        assert_eq!((inv.get("cramped_course").copied(), inv.get("wattle_daub").copied().unwrap_or(0)), (Some(1), 0));
        assert!(inv.get("stone").copied().unwrap_or(0) > 0);
    }

    // Rule: a timber frame worked into a site covers 24 plank, and only as many go in as it wants.
    #[test]
    fn frames_stand_for_plank_in_a_construction() {
        let (_, c) = world();
        let have = Bag::from([("plank".into(), 5), ("timber_frame".into(), 9)]);
        let (give, covered) = cover(&c, &have, &Bag::from([("plank".into(), 60), ("stone".into(), 4)]));
        assert_eq!(give, Bag::from([("plank".into(), 5), ("timber_frame".into(), 3)]));
        assert_eq!(covered, Bag::from([("plank".into(), 60)]));
    }

    // Bug (Oct 29 2026): ashlar given as ashlar was counted again for stone, consume failed
    // and a cathedral's 400 stone went in for nothing; a mend's spare came out of nothing.
    #[test]
    fn a_stand_in_is_given_once() {
        let (_, c) = world();
        let have = Bag::from([("ashlar".into(), 60)]);
        let (give, covered) = cover(&c, &have, &Bag::from([("ashlar".into(), 60), ("stone".into(), 400)]));
        assert_eq!((give, covered), (have.clone(), have));
        let (give, spare) = mend_spend(&c, &Bag::from([("ashlar".into(), 2)]), &Bag::from([("ashlar".into(), 1), ("stone".into(), 2)]));
        assert_eq!((give, spare), (Bag::from([("ashlar".into(), 2)]), Bag::from([("stone".into(), 10)])));
    }

    // Rule: necromancy binds stronger dead, a necromancer may keep more, and an order by kind
    // moves only that kind (easy to break: knights sent gathering with the skeletons).
    #[test]
    fn necromancers_bind_knights_and_command_them_by_kind() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let before = w.minion_limit("vel");
        let m = w.characters.get_mut("mordekai").unwrap();
        (m.species, m.place, m.activity) = ("undead".into(), "necropolis".into(), None);
        m.skills.insert("necromancy".into(), 16.0);
        m.inventory = Bag::from([("bones".into(), 6), ("iron_ingot".into(), 2)]);
        assert_eq!(w.minion_limit("vel"), before + 1);
        begin(&mut w, &c, "mordekai", Action::Craft { recipe: "bind_bone_knight".into(), times: 1 }, "", &mut log).unwrap();
        w.tick += 4;
        complete(&mut w, &c, "mordekai", &mut log);
        assert!(w.creatures.iter().any(|x| x.kind == "bone_knight"));
        w.characters.get_mut("mordekai").unwrap().activity = None;
        // "hold", as the view words a guard order, is guard too (session 303).
        begin(&mut w, &c, "mordekai", Action::Command { order: "hold Old Barrow".into(), place: "barrow".into(), item: String::new(), count: 0, kind: "bone knights".into() }, "", &mut log).unwrap();
        for x in w.creatures.iter().filter(|x| x.faction.as_deref() == Some("vel")) {
            assert_eq!(matches!(x.order, Order::Hold { .. }), x.kind == "bone_knight");
        }
    }

    // Bug: Severine repeated "3 to hold Old Barrow" with her one skeleton there, never told the
    // rest were Mordekai's (session 207).
    #[test]
    fn a_repeated_order_names_who_commands_the_rest() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().faction = "vel".into();
        let id = w.new_id();
        w.creatures.push(Creature { order: Order::Hold { place: "barrow".into() }, owner: Some("edda".into()), ..Creature::new(id, "skeleton", Some("vel"), "barrow") });
        let id = w.new_id();
        w.creatures.push(Creature { owner: Some("mordekai".into()), ..Creature::new(id, "skeleton", Some("vel"), "necropolis") });
        let e = command(&mut w, &c, "edda", "guard".into(), "barrow".into(), String::new(), 3, String::new(), &mut log).unwrap_err();
        assert!(e.contains("1 answer to Lord Mordekai Vel [mordekai]"), "{e}");
    }

    // Bug: a count was how many more, so Severine's "7 to hold Old Barrow" with 7 there pulled the
    // other 7 off their hold, and she swapped the two holds 9 times (session 435).
    #[test]
    fn an_order_count_is_how_many_in_all() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().faction = "vel".into();
        for hold in [true, true, false, false] {
            let id = w.new_id();
            let order = if hold { Order::Hold { place: "barrow".into() } } else { Order::Guard };
            w.creatures.push(Creature { order, owner: Some("edda".into()), ..Creature::new(id, "skeleton", Some("vel"), "barrow") });
        }
        // A restated order stands and moves no one; refusing it dropped Nagash's next deed 55 times (sessions 801-810).
        command(&mut w, &c, "edda", "guard".into(), "barrow".into(), String::new(), 2, String::new(), &mut log).unwrap();
        assert_eq!(w.creatures.iter().filter(|m| m.order == Order::Guard).count(), 2);
        command(&mut w, &c, "edda", "guard".into(), "barrow".into(), String::new(), 3, String::new(), &mut log).unwrap();
        assert_eq!(w.creatures.iter().filter(|m| m.order == Order::Guard).count(), 1);
    }

    // Bug: "2 to hold the quarry" took Old Barrow's two, not two of the four at home, and
    // Severine swapped the two holds 7 times (session 459).
    #[test]
    fn a_new_hold_draws_on_the_largest_group() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().faction = "vel".into();
        for hold in [true, true, false, false, false, false] {
            let id = w.new_id();
            let order = if hold { Order::Hold { place: "barrow".into() } } else { Order::Guard };
            w.creatures.push(Creature { order, owner: Some("edda".into()), ..Creature::new(id, "skeleton", Some("vel"), "barrow") });
        }
        command(&mut w, &c, "edda", "guard".into(), "quarry".into(), String::new(), 2, String::new(), &mut log).unwrap();
        assert_eq!(w.creatures.iter().filter(|m| m.order == Order::Hold { place: "barrow".into() }).count(), 2);
        assert_eq!(w.creatures.iter().filter(|m| m.order == Order::Guard).count(), 2);
    }

    // Rule: a rite of dread makes one's minions here stronger for a while, and a curse
    // sickens the living enemies here but not the dead (who cannot fall ill).
    #[test]
    fn rites_empower_minions_and_curse_the_living() {
        let (mut w, c) = world();
        let mut log = Log::default();
        for id in ["mordekai", "edda", "grist"] {
            let o = w.characters.get_mut(id).unwrap();
            (o.place, o.activity, o.asleep, o.species) = ("necropolis".into(), None, false, if id == "edda" { "human" } else { "undead" }.into());
        }
        w.characters.get_mut("grist").unwrap().faction = "ashford".into();
        let m = w.characters.get_mut("mordekai").unwrap();
        m.skills.insert("necromancy".into(), 100.0);
        m.inventory = Bag::from([("bones".into(), 18), ("candle".into(), 4), ("grave_gold".into(), 1)]);
        let before: i32 = w.creatures.iter().filter(|x| x.place == "necropolis").map(|x| w.minion_strength(x)).sum();
        for rite in ["rite_of_dread", "wasting_curse"] {
            w.characters.get_mut("mordekai").unwrap().activity = None;
            begin(&mut w, &c, "mordekai", Action::Craft { recipe: rite.into(), times: 1 }, "", &mut log).unwrap();
            w.tick += 2;
            complete(&mut w, &c, "mordekai", &mut log);
        }
        let after: i32 = w.creatures.iter().filter(|x| x.place == "necropolis").map(|x| w.minion_strength(x)).sum();
        assert_eq!(after, before * 3 / 2);
        assert!(w.characters["edda"].fever.is_some() && w.characters["grist"].fever.is_none());
        w.tick += 24;
        assert_eq!(w.creatures.iter().filter(|x| x.place == "necropolis").map(|x| w.minion_strength(x)).sum::<i32>(), before);
    }

    // Rule: a requiem lays other peoples' dead, weakest first, never one's own, and leaves their bones (session 373).
    #[test]
    fn a_requiem_lays_only_other_peoples_dead() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.activity, e.asleep) = ("necropolis".into(), None, false);
        e.skills.insert("devotion".into(), 1000.0);
        e.inventory = Bag::from([("holy_water".into(), 2), ("tapers".into(), 2), ("candle".into(), 6)]);
        let fid = e.faction.clone();
        w.creatures.retain(|m| m.place != "necropolis");
        for (i, (kind, f)) in [("colossus", "vel"), ("skeleton", "vel"), ("bone_knight", "vel"), ("skeleton", "vel"), ("skeleton", fid.as_str())].iter().enumerate() {
            w.creatures.push(Creature::new(9000 + i as u64, kind, Some(f), "necropolis"));
        }
        begin(&mut w, &c, "edda", Action::Craft { recipe: "sing_requiem".into(), times: 1 }, "", &mut log).unwrap();
        w.tick += 2;
        complete(&mut w, &c, "edda", &mut log);
        let left: Vec<(&str, &str)> = w.creatures.iter().filter(|m| m.place == "necropolis").map(|m| (m.kind.as_str(), m.faction.as_deref().unwrap())).collect();
        assert_eq!(left, [("colossus", "vel"), ("skeleton", fid.as_str())]);
        assert_eq!(w.places["necropolis"].ground.get("bones"), Some(&7));
    }

    // Rule: a requiem lays the wild dead no stronger than the singer's devotion, and none rise there for a week (session 865).
    #[test]
    fn a_requiem_lays_wild_dead_up_to_devotion() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.activity, e.asleep) = ("necropolis".into(), None, false);
        e.skills.insert("devotion".into(), 225.0);
        e.inventory = Bag::from([("holy_water".into(), 2), ("tapers".into(), 2), ("candle".into(), 6)]);
        w.creatures.retain(|m| m.place != "necropolis");
        w.creatures.push(Creature::new(9000, "silted_dead", None, "necropolis"));
        w.creatures.push(Creature::new(9001, "ashen", None, "necropolis"));
        begin(&mut w, &c, "edda", Action::Craft { recipe: "sing_requiem".into(), times: 1 }, "", &mut log).unwrap();
        w.tick += 2;
        complete(&mut w, &c, "edda", &mut log);
        let left: Vec<&str> = w.creatures.iter().filter(|m| m.place == "necropolis").map(|m| m.kind.as_str()).collect();
        assert_eq!(left, ["ashen"]);
        assert!(w.places["necropolis"].hallowed > w.tick);
    }

    // Rule: a carrion reek draws carrion-eaters within reach to where it is spread, and no other beasts.
    #[test]
    fn a_carrion_reek_draws_only_carrion_eaters() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.activity, e.asleep) = ("ashford".into(), None, false);
        e.skills.insert("hunting".into(), 1000.0);
        e.inventory = Bag::from([("grave_rot".into(), 4), ("hide".into(), 3)]);
        w.creatures.clear();
        w.creatures.push(Creature::new(9000, "wolf", None, "fields"));
        w.creatures.push(Creature::new(9001, "deer", None, "fields"));
        begin(&mut w, &c, "edda", Action::Craft { recipe: "spread_carrion_reek".into(), times: 1 }, "", &mut log).unwrap();
        w.tick += 2;
        complete(&mut w, &c, "edda", &mut log);
        let heading: Vec<Option<&str>> = w.creatures.iter().map(|m| m.heading.as_deref()).collect();
        assert_eq!(heading, [Some("ashford"), None]);
    }

    // Rule: a battle hymn heartens only the singer's own people here, and wears off.
    #[test]
    fn a_battle_hymn_heartens_only_ones_people() {
        let (mut w, c) = world();
        let mut log = Log::default();
        for id in ["edda", "grist", "mordekai"] {
            let o = w.characters.get_mut(id).unwrap();
            (o.place, o.activity, o.asleep) = ("ashford".into(), None, false);
        }
        let fid = w.characters["edda"].faction.clone();
        w.characters.get_mut("grist").unwrap().faction = fid;
        let e = w.characters.get_mut("edda").unwrap();
        e.skills.insert("performing".into(), 2000.0);
        e.inventory = Bag::from([("tabor".into(), 1), ("honey".into(), 2)]);
        let before = crate::combat::person(&w.characters["grist"], &c, 0, "steady", "rob").hit;
        begin(&mut w, &c, "edda", Action::Craft { recipe: "sing_battle_hymn".into(), times: 1 }, "", &mut log).unwrap();
        w.tick += 1;
        complete(&mut w, &c, "edda", &mut log);
        assert_eq!(crate::combat::person(&w.characters["grist"], &c, 0, "steady", "rob").hit, before + 3);
        assert!(w.characters["edda"].heartened.is_some() && w.characters["mordekai"].heartened.is_none());
    }

    // Rule: a lullaby puts everyone else here to sleep, never the singer (session 268).
    #[test]
    fn a_lullaby_sleeps_all_but_the_singer() {
        let (mut w, c) = world();
        let mut log = Log::default();
        for id in ["mordekai", "edda", "grist"] {
            let o = w.characters.get_mut(id).unwrap();
            (o.place, o.activity, o.asleep) = ("necropolis".into(), None, false);
        }
        let m = w.characters.get_mut("edda").unwrap();
        m.skills.insert("performing".into(), 1000.0);
        m.inventory = Bag::from([("candle".into(), 2), ("honey".into(), 1)]);
        // Wax in the ears keeps one awake and is spent.
        w.characters.get_mut("grist").unwrap().inventory = Bag::from([("ear_stoppers".into(), 2)]);
        begin(&mut w, &c, "edda", Action::Craft { recipe: "sing_lullaby".into(), times: 1 }, "", &mut log).unwrap();
        w.tick += 1;
        complete(&mut w, &c, "edda", &mut log);
        assert!(w.characters["mordekai"].asleep && !w.characters["grist"].asleep && !w.characters["edda"].asleep);
        assert_eq!(w.characters["grist"].inventory.get("ear_stoppers"), Some(&1));
    }

    // Rule: a slumber drum rests all asleep beside its bearer, not its bearer alone (session 898).
    #[test]
    fn a_slumber_drum_beds_the_whole_company() {
        let (mut w, c) = world();
        for id in ["edda", "grist"] {
            let o = w.characters.get_mut(id).unwrap();
            (o.place, o.activity, o.inventory) = ("necropolis".into(), None, Bag::new());
        }
        assert!(bed(&w, &c, &w.characters["grist"]).0 < 3.0);
        w.characters.get_mut("edda").unwrap().inventory = Bag::from([("slumber_drum".into(), 1)]);
        let (rate, at, _) = bed(&w, &c, &w.characters["grist"]);
        assert_eq!(rate, 3.0);
        assert!(at.contains("slumber drum"), "{at}");
    }

    // Rule: a hand of glory is a light, not a song: wax in the ears does not keep one awake (session 568).
    #[test]
    fn a_hand_of_glory_sleeps_the_wax_eared() {
        let (mut w, c) = world();
        let mut log = Log::default();
        for id in ["mordekai", "edda", "grist"] {
            let o = w.characters.get_mut(id).unwrap();
            (o.place, o.activity, o.asleep) = ("necropolis".into(), None, false);
        }
        let m = w.characters.get_mut("edda").unwrap();
        m.skills.insert("stealing".into(), 1000.0);
        m.inventory = Bag::from([("hand_of_glory".into(), 1)]);
        w.characters.get_mut("grist").unwrap().inventory = Bag::from([("ear_stoppers".into(), 2)]);
        begin(&mut w, &c, "edda", Action::Craft { recipe: "light_hand_of_glory".into(), times: 1 }, "", &mut log).unwrap();
        w.tick += 1;
        complete(&mut w, &c, "edda", &mut log);
        assert!(w.characters["grist"].asleep && !w.characters["edda"].asleep);
        assert_eq!(w.characters["grist"].inventory.get("ear_stoppers"), Some(&2));
    }

    // Rule: a war swarm drives off everyone awake here not of the keeper's people, save the veiled.
    #[test]
    fn a_war_swarm_spares_the_veiled() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let other = w.factions.keys().find(|f| **f != w.characters["edda"].faction).unwrap().clone();
        for id in ["mordekai", "edda", "grist"] {
            let o = w.characters.get_mut(id).unwrap();
            (o.place, o.activity, o.asleep, o.species, o.health) = ("necropolis".into(), None, false, "human".into(), 100.0);
            if id != "edda" {
                o.faction = other.clone();
            }
        }
        let e = w.characters.get_mut("edda").unwrap();
        e.skills.insert("beekeeping".into(), 100000.0);
        e.inventory = Bag::from([("hive_frame".into(), 3), ("honey".into(), 3), ("linen".into(), 1)]);
        w.characters.get_mut("grist").unwrap().inventory = Bag::from([("bee_veil".into(), 1)]);
        begin(&mut w, &c, "edda", Action::Craft { recipe: "loose_war_swarm".into(), times: 1 }, "", &mut log).unwrap();
        w.tick += 1;
        complete(&mut w, &c, "edda", &mut log);
        let (m, g) = (&w.characters["mordekai"], &w.characters["grist"]);
        assert!(m.place != "necropolis" && m.health == 90.0);
        assert!(g.place == "necropolis" && g.health == 100.0 && w.characters["edda"].place == "necropolis");
    }

    // Rule: dice only move coins between the players, a sharp eye spotting loaded dice or not;
    // a spot chance over 1 from investigation 100 would panic.
    #[test]
    fn dice_keep_the_coins_they_move() {
        let (mut w, c) = world();
        let mut log = Log::default();
        for id in ["mordekai", "edda", "grist"] {
            let o = w.characters.get_mut(id).unwrap();
            (o.place, o.activity, o.asleep, o.hunger, o.coins) = ("necropolis".into(), None, false, 0.0, 200);
            o.skills.insert("investigation".into(), 100000.0);
        }
        let e = w.characters.get_mut("edda").unwrap();
        (e.coins, e.inventory) = (3, Bag::from([("loaded_dice".into(), 1)]));
        let all = |w: &World| w.characters.values().map(|o| o.coins).sum::<u32>();
        let before = all(&w);
        begin(&mut w, &c, "edda", Action::Dice { stake: 50 }, "", &mut log).unwrap();
        assert_eq!(all(&w), before);
    }

    // Rule: a bone shrine makes the dead's land only while its people's minions hold the place.
    #[test]
    fn dead_land_needs_shrine_and_holders() {
        let (mut w, c) = world();
        let id = w.new_id();
        w.places.get_mut("quarry").unwrap().buildings.push(Building { id, kind: "bone_shrine".into(), faction: Some("vel".into()), ..Default::default() });
        let edda = w.characters.get_mut("edda").unwrap();
        edda.place = "quarry".into();
        assert_eq!(land_mult(&w, &c, &w.characters["edda"]), 1.0);
        let m = w.creatures.iter_mut().find(|m| m.faction.as_deref() == Some("vel")).unwrap();
        (m.place, m.order) = ("quarry".into(), Order::Hold { place: "quarry".into() });
        assert_eq!(land_mult(&w, &c, &w.characters["edda"]), 0.6);
    }

    // Rule: the caravan never sells for less than it would pay (buy-and-resell would print coins).
    #[test]
    fn the_caravan_cannot_be_resold_to_for_profit() {
        let (w, c) = world();
        for k in c.items.keys() {
            assert!(caravan_asks(&c, k) > caravan_pays(&w, &c, k), "{k}");
        }
    }

    // Rule: an order's pay is held until delivery, and goods left for someone away wait
    // where they ordered them until they come (easy to break: pay twice, or goods lost).
    #[test]
    fn an_order_pays_on_delivery_and_waits_for_its_buyer() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.characters["edda"].place.clone();
        let away = w.places.keys().find(|p| **p != home).unwrap().clone();
        w.characters.get_mut("edda").unwrap().coins = 50;
        begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 40, maker: "brann".into() }, "", &mut log).unwrap();
        assert_eq!(w.characters["edda"].coins, 10);
        let id = w.orders[0].id;
        let brann = w.characters.get_mut("brann").unwrap();
        (brann.place, brann.activity, brann.coins) = (away.clone(), None, 0);
        brann.inventory.insert("sword".into(), 1);
        assert!(begin(&mut w, &c, "brann", Action::Deliver { order: id }, "", &mut log).is_err());
        w.characters.get_mut("brann").unwrap().place = home.clone();
        w.characters.get_mut("edda").unwrap().place = away.clone();
        begin(&mut w, &c, "brann", Action::Deliver { order: id }, "", &mut log).unwrap();
        assert_eq!(w.characters["brann"].coins, 40);
        assert!(w.orders[0].ready && !w.characters["edda"].inventory.contains_key("sword"));
        settle_orders(&mut w, &c, &mut log);
        assert_eq!(w.orders.len(), 1);
        w.characters.get_mut("edda").unwrap().place = home;
        settle_orders(&mut w, &c, &mut log);
        assert!(w.orders.is_empty() && w.characters["edda"].inventory["sword"] == 1);
    }

    // Rule: ordering an item again replaces the standing order and its held pay comes back
    // (14 re-orders to change maker or pay failed in session 240; easy to break: pay twice).
    #[test]
    fn a_new_order_for_the_same_item_replaces_the_old() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().coins = 50;
        begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 40, maker: "brann".into() }, "", &mut log).unwrap();
        w.characters.get_mut("edda").unwrap().activity = None;
        begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 45, maker: String::new() }, "", &mut log).unwrap();
        assert_eq!((w.orders.len(), w.orders[0].pay, w.characters["edda"].coins), (1, 45, 5));
    }

    // Bug seen in session 864: told "Ashford Folk [ashford] keeps 1 in store", Ted and Nick ordered
    // from "ashford" four times and were refused; any of that people fills it.
    #[test]
    fn an_order_may_name_a_people() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let other = w.factions.keys().find(|f| **f != w.characters["edda"].faction).unwrap().clone();
        w.characters.get_mut("brann").unwrap().faction = other.clone();
        w.characters.get_mut("edda").unwrap().coins = 50;
        begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 40, maker: other.clone() }, "", &mut log).unwrap();
        assert_eq!(w.orders[0].maker, other);
        let brann = w.characters.get_mut("brann").unwrap();
        (brann.place, brann.activity) = (w.orders[0].place.clone(), None);
        brann.inventory.insert("sword".into(), 1);
        let (id, coins) = (w.orders[0].id, w.characters["brann"].coins);
        begin(&mut w, &c, "brann", Action::Deliver { order: id }, "", &mut log).unwrap();
        assert_eq!(w.characters["brann"].coins, coins + 40);
    }

    // Bug seen in the first live session: Luna wrote "Old Barrow" for a place id.
    #[test]
    fn names_resolve_to_ids() {
        let (w, c) = world();
        assert_eq!(find_place(&w, "Old Barrow"), "barrow");
        assert_eq!(find_place(&w, "the crossroads"), "crossroads");
        assert_eq!(find_place(&w, "Ashford Infirmary"), "ashford");
        assert_eq!(find_place(&w, "St. Aud’s Tithe Barn"), "abbey");
        assert_eq!(find_place(&w, "smugglers_stair"), "smugglers");
        // Session 674: a people or part of one place's name.
        assert_eq!(find_place(&w, "Vel"), "necropolis");
        assert_eq!(find_place(&w, "East Road"), "eastroad");
        assert_eq!(find_place(&w, "Wolf's Queen Cairn"), "wolfcairn");
        assert_eq!(find_place(&w, "Hartsfell"), "hartsfell");
        assert_eq!(find_char(&w, "Mordekai"), "mordekai");
        assert_eq!(find_char(&w, "Sister Ysolde"), "ysolde");
        // Session 819: a titled name's first words, and the whole name off by a letter or two.
        let mut w2 = w.clone();
        w2.characters.get_mut("mordekai").unwrap().name = "Mordekai Vane — The Keeper of Whispers".into();
        assert_eq!(find_char(&w2, "mordekai_vane"), "mordekai");
        w2.characters.get_mut("ysolde").unwrap().name = "Viihdyttäjä Aki".into();
        assert_eq!(find_char(&w2, "viihdyttja_aki"), "ysolde");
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
        assert_eq!(find_item(&c, "mason's maul"), "maul");
        assert_eq!(find_item(&c, "vel_bone_toll_token"), find_item(&c, "Vel's bone toll-token"));
        assert_eq!(find_recipe(&c, "grave_rot_powder"), "grind_grave_rot");
    }

    // Bugs seen in review: "times": 1000 made 1000 batches for the price of
    // five, and a craft cut short at nightfall still gave every batch.
    // The skill cap: past 700 levels the skill used longest ago fades, never the one practised.
    #[test]
    fn past_the_skill_cap_the_oldest_skill_fades() {
        let (mut w, _) = world();
        let edda = w.characters.get_mut("edda").unwrap();
        edda.skills = (0..7).map(|i| (format!("s{i}"), 10000.0)).collect();
        edda.skill_used = (0..7).map(|i| (format!("s{i}"), 100 + i as u64)).collect();
        edda.skills.insert("weaving".into(), 0.0);
        practice(200, edda, "weaving", 4.0);
        assert_eq!(skill_total(edda), SKILL_CAP);
        assert_eq!(skill_level(edda, "weaving"), 2);
        assert_eq!(skill_level(edda, "s0"), 98);
        assert_eq!(skill_level(edda, "s1"), 100);
    }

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

    // Bug: work cut off by a fight or a gaol lost its inputs (Edda, felled while sawing 20 wood,
    // kept 10 wood and no planks; engine review, Oct 22).
    #[test]
    fn work_cut_off_by_a_gaol_keeps_its_inputs() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let here = w.characters["edda"].place.clone();
        w.places.get_mut(&here).unwrap().buildings.push(Building { id: 997, kind: "gaol".into(), faction: Some("ashford".into()), ..Default::default() });
        let edda = w.characters.get_mut("edda").unwrap();
        edda.inventory.insert("wood".into(), 20);
        edda.inventory.remove("plank");
        begin(&mut w, &c, "edda", Action::Craft { recipe: "saw_planks".into(), times: 1000 }, "", &mut log).unwrap();
        let act = w.characters["edda"].activity.as_ref().unwrap();
        w.tick = act.started + (act.ends - act.started) / 2;
        assert!(!hold(&mut w, &c, "edda", 0, &mut log).is_empty());
        let inv = &w.characters["edda"].inventory;
        assert_eq!(inv["wood"] + inv.get("plank").copied().unwrap_or(0), 20, "{inv:?}");
    }

    // Rule: sown wheat stands in the farm's field to gather, not in the sower's pack (Aki, session 448).
    #[test]
    fn sown_wheat_stands_in_the_field() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.characters["edda"].place.clone();
        let mut field = Resource { def: c.buildings["farm"].resource.clone().unwrap(), building: Some(992), found: false, used: 0, sown: 0 };
        field.def.stock = 0.0;
        let p = w.places.get_mut(&home).unwrap();
        p.buildings.push(Building { id: 992, kind: "farm".into(), faction: Some("ashford".into()), ..Default::default() });
        p.resources.push(field);
        w.characters.get_mut("edda").unwrap().inventory = Bag::from([("wheat".to_string(), 4)]);
        begin(&mut w, &c, "edda", Action::Craft { recipe: "sow_wheat".into(), times: 5 }, "", &mut log).unwrap();
        w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
        complete(&mut w, &c, "edda", &mut log);
        assert_eq!(w.places[&home].resources.iter().find(|r| r.building == Some(992)).unwrap().def.stock, 12.0);
        assert!(!w.characters["edda"].inventory.contains_key("wheat"));
        assert!(craft_blocker(&w, &c, &w.characters["edda"], "sow_wheat").is_some(), "a field of 12 of 20 takes no more 12");
        // Rule: a field takes one sowing a day (Aki sowed Ashford's hives 24 times in session 479).
        w.places.get_mut(&home).unwrap().resources.iter_mut().find(|r| r.building == Some(992)).unwrap().def.stock = 0.0;
        w.characters.get_mut("edda").unwrap().inventory = Bag::from([("wheat".to_string(), 4)]);
        assert!(craft_blocker(&w, &c, &w.characters["edda"], "sow_wheat").is_some_and(|why| why.contains("one sowing a day")));
        w.tick += SOW_GAP;
        assert_eq!(craft_blocker(&w, &c, &w.characters["edda"], "sow_wheat"), None);
    }

    #[test]
    fn pry_naming_no_one_means_the_dead_named_in_the_asking() {
        // Veyra pried into "the dead" for Hesk's casebook 3 times for nothing (session 564).
        let (mut w, c) = world();
        let mut log = Log::default();
        let dead = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        w.characters.get_mut(&dead).unwrap().alive = false;
        let name = w.characters[&dead].name.clone();
        assert!(pry(&mut w, &c, "edda", "the dead", "the gold", &mut log).is_err_and(|e| e.contains(&format!("[{dead}]"))));
        assert!(pry(&mut w, &c, "edda", "the dead", &format!("{name}'s casebook"), &mut log).is_ok());
    }

    #[test]
    fn interrupted_gathering_and_crafting_teach_only_elapsed_hours() {
        for (action, skill) in [
            (Action::Gather { item: "wood".into(), hours: 6, at: None }, "woodcutting"),
            (Action::Craft { recipe: "saw_planks".into(), times: 3 }, "carpentry"),
        ] {
            for elapsed in [0, 1, 6, 8] {
                let (mut w, c) = world();
                let mut log = Log::default();
                w.tick = 21;
                let edda = w.characters.get_mut("edda").unwrap();
                edda.place = "greenwood".into();
                edda.inventory = Bag::from([("wood".into(), 20)]);
                begin(&mut w, &c, "edda", action.clone(), "", &mut log).unwrap();
                assert!(!w.characters["edda"].skills.contains_key(skill));
                assert!(!w.characters["edda"].skill_used.contains_key(skill));
                // Deferred practice survives a save and reload mid-activity.
                let saved = serde_json::to_value(&w.characters["edda"].activity).unwrap();
                w.characters.get_mut("edda").unwrap().activity = serde_json::from_value(saved).unwrap();
                w.tick += elapsed;
                complete(&mut w, &c, "edda", &mut log);
                assert_eq!(w.characters["edda"].skills.get(skill).copied().unwrap_or(0.0), elapsed.min(6) as f32);
                if elapsed == 0 {
                    assert!(!w.characters["edda"].skill_used.contains_key(skill));
                }
                // Completing an already-finished activity cannot award it again.
                complete(&mut w, &c, "edda", &mut log);
                assert_eq!(w.characters["edda"].skills.get(skill).copied().unwrap_or(0.0), elapsed.min(6) as f32);
            }
        }
    }

    #[test]
    fn legacy_gathering_and_crafting_do_not_receive_practice_twice() {
        for (action, skill) in [
            (Action::Gather { item: "wood".into(), hours: 6, at: None }, "woodcutting"),
            (Action::Craft { recipe: "saw_planks".into(), times: 3 }, "carpentry"),
        ] {
            let (mut w, c) = world();
            let mut log = Log::default();
            w.tick = 21;
            let edda = w.characters.get_mut("edda").unwrap();
            edda.place = "greenwood".into();
            edda.inventory = Bag::from([("wood".into(), 20)]);
            begin(&mut w, &c, "edda", action, "", &mut log).unwrap();
            // Old saves lack the deferred skill and already received planned practice at begin.
            let mut saved = serde_json::to_value(w.characters["edda"].activity.as_ref().unwrap()).unwrap();
            saved.as_object_mut().unwrap().remove("practice");
            w.characters.get_mut("edda").unwrap().activity = Some(serde_json::from_value(saved).unwrap());
            practice(w.tick, w.characters.get_mut("edda").unwrap(), skill, 6.0);
            w.tick += 1;
            complete(&mut w, &c, "edda", &mut log);
            assert_eq!(w.characters["edda"].skills[skill], 6.0);
        }
    }

    // Rule: gathering beside another at the same skill yields a quarter more; alone, no more.
    #[test]
    fn a_crew_gathers_more_than_one_alone() {
        let (mut w, c) = world();
        let mut log = Log::default();
        for id in ["edda", "aldric"] {
            let c = w.characters.get_mut(id).unwrap();
            c.place = "greenwood".into();
            c.skills.insert("woodcutting".into(), 100.0);
        }
        w.places.get_mut("greenwood").unwrap().resources.iter_mut().for_each(|r| r.def.stock = 1e6);
        let wood = Action::Gather { item: "wood".into(), hours: 6, at: None };
        begin(&mut w, &c, "edda", wood.clone(), "", &mut log).unwrap();
        let alone = w.characters["edda"].activity.as_ref().unwrap().pending["wood"];
        assert!(!w.characters["edda"].activity.as_ref().unwrap().crew);
        begin(&mut w, &c, "aldric", wood, "", &mut log).unwrap();
        let act = w.characters["aldric"].activity.as_ref().unwrap();
        assert!(act.crew);
        assert!(act.pending["wood"] > alone, "{} vs {alone}", act.pending["wood"]);
    }

    // Bug: Archeon and Gideon gathered a "1 per 2h" gold bar for 1h and failed (session 612).
    #[test]
    fn too_few_gather_hours_stretch_to_one_unit() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().place = "greenwood".into();
        w.places.get_mut("greenwood").unwrap().resources.iter_mut().for_each(|r| r.def.hours_per_unit = 3.0);
        begin(&mut w, &c, "edda", Action::Gather { item: "wood".into(), hours: 1, at: None }, "", &mut log).unwrap();
        let act = w.characters["edda"].activity.as_ref().unwrap();
        assert!(act.pending["wood"] >= 1 && act.ends > w.tick + 1);
    }

    // Rule (the Crimson Pact's proposal, session 629): a full pack does not stop gathering;
    // the overflow goes to the gatherer's people's store.
    #[test]
    fn gathering_past_a_full_pack_fills_the_peoples_store() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let e = w.characters.get_mut("edda").unwrap();
        e.place = "greenwood".into();
        e.inventory.insert("stone".into(), 200);
        let faction = e.faction.clone();
        let before = w.factions[&faction].stockpile.get("wood").copied().unwrap_or(0);
        begin(&mut w, &c, "edda", Action::Gather { item: "wood".into(), hours: 6, at: None }, "", &mut log).unwrap();
        let planned = w.characters["edda"].activity.as_ref().unwrap().pending["wood"];
        w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
        complete(&mut w, &c, "edda", &mut log);
        assert_eq!(w.factions[&faction].stockpile["wood"], before + planned);
        assert!(!w.characters["edda"].inventory.contains_key("wood"));
    }

    #[test]
    fn gathering_still_teaches_when_its_source_is_removed() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().place = "greenwood".into();
        begin(&mut w, &c, "edda", Action::Gather { item: "wood".into(), hours: 6, at: None }, "", &mut log).unwrap();
        w.places.get_mut("greenwood").unwrap().resources.retain(|r| r.def.item != "wood");
        w.tick += 1;
        complete(&mut w, &c, "edda", &mut log);
        assert_eq!(w.characters["edda"].skills["woodcutting"], 1.0);
    }

    #[test]
    fn death_preserves_only_elapsed_gathering_and_crafting_practice() {
        for (action, skill) in [
            (Action::Gather { item: "wood".into(), hours: 6, at: None }, "woodcutting"),
            (Action::Craft { recipe: "saw_planks".into(), times: 3 }, "carpentry"),
        ] {
            let (mut w, c) = world();
            let mut log = Log::default();
            let edda = w.characters.get_mut("edda").unwrap();
            edda.place = "greenwood".into();
            edda.inventory = Bag::from([("wood".into(), 20)]);
            begin(&mut w, &c, "edda", action, "", &mut log).unwrap();
            w.tick += 1;
            hurt(&mut w, &c, "edda", 1000.0, "a falling tree", &mut log);
            assert!(!w.characters["edda"].alive);
            assert!(w.characters["edda"].activity.is_none());
            assert_eq!(w.characters["edda"].skills[skill], 1.0);
        }
    }

    // Rule: a region behind hidden places stays out of reach; exploring
    // reveals one place at a time.
    #[test]
    fn hidden_places_open_one_at_a_time() {
        let (mut w, c) = world();
        let mut log = Log::default();
        assert!(w.route("quarry", "cairnridge", "grist").is_none());
        let grist = w.characters.get_mut("grist").unwrap();
        grist.place = "quarry".into();
        grist.inventory.insert("bread".into(), 200);
        for _ in 0..40 {
            if w.knows_way("grist", "rustwater") {
                break;
            }
            begin(&mut w, &c, "grist", Action::Explore, "", &mut log).unwrap();
        }
        assert!(w.route("quarry", "rustwater", "grist").is_some());
        assert!(w.route("quarry", "cairnridge", "grist").is_none());
    }

    // Rule: a watch post alone makes unowned land its people's and sees a road away (the user, Oct 29 2026).
    #[test]
    fn a_watch_post_takes_the_land_and_sees_the_roads() {
        let (mut w, _) = world();
        w.claim_lands();
        let place = w.places.iter().find(|(pid, p)| p.owner.is_none() && !w.factions.values().any(|f| &f.home == *pid) && p.buildings.is_empty() && !w.roads_from(pid).is_empty()).map(|(k, _)| k.clone()).unwrap();
        w.places.get_mut(&place).unwrap().buildings.push(Building { id: 0, kind: "watch_post".into(), faction: Some("ashford".into()), ..Default::default() });
        assert_eq!(w.claim_lands(), vec![(place.clone(), "ashford".to_string())]);
        let road = w.roads_from(&place)[0].clone();
        assert!(w.watched("ashford").contains(&road) && !w.watched("vel").contains(&road));
    }

    // Rule: land is taken by building only while no people owns it; after that building changes nothing
    // (the user's wish, Oct 23: the map must not flip with every shed).
    #[test]
    fn land_once_owned_is_not_built_away() {
        let (mut w, _) = world();
        w.claim_lands();
        let place = w.places.iter().find(|(pid, p)| p.owner.is_none() && !w.factions.values().any(|f| &f.home == *pid) && p.buildings.is_empty()).map(|(k, _)| k.clone()).unwrap();
        let shed = |f: &str| Building { id: 0, kind: "well".into(), faction: Some(f.into()), ..Default::default() };
        w.places.get_mut(&place).unwrap().buildings.push(shed("ashford"));
        assert!(w.claim_lands().is_empty());
        w.places.get_mut(&place).unwrap().buildings.push(shed("ashford"));
        assert_eq!(w.claim_lands(), vec![(place.clone(), "ashford".to_string())]);
        w.places.get_mut(&place).unwrap().buildings.extend([shed("vel"), shed("vel"), shed("vel")]);
        w.claim_lands();
        assert_eq!(w.places[&place].owner.as_deref(), Some("ashford"));
    }

    // Rule: at war a watch post holds an enemy's land for its people, its masters' coming starts the
    // count over, a home is never occupied, and peace hands what was occupied back (Oct 31 2026).
    #[test]
    fn towers_occupy_enemy_land_till_peace() {
        let (mut w, _) = world();
        w.sights.insert("watch_post".into());
        w.characters.clear();
        w.creatures.clear();
        let place = w.places.iter().find(|(pid, _)| !w.factions.values().any(|f| &f.home == *pid)).map(|(k, _)| k.clone()).unwrap();
        let home = w.factions["vel"].home.clone();
        let post = |f: &str| Building { id: 0, kind: "watch_post".into(), faction: Some(f.into()), condition: 100.0, ..Default::default() };
        for p in [&place, &home] {
            let p = w.places.get_mut(p).unwrap();
            (p.owner, p.buildings) = (Some("vel".into()), vec![post("ashford")]);
        }
        w.war("ashford", "vel");
        for _ in 1..crate::state::OCCUPY_DAYS {
            assert!(w.occupy().is_empty());
        }
        w.places.get_mut(&place).unwrap().buildings.push(post("vel"));
        assert!(w.occupy().is_empty() && w.places[&place].taking.is_none());
        w.places.get_mut(&place).unwrap().buildings.pop();
        for _ in 1..crate::state::OCCUPY_DAYS {
            w.occupy();
        }
        assert_eq!(w.occupy(), vec![(place.clone(), "ashford".to_string(), false)]);
        assert_eq!(w.places[&place].occupier.as_deref(), Some("ashford"));
        assert!(w.places[&home].occupier.is_none() && w.places[&home].taking.is_none());
        w.peace("ashford", "vel", w.tick + 10);
        assert!(w.places[&place].occupier.is_none());
        assert_eq!(w.places[&place].owner.as_deref(), Some("vel"));
    }

    // Rule: a war is both sides', and only a peace both accept ends it, with a truce after ("their
    // war: only they can end it" before Oct 23); an ally who refuses the call to war breaks the alliance.
    #[test]
    fn peace_is_made_by_both_and_allies_are_called() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let (a, b, x) = ("ashford".to_string(), "vel".to_string(), "wardens".to_string());
        let mut third = w.factions[&a].clone();
        (third.hostile, third.proposals) = (vec![], vec![]);
        w.factions.insert(x.clone(), third);
        w.factions.get_mut(&a).unwrap().hostile.clear();
        w.factions.get_mut(&b).unwrap().hostile = vec![a.clone()];
        w.sync_rules(&crate::content::load_world_def(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content"), &c).unwrap(), &c);
        assert!(w.factions[&a].hostile.contains(&b));
        let by = w.characters.values().find(|o| o.faction == a).unwrap().id.clone();
        let motion = |w: &mut World, f: &str, m: Motion| {
            let id = w.new_id();
            w.factions.get_mut(f).unwrap().proposals.push(Proposal { id, by: by.clone(), motion: m, why: String::new(), tick: 0, ballots: BTreeMap::new() });
            id
        };
        w.factions.get_mut(&a).unwrap().treasury = 100;
        let id = motion(&mut w, &a, Motion::Peace { faction: b.clone(), give: 40, ask: 0, clauses: Clauses::default() });
        settle_motions(&mut w, &c, &a, &BTreeMap::from([(id, (9, 0))]), &mut log);
        assert!(w.is_hostile(&a, &b));
        let offer = w.factions[&b].proposals.iter().find(|p| matches!(p.motion, Motion::Accept { .. })).unwrap().id;
        let theirs = w.factions[&b].treasury;
        settle_motions(&mut w, &c, &b, &BTreeMap::from([(offer, (9, 0))]), &mut log);
        assert!(!w.is_hostile(&a, &b));
        assert_eq!((w.factions[&a].treasury, w.factions[&b].treasury), (60, theirs + 40));
        assert!(diplomacy_bar(&w, &b, &a, "war").is_some());
        w.tick += TRUCE_DAYS * 24 + 1;
        assert!(diplomacy_bar(&w, &b, &a, "war").is_none());
        // Ashford's ally is called when Vel makes war on Ashford, and refusing ends the alliance.
        w.ally(&a, &x, true, false);
        let id = motion(&mut w, &b, Motion::War { faction: a.clone() });
        settle_motions(&mut w, &c, &b, &BTreeMap::from([(id, (9, 0))]), &mut log);
        let call = w.factions[&x].proposals.iter().find(|p| matches!(p.motion, Motion::JoinWar { .. })).unwrap().id;
        settle_motions(&mut w, &c, &x, &BTreeMap::from([(call, (0, 9))]), &mut log);
        assert!(!w.factions[&a].allies.contains(&x) && !w.is_hostile(&x, &b));
    }

    // Rule: a treaty's clauses do what they say: land and its common buildings change hands, free
    // trade lifts the toll, tribute is paid at dawn, and a treasury that cannot pay breaks it and
    // stains the payer's word (diplomacy went unused once nothing agreed ran on, Oct 29 2026).
    #[test]
    fn a_treaty_runs_on_and_breaks_when_unpaid() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let (a, b) = ("ashford".to_string(), "vel".to_string());
        for f in [&a, &b] {
            w.factions.get_mut(f).unwrap().hostile.clear();
        }
        let land = w.places.keys().find(|p| !w.factions.values().any(|f| &f.home == *p)).unwrap().clone();
        w.places.get_mut(&land).unwrap().owner = Some(a.clone());
        let by = w.characters.values().find(|o| o.faction == a).unwrap().id.clone();
        // Goods change stores at signing too: bread from the offerer's, bones asked of theirs.
        w.factions.get_mut(&a).unwrap().stockpile = Bag::from([("bread".to_string(), 10)]);
        w.factions.get_mut(&b).unwrap().stockpile = Bag::from([("bones".to_string(), 5)]);
        let clauses = Clauses { tribute: 30, trade: true, cede: vec![land.clone()], goods: Bag::from([("bread".to_string(), 4)]), wants: Bag::from([("bones".to_string(), 2)]), ..Clauses::default() };
        let id = w.new_id();
        w.factions.get_mut(&a).unwrap().proposals.push(Proposal { id, by, motion: Motion::Treaty { faction: b.clone(), give: 0, ask: 0, clauses }, why: String::new(), tick: 0, ballots: BTreeMap::new() });
        settle_motions(&mut w, &c, &a, &BTreeMap::from([(id, (9, 0))]), &mut log);
        let offer = w.factions[&b].proposals.iter().find(|p| matches!(p.motion, Motion::Accept { treaty: true, .. })).unwrap().id;
        settle_motions(&mut w, &c, &b, &BTreeMap::from([(offer, (9, 0))]), &mut log);
        assert_eq!(w.places[&land].owner.as_deref(), Some(b.as_str()));
        assert!(w.free_trade(&a, &b) && w.free_trade(&b, &a));
        assert_eq!((w.factions[&a].stockpile.get("bread"), w.factions[&a].stockpile.get("bones")), (Some(&6), Some(&2)));
        assert_eq!((w.factions[&b].stockpile.get("bread"), w.factions[&b].stockpile.get("bones")), (Some(&4), Some(&3)));
        // Vel pays Ashford its tribute each dawn while it can.
        w.factions.get_mut(&b).unwrap().treasury = 40;
        let ours = w.factions[&a].treasury;
        treaty_dawn(&mut w, &c, &mut log);
        assert_eq!((w.factions[&a].treasury, w.factions[&b].treasury), (ours + 30, 10));
        treaty_dawn(&mut w, &c, &mut log);
        assert!(w.treaty(&a, &b).is_none());
        assert_eq!((w.factions[&b].broken, w.factions[&a].broken), (1, 0));
    }

    // Rule: while none of a people lives, the spouse of one waiting to rise speaks for it, and a
    // treaty's union folds the smaller people into the larger; the regent stays in their own (the
    // Black Library's player wanted Vel by Seraphine's marriage to Ilyra, Oct 30 2026).
    #[test]
    fn a_regent_folds_an_empty_people_into_their_own() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let (a, b) = ("ashford".to_string(), "vel".to_string());
        for f in [&a, &b] {
            w.factions.get_mut(f).unwrap().hostile.clear();
        }
        let vel: Vec<String> = w.characters.values().filter(|o| o.faction == b).map(|o| o.id.clone()).collect();
        let s = w.characters.values().find(|o| o.faction == a).unwrap().id.clone();
        for v in &vel {
            let o = w.characters.get_mut(v).unwrap();
            (o.alive, o.spirit) = (false, true);
        }
        let home = w.factions[&b].home.clone();
        w.factions.get_mut(&b).unwrap().treasury = 500;
        let land = w.places.keys().find(|p| !w.factions.values().any(|f| &f.home == *p)).unwrap().clone();
        w.places.get_mut(&land).unwrap().owner = Some(b.clone());
        let union = Clauses { union: true, ..Clauses::default() };
        let speak = |w: &mut World, log: &mut Log| begin(w, &c, &s, Action::Propose { motion: "treaty".into(), building: 0, to: String::new(), coins: 0, faction: a.clone(), why: String::new(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: union.clone(), people: b.clone() }, "", log);
        assert!(speak(&mut w, &mut log).is_err(), "unwed, no one speaks for Vel");
        w.characters.get_mut(&vel[0]).unwrap().spouse = s.clone();
        w.characters.get_mut(&s).unwrap().spouse = vel[0].clone();
        w.characters.get_mut(&s).unwrap().place = home.clone();
        speak(&mut w, &mut log).unwrap();
        assert_eq!(w.characters[&s].faction, a);
        let offer = w.factions[&a].proposals.iter().find(|p| matches!(p.motion, Motion::Accept { treaty: true, .. })).unwrap().id;
        let ours = w.factions[&a].treasury;
        settle_motions(&mut w, &c, &a, &BTreeMap::from([(offer, (9, 0))]), &mut log);
        assert!(!w.factions.contains_key(&b));
        assert!(vel.iter().all(|v| w.characters[v].faction == a));
        assert_eq!((w.places[&home].owner.as_deref(), w.places[&land].owner.as_deref()), (Some(a.as_str()), Some(a.as_str())));
        assert_eq!(w.factions[&a].treasury, ours + 500);
    }

    // Rule: a sealed treaty pays its notary at signing, and its breaker forfeits to them and has it
    // counted twice (the Black Library as the valley's notary, Oct 29 2026).
    #[test]
    fn a_sealed_treaty_broken_costs_the_breaker() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let (a, b) = ("ashford".to_string(), "vel".to_string());
        let n = "the_black_library".to_string();
        let lib = Faction { name: "Black Library".into(), treasury: 0, proposals: vec![], ..w.factions[&a].clone() };
        w.factions.insert(n.clone(), lib);
        for f in [&a, &b] {
            w.factions.get_mut(f).unwrap().hostile.clear();
            w.factions.get_mut(f).unwrap().treasury = 1000;
        }
        let home = w.factions[&n].home.clone();
        let id = w.new_id();
        let lib: Building = Building { id, kind: "black_library".into(), faction: Some(n.clone()), ..w.places[&home].buildings[0].clone() };
        w.places.get_mut(&home).unwrap().buildings.push(lib);
        let before = w.factions[&n].treasury;
        let by = w.characters.values().find(|o| o.faction == a).unwrap().id.clone();
        let clauses = Clauses { trade: true, seal: n.clone(), ..Clauses::default() };
        let id = w.new_id();
        w.factions.get_mut(&a).unwrap().proposals.push(Proposal { id, by, motion: Motion::Treaty { faction: b.clone(), give: 0, ask: 0, clauses }, why: String::new(), tick: 0, ballots: BTreeMap::new() });
        settle_motions(&mut w, &c, &a, &BTreeMap::from([(id, (9, 0))]), &mut log);
        let offer = w.factions[&b].proposals.iter().find(|p| matches!(p.motion, Motion::Accept { treaty: true, .. })).unwrap().id;
        settle_motions(&mut w, &c, &b, &BTreeMap::from([(offer, (9, 0))]), &mut log);
        assert_eq!((w.factions[&a].treasury, w.factions[&n].treasury), (950, before + 100));
        let id = w.new_id();
        let by = w.characters.values().find(|o| o.faction == b).unwrap().id.clone();
        w.factions.get_mut(&b).unwrap().proposals.push(Proposal { id, by, motion: Motion::Break { faction: a.clone() }, why: String::new(), tick: 0, ballots: BTreeMap::new() });
        settle_motions(&mut w, &c, &b, &BTreeMap::from([(id, (9, 0))]), &mut log);
        assert_eq!((w.factions[&b].broken, w.factions[&b].treasury, w.factions[&n].treasury), (2, 450, before + 600));
    }

    // Rule: the way to a hidden place is known by one alone: its own people, and each who found it
    // or was told; it never passes to the finder's people (the Crimson Pact's hideout, Oct 23).
    #[test]
    fn a_hidden_way_is_known_by_one_alone() {
        let (mut w, _) = world();
        let (member, guest, kin) = ("grist", "edda", "wren");
        let fid = w.characters[member].faction.clone();
        w.characters.get_mut(kin).unwrap().faction = w.characters[guest].faction.clone();
        assert_ne!(fid, w.characters[guest].faction);
        w.places.get_mut("rustwater").unwrap().hidden = true;
        w.factions.get_mut(&fid).unwrap().home = "rustwater".into();
        assert!(w.knows_way(member, "rustwater") && w.knows_way(&fid, "rustwater"));
        assert!(!w.knows_way(guest, "rustwater"));
        w.places.get_mut("rustwater").unwrap().known.push(guest.into());
        assert!(w.knows_way(guest, "rustwater") && w.route("quarry", "rustwater", guest).is_some());
        assert!(!w.knows_way(kin, "rustwater") && w.route("quarry", "rustwater", kin).is_none());
    }

    // Bug: Vaelith went out in Seraphine's company by hidden gullies, never learnt them, and was
    // told "no road leads there" six times going home (session 831): company learns the road.
    #[test]
    fn who_walks_a_hidden_road_in_company_knows_it() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.places.get_mut("rustwater").unwrap().hidden = true;
        w.places.get_mut("rustwater").unwrap().known.push("edda".into());
        for id in ["edda", "grist"] {
            let x = w.characters.get_mut(id).unwrap();
            (x.place, x.asleep, x.activity) = ("quarry".into(), false, None);
        }
        let e = begin(&mut w, &c, "grist", Action::Move { to: "rustwater".into() }, "", &mut log).unwrap_err();
        assert!(e.contains("hidden"), "{e}");
        w.characters.get_mut("grist").unwrap().follows = "edda".into();
        begin(&mut w, &c, "edda", Action::Move { to: "rustwater".into() }, "", &mut log).unwrap();
        assert!(w.knows_way("grist", "rustwater"));
    }

    // Rule: the country around a place holds a few finds and no more: at most
    // one shorter road and one vein, then exploring there is refused, unless the tales place a
    // relic there not yet found (the user, Oct 29 2026).
    #[test]
    fn exploring_spends_a_place_s_finds() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let roads = w.roads_from("downs").len();
        let grist = w.characters.get_mut("grist").unwrap();
        grist.place = "downs".into();
        grist.inventory.insert("bread".into(), 400);
        for _ in 0..80 {
            if finds_left(&w, &c, "downs") == 0 {
                break;
            }
            begin(&mut w, &c, "grist", Action::Explore, "", &mut log).unwrap();
        }
        assert_eq!(finds_left(&w, &c, "downs"), 0);
        assert!(w.roads_from("downs").len() <= roads + 1);
        assert!(w.places["downs"].resources.iter().filter(|r| r.found).count() <= 1);
        w.relics_found.extend(c.explore.relics.iter().map(|r| r.item.clone()));
        assert!(begin(&mut w, &c, "grist", Action::Explore, "", &mut log).is_err());
    }

    // Bug seen in session 158: a withdrawal asking for one good the stockpile
    // lacked took nothing, and half of all withdrawals failed.
    #[test]
    fn a_withdrawal_takes_what_the_stockpile_holds() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.characters.get_mut("edda").unwrap().place = home;
        w.factions.get_mut("ashford").unwrap().stockpile.insert("bread".into(), 5);
        w.factions.get_mut("ashford").unwrap().stockpile.remove("salve");
        let had = w.characters["edda"].inventory.get("bread").copied().unwrap_or(0);
        let ask = Action::Withdraw { items: Bag::from([("bread".into(), 3), ("salve".into(), 2)]) };
        begin(&mut w, &c, "edda", ask, "", &mut log).unwrap();
        assert_eq!(w.characters["edda"].inventory["bread"], had + 3);
        let none = Action::Withdraw { items: Bag::from([("salve".into(), 2)]) };
        assert!(begin(&mut w, &c, "edda", none, "", &mut log).is_err());
    }

    // Bug seen in session 747: Bob, Beard and Ted could not put back what they took (ten
    // failures); the rule of session 651 holds: what went back does not come out again soon.
    #[test]
    fn what_was_taken_goes_back_once() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.characters.get_mut("edda").unwrap().place = home;
        w.factions.get_mut("ashford").unwrap().stockpile.insert("bread".into(), 5);
        let bread = || Bag::from([("bread".into(), 1)]);
        begin(&mut w, &c, "edda", Action::Withdraw { items: bread() }, "", &mut log).unwrap();
        begin(&mut w, &c, "edda", Action::Deposit { items: bread() }, "", &mut log).unwrap();
        assert_eq!(w.factions["ashford"].stockpile["bread"], 5);
        assert!(begin(&mut w, &c, "edda", Action::Withdraw { items: bread() }, "", &mut log).is_err());
    }

    // Bug seen in session 783: Jaquki took 1 bread an hour eight times while carrying it.
    // Once eaten, it may be taken again.
    #[test]
    fn what_is_taken_and_still_carried_is_not_taken_again() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.characters.get_mut("edda").unwrap().place = home;
        w.factions.get_mut("ashford").unwrap().stockpile.insert("bread".into(), 5);
        let bread = || Bag::from([("bread".into(), 1)]);
        begin(&mut w, &c, "edda", Action::Withdraw { items: bread() }, "", &mut log).unwrap();
        assert!(begin(&mut w, &c, "edda", Action::Withdraw { items: bread() }, "", &mut log).is_err());
        w.characters.get_mut("edda").unwrap().inventory.remove("bread");
        begin(&mut w, &c, "edda", Action::Withdraw { items: bread() }, "", &mut log).unwrap();
    }

    // Bug seen in w1: a stall was a store without bounds (Mira's held 14,820 planks).
    #[test]
    fn a_stall_holds_only_so_much() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().inventory.insert("bread".into(), STALL_HOLDS + 50);
        let put = |n: u32| Action::Stall { put: [("bread".to_string(), n)].into(), prices: [("bread".to_string(), 3)].into(), take: Bag::new(), name: String::new() };
        begin(&mut w, &c, "edda", put(STALL_HOLDS + 50), "", &mut log).unwrap();
        assert_eq!(c.weight(&w.stalls["edda"].goods), STALL_HOLDS);
        let more = Action::Stall { put: [("bread".to_string(), 10)].into(), prices: Bag::new(), take: Bag::new(), name: String::new() };
        assert!(begin(&mut w, &c, "edda", more, "", &mut log).is_err());
    }

    // Bug seen in w1 session 495: boar meat gave Velora 0 in 2h, so it was never offered and she starved beside it.
    #[test]
    fn a_slow_source_is_offered_over_more_hours() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().place = "greenwood".into();
        for r in &mut w.places.get_mut("greenwood").unwrap().resources {
            r.def.hours_per_unit = 2.5;
        }
        let ch = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "gather" && ch.template["item"] == "wood").unwrap();
        assert!(ch.template["hours"].as_u64().unwrap() > 2);
        let Ok(gather) = resolve(&ch, &json!({})) else { panic!() };
        begin(&mut w, &c, "edda", gather, "", &mut log).unwrap();
    }

    // Bug seen in w1 session 267: after three stall keepings a day, Rowena could not take her wheat back off her stall.
    #[test]
    fn a_kept_stall_still_gives_goods_back() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().inventory.insert("bread".into(), 10);
        begin(&mut w, &c, "edda", Action::Stall { put: [("bread".to_string(), 10)].into(), prices: [("bread".to_string(), 3)].into(), take: Bag::new(), name: String::new() }, "", &mut log).unwrap();
        let tick = w.tick;
        let kept = Thought { tick, action: "keep your one stall here".into(), why: String::new(), failed: None };
        w.characters.get_mut("edda").unwrap().thoughts.extend([kept.clone(), kept.clone(), kept]);
        let back = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "stall").unwrap();
        let Ok(take) = resolve(&back, &json!({"take":{"bread":4}})) else { panic!() };
        begin(&mut w, &c, "edda", take, "", &mut log).unwrap();
        assert_eq!(w.characters["edda"].inventory["bread"], 4);
    }

    // Bug seen in w1 session 447: Tobias's bread sold out beside unsold ale, and after three keepings he could not restock it.
    #[test]
    fn a_kept_stall_takes_a_sold_out_ware_again() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().inventory.extend([("bread".to_string(), 10), ("ale".to_string(), 5)]);
        begin(&mut w, &c, "edda", Action::Stall { put: [("bread".to_string(), 10), ("ale".to_string(), 5)].into(), prices: [("bread".to_string(), 3), ("ale".to_string(), 2)].into(), take: Bag::new(), name: String::new() }, "", &mut log).unwrap();
        w.stalls.get_mut("edda").unwrap().goods.remove("bread");
        w.characters.get_mut("edda").unwrap().inventory.insert("bread".into(), 6);
        let kept = Thought { tick: w.tick, action: "keep your one stall here".into(), why: String::new(), failed: None };
        w.characters.get_mut("edda").unwrap().thoughts.extend([kept.clone(), kept.clone(), kept]);
        let keep = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "stall").unwrap();
        assert!(keep.args.contains("put"), "{}", keep.label);
    }

    // Rule: hired minions cost their keep and a fifth more for each other one of the kind kept,
    // and the newest leaves while the treasury and masters' purses hold less than a month of it.
    #[test]
    fn sellswords_cost_more_the_more_are_kept_and_leave_short_of_a_month() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.creatures.retain(|m| m.faction.as_deref() != Some("ashford"));
        w.creature_kinds.get_mut("sellsword").unwrap().upkeep = Bag::from([(COINS.to_string(), 5)]);
        let ids: Vec<u64> = (0..2).map(|_| w.new_id()).collect();
        for id in &ids {
            w.creatures.push(Creature { order: Order::Guard, health: 100.0, owner: Some("edda".into()), ..Creature::new(*id, "sellsword", Some("ashford"), "ashford") });
        }
        w.characters.get_mut("edda").unwrap().coins = 360;
        w.factions.get_mut("ashford").unwrap().treasury = 0;
        crate::creatures::upkeep(&mut w, &c, &mut log);
        assert_eq!((w.creatures.iter().filter(|m| ids.contains(&m.id)).count(), w.characters["edda"].coins), (2, 348));
        crate::creatures::upkeep(&mut w, &c, &mut log);
        assert!(!w.creatures.iter().any(|m| m.id == ids[1]));
        assert_eq!(w.characters["edda"].coins, 343);
    }

    // Bug: Petra could not let her idle sellswords go and paid them every dawn (session 201).
    #[test]
    fn a_hired_sellsword_can_be_dismissed() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let id = w.new_id();
        let place = w.characters["edda"].place.clone();
        w.creatures.push(Creature { owner: Some("edda".into()), ..Creature::new(id, "sellsword", Some(&w.characters["edda"].faction.clone()), &place) });
        let dismiss = Action::Command { order: "dismiss".into(), place: String::new(), item: String::new(), count: 0, kind: String::new() };
        begin(&mut w, &c, "edda", dismiss, "", &mut log).unwrap();
        assert!(!w.creatures.iter().any(|m| m.id == id));
    }

    // Rule: a people whose creed forbids it are never offered, nor allowed, to rob each other.
    #[test]
    fn a_creed_keeps_brothers_from_robbing_each_other() {
        let (mut w, mut c) = world();
        let mut log = Log::default();
        c.creeds.insert("ashford".into(), crate::content::CreedDef { text: "honour".into(), day: String::new(), no_theft_within: true, kin_known: false, calling_card: false, shared_goods: false, raise_own: false });
        let place = w.characters["edda"].place.clone();
        w.characters.get_mut("brann").unwrap().place = place.clone();
        let steal = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "steal");
        assert!(steal.is_none_or(|ch| !ch.label.contains("brann")));
        let rob = Action::Steal { from: "brann".into(), items: Bag::from([(COINS.to_string(), 1)]) };
        assert!(begin(&mut w, &c, "edda", rob, "", &mut log).is_err());
        // Nor drug one asleep only to find they cannot be robbed (Velora, 14 times in sessions 440-441).
        w.characters.get_mut("edda").unwrap().inventory.insert("draught".into(), 1);
        w.characters.get_mut("brann").unwrap().asleep = false;
        let drug = begin(&mut w, &c, "edda", Action::Poison { target: "brann".into(), item: String::new() }, "", &mut log);
        assert!(drug.is_err_and(|e| e.contains("creed")));
        // Nor does a brother give a brother away: with only brothers awake around, nobody catches the thief.
        for o in w.characters.values_mut().filter(|o| o.place == place && o.id != "edda") {
            o.faction = "ashford".into();
            o.asleep = false;
        }
        let stranger = w.characters.keys().find(|k| w.characters[*k].place != place).unwrap().clone();
        w.characters.get_mut(&stranger).unwrap().place = place.clone();
        w.characters.get_mut(&stranger).unwrap().asleep = true;
        w.characters.get_mut(&stranger).unwrap().faction = "vel".into();
        w.characters.get_mut(&stranger).unwrap().coins = 100;
        for _ in 0..20 {
            w.characters.get_mut("edda").unwrap().stole = 0;
            let before = w.characters["edda"].coins;
            begin(&mut w, &c, "edda", Action::Steal { from: stranger.clone(), items: Bag::from([(COINS.to_string(), 1)]) }, "", &mut log).unwrap();
            assert_eq!(w.characters["edda"].coins, before + 1);
        }
        // Rule: a calling card names the people to the valley, never the brother.
        c.creeds.get_mut("ashford").unwrap().calling_card = true;
        w.characters.get_mut("edda").unwrap().stole = 0;
        begin(&mut w, &c, "edda", Action::Steal { from: stranger.clone(), items: Bag::from([(COINS.to_string(), 1)]) }, "", &mut log).unwrap();
        let word = &w.news.last().unwrap().text;
        assert!(word.contains(&w.factions["ashford"].name) && !word.contains(&w.characters["edda"].name), "{word}");
        // Rule: a calling bird carried is left with the robbed and signs over the people's mark.
        w.characters.get_mut("edda").unwrap().inventory.insert("calling_bird".into(), 1);
        w.characters.get_mut("edda").unwrap().stole = 0;
        begin(&mut w, &c, "edda", Action::Steal { from: stranger.clone(), items: Bag::from([(COINS.to_string(), 1)]) }, "", &mut log).unwrap();
        let word = &w.news.last().unwrap().text;
        assert!(word.contains("calling bird") && !word.contains(&w.characters["edda"].name), "{word}");
        assert_eq!(w.characters[&stranger].inventory.get("calling_bird"), Some(&1));
    }

    // Rule: outside the Brotherhood one tries stealing once a week, caught or not, and is
    // not even offered it before then (24 of 26 people in w1 stole, sessions 175-208).
    #[test]
    fn a_thief_outside_the_brotherhood_waits_a_week() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        w.characters.get_mut("brann").unwrap().place = place;
        w.characters.get_mut("brann").unwrap().coins = 100;
        let offered = |w: &World| choices(w, &c, "edda").into_iter().any(|ch| ch.template["verb"] == "steal");
        assert!(offered(&w));
        begin(&mut w, &c, "edda", Action::Steal { from: "brann".into(), items: Bag::from([(COINS.to_string(), 1)]) }, "", &mut log).unwrap();
        w.tick += THIEF_WEEK - 1;
        assert!(!offered(&w));
        assert!(begin(&mut w, &c, "edda", Action::Steal { from: "brann".into(), items: Bag::from([(COINS.to_string(), 1)]) }, "", &mut log).is_err());
        w.tick += 1;
        assert!(offered(&w));
    }

    // Rule: a pigeon's message reaches its one reader wherever they are, and nobody standing by.
    #[test]
    fn a_pigeon_finds_its_reader_anywhere_and_only_them() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("brann").unwrap().place = "nowhere_near".into();
        w.characters.get_mut("edda").unwrap().inventory.insert("pigeon".into(), 2);
        begin(&mut w, &c, "edda", Action::Send { to: "brann".into(), text: "meet me at dusk".into(), under: String::new() }, "", &mut log).unwrap();
        let e = log.events.last().unwrap();
        assert!(e.place.is_none() && e.actors.contains(&"brann".to_string()) && e.text.contains("meet me at dusk"));
        assert_eq!(w.characters["edda"].inventory["pigeon"], 1);
        // Session 702: nobody carried one while Ashford's stockpile held 158; one there flies from it.
        w.characters.get_mut("edda").unwrap().inventory.remove("pigeon");
        let home = w.factions["ashford"].home.clone();
        w.characters.get_mut("edda").unwrap().place = home;
        w.characters.get_mut("edda").unwrap().activity = None;
        bag_add(&mut w.factions.get_mut("ashford").unwrap().stockpile, "pigeon", 3);
        begin(&mut w, &c, "edda", Action::Send { to: "brann".into(), text: "again".into(), under: String::new() }, "", &mut log).unwrap();
        assert_eq!(w.factions["ashford"].stockpile["pigeon"], 2);
    }

    // Rule: an offer to one away goes only by bird, unheard, and is settled across the valley.
    #[test]
    fn a_sealed_offer_flies_to_one_away_and_is_struck_there() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("brann").unwrap().place = "nowhere_near".into();
        w.characters.get_mut("brann").unwrap().inventory.insert("flour".into(), 2);
        w.characters.get_mut("edda").unwrap().coins = 10;
        let offer = || Action::Offer { to: "brann".into(), give: Bag::from([("coins".into(), 5)]), want: Bag::from([("flour".into(), 2)]), pay_later_hours: 0 };
        assert!(begin(&mut w, &c, "edda", offer(), "", &mut log).unwrap_err().contains("messenger bird"));
        w.characters.get_mut("edda").unwrap().inventory.insert("pigeon".into(), 1);
        begin(&mut w, &c, "edda", offer(), "", &mut log).unwrap();
        assert!(log.events.last().unwrap().place.is_none() && !w.characters["edda"].inventory.contains_key("pigeon"));
        let o = w.offers.pop().unwrap();
        settle(&mut w, &c, &o, &mut log).unwrap();
        assert_eq!(w.characters["edda"].inventory["flour"], 2);
    }

    // Rule: a mask hides its wearer everywhere one names people here (the list, the options, talk)
    // and its alias leads back to them; a sharper eye sees through it, and being caught tears it off.
    #[test]
    fn a_masked_one_is_seen_as_their_guise_and_caught_unmasked() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        w.characters.get_mut("brann").unwrap().place = place.clone();
        w.characters.get_mut("brann").unwrap().inventory.insert("mummers_mask".into(), 1);
        begin(&mut w, &c, "brann", Action::Disguise { name: "Brother Anselm".into(), people: "vel".into() }, "", &mut log).unwrap();
        let alias = w.characters["brann"].guise.as_ref().unwrap().alias.clone();
        let view = crate::view::day_prompt(&w, &c, &w.characters["edda"], &choices(&w, &c, "edda"));
        assert!(view.contains(&format!("Brother Anselm [{alias}] of")) && !view.contains("[brann]") && !view.contains("Brann"));
        assert_eq!(find_char(&w, &alias), "brann");
        w.characters.get_mut("edda").unwrap().skills.insert("investigation".into(), 400.0);
        let view = crate::view::day_prompt(&w, &c, &w.characters["edda"], &choices(&w, &c, "edda"));
        assert!(view.contains("[brann]") && view.contains("see through it"));
        w.characters.get_mut("brann").unwrap().activity = None;
        begin(&mut w, &c, "brann", Action::Disguise { name: String::new(), people: String::new() }, "", &mut log).unwrap();
        assert!(w.guise(&w.characters["brann"]).is_none());
        // Bug (session 537): the option says "none for a stranger", and "none" failed as no people.
        let a = normalize(&w, &c, Action::Disguise { name: "a stranger".into(), people: "none".into() });
        begin(&mut w, &c, "brann", a, "", &mut log).unwrap();
        assert_eq!(w.characters["brann"].guise.as_ref().unwrap().faction, "");
    }

    // Rule: a faith is founded with its teaching, taken up by name, and a sermon heartens its believers for an offering.
    #[test]
    fn a_sermon_heartens_believers_for_an_offering() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        w.characters.get_mut("brann").unwrap().place = place;
        w.characters.get_mut("brann").unwrap().coins = 50;
        let preach = |f: &str, t: &str| Action::Preach { faith: f.into(), teaching: t.into() };
        assert!(begin(&mut w, &c, "edda", preach("The Silent One", ""), "", &mut log).is_err());
        begin(&mut w, &c, "edda", preach("The Silent One", "Silence above toil."), "", &mut log).unwrap();
        begin(&mut w, &c, "brann", preach("the silent one", ""), "", &mut log).unwrap();
        assert_eq!(w.characters["brann"].faith, "The Silent One");
        w.characters.get_mut("edda").unwrap().activity = None;
        w.characters.get_mut("brann").unwrap().activity = None;
        // Bug: the elder's sermon with words only set the common work, with no offering (Father Cain, session 825).
        let before = w.characters["edda"].coins;
        begin(&mut w, &c, "edda", preach("The Silent One", "Keep the hush."), "", &mut log).unwrap();
        assert_eq!(w.faiths["The Silent One"].work, "Keep the hush.");
        assert!(w.characters["brann"].boons.contains_key("vigour") && w.characters["edda"].coins == before + 1);
    }

    // Rule: a pilgrim's reliquary carried wins souls away from a church; without it none are won there.
    #[test]
    fn a_wayside_reliquary_wins_souls_on_the_road() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        w.characters.get_mut("brann").unwrap().place = place;
        w.characters.get_mut("edda").unwrap().skills.insert("devotion".into(), 10000.0);
        w.faiths.insert("The Road".into(), Faith { teaching: "Walk.".into(), prophet: "nobody".into(), since: 0, work: String::new() });
        w.characters.get_mut("edda").unwrap().faith = "The Road".into();
        let mut sermon = |w: &mut World| {
            w.characters.get_mut("edda").unwrap().activity = None;
            begin(w, &c, "edda", Action::Preach { faith: "The Road".into(), teaching: String::new() }, "", &mut log).unwrap();
        };
        for _ in 0..30 {
            sermon(&mut w);
        }
        assert!(w.characters["brann"].faith.is_empty());
        w.characters.get_mut("edda").unwrap().inventory.insert("pilgrim_reliquary".into(), 1);
        for _ in 0..60 {
            sermon(&mut w);
        }
        assert_eq!(w.characters["brann"].faith, "The Road");
    }

    // Bug: "The Quiet", "The Silent One" and "The Silent One's Quiet" were three faiths of four believers (w1, Oct 26).
    #[test]
    fn a_faith_named_like_one_preached_is_that_one() {
        let (mut w, _) = world();
        w.faiths.insert("The Silent One's Quiet".into(), Faith { teaching: "Cherish silence.".into(), prophet: "edda".into(), since: 0, work: String::new() });
        // And "the_silent_one's_quiet" and "The Silent One’s Quiet" split it again in three (w1, Oct 29).
        for name in ["the quiet", "The Silent One", "Silent One's Quiet", "the_silent_one's_quiet", "The Silent One’s Quiet"] {
            assert_eq!(same_faith(&w, name).as_deref(), Some("The Silent One's Quiet"), "{name}");
        }
        assert_eq!(same_faith(&w, "The Old Ways"), None);
    }

    // Rule: one in sanctuary cannot be arrested and guards pass them by; who attacks them breaks it before all.
    #[test]
    fn sanctuary_shelters_and_an_attack_breaks_it() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let here = w.characters["edda"].place.clone();
        w.places.get_mut(&here).unwrap().buildings.push(Building { id: 994, kind: "church".into(), ..Default::default() });
        w.characters.get_mut("brann").unwrap().place = here.clone();
        begin(&mut w, &c, "edda", Action::Sanctuary, "", &mut log).unwrap();
        assert!(in_sanctuary(&w.characters["edda"]));
        let rep = w.characters["brann"].reputation;
        attack(&mut w, &c, "brann", "edda", "steady", "rob", (0, false, 0), &mut log).unwrap();
        assert!(w.characters["brann"].reputation <= rep - 15);
    }

    // Rule: a rumour is heard at a talking place without its teller, but never by the teller as news.
    #[test]
    fn a_rumour_is_heard_without_its_teller() {
        let (mut w, c) = world();
        let mut log = Log::default();
        for id in ["edda", "brann"] {
            w.characters.get_mut(id).unwrap().place = "crossroads".into();
        }
        begin(&mut w, &c, "edda", Action::Rumor { text: "the Vel store lies unguarded tonight".into() }, "", &mut log).unwrap();
        let heard = |w: &World, id: &str| crate::view::day_prompt(w, &c, &w.characters[id], &choices(w, &c, id));
        assert!(heard(&w, "brann").contains("Word going round here: \"the Vel store lies unguarded tonight\"\n"));
        assert!(!heard(&w, "edda").contains("Word going round here"));
        w.characters.get_mut("edda").unwrap().activity = None;
        assert!(begin(&mut w, &c, "edda", Action::Rumor { text: "again".into() }, "", &mut log).is_err());
    }

    // Rule: a notice forged under another's seal is the forger's one post of the day, not the victim's.
    #[test]
    fn a_forged_notice_bears_the_victims_name_but_spends_the_forgers_day() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().inventory.insert("false_seal".into(), 1);
        begin(&mut w, &c, "edda", Action::Post { text: "free bread".into(), under: "brann".into() }, "", &mut log).unwrap();
        let here = w.characters["edda"].place.clone();
        assert_eq!(w.places[&here].notices.last().unwrap().by, "brann");
        assert!(posted_today(&w, "edda") && !posted_today(&w, "brann"));
        assert!(!w.characters["edda"].inventory.get("false_seal").is_some_and(|n| *n > 0));
    }

    // Rule: a deed a profession names (a builder's foundations) is that trade's alone.
    #[test]
    fn a_trade_deed_is_that_professions_alone() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let e = w.characters.get_mut("edda").unwrap();
        e.professions = vec!["baker".into(), "farmer".into()];
        e.profession_skills = vec!["baking".into(), "milling".into(), "farming".into(), "husbandry".into()];
        let err = begin(&mut w, &c, "edda", Action::Build { building: "well".into(), owner: String::new() }, "", &mut log).unwrap_err();
        assert!(err.contains("builder"), "{err}");
        assert!(set_aside(&c, &w.characters["edda"], "offer").is_none());
        // Rule: one's own building is anyone's to lay (69 trades given up for builder in w1 to lay one's own).
        begin(&mut w, &c, "edda", Action::Build { building: "well".into(), owner: "you".into() }, "", &mut log).unwrap();
        assert!(w.places[&w.characters["edda"].place].sites.iter().any(|s| s.kind == "well" && s.owner.as_deref() == Some("edda")));
    }

    // Bug: Petra could not lay her own oven beside her people's common one, told to use or upgrade it (session 486).
    #[test]
    fn ones_own_oven_goes_up_beside_a_common_one() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let (here, f) = (w.characters["edda"].place.clone(), Some(w.characters["edda"].faction.clone()));
        w.characters.get_mut("edda").unwrap().skills.insert("building".into(), 100.0);
        let p = w.places.get_mut(&here).unwrap();
        p.buildings.retain(|b| b.kind != "oven");
        p.buildings.push(Building { id: 996, kind: "hearth".into(), faction: f.clone(), level: 1, ..Default::default() });
        p.buildings.push(Building { id: 997, kind: "oven".into(), faction: f, level: 1, ..Default::default() });
        let err = begin(&mut w, &c, "edda", Action::Build { building: "oven".into(), owner: String::new() }, "", &mut log).unwrap_err();
        assert!(err.contains("of your own"), "{err}");
        begin(&mut w, &c, "edda", Action::Build { building: "oven".into(), owner: "you".into() }, "", &mut log).unwrap();
        assert!(w.places[&here].sites.iter().any(|s| s.kind == "oven" && s.owner.as_deref() == Some("edda")));
    }

    // Bug: Father Cain's chapel "for the_crimson_pact", his own people, was refused (session 636).
    #[test]
    fn building_for_ones_people_is_in_common() {
        let (w, c) = world();
        let f = w.characters["edda"].faction.clone();
        let Action::Build { owner, .. } = normalize(&w, &c, Action::Build { building: "well".into(), owner: f }) else { panic!() };
        assert!(owner.is_empty());
    }

    // Rule: bells ring at a store with nobody awake to catch the thief; there is no
    // catcher to pick (an empty pick crashed session 37), so the thief flees, and each try springs one.
    #[test]
    fn bells_on_an_unwatched_store_ring_without_a_catcher() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let fid = w.factions.keys().find(|f| **f != w.characters["edda"].faction).unwrap().clone();
        let f = w.factions.get_mut(&fid).unwrap();
        f.treasury = 1000;
        f.stockpile.insert("tell_bells".into(), 30);
        let home = f.home.clone();
        for o in w.characters.values_mut() {
            o.asleep = o.id != "edda";
        }
        w.characters.get_mut("edda").unwrap().place = home;
        for _ in 0..30 {
            w.characters.get_mut("edda").unwrap().stole = 0;
            begin(&mut w, &c, "edda", Action::Steal { from: fid.clone(), items: Bag::from([(COINS.to_string(), 2)]) }, "", &mut log).unwrap();
        }
        assert_eq!(w.factions[&fid].stockpile.get("tell_bells").copied().unwrap_or(0), 0);
        assert!(w.factions[&fid].treasury > 1000 - 60, "some tries rang and took nothing");
    }

    // Rule: a theft nobody saw leaves a clue at the place, and investigating there can name the thief.
    #[test]
    fn an_unseen_theft_can_be_traced() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        for o in w.characters.values_mut() {
            o.asleep = o.id != "edda";
        }
        let victim = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        w.characters.get_mut(&victim).unwrap().place = place.clone();
        w.characters.get_mut(&victim).unwrap().coins = 50;
        begin(&mut w, &c, "edda", Action::Steal { from: victim.clone(), items: Bag::from([(COINS.to_string(), 2)]) }, "", &mut log).unwrap();
        assert_eq!(w.clues.len(), 1);
        // One's own people's thefts are known work, not a case: only an outsider traces Edda.
        let kin = w.characters.values().find(|o| o.id != "edda" && o.faction == w.characters["edda"].faction).unwrap().id.clone();
        w.characters.get_mut(&kin).unwrap().place = place.clone();
        w.characters.get_mut(&kin).unwrap().asleep = false;
        assert!(begin(&mut w, &c, &kin, Action::Investigate, "", &mut log).is_err());
        let sleuth = w.characters.values().find(|o| o.id != victim && o.faction != w.characters["edda"].faction).unwrap().id.clone();
        let s = w.characters.get_mut(&sleuth).unwrap();
        s.place = place;
        s.asleep = false;
        s.skills.insert("investigation".into(), 10000.0);
        for _ in 0..40 {
            if !w.clues[0].solved_by.is_empty() {
                break;
            }
            begin(&mut w, &c, &sleuth, Action::Investigate, "", &mut log).unwrap();
        }
        assert_eq!(w.clues[0].solved_by, vec![sleuth.clone()]);
        assert!(w.characters[&sleuth].mind.knowledge.iter().any(|k| k.contains(&w.characters["edda"].name)));
        assert!(begin(&mut w, &c, &sleuth, Action::Investigate, "", &mut log).is_err());
    }

    // Rule: a theft at a lawless place leaves no clue (players' proposal, session 663: Smugglers' Stair).
    #[test]
    fn a_theft_where_no_law_reaches_leaves_no_trail() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        w.places.get_mut(&place).unwrap().lawless = true;
        for o in w.characters.values_mut() {
            o.asleep = o.id != "edda";
        }
        let victim = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        w.characters.get_mut(&victim).unwrap().place = place;
        w.characters.get_mut(&victim).unwrap().coins = 50;
        begin(&mut w, &c, "edda", Action::Steal { from: victim, items: Bag::from([(COINS.to_string(), 2)]) }, "", &mut log).unwrap();
        assert!(w.clues.is_empty());
    }

    // Rule: an unseen poisoning's dregs are read only by someone carrying an assay case (session 382).
    #[test]
    fn a_poisoning_is_traced_only_with_an_assay_case() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let sleuth = w.characters.values().find(|o| o.faction != w.characters["edda"].faction).unwrap().id.clone();
        w.clues.push(Clue { tick: w.tick, place: place.clone(), thief: "edda".into(), victim: "someone".into(), items: Bag::from([("draught".to_string(), 1)]), poison: true, solved_by: vec![] });
        let s = w.characters.get_mut(&sleuth).unwrap();
        s.place = place;
        s.asleep = false;
        s.skills.insert("investigation".into(), 10000.0);
        assert!(begin(&mut w, &c, &sleuth, Action::Investigate, "", &mut log).is_err());
        w.characters.get_mut(&sleuth).unwrap().inventory.insert("assay_case".into(), 1);
        assert!(begin(&mut w, &c, &sleuth, Action::Investigate, "", &mut log).is_ok());
    }

    // Bug: nobody investigated in 20 w1 sessions; the robbed, no sleuths, were never offered it.
    #[test]
    fn the_robbed_may_investigate_where_it_happened() {
        let (mut w, c) = world();
        let place = w.characters["edda"].place.clone();
        let victim = w.characters.values().find(|o| o.faction != w.characters["edda"].faction).unwrap().id.clone();
        let v = w.characters.get_mut(&victim).unwrap();
        (v.place, v.asleep) = (place.clone(), false);
        v.skills.clear();
        let name = v.name.clone();
        let offered = |w: &World| choices(w, &c, &victim).iter().any(|ch| ch.template["verb"] == "investigate");
        w.clues.push(Clue { tick: w.tick, place: place.clone(), thief: "edda".into(), victim: "someone".into(), items: Bag::from([(COINS.to_string(), 5)]), poison: false, solved_by: vec![] });
        assert!(!offered(&w));
        w.clues[0].victim = name;
        assert!(offered(&w));
    }

    // Rule: an enemy building away from its people's home burns only while none of them or their guards stand by.
    #[test]
    fn an_unguarded_enemy_building_can_be_burnt() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.factions.get_mut("vel").unwrap().hostile = vec!["ashford".into()];
        let place = w.characters["edda"].place.clone();
        for o in w.characters.values_mut().filter(|o| o.faction == "vel") {
            o.place = "necropolis".into();
        }
        let id = w.new_id();
        w.places.get_mut(&place).unwrap().buildings.push(Building { id, kind: "crypt".into(), faction: Some("vel".into()), ..Default::default() });
        let guard = w.new_id();
        w.creatures.push(Creature { order: Order::Hold { place: place.clone() }, health: 100.0, ..Creature::new(guard, "skeleton", Some("vel"), &place) });
        assert!(begin(&mut w, &c, "edda", Action::Raze { building: "crypt".into() }, "", &mut log).is_err());
        w.creatures.retain(|m| m.id != guard);
        begin(&mut w, &c, "edda", Action::Raze { building: "crypt".into() }, "", &mut log).unwrap();
        assert!(!w.places[&place].buildings.iter().any(|b| b.id == id));
    }

    // Rule: a blade drawn on a sleeper with no one awake to see lands from hiding; a creed's brothers are spared.
    #[test]
    fn a_backstab_on_a_sleeper_goes_unseen() {
        let (mut w, mut c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let mark = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        for o in w.characters.values_mut() {
            o.asleep = o.id != "edda";
            if o.id == mark {
                o.place = place.clone();
            }
        }
        // Only a practised hand with a small blade may strike from hiding.
        assert!(begin(&mut w, &c, "edda", Action::Backstab { target: mark.clone(), mercy: "rob".into() }, "", &mut log).is_err());
        let edda = w.characters.get_mut("edda").unwrap();
        edda.skills.insert("stealth".into(), (BACKSTAB_STEALTH * BACKSTAB_STEALTH) as f32);
        edda.inventory.insert("dagger".into(), 1);
        begin(&mut w, &c, "edda", Action::Backstab { target: mark.clone(), mercy: "rob".into() }, "", &mut log).unwrap();
        let a = w.ambushes.last().unwrap();
        assert!(a.sneak >= 1 && a.sure && a.victim == mark);
        // Rule: a sleeper's trip-cord wakes them, so the blow is not sure, and it is spent.
        c.items.get_mut("trip_cord").unwrap().wakes = 1.0;
        w.characters.get_mut(&mark).unwrap().inventory.insert("trip_cord".into(), 1);
        begin(&mut w, &c, "edda", Action::Backstab { target: mark.clone(), mercy: "rob".into() }, "", &mut log).unwrap();
        assert!(!w.ambushes.last().unwrap().sure && !w.characters[&mark].asleep && !w.characters[&mark].inventory.contains_key("trip_cord"));
        let fid = w.characters["edda"].faction.clone();
        w.characters.get_mut(&mark).unwrap().faction = fid.clone();
        c.creeds.insert(fid, crate::content::CreedDef { text: "honour".into(), day: String::new(), no_theft_within: true, kin_known: false, calling_card: false, shared_goods: false, raise_own: false });
        assert!(begin(&mut w, &c, "edda", Action::Backstab { target: mark, mercy: "rob".into() }, "", &mut log).is_err());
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
            sigil: String::new(),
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

    // Bug (session 285): "abandon {"building":"house"}" fell on a finished house, not one's own foundation.
    #[test]
    fn abandoning_a_kind_finds_ones_foundation() {
        let (mut w, c) = world();
        let site: Site = serde_json::from_value(json!({"id": 999, "kind": "house", "faction": "ashford", "started_by": "edda", "work_done": 0.0, "work_needed": 10.0})).unwrap();
        w.places.get_mut("ashford").unwrap().sites.push(site);
        let choice = Choice { label: String::new(), template: json!({"verb":"demolish","building":0}), args: "building" };
        let mut args = json!({"building": "house"});
        name_building(&w, &c, &w.characters["edda"], &choice, &mut args);
        assert_eq!(args["building"], 999);
    }

    // Bug: Edric promised for two days to withdraw his motion and could not (session 588).
    #[test]
    fn a_motion_can_be_withdrawn() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let house = w.places["ashford"].buildings.iter().find(|b| b.kind == "house").unwrap().id;
        let motion = |m: &str| Action::Propose { motion: m.into(), building: house, to: String::new(), coins: 0, faction: String::new(), why: "x".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default(), people: String::new() };
        begin(&mut w, &c, "edda", motion("demolish"), "", &mut log).unwrap();
        let e = w.characters.get_mut("edda").unwrap();
        (e.activity, e.mind.plan) = (None, "Withdraw #28596.".into());
        assert!(choices(&w, &c, "edda").iter().any(|ch| ch.template["motion"] == "withdraw"));
        begin(&mut w, &c, "edda", motion("withdraw"), "", &mut log).unwrap();
        assert!(w.factions["ashford"].proposals.is_empty());
    }

    // Bug: Jaquki's home stayed at Ashford when the Pact moved to Bloodbriar; one each barred a new
    // one and no option offered pulling the old one down (sessions 580-589).
    #[test]
    fn one_pulls_down_ones_own_home() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let house = w.places["ashford"].buildings.iter().find(|b| b.kind == "house").unwrap().id;
        let h = w.places.get_mut("ashford").unwrap().buildings.iter_mut().find(|b| b.id == house).unwrap();
        (h.owner, h.stash) = (Some("edda".into()), Bag::from([(COINS.to_string(), 50), ("bread".to_string(), 3)]));
        let e = w.characters.get_mut("edda").unwrap();
        (e.activity, e.mind.plan, e.coins) = (None, "Pull down my home to move.".into(), 0);
        assert!(choices(&w, &c, "edda").iter().any(|ch| ch.template["verb"] == "demolish" && ch.template["building"] == house));
        begin(&mut w, &c, "edda", Action::Demolish { building: house }, "", &mut log).unwrap();
        assert_eq!(w.characters["edda"].coins, 50);
        assert_eq!(w.places["ashford"].ground.get("bread"), Some(&3));
    }

    // Rule: in a council a building comes down only by the evening vote, and
    // one voice is not enough.
    #[test]
    fn council_demolition_needs_a_vote() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let house = w.places["ashford"].buildings.iter().find(|b| b.kind == "house").unwrap().id;
        assert!(begin(&mut w, &c, "edda", Action::Demolish { building: house }, "", &mut log).is_err());
        let propose = Action::Propose { motion: "demolish".into(), building: house, to: String::new(), coins: 0, faction: String::new(), why: "x".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default(), people: String::new() };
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

    // Rule: walls add plots, times their level, without taking one; everything else takes one.
    #[test]
    fn walls_add_plots() {
        let (mut w, c) = world();
        let free = w.free_plots("ashford", &c);
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 999, kind: "palisade".into(), faction: Some("ashford".into()), ..Default::default() });
        assert_eq!(w.free_plots("ashford", &c), free + 4);
        w.places.get_mut("ashford").unwrap().buildings.last_mut().unwrap().level = 2;
        assert_eq!(w.free_plots("ashford", &c), free + 8);
    }

    // Rule: a scaling ladder counts the walls once, not three times, a firepot
    // once fewer, both not at all, and the raid uses them up.
    #[test]
    fn ladder_gets_over_walls_once() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 999, kind: "palisade".into(), faction: Some("ashford".into()), ..Default::default() });
        w.characters.get_mut("grist").unwrap().place = "ashford".into();
        let def = |w: &World| raid_sides(w, &c, &w.characters["grist"], "ashford").unwrap().2;
        let without = def(&w);
        w.characters.get_mut("grist").unwrap().inventory.insert("ladder".into(), 1);
        assert_eq!(def(&w), without - 2 * w.defense_at("ashford", &c));
        w.characters.get_mut("grist").unwrap().inventory.insert("firepot".into(), 1);
        assert_eq!(def(&w), without - 3 * w.defense_at("ashford", &c));
        let _ = begin(&mut w, &c, "grist", Action::Raid { want: Bag::new() }, "", &mut log);
        assert!(!w.characters["grist"].inventory.contains_key("ladder"));
        assert!(!w.characters["grist"].inventory.contains_key("firepot"));
    }

    // Rule: a won raid tells only the raiders one secret of the raided people.
    #[test]
    fn won_raid_turns_up_a_secret() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let fid = w.factions.iter().find(|(_, f)| f.home == "ashford").map(|(k, _)| k.clone()).unwrap();
        for m in w.characters.values_mut().filter(|m| m.faction == fid) {
            m.secret = "hides wheat under the mill".into();
            m.place = "fields".into();
        }
        w.creatures.clear();
        w.characters.get_mut("grist").unwrap().place = "ashford".into();
        for _ in 0..200 {
            w.characters.get_mut("grist").unwrap().stole = 0;
            w.characters.get_mut("grist").unwrap().health = 100.0;
            w.tick += 1000;
            let _ = raid(&mut w, &c, "grist", &Bag::new(), &mut log);
            if log.events.iter().any(|e| e.kind == "secret") {
                break;
            }
        }
        let e = log.events.iter().find(|e| e.kind == "secret").expect("no raid was won");
        assert!(e.place.is_none() && e.actors == ["grist"] && e.text.contains("wheat under the mill"));
    }

    // Rule: wild beasts wound but never kill, so people can always flee.
    #[test]
    fn beasts_never_kill() {
        let (mut w, c) = world();
        let mut log = Log::default();
        for _ in 0..50 {
            let id = w.new_id();
            w.creatures.push(Creature::new(id, "wight", None, "ashford"));
            w.characters.get_mut("edda").unwrap().health = 12.0;
            crate::creatures::fight_wild(&mut w, &c, id, "edda", true, &mut log);
            assert!(w.characters["edda"].alive);
        }
    }

    // Rule: a wyrm at a settlement takes from the fattest purse there when it is worth more than any store.
    #[test]
    fn wyrm_robs_fattest_purse() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.creatures.clear();
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.place, edda.coins) = ("ashford".into(), 100_000);
        w.creatures.push(Creature::new(999, "wyrm", None, "ashford"));
        crate::creatures::step(&mut w, &c, &mut log);
        assert_eq!(w.characters["edda"].coins, 100_000 - 100);
    }

    // Rule: a decoy strongbox in the store draws a hoarder's grab, and a rigged one makes it drop half its hoard there.
    #[test]
    fn rigged_decoy_draws_the_hoarders_grab() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.creatures.clear();
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.place, edda.coins) = ("ashford".into(), 100_000);
        let f = w.factions.get_mut("ashford").unwrap();
        f.stockpile.insert("rot_box".into(), 1);
        let treasury = f.treasury;
        let mut wyrm = Creature::new(999, "wyrm", None, "ashford");
        wyrm.carrying.insert(COINS.into(), 200);
        w.creatures.push(wyrm);
        crate::creatures::step(&mut w, &c, &mut log);
        assert_eq!(w.characters["edda"].coins, 100_000);
        assert!(!w.factions["ashford"].stockpile.contains_key("rot_box"));
        assert!(w.factions["ashford"].treasury >= treasury + 100);
    }

    // Bug: each raider at a settlement raided for itself and only the first moved on, so two
    // highwaymen broke into Smugglers' Stair twice an hour all evening (w1, session 198).
    #[test]
    fn a_raiding_band_raids_once_and_moves_on() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.creatures.clear();
        for id in 990..996 {
            w.creatures.push(Creature::new(id, "highwayman", None, "ashford"));
        }
        for _ in 0..3 {
            crate::creatures::step(&mut w, &c, &mut log);
            w.tick += 1;
        }
        assert_eq!(log.events.iter().filter(|e| e.text.starts_with("Raiders")).count(), 1);
    }

    // Rule: a plunderer that beats someone cuts a quarter of their purse (at most 100) and its killer gets it back.
    #[test]
    fn highwayman_cuts_purse_for_its_killer() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.creatures.clear();
        let place = "fields".to_string();
        w.characters.get_mut("edda").unwrap().place = place.clone();
        // A lucky win kills it before it robs her: set it loose again. Each win taught her
        // combat until she could not lose, and the loop ate 119 GB and the machine (Oct 17):
        // she starts each try as she was, and a few hundred tries are plenty.
        let edda0 = w.characters["edda"].clone();
        for _ in 0..500 {
            if w.characters["edda"].coins == 900 {
                break;
            }
            if w.creatures.is_empty() {
                w.creatures.push(Creature::new(999, "highwayman", None, &place));
            }
            *w.characters.get_mut("edda").unwrap() = edda0.clone();
            w.characters.get_mut("edda").unwrap().coins = 1000;
            log = Log::default();
            crate::creatures::fight_wild(&mut w, &c, 999, "edda", true, &mut log);
        }
        assert_eq!(w.characters["edda"].coins, 900, "the highwayman never won in 500 fights");
        // Beaten, she lay senseless; she gets up before going after it again.
        *w.characters.get_mut("edda").unwrap() = Character { coins: 900, ..edda0.clone() };
        w.characters.get_mut("edda").unwrap().skills.insert("blades".into(), 1e6);
        w.characters.get_mut("edda").unwrap().inventory.insert("sword".into(), 1);
        crate::creatures::fight_wild(&mut w, &c, 999, "edda", false, &mut log);
        assert_eq!(w.characters["edda"].coins, 1008);
    }

    // Bug: a hill giant felled the Stair's level-1 palisade and its upgrade site went on asking
    // 480 plank for a wall no longer there; it now builds the wall anew, what was brought counting.
    #[test]
    fn a_fallen_walls_upgrade_builds_it_anew() {
        let (mut w, c) = world();
        let p = w.places.get_mut("greenwood").unwrap();
        p.buildings.retain(|b| c.buildings[&b.kind].defense == 0);
        p.buildings.push(Building { id: 900, kind: "palisade".into(), level: 1, ..Default::default() });
        p.sites.push(Site { id: 901, kind: "palisade".into(), faction: Some("ashford".into()), started_by: "edda".into(), work_done: 11.0, work_needed: 60.0, upgrade: Some(900), owner: None, needed: Bag::from([("plank".into(), 308)]), materials: 480, hands: vec![], purse: 0 });
        w.batter_wall("greenwood", &c).unwrap();
        let s = &w.places["greenwood"].sites[0];
        assert_eq!((s.upgrade, s.needed["plank"], s.work_needed), (None, 68, 30.0));
    }

    // Rule: a killed undead's spirit goes home and their people can call it back there for its price.
    #[test]
    fn an_undead_spirit_can_be_called_back() {
        // Rule: a fallen leader's spirit gets the crown back on the recall (Grist kept Vel after Mordekai rose).
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("mordekai").unwrap().species = "undead".into();
        assert!(w.characters["mordekai"].leader);
        hurt(&mut w, &c, "mordekai", 1000.0, "Raivo", &mut log);
        assert!(!w.characters["mordekai"].alive && w.characters["mordekai"].spirit);
        assert!(w.characters.values().any(|o| o.alive && o.faction == "vel" && o.leader));
        let home = w.factions["vel"].home.clone();
        w.characters.get_mut("ysolde").unwrap().place = home.clone();
        w.factions.get_mut("vel").unwrap().stockpile = Bag::from([("bones".into(), 100), ("grave_gold".into(), 10)]);
        begin(&mut w, &c, "ysolde", Action::Recall { who: "mordekai".into() }, "", &mut log).unwrap();
        let m = &w.characters["mordekai"];
        assert!(m.alive && !m.spirit && m.place == home);
        assert_eq!(w.factions["vel"].stockpile["bones"], 40);
        assert!(w.characters.values().all(|o| o.faction != "vel" || o.leader == (o.id == "mordekai")));
    }

    // Rule: a slain player's character waits at the altar, where anyone's coins add up until the gods
    // raise them there (nothing else does); others leave kin, not a spirit.
    #[test]
    fn a_slain_players_character_waits_at_the_altar_and_coins_raise_them() {
        let (mut w, c) = world();
        let mut log = Log::default();
        hurt(&mut w, &c, "aldric", 1000.0, "a cave troll", &mut log);
        assert!(!w.characters["aldric"].spirit);
        w.characters.get_mut("brann").unwrap().player = true;
        w.characters.get_mut("brann").unwrap().hunger = 100.0;
        hurt(&mut w, &c, "brann", 1000.0, "a cave troll", &mut log);
        assert!(w.at_altar(&w.characters["brann"]));
        let home = w.factions["ashford"].home.clone();
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.place, edda.coins) = (home, 5000);
        assert!(begin(&mut w, &c, "edda", Action::Recall { who: "brann".into() }, "", &mut log).is_err());
        let altar = w.altar.clone();
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.place, edda.coins) = (altar.clone(), 1000);
        begin(&mut w, &c, "edda", Action::Pray { who: "brann".into(), coins: 1000 }, "", &mut log).unwrap();
        assert!(!w.characters["brann"].alive && w.characters["brann"].offered == 1000);
        let mordekai = w.characters.get_mut("mordekai").unwrap();
        (mordekai.place, mordekai.coins, mordekai.activity) = (altar.clone(), 3000, None);
        begin(&mut w, &c, "mordekai", Action::Pray { who: "brann".into(), coins: 3000 }, "", &mut log).unwrap();
        let b = &w.characters["brann"];
        assert!(b.alive && b.place == altar && b.offered == 0 && b.hunger == 0.0);
        // And they remember their death, waking to a new day.
        assert!(b.mind.memories.last().is_some_and(|m| m.text.contains("a cave troll") && m.text.contains("lay dead")) && b.mind.plan.is_empty());
        assert_eq!(w.characters["mordekai"].coins, 3000 - (w.altar_price() - 1000));
    }

    // Rule: one changes sides only at the new people's home with one of them vouching and in sworn words; a defecting
    // leader leaves the crown behind and the old people trust the turncoat less.
    #[test]
    fn a_defector_needs_a_backer_and_leaves_the_crown() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        for o in w.characters.values_mut() {
            (o.place, o.asleep, o.activity) = (home.clone(), false, None);
        }
        assert!(begin(&mut w, &c, "mordekai", Action::Defect { to: "ashford".into(), oath: "yours".into() }, "", &mut log).is_err());
        w.characters.get_mut("edda").unwrap().mind.relations.entry("mordekai".into()).or_default().trust = 3;
        assert!(begin(&mut w, &c, "mordekai", Action::Defect { to: "Ashford Folk".into(), oath: String::new() }, "", &mut log).is_err());
        assert_eq!(w.characters["mordekai"].faction, "vel", "a bare pick of the option changed sides (Rufus, session 893)");
        begin(&mut w, &c, "mordekai", Action::Defect { to: "Ashford Folk".into(), oath: "yours".into() }, "", &mut log).unwrap();
        let m = &w.characters["mordekai"];
        assert!(m.faction == "ashford" && !m.leader);
        assert!(w.characters.values().any(|o| o.faction == "vel" && o.leader));
        assert!(w.characters["grist"].mind.relations["mordekai"].trust <= -5);
    }

    // Rule: the last of a people may change sides, and the people ends, its store left at its
    // home (Sherlock, the last Warden, was refused three times: "nobody to forswear").
    #[test]
    fn the_last_of_a_people_may_defect() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        let vel_home = w.factions["vel"].home.clone();
        w.characters.retain(|id, o| o.faction != "vel" || id == "mordekai");
        w.factions.get_mut("vel").unwrap().treasury = 77;
        for o in w.characters.values_mut() {
            (o.place, o.asleep, o.activity) = (home.clone(), false, None);
        }
        w.characters.get_mut("edda").unwrap().mind.relations.entry("mordekai".into()).or_default().trust = 3;
        begin(&mut w, &c, "mordekai", Action::Defect { to: "ashford".into(), oath: "yours".into() }, "", &mut log).unwrap();
        assert!(w.characters["mordekai"].faction == "ashford" && !w.factions.contains_key("vel"));
        assert_eq!(w.places[&vel_home].ground.get(COINS), Some(&77));
    }

    // Rule: a people of the dead alone ends; one whose spirit waits at the altar keeps it (the Grey
    // Wardens' eight lay dead with no kin to come, their 7,792 coins in a people of none, Oct 29).
    #[test]
    fn a_people_of_the_dead_ends() {
        let (mut w, _) = world();
        let vel_home = w.factions["vel"].home.clone();
        w.factions.get_mut("vel").unwrap().treasury = 77;
        let dead: Vec<String> = w.characters.values().filter(|o| o.faction == "vel").map(|o| o.id.clone()).collect();
        for id in &dead {
            w.characters.get_mut(id).unwrap().alive = false;
        }
        w.characters.get_mut(&dead[0]).unwrap().spirit = true;
        w.end_if_none_left("vel");
        assert!(w.factions.contains_key("vel"));
        w.characters.get_mut(&dead[0]).unwrap().spirit = false;
        w.end_if_none_left("vel");
        assert!(!w.factions.contains_key("vel") && w.places[&vel_home].ground.get(COINS) == Some(&77));
    }

    // Rule: a people that dies out with one of them wed to a living stranger goes to the spouse's
    // people (the Black Library's proposal, Oct 30 2026).
    #[test]
    fn a_marriage_inherits_a_people() {
        let (mut w, _) = world();
        let treasury = w.factions["ashford"].treasury;
        w.factions.get_mut("vel").unwrap().treasury = 77;
        let dead: Vec<String> = w.characters.values().filter(|o| o.faction == "vel").map(|o| o.id.clone()).collect();
        for id in &dead {
            w.characters.get_mut(id).unwrap().alive = false;
        }
        w.characters.get_mut(&dead[0]).unwrap().spouse = "edda".into();
        w.end_if_none_left("vel");
        assert!(!w.factions.contains_key("vel") && w.factions["ashford"].treasury == treasury + 77);
    }

    // Rule: a plea (nothing, or {"coins": 0}, given) is no offer: 6 of 448 were taken (sessions 338-348).
    #[test]
    fn a_plea_is_no_offer() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let brann = w.characters.get_mut("brann").unwrap();
        (brann.place, brann.activity, brann.asleep) = (place, None, false);
        brann.inventory.insert("flour".into(), 3);
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.activity, edda.coins) = (None, 0);
        let plea = Action::Offer { to: "brann".into(), give: Bag::from([("coins".into(), 0)]), want: Bag::from([("flour".into(), 1)]), pay_later_hours: 24 };
        let plea = normalize(&w, &c, plea);
        assert!(begin(&mut w, &c, "edda", plea, "", &mut log).unwrap_err().contains("plea"));
        assert!(w.offers.is_empty());
        // Rule: a plea for goods from a full purse offers their worth in coins (Tilda, session 405).
        w.characters.get_mut("edda").unwrap().coins = 50;
        let plea = Action::Offer { to: "brann".into(), give: Bag::new(), want: Bag::from([("flour".into(), 1)]), pay_later_hours: 24 };
        begin(&mut w, &c, "edda", plea, "", &mut log).unwrap();
        assert_eq!(w.offers[0].give[COINS], c.items["flour"].value.max(1));
        w.offers.clear();
        w.characters.get_mut("edda").unwrap().activity = None;
        // Rule: one turned down asks the same person again only after REFUSED_HOURS (Hester, session 345).
        let tick = w.tick;
        w.characters.get_mut("edda").unwrap().mind.turned_down.insert("brann".into(), tick);
        w.characters.get_mut("edda").unwrap().coins = 50;
        let again = Action::Offer { to: "brann".into(), give: Bag::from([("coins".into(), 2)]), want: Bag::from([("flour".into(), 1)]), pay_later_hours: 24 };
        assert!(begin(&mut w, &c, "edda", again, "", &mut log).unwrap_err().contains("turned down"));
        // Rule: a trade paid at once is an offer, settled hand to hand with no debt: refused
        // outright, no offer was made in w1's last 20 sessions while stores overflowed.
        w.characters.get_mut("edda").unwrap().mind.turned_down.clear();
        w.characters.get_mut("edda").unwrap().activity = None;
        let now = Action::Offer { to: "brann".into(), give: Bag::from([("coins".into(), 5)]), want: Bag::from([("flour".into(), 2)]), pay_later_hours: 0 };
        begin(&mut w, &c, "edda", now, "", &mut log).unwrap();
        let o = w.offers.pop().unwrap();
        settle(&mut w, &c, &o, &mut log).unwrap();
        assert_eq!((w.characters["edda"].coins, w.characters["brann"].inventory["flour"]), (45, 1));
        assert!(w.contracts.is_empty());
    }

    // Rule: wares cried from a pack are bought at once, the coins to the seller, without asking them
    // (four offers in five were turned down, each a model's answer, sessions 469-473).
    #[test]
    fn cried_wares_sell_from_the_pack() {
        let (mut w, c) = world();
        for f in w.factions.values_mut() {
            f.tax = 0;
        }
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let brann = w.characters.get_mut("brann").unwrap();
        (brann.place, brann.activity, brann.asleep, brann.coins) = (place, None, false, 0);
        brann.inventory.insert("flour".into(), 3);
        begin(&mut w, &c, "brann", Action::Hawk { prices: Bag::from([("flour".into(), 4)]) }, "", &mut log).unwrap();
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.activity, edda.coins) = (None, 20);
        edda.inventory.remove("flour");
        begin(&mut w, &c, "edda", Action::Buy { items: Bag::from([("flour".into(), 5)]), from: "brann".into() }, "", &mut log).unwrap();
        assert_eq!((w.characters["edda"].inventory["flour"], w.characters["edda"].coins, w.characters["brann"].coins), (3, 8, 12));
        assert!(!w.characters["brann"].inventory.contains_key("flour"));
    }

    // Rule: counterfeit crowns pay before real coins and reach the seller as pieces, never as coins
    // (the Brotherhood's proposal, session 608).
    #[test]
    fn false_coin_pays_first_and_the_seller_holds_the_pieces() {
        let (mut w, c) = world();
        for f in w.factions.values_mut() {
            f.tax = 0;
        }
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let brann = w.characters.get_mut("brann").unwrap();
        (brann.place, brann.activity, brann.asleep, brann.coins) = (place, None, false, 0);
        brann.inventory.insert("flour".into(), 3);
        begin(&mut w, &c, "brann", Action::Hawk { prices: Bag::from([("flour".into(), 4)]) }, "", &mut log).unwrap();
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.activity, edda.coins) = (None, 5);
        edda.inventory.insert("false_coin".into(), 10);
        begin(&mut w, &c, "edda", Action::Buy { items: Bag::from([("flour".into(), 3)]), from: "brann".into() }, "", &mut log).unwrap();
        assert_eq!((w.characters["edda"].coins, w.characters["brann"].coins, w.characters["brann"].inventory["false_coin"]), (3, 2, 10));
        assert!(!w.characters["edda"].inventory.contains_key("false_coin"));
    }

    // Bug: a hawk's 0 beside a price was dropped as padding, so the ware stayed cried and the try
    // failed as "cried already" (13 times, session 501).
    #[test]
    fn a_hawk_price_of_zero_takes_a_ware_off_beside_others() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let brann = w.characters.get_mut("brann").unwrap();
        (brann.activity, brann.asleep) = (None, false);
        brann.inventory.extend([("flour".into(), 3), ("wood".into(), 3)]);
        brann.wares = Bag::from([("flour".into(), 4), ("wood".into(), 2)]);
        let a = normalize(&w, &c, Action::Hawk { prices: Bag::from([("flour".into(), 0), ("wood".into(), 2)]) });
        begin(&mut w, &c, "brann", a, "", &mut log).unwrap();
        assert_eq!(w.characters["brann"].wares, Bag::from([("wood".into(), 2)]));
    }

    // Bug: Corvin bought the 26 planks Roadman George hauled 14h for Alban's order out of his pack (session 912).
    #[test]
    fn a_pack_does_not_cry_what_an_order_of_ones_people_wants() {
        let (mut w, _) = world();
        let brann = w.characters.get_mut("brann").unwrap();
        brann.inventory.insert("wood".into(), 5);
        brann.wares = Bag::from([("wood".into(), 2)]);
        let (place, faction) = (brann.place.clone(), brann.faction.clone());
        w.orders.push(WorkOrder { id: 1, by: "someone".into(), maker: faction, place, item: "wood".into(), count: 3, pay: 30, tick: 0, ready: false });
        assert_eq!(tray(&w, &w.characters["brann"]).goods, Bag::from([("wood".into(), 2)]));
    }

    // Bug: Bob, Corvin and Velora cried what stood on their stalls where they stood, and failed
    // 11 times (session 672): the cry reprices the stall.
    #[test]
    fn crying_a_ware_on_ones_stall_here_reprices_it() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let brann = w.characters.get_mut("brann").unwrap();
        (brann.activity, brann.asleep) = (None, false);
        brann.inventory.remove("bread");
        let place = brann.place.clone();
        w.stalls.insert("brann".into(), Stall { place, name: "Brann's".into(), goods: Bag::from([("bread".into(), 5)]), prices: Bag::from([("bread".into(), 9)]), till: 0 });
        begin(&mut w, &c, "brann", Action::Hawk { prices: Bag::from([("bread".into(), 4)]) }, "", &mut log).unwrap();
        assert_eq!(w.stalls["brann"].prices["bread"], 4);
    }

    // Bug: Severine cried her arms at 1c and took them off at 0 by turns, 16 times (session 582).
    #[test]
    fn a_ware_just_cried_is_not_taken_off_at_once() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let brann = w.characters.get_mut("brann").unwrap();
        (brann.activity, brann.asleep) = (None, false);
        brann.inventory.insert("flour".into(), 3);
        begin(&mut w, &c, "brann", Action::Hawk { prices: Bag::from([("flour".into(), 4)]) }, "", &mut log).unwrap();
        w.characters.get_mut("brann").unwrap().activity = None;
        let off = || Action::Hawk { prices: Bag::from([("flour".into(), 0)]) };
        assert!(begin(&mut w, &c, "brann", off(), "", &mut log).is_err());
        w.tick += 6;
        begin(&mut w, &c, "brann", off(), "", &mut log).unwrap();
        assert!(w.characters["brann"].wares.is_empty());
    }

    // Rule: a 0 beside real amounts is dropped, not a failure; alone it is still named (session 372).
    #[test]
    fn a_zero_beside_real_amounts_is_dropped() {
        let (_, c) = world();
        let b = norm_bag(&c, &Bag::from([("coins".into(), 0), ("wood".into(), 2)]));
        assert_eq!(b, Bag::from([("wood".into(), 2)]));
        assert_eq!(norm_bag(&c, &Bag::from([("coins".into(), 0)])).len(), 1);
    }

    // Bug: a count copied into the name, {"2 wood": 2}, was "not a known item" (session 375).
    #[test]
    fn a_count_in_the_item_name_is_dropped() {
        let (_, c) = world();
        assert_eq!(find_item(&c, "2 wood"), "wood");
        assert_eq!(find_item(&c, "12_coins"), COINS);
    }

    // Rule: a foundation costs nothing, working puts in what the worker carries, and the work
    // goes only as far as the materials allow (building must not become carrying goods about).
    #[test]
    fn foundations_are_free_and_work_follows_materials() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.factions.get_mut("ashford").unwrap().stockpile.clear();
        let edda = w.characters.get_mut("edda").unwrap();
        edda.skills.insert("building".into(), 100.0);
        edda.inventory.clear();
        begin(&mut w, &c, "edda", Action::Build { building: "storehouse".into(), owner: String::new() }, "", &mut log).unwrap();
        let site = w.places["ashford"].sites[0].id;
        assert_eq!(w.places["ashford"].sites[0].needed, c.buildings["storehouse"].cost);
        w.characters.get_mut("edda").unwrap().activity = None;
        assert!(begin(&mut w, &c, "edda", Action::Work { site, hours: 6 }, "", &mut log).is_err());
        w.characters.get_mut("edda").unwrap().inventory.extend([("plank".to_string(), 60), ("stone".to_string(), 20)]);
        begin(&mut w, &c, "edda", Action::Work { site, hours: 6 }, "", &mut log).unwrap();
        w.places.get_mut("ashford").unwrap().sites[0].work_done = 0.0;
        w.tick += 99;
        complete(&mut w, &c, "edda", &mut log);
        let s = &w.places["ashford"].sites[0];
        assert!(s.work_done <= s.work_needed / 2.0 + 0.01 && !w.places["ashford"].buildings.iter().any(|b| b.id == site));
    }

    // Bug seen in session 246: work on Mordekai's own ossuary was offered the House's stored
    // ashlar, which only a common building takes, and nine works failed.
    #[test]
    fn work_on_ones_own_building_is_not_offered_the_stores() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let edda = w.characters.get_mut("edda").unwrap();
        edda.skills.insert("building".into(), 100.0);
        edda.inventory.clear();
        begin(&mut w, &c, "edda", Action::Build { building: "storehouse".into(), owner: "edda".into() }, "", &mut log).unwrap();
        w.characters.get_mut("edda").unwrap().activity = None;
        w.factions.get_mut("ashford").unwrap().stockpile.extend([("plank".to_string(), 999), ("stone".to_string(), 999)]);
        // Session 465: with no work left that its materials allow, the stores' share is offered as a withdraw, not as work.
        let all = choices(&w, &c, "edda");
        assert!(!all.iter().any(|o| o.label.starts_with("work on")));
        let take = all.into_iter().find(|o| o.label.contains("for the storehouse")).unwrap();
        assert!(take.template["verb"] == "withdraw" && take.template["items"]["plank"].as_u64() > Some(0), "{}", take.label);
    }

    // Rule: an upgrade takes no plot and multiplies what the building gives.
    #[test]
    fn upgrades_take_no_plot() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "storehouse".into(), faction: Some("ashford".into()), ..Default::default() });
        let (free, room) = (w.free_plots("ashford", &c), w.stock_capacity("ashford", &c));
        let edda = w.characters.get_mut("edda").unwrap();
        edda.skills.insert("building".into(), 100.0);
        edda.inventory.extend([("plank".to_string(), 999), ("stone".to_string(), 999)]);
        begin(&mut w, &c, "edda", Action::Upgrade { building: 998 }, "", &mut log).unwrap();
        assert_eq!(w.free_plots("ashford", &c), free);
        w.places.get_mut("ashford").unwrap().sites[0].work_done = 999.0;
        complete(&mut w, &c, "edda", &mut log);
        assert_eq!(w.stock_capacity("ashford", &c), room + 2000);
    }

    // Bug (session 918): Alban's watchtower upgrade, waiting on plank and stone, counted as his one
    // waiting foundation, so the bathhouse he planned three nights was never offered him.
    #[test]
    fn a_waiting_upgrade_does_not_hold_back_a_new_foundation() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.factions.get_mut("ashford").unwrap().stockpile.clear();
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "storehouse".into(), faction: Some("ashford".into()), ..Default::default() });
        let edda = w.characters.get_mut("edda").unwrap();
        edda.skills.insert("building".into(), 100.0);
        edda.inventory.clear();
        begin(&mut w, &c, "edda", Action::Upgrade { building: 998 }, "", &mut log).unwrap();
        assert!(!w.places["ashford"].sites[0].needed.is_empty());
        w.characters.get_mut("edda").unwrap().activity = None;
        begin(&mut w, &c, "edda", Action::Build { building: "storehouse".into(), owner: String::new() }, "", &mut log).unwrap();
    }

    // Bug (session 204): Liora worked oven #8574 four more nights after Petra
    // finished it, since only the finisher heard and not by its number.
    #[test]
    fn every_hand_hears_its_site_finished() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "storehouse".into(), faction: Some("ashford".into()), ..Default::default() });
        for who in ["edda", "brann"] {
            w.characters.get_mut(who).unwrap().skills.insert("building".into(), 100.0);
        }
        w.characters.get_mut("edda").unwrap().inventory.extend([("plank".to_string(), 999), ("stone".to_string(), 999)]);
        begin(&mut w, &c, "edda", Action::Upgrade { building: 998 }, "", &mut log).unwrap();
        let site = w.places["ashford"].sites[0].id;
        begin(&mut w, &c, "brann", Action::Work { site, hours: 1 }, "", &mut log).unwrap();
        w.places.get_mut("ashford").unwrap().sites[0].work_done = 999.0;
        complete(&mut w, &c, "edda", &mut log);
        let e = log.events.last().unwrap();
        assert!(e.kind == "built" && e.actors.contains(&"brann".to_string()) && e.text.contains(&format!("#{site}")));
    }

    // Rule: the engine's winter is the viewer's (the last quarter of a 365-day year), and its
    // warning counts down to the day the season turns.
    #[test]
    fn winter_falls_where_the_viewer_paints_it() {
        for day in 0..800u64 {
            let t = day * 24 + 12;
            assert_eq!(crate::state::season(t) == 3, crate::state::winter_days(t).0 == 0, "day {day}");
            let (n, _) = crate::state::winter_days(t);
            if n > 0 {
                assert_eq!(crate::state::season(t + n * 24), 3, "day {day}");
                assert_ne!(crate::state::season(t + (n - 1) * 24), 3, "day {day}");
            }
        }
    }

    // Rule: a construction's purse pays its hands a wage, and what is left goes to whose it will be
    // (Nella would not work on the gaol without a definite wage, session 480).
    #[test]
    fn a_site_purse_pays_its_hands() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "storehouse".into(), faction: Some("ashford".into()), ..Default::default() });
        for who in ["edda", "brann"] {
            w.characters.get_mut(who).unwrap().skills.insert("building".into(), 100.0);
        }
        let edda = w.characters.get_mut("edda").unwrap();
        edda.inventory.extend([("plank".to_string(), 999), ("stone".to_string(), 999)]);
        edda.coins = 200;
        begin(&mut w, &c, "edda", Action::Upgrade { building: 998 }, "", &mut log).unwrap();
        let site = w.places["ashford"].sites[0].id;
        w.characters.get_mut("edda").unwrap().activity = None;
        begin(&mut w, &c, "edda", Action::Give { to: format!("#{site}"), items: Bag::from([(COINS.to_string(), 100)]) }, "", &mut log).unwrap();
        assert_eq!((w.characters["edda"].coins, w.places["ashford"].sites[0].purse), (100, 100));
        let before = w.characters["brann"].coins;
        begin(&mut w, &c, "brann", Action::Work { site, hours: 2 }, "", &mut log).unwrap();
        w.tick = w.characters["brann"].activity.as_ref().unwrap().ends;
        complete(&mut w, &c, "brann", &mut log);
        assert_eq!(w.characters["brann"].coins, before + 2 * SITE_WAGE);
        let treasury = w.factions["ashford"].treasury;
        w.places.get_mut("ashford").unwrap().sites[0].work_done = 999.0;
        begin(&mut w, &c, "brann", Action::Work { site, hours: 1 }, "", &mut log).unwrap();
        w.tick = w.characters["brann"].activity.as_ref().unwrap().ends;
        complete(&mut w, &c, "brann", &mut log);
        assert_eq!(w.factions["ashford"].treasury, treasury + 100 - 3 * SITE_WAGE);
    }


    // Rule: a lord of the wild comes once in a world, keeping its relic at its grave; killed, it
    // does not come again (the user, Oct 29 2026).
    #[test]
    fn a_lord_of_the_wild_comes_once() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let lord = |w: &World| w.creatures.iter().filter(|m| m.kind == "crow_king").map(|m| (m.place.clone(), m.carrying.get("crow_banner").copied())).collect::<Vec<_>>();
        crate::creatures::daily(&mut w, &c, &mut log);
        assert_eq!(lord(&w), vec![("crowfield".to_string(), Some(1))]);
        w.creatures.retain(|m| m.kind != "crow_king");
        crate::creatures::daily(&mut w, &c, &mut log);
        assert!(lord(&w).is_empty());
    }

    // Rule: relics stay in the valley; three left it in the caravan's wagons (the user, Oct 27 2026).
    #[test]
    fn the_caravan_buys_no_relic() {
        let (mut w, c) = world();
        let d = c.caravan.clone();
        w.tick = d.next(w.tick);
        let relic = c.explore.relics[0].item.clone();
        let edda = w.characters.get_mut("edda").unwrap();
        edda.place = d.place_at(w.tick).to_string();
        edda.inventory.insert(relic.clone(), 1);
        w.caravan = Caravan { arrived: w.tick, purse: 5000, stock: d.sells.clone(), ..Default::default() };
        let e = begin(&mut w, &c, "edda", Action::Sell { items: [(relic.clone(), 1)].into() }, "", &mut Log::default()).unwrap_err();
        assert!(e.contains("one of a kind") && w.characters["edda"].inventory[&relic] == 1, "{e}");
    }

    // Rule: the caravan pays less for each one it buys, never beyond its
    // purse, sells only what it brought, and only while it is here.
    #[test]
    fn caravan_prices_fall_and_purse_limits() {
        let (mut w, c) = world();
        for f in w.factions.values_mut() {
            f.tax = 0;
        }
        let mut log = Log::default();
        let d = c.caravan.clone();
        w.tick = d.next(w.tick);
        let edda = w.characters.get_mut("edda").unwrap();
        edda.place = d.place_at(w.tick).to_string();
        edda.inventory.insert("bread".into(), 500);
        w.caravan = Caravan { arrived: w.tick, purse: 40, stock: d.sells.clone(), ..Default::default() };
        let fresh = caravan_pays(&w, &c, "bread");
        begin(&mut w, &c, "edda", Action::Sell { items: [("bread".to_string(), 500)].into() }, "", &mut log).unwrap();
        assert!(w.caravan.bought["bread"] < 500 && w.caravan.purse < fresh && w.characters["edda"].coins + w.caravan.purse == 48);
        assert!(caravan_pays(&w, &c, "bread") < fresh);
        // What it buys it carries on to sell (the user, Oct 29 2026).
        assert_eq!(w.caravan.stock["bread"], w.caravan.bought["bread"]);
        w.characters.get_mut("edda").unwrap().activity = None;
        // The unsold bread would leave no room in her pack to buy.
        w.characters.get_mut("edda").unwrap().inventory.insert("bread".into(), 1);
        assert!(begin(&mut w, &c, "edda", Action::Buy { items: [("iron_ingot".to_string(), 99)].into(), from: String::new() }, "", &mut log).is_err());
        // Ten asked the caravan for goods it does not sell in session 600: it says where else they are.
        let e = begin(&mut w, &c, "edda", Action::Buy { items: [("flour".to_string(), 1)].into(), from: String::new() }, "", &mut log).unwrap_err();
        assert!(e.contains("; flour: "), "{e}");
        begin(&mut w, &c, "edda", Action::Buy { items: [("iron_ingot".to_string(), 1)].into(), from: String::new() }, "", &mut log).unwrap();
        w.tick += d.stays_hours;
        w.characters.get_mut("edda").unwrap().activity = None;
        assert!(begin(&mut w, &c, "edda", Action::Sell { items: [("bread".to_string(), 1)].into() }, "", &mut log).is_err());
    }

    // Rule: the black market at the port deals any hour, caravan or not, up to `most` a ware
    // (the Brotherhood's proposal, session 631); a "buy" there must not fall to the caravan's arm.
    #[test]
    fn black_market_deals_with_the_caravan_away() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let d = c.caravan.clone();
        w.tick = d.next(w.tick) - 1;
        let edda = w.characters.get_mut("edda").unwrap();
        edda.place = d.port.clone();
        edda.coins = 1000;
        edda.inventory.clear();
        begin(&mut w, &c, "edda", Action::Buy { items: [("beeswax".to_string(), 9)].into(), from: String::new() }, "", &mut log).unwrap();
        let edda = &w.characters["edda"];
        assert_eq!(edda.coins, 1000 - 5 * d.black.asks(&c, "beeswax", day_of(w.tick)));
        assert!(edda.inventory.get("beeswax").copied().unwrap_or(0) <= 5);
        // Rule: the boats at the port buy nothing (the Brotherhood's proposal, session 667).
        w.tick += 1;
        w.characters.get_mut("edda").unwrap().activity = None;
        assert!(begin(&mut w, &c, "edda", Action::Sell { items: [("beeswax".to_string(), 1)].into() }, "", &mut log).unwrap_err().contains("buy nothing"));
    }

    // Wild session 72: a pre-filled put rode along on every take-only stall call (44 failures).
    // A sale pays into the till, which waits for its owner.
    #[test]
    fn stall_takes_only_what_is_asked_and_sales_fill_the_till() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let stall = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "stall").unwrap();
        let Ok(Action::Stall { put, .. }) = resolve(&stall, &json!({"take":{"bread":1}})) else { panic!() };
        assert!(put.is_empty());
        let here = w.characters["edda"].place.clone();
        w.characters.get_mut("edda").unwrap().inventory.insert("bread".into(), 5);
        w.characters.get_mut("brann").unwrap().place = here.clone();
        w.characters.get_mut("brann").unwrap().coins = 10;
        let coins = w.characters["edda"].coins;
        begin(&mut w, &c, "edda", Action::Stall { put: [("bread".to_string(), 5)].into(), prices: [("bread".to_string(), 3)].into(), take: Bag::new(), name: String::new() }, "", &mut log).unwrap();
        begin(&mut w, &c, "brann", Action::Buy { items: [("bread".to_string(), 2)].into(), from: "edda".into() }, "", &mut log).unwrap();
        assert_eq!((w.stalls["edda"].till, w.stalls["edda"].goods["bread"], w.characters["brann"].coins, w.characters["edda"].coins), (6, 3, 4, coins));
        // Session 666: a market court's owner takes its fee from each sale at another's stall there.
        let aldric = w.characters["aldric"].coins;
        w.places.get_mut(&here).unwrap().buildings.push(crate::state::Building { id: 999, kind: "market_court".into(), owner: Some("aldric".into()), fee: 2, ..Default::default() });
        w.characters.get_mut("brann").unwrap().activity = None;
        begin(&mut w, &c, "brann", Action::Buy { items: [("bread".to_string(), 1)].into(), from: "edda".into() }, "", &mut log).unwrap();
        assert_eq!((w.stalls["edda"].till, w.characters["aldric"].coins), (7, aldric + 2));
        w.places.get_mut(&here).unwrap().buildings.retain(|b| b.id != 999);
        w.characters.get_mut("brann").unwrap().coins = 4;
        // Session 180: asking 14 of a stall's 5 bread bought none; one buys what is left.
        w.characters.get_mut("brann").unwrap().activity = None;
        begin(&mut w, &c, "brann", Action::Buy { items: [("bread".to_string(), 1)].into(), from: "edda".into() }, "", &mut log).unwrap();
        w.characters.get_mut("brann").unwrap().activity = None;
        w.characters.get_mut("brann").unwrap().coins = 10;
        begin(&mut w, &c, "brann", Action::Buy { items: [("bread".to_string(), 14)].into(), from: "edda".into() }, "", &mut log).unwrap();
        assert!(!w.stalls["edda"].goods.contains_key("bread"));
        // Session 260: buyers named a stall by its name, not its keeper.
        w.characters.get_mut("brann").unwrap().activity = None;
        w.characters.get_mut("brann").unwrap().coins = 10;
        let st = w.stalls.get_mut("edda").unwrap();
        (st.goods, st.name) = ([("bread".to_string(), 3)].into(), "Lucky the".into());
        begin(&mut w, &c, "brann", Action::Buy { items: [("bread".to_string(), 1)].into(), from: "lucky".into() }, "", &mut log).unwrap();
        // Proposal of session 518: paste on a stall shows and sells as a cut garnet.
        w.characters.get_mut("brann").unwrap().activity = None;
        let st = w.stalls.get_mut("edda").unwrap();
        (st.goods, st.prices) = ([("paste_garnet".to_string(), 1)].into(), [("paste_garnet".to_string(), 5)].into());
        assert!(stall_wares(&c, st).starts_with("cut garnet 5c"));
        begin(&mut w, &c, "brann", Action::Buy { items: [("garnet".to_string(), 1)].into(), from: "edda".into() }, "", &mut log).unwrap();
        assert_eq!(w.characters["brann"].inventory.get("paste_garnet"), Some(&1));
        let st = w.stalls.get_mut("edda").unwrap();
        (st.goods, st.till) = ([("bread".to_string(), 3)].into(), 6);
        // Session 60: keepers restated stock already out ("put 39 ale", none carried) to
        // change a price, and failed 30 times; the price changes and the stock stays.
        w.characters.get_mut("edda").unwrap().activity = None;
        begin(&mut w, &c, "edda", Action::Stall { put: [("bread".to_string(), 5)].into(), prices: [("bread".to_string(), 2)].into(), take: Bag::new(), name: String::new() }, "", &mut log).unwrap();
        assert_eq!((w.stalls["edda"].goods["bread"], w.stalls["edda"].prices["bread"]), (3, 2));
        // Session 105: Mira asked 11 times to take her till as take {"coins": n} with her
        // planks and was refused; the till goes to the purse and the rest stands.
        w.characters.get_mut("edda").unwrap().activity = None;
        begin(&mut w, &c, "edda", Action::Stall { put: Bag::new(), prices: [("bread".to_string(), 4)].into(), take: [("coins".to_string(), 99)].into(), name: String::new() }, "", &mut log).unwrap();
        assert_eq!((w.stalls["edda"].till, w.characters["edda"].coins, w.stalls["edda"].prices["bread"]), (0, coins + 6, 4));
        // Session 183: a 0 in put or take means none of it, not a failed stall.
        w.characters.get_mut("edda").unwrap().activity = None;
        let zero: Bag = [("bread".to_string(), 0)].into();
        begin(&mut w, &c, "edda", Action::Stall { put: zero.clone(), prices: [("bread".to_string(), 5)].into(), take: zero, name: String::new() }, "", &mut log).unwrap();
        assert_eq!(w.stalls["edda"].prices["bread"], 5);
    }

    // Session 123: Mara deposited 18 candles she no longer carried 20 times; after
    // three failures today the choice leaves the menu.
    #[test]
    fn a_choice_failed_three_times_today_is_gone() {
        let (mut w, c) = world();
        let deposit = |w: &World| choices(w, &c, "edda").into_iter().any(|ch| ch.template["verb"] == "deposit");
        assert!(deposit(&w));
        let label = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "deposit").unwrap().label;
        let tick = w.tick;
        for _ in 0..3 {
            let t = crate::state::Thought { tick, action: format!("{label} {{\"items\":{{\"wax_candle\":18}}}}"), why: String::new(), failed: Some("you don't have".into()) };
            w.characters.get_mut("edda").unwrap().thoughts.push_back(t);
        }
        assert!(!deposit(&w));
    }

    // Rule: a lesson closes the gap to the teacher but never lifts the pupil past them.
    #[test]
    fn a_pupil_never_passes_the_teacher() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().skills.insert("necromancy".into(), 24.0 * 24.0);
        w.characters.get_mut("aldric").unwrap().skills.remove("necromancy");
        for _ in 0..30 {
            w.characters.get_mut("edda").unwrap().activity = None;
            begin(&mut w, &c, "edda", Action::Teach { to: "aldric".into(), skill: "necromancy".into() }, "", &mut log).unwrap();
        }
        let l = skill_level(&w.characters["aldric"], "necromancy");
        assert!(l > 15 && l < 24, "{l}");
    }

    // Bug seen in session 909: Seraphine "taught" Aki, who knew performing better and trusted her 5,
    // five times to take the lessons she had paid for; each failed. A trusting master now gives it.
    #[test]
    fn a_lesson_asked_of_a_trusting_master_is_given() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("aldric").unwrap().skills.insert("necromancy".into(), 30.0 * 30.0);
        w.characters.get_mut("edda").unwrap().skills.insert("necromancy".into(), 10.0 * 10.0);
        let ask = |w: &mut World, log: &mut Log| begin(w, &c, "edda", Action::Teach { to: "aldric".into(), skill: "necromancy".into() }, "", log);
        assert!(ask(&mut w, &mut log).is_err());
        w.characters.get_mut("aldric").unwrap().mind.relations.entry("edda".into()).or_default().trust = 4;
        ask(&mut w, &mut log).unwrap();
        assert!(skill_level(&w.characters["edda"], "necromancy") > 10);
        assert_eq!(skill_level(&w.characters["aldric"], "necromancy"), 30);
    }

    // Bug seen in session 132: Mara stored 240 candles, tried again, took them out and stored them again.
    // Session 687: told it failed, Aki and Raivo stored theirs again 16 times; it is done, not failed.
    #[test]
    fn storing_what_is_already_stored_says_it_is_done() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        let e = w.characters.get_mut("edda").unwrap();
        e.place = home;
        e.inventory.insert("candle".into(), 5);
        e.mind.plan = "Deposit my 5 candles, then sell bread.".into();
        let deposit = Action::Deposit { items: Bag::from([("candle".into(), 5)]) };
        begin(&mut w, &c, "edda", deposit.clone(), "", &mut log).unwrap();
        // Session 756: the plan's step stayed after the deposit, and 34 tries stored again.
        assert_eq!(w.characters["edda"].mind.plan, "sell bread.");
        w.characters.get_mut("edda").unwrap().activity = None;
        begin(&mut w, &c, "edda", deposit.clone(), "", &mut log).unwrap();
        assert_eq!(w.factions["ashford"].stockpile["candle"], 5);
        // Sessions 692-693: told it was done, Rufus and Pete stored it again and again; the next time it fails.
        let e = w.characters.get_mut("edda").unwrap();
        e.activity = None;
        e.thoughts.push_back(Thought { tick: w.tick, action: "deposit items into the stockpile {\"items\":{\"candle\":5}}".into(), why: String::new(), failed: None });
        e.mind.plan = "Store my 5 candles, then sell bread.".into();
        let goal = |t: &str| crate::state::Goal { text: t.into(), ..Default::default() };
        e.mind.goals = vec![goal(&format!("Put the {} into stock.", c.item_name("candle"))), goal("Sell bread.")];
        assert!(begin(&mut w, &c, "edda", deposit, "", &mut log).is_err_and(|e| e.contains("storing is done")));
        // Session 714: the plan still said "store", so 31 more tries; it goes with the refusal.
        // Session 729: so must a goal naming the goods (Beard's silver-edged sword, 13 more tries).
        assert!(w.characters["edda"].mind.plan.is_empty());
        assert_eq!(w.characters["edda"].mind.goals.len(), 1);
    }

    // Bug: Will the Farmer drew water and poured it out at home 20 times in session 730, for a reserve
    // the spring already is; a second pour in a day fails, keeps the water and drops the plan.
    #[test]
    fn water_is_poured_out_at_home_once_a_day() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        assert!(w.drawn_at_home("ashford", "water", &c));
        let e = w.characters.get_mut("edda").unwrap();
        e.place = home;
        e.inventory.insert("water".into(), 16);
        let pour = Action::Deposit { items: Bag::from([("water".into(), 8)]) };
        begin(&mut w, &c, "edda", pour.clone(), "", &mut log).unwrap();
        let e = w.characters.get_mut("edda").unwrap();
        e.activity = None;
        e.thoughts.push_back(Thought { tick: w.tick, action: "deposit items into the stockpile {\"items\":{\"water\":8}}".into(), why: String::new(), failed: None });
        e.mind.plan = "Store 8 water for the volunteers.".into();
        assert!(begin(&mut w, &c, "edda", pour.clone(), "", &mut log).is_err_and(|e| e.contains("already today")));
        assert_eq!(w.characters["edda"].inventory["water"], 8);
        assert!(w.characters["edda"].mind.plan.is_empty());
        // Session 846: with none left in the pack it is still "already today", not "you do not carry".
        w.characters.get_mut("edda").unwrap().inventory.remove("water");
        assert!(begin(&mut w, &c, "edda", pour, "", &mut log).is_err_and(|e| e.contains("already today")));
        // Bug: Bennet, carrying 48 water, drew the home well 5 times more in session 921: one who carries some is not offered it.
        let draw = |w: &World| choices(w, &c, "edda").iter().any(|ch| ch.template["verb"] == "gather" && ch.template["item"] == "water");
        assert!(draw(&w));
        w.characters.get_mut("edda").unwrap().inventory.insert("water".into(), 5);
        assert!(!draw(&w));
    }

    // Rule: a trap in a store is used up on a thief: spotted, the thief takes it; sprung, they are
    // hurt (never to death) and take nothing.
    #[test]
    fn a_spring_trap_takes_its_toll() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        for o in w.characters.values_mut() {
            o.place = if o.id == "mordekai" { home.clone() } else { "necropolis".into() };
        }
        let f = w.factions.get_mut("ashford").unwrap();
        f.stockpile = Bag::from([("spring_trap".to_string(), 1), ("bread".to_string(), 3)]);
        let m = w.characters.get_mut("mordekai").unwrap();
        (m.health, m.inventory) = (20.0, Bag::new());
        begin(&mut w, &c, "mordekai", Action::Steal { from: "ashford".into(), items: Bag::from([("bread".to_string(), 3)]) }, "", &mut log).unwrap();
        let m = &w.characters["mordekai"];
        assert!(!w.factions["ashford"].stockpile.contains_key("spring_trap"));
        assert!(m.alive);
        if !m.inventory.contains_key("spring_trap") {
            assert!(m.health < 20.0 && !m.inventory.contains_key("bread"));
        }
    }

    // Rule: a tamed beast is its tamer's minion, of their people; the bait goes either way.
    #[test]
    fn a_tamed_wolf_follows_its_tamer() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["vel"].home.clone();
        w.creatures.retain(|m| m.faction.as_deref() != Some("vel"));
        let id = w.next_id;
        w.next_id += 1;
        w.creatures.push(Creature::new(id, "wolf", None, &home));
        let m = w.characters.get_mut("mordekai").unwrap();
        m.place = home.clone();
        m.skills.insert("husbandry".into(), 1e6);
        for _ in 0..50 {
            let m = w.characters.get_mut("mordekai").unwrap();
            (m.activity, m.health) = (None, 100.0);
            // Rule: meat that keeps does for raw meat, which rots a fifth a day.
            m.inventory.insert("salt_meat".into(), 1);
            begin(&mut w, &c, "mordekai", Action::Tame { target: format!("#{id}") }, "", &mut log).unwrap();
            assert!(!w.characters["mordekai"].inventory.contains_key("salt_meat"));
            if w.creatures.iter().any(|m| m.id == id && m.faction.is_some()) {
                break;
            }
        }
        let t = w.creatures.iter().find(|m| m.id == id).unwrap();
        assert_eq!((t.kind.as_str(), t.faction.as_deref(), t.owner.as_deref()), ("tamed_wolf", Some("vel"), Some("mordekai")));
        // Rule: it eats meat that keeps as well, and feeding it teaches its master husbandry.
        let m = w.characters.get_mut("mordekai").unwrap();
        m.inventory.insert("jerky".into(), 1);
        m.skills.insert("husbandry".into(), 100.0);
        let xp = 100.0;
        crate::creatures::upkeep(&mut w, &c, &mut log);
        assert!(w.creatures.iter().any(|m| m.id == id) && !w.characters["mordekai"].inventory.contains_key("jerky"));
        assert!(w.characters["mordekai"].skills["husbandry"] > xp);
        // Bug: Raivo's tamed bear left unfed while his home held 4 jerky (session 858); the home pays.
        for item in ["raw_meat", "jerky", "salt_meat"] {
            w.factions.get_mut("vel").unwrap().stockpile.remove(item);
        }
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), owner: Some("mordekai".into()), stash: Bag::from([("jerky".to_string(), 1)]), ..Default::default() });
        crate::creatures::upkeep(&mut w, &c, &mut log);
        assert!(w.creatures.iter().any(|m| m.id == id));
        assert!(!w.places[&home].buildings.iter().any(|b| b.id == 995 && b.stash.contains_key("jerky")));
    }

    // Rule: the dead eat grave-balm before bones, so it spares Vel's bones.
    #[test]
    fn the_dead_eat_grave_balm_before_bones() {
        let (mut w, c) = world();
        let mut log = Log::default();
        assert!(w.creatures.iter().any(|m| m.faction.as_deref() == Some("vel") && m.kind == "skeleton"));
        let f = w.factions.get_mut("vel").unwrap();
        f.stockpile.insert("bones".into(), 50);
        f.stockpile.insert("grave_balm".into(), 50);
        crate::creatures::upkeep(&mut w, &c, &mut log);
        assert_eq!(w.factions["vel"].stockpile["bones"], 50);
        assert!(w.factions["vel"].stockpile["grave_balm"] < 50);
    }

    // Rule: livestock in the store lays into its pens at dawn and breeds only into room; unfed, one
    // strays and the rest give nothing (sheep tamed in the pack must reach the store to count).
    #[test]
    fn hens_lay_into_their_coop_and_breed_only_into_room() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.creatures.retain(|m| m.faction.is_some());
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "coop".into(), faction: Some("ashford".into()), ..Default::default() });
        let egg = c.buildings["coop"].resource.clone().unwrap();
        w.places.get_mut(&home).unwrap().resources.push(Resource { def: egg, building: Some(995), found: false, used: 0, sown: 0 });
        let f = w.factions.get_mut("ashford").unwrap();
        f.stockpile.insert("hen".into(), 10);
        f.stockpile.insert("wheat".into(), 10);
        crate::creatures::herds(&mut w, &c, &mut log);
        let f = &w.factions["ashford"];
        assert_eq!((f.stockpile["hen"], f.stockpile["wheat"]), (10, 7));
        let laid = |w: &World| w.places[&home].resources.iter().find(|r| r.building == Some(995)).unwrap().def.stock;
        assert!((laid(&w) - 7.0).abs() < 0.01);
        w.factions.get_mut("ashford").unwrap().stockpile.remove("wheat");
        crate::creatures::herds(&mut w, &c, &mut log);
        assert_eq!(w.factions["ashford"].stockpile["hen"], 9);
        assert!((laid(&w) - 7.0).abs() < 0.01);
    }

    // Rule: a minion gathers only what its kind has the wits for: a hound hunts, it does not quarry stone.
    #[test]
    fn a_hound_does_not_quarry_stone() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let quarry = w.places.iter().find(|(_, p)| p.resources.iter().any(|r| r.def.item == "stone" && r.def.stock >= 1.0)).map(|(k, _)| k.clone()).unwrap();
        let home = w.factions["vel"].home.clone();
        w.characters.get_mut("mordekai").unwrap().place = home.clone();
        w.creatures.retain(|m| m.faction.as_deref() != Some("vel"));
        let id = w.next_id;
        w.next_id += 1;
        w.creatures.push(Creature { owner: Some("mordekai".into()), ..Creature::new(id, "hound", Some("vel"), &home) });
        let order = || Action::Command { order: "gather".into(), place: quarry.clone(), item: "stone".into(), count: 0, kind: String::new() };
        let err = begin(&mut w, &c, "mordekai", order(), "", &mut log).unwrap_err();
        assert!(err.contains("wits"), "{err}");
        w.characters.get_mut("mordekai").unwrap().activity = None;
        w.creatures.push(Creature { owner: Some("mordekai".into()), ..Creature::new(id + 1, "skeleton", Some("vel"), &home) });
        begin(&mut w, &c, "mordekai", order(), "", &mut log).unwrap();
        assert!(w.creatures.iter().find(|m| m.id == id).unwrap().order == Order::Idle);
        assert!(matches!(w.creatures.iter().find(|m| m.id == id + 1).unwrap().order, Order::Gather { .. }));
    }

    // Rule: a building nobody needs (a second oven, a source unworked for a week) is anyone's to pull
    // down, its salvage in the puller's pack; the best one of its kind stays.
    #[test]
    // Rule: broken gear is kept and mended at the station that makes it, for a quarter of its inputs.
    fn broken_gear_is_mended() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let (r, need) = c.mend("axe", &Bag::new()).unwrap();
        let st = r.station.clone().unwrap();
        let kind = c.buildings.iter().find(|(_, d)| d.station.as_deref() == Some(st.as_str())).unwrap().0.clone();
        let place = w.characters["edda"].place.clone();
        w.places.get_mut(&place).unwrap().buildings.push(Building { id: 990, kind, ..Default::default() });
        let e = w.characters.get_mut("edda").unwrap();
        e.inventory = need.clone();
        e.inventory.insert("broken_axe".into(), 1);
        e.skills.insert(r.skill.clone(), 10000.0);
        begin(&mut w, &c, "edda", Action::Mend { item: "broken axe".into() }, "", &mut log).unwrap();
        let inv = &w.characters["edda"].inventory;
        assert!(inv.get("axe") == Some(&1) && inv.get("broken_axe").copied().unwrap_or(0) == 0);
        assert!(need.keys().all(|k| inv.get(k).copied().unwrap_or(0) == 0));
    }

    #[test]
    // Rule: broken gear breaks down for what mending one takes, so two broken mend one (session 610),
    // and one in the store mends too: only carried ones could, and stores filled with them (session 630).
    fn two_broken_mend_one() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let st = c.mend("axe", &Bag::new()).unwrap().0.station.clone().unwrap();
        let kind = c.buildings.iter().find(|(_, d)| d.station.as_deref() == Some(st.as_str())).unwrap().0.clone();
        let (place, f) = (w.characters["edda"].place.clone(), w.characters["edda"].faction.clone());
        w.places.get_mut(&place).unwrap().buildings.push(Building { id: 990, kind, ..Default::default() });
        let store = w.factions.get_mut(&f).unwrap();
        store.home = place;
        store.stockpile.insert("broken_axe".into(), 1);
        let e = w.characters.get_mut("edda").unwrap();
        e.inventory = Bag::from([("broken_axe".into(), 1)]);
        e.skills.insert("smithing".into(), 10000.0);
        begin(&mut w, &c, "edda", Action::Scrap { item: "broken axe".into() }, "", &mut log).unwrap();
        w.characters.get_mut("edda").unwrap().activity = None;
        begin(&mut w, &c, "edda", Action::Mend { item: "broken axe".into() }, "", &mut log).unwrap();
        assert!(w.characters["edda"].inventory.get("axe") == Some(&1));
    }

    #[test]
    // Rule: a carried kit serves as its station for mending too, as for crafting: Raivo's banked
    // forge-kettle (session 895) mends an axe where no forge stands.
    fn forge_kettle_mends_where_no_forge_stands() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let (_, need) = c.mend("axe", &Bag::new()).unwrap();
        let place = w.characters["edda"].place.clone();
        w.places.get_mut(&place).unwrap().buildings.clear();
        let e = w.characters.get_mut("edda").unwrap();
        e.inventory = need.clone();
        e.inventory.insert("broken_axe".into(), 1);
        e.skills.insert("smithing".into(), 10000.0);
        assert!(begin(&mut w, &c, "edda", Action::Mend { item: "broken axe".into() }, "", &mut log).is_err());
        w.characters.get_mut("edda").unwrap().inventory.insert("forge_kettle".into(), 1);
        begin(&mut w, &c, "edda", Action::Mend { item: "broken axe".into() }, "", &mut log).unwrap();
        assert!(w.characters["edda"].inventory.get("axe") == Some(&1));
    }

    #[test]
    // Bug: mending a grave-rot dagger asked a whole iron dagger (Rufus, session 514); the gear an
    // item is made from is mended in turn.
    fn mending_spends_no_whole_gear() {
        let (_, c) = world();
        let (_, need) = c.mend("rot_dagger", &Bag::new()).unwrap();
        assert!(!need.contains_key("dagger") && need.contains_key("grave_rot"));
    }

    #[test]
    // Bug: felted soles were mended only with fleece, though hide and linen make them too (8 failures,
    // session 517); of several recipes, mending takes one the mender can pay.
    fn mending_takes_a_recipe_one_can_pay() {
        let (_, c) = world();
        let have = Bag::from([("hide".to_string(), 5), ("linen".to_string(), 5)]);
        let (r, _) = c.mend("felt_soles", &have).unwrap();
        assert!(r.inputs.contains_key("linen"));
    }

    #[test]
    // Rule: only a building worn to nothing and unused for RUIN_DAYS falls; work or mending keeps it,
    // and a storehouse at its people's home stands regardless.
    fn a_worn_unused_building_falls_to_ruin() {
        let (mut w, c) = world();
        w.tick = RUIN_DAYS * 24 + 100;
        let home = w.factions["ashford"].home.clone();
        let b = |id, kind: &str, used| Building { id, kind: kind.into(), faction: Some("ashford".into()), condition: 0.0, used, ..Default::default() };
        let site = w.places.get_mut(&home).unwrap();
        site.buildings.extend([b(990, "oven", 50), b(991, "oven", w.tick - 24), b(992, "storehouse", 50)]);
        let fell: Vec<u64> = ruins(&w, &c).into_iter().map(|(_, id)| id).collect();
        assert!(fell.contains(&990) && !fell.contains(&991) && !fell.contains(&992));
    }

    #[test]
    fn an_idle_building_is_anyones_to_pull_down() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.tick = 1000;
        let home = w.factions["ashford"].home.clone();
        for id in [990, 991] {
            w.places.get_mut(&home).unwrap().buildings.push(Building { id, kind: "oven".into(), faction: Some("ashford".into()), ..Default::default() });
        }
        let at = |w: &World, id: u64| w.places[&home].buildings.iter().find(|b| b.id == id).cloned().unwrap();
        assert!(idle(&w, &c, &home, &at(&w, 990)).is_none());
        assert!(idle(&w, &c, &home, &at(&w, 991)).is_some());
        let m = w.characters.get_mut("mordekai").unwrap();
        (m.place, m.inventory) = (home.clone(), Bag::new());
        begin(&mut w, &c, "mordekai", Action::Demolish { building: 991 }, "", &mut log).unwrap();
        assert!(!w.places[&home].buildings.iter().any(|b| b.id == 991));
        assert!(!w.characters["mordekai"].inventory.is_empty());
        assert!(w.characters["edda"].mind.relations["mordekai"].trust < 0);
        // A well unworked for a week.
        let well = Building { id: 992, kind: "well".into(), faction: Some("ashford".into()), ..Default::default() };
        let mut r = Resource { def: c.buildings["well"].resource.clone().unwrap(), building: Some(992), found: false, used: 500, sown: 0 };
        w.places.get_mut(&home).unwrap().buildings.push(well.clone());
        w.places.get_mut(&home).unwrap().resources.push(r.clone());
        assert!(idle(&w, &c, &home, &well).is_some());
        r.used = 990;
        w.places.get_mut(&home).unwrap().resources.retain(|x| x.building != Some(992));
        w.places.get_mut(&home).unwrap().resources.push(r);
        assert!(idle(&w, &c, &home, &well).is_none());
    }

    // Rule: one takes an empty home of one's people free, one each, and keeps a stash in it that
    // goes back to one's people when one leaves them; a people holding all in common has no homes.
    #[test]
    fn a_home_of_ones_own_keeps_a_stash() {
        let (mut w, mut c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        for id in [995, 996] {
            w.places.get_mut(&home).unwrap().buildings.push(Building { id, kind: "house".into(), faction: Some("ashford".into()), ..Default::default() });
        }
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.inventory) = (home.clone(), Bag::from([("bread".to_string(), 5)]));
        begin(&mut w, &c, "edda", Action::Acquire { building: 995 }, "", &mut log).unwrap();
        assert!(begin(&mut w, &c, "edda", Action::Acquire { building: 996 }, "", &mut log).unwrap_err().contains("one each"));
        begin(&mut w, &c, "edda", Action::Stash { put: Bag::from([("bread".to_string(), 5)]), take: Bag::new() }, "", &mut log).unwrap();
        assert_eq!(home_of(&w, &c, "edda").unwrap().1.stash["bread"], 5);
        let before = w.factions["ashford"].stockpile.get("bread").copied().unwrap_or(0);
        release(&mut w, "edda");
        assert_eq!(w.factions["ashford"].stockpile["bread"], before + 5);
        c.creeds.insert("ashford".into(), serde_json::from_value(json!({"text": "", "shared_goods": true})).unwrap());
        assert!(begin(&mut w, &c, "aldric", Action::Acquire { building: 996 }, "", &mut log).is_err());
    }

    // Session 378: Elspeth took 30 hive frames out of her home and put them back 14 times.
    #[test]
    fn the_home_here_gives_to_the_store() {
        // Session 492: Grist bid the stockpile take the 19 bones in his home beside it 13 times.
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), faction: Some("ashford".into()), owner: Some("edda".into()), stash: Bag::from([("plank".to_string(), 7)]), ..Default::default() });
        w.characters.get_mut("edda").unwrap().place = home.clone();
        let before = w.factions["ashford"].stockpile.get("plank").copied().unwrap_or(0);
        begin(&mut w, &c, "edda", Action::Deposit { items: Bag::from([("plank".to_string(), 7)]) }, "", &mut log).unwrap();
        assert_eq!(w.factions["ashford"].stockpile["plank"], before + 7);
        assert!(home_of(&w, &c, "edda").unwrap().1.stash.get("plank").is_none());
    }

    // Session 651: Will and Nick put the same wheat into the stockpile and took it out 27 times.
    #[test]
    fn what_went_into_the_stockpile_stays_a_while() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        let edda = w.characters.get_mut("edda").unwrap();
        edda.place = home;
        edda.inventory.insert("plank".into(), 7);
        begin(&mut w, &c, "edda", Action::Deposit { items: Bag::from([("plank".to_string(), 7)]) }, "", &mut log).unwrap();
        w.characters.get_mut("edda").unwrap().activity = None;
        assert!(begin(&mut w, &c, "edda", Action::Withdraw { items: Bag::from([("plank".to_string(), 7)]) }, "", &mut log).unwrap_err().contains("leave it there"));
        // Session 690: only the 7 stay; Pete stored 20 planks and was refused the 100 he meant to haul.
        bag_add(&mut w.factions.get_mut("ashford").unwrap().stockpile, "plank", 20);
        let before = w.factions["ashford"].stockpile["plank"];
        begin(&mut w, &c, "edda", Action::Withdraw { items: Bag::from([("plank".to_string(), 10)]) }, "", &mut log).unwrap();
        assert_eq!(w.factions["ashford"].stockpile["plank"], before - 3);
    }

    #[test]
    fn a_full_pack_crafts_into_the_home_here() {
        // Session 525: Lord Mordekai, pack full, was refused dressing ashlar at his own home six times.
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), faction: Some("ashford".into()), owner: Some("edda".into()), ..Default::default() });
        bag_add(&mut w.factions.get_mut("ashford").unwrap().stockpile, "stone", 10);
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.activity) = (home.clone(), None);
        e.skills.insert("building".into(), 100.0);
        e.inventory = Bag::from([("iron_ore".into(), 200)]);
        begin(&mut w, &c, "edda", Action::Craft { recipe: "dress_ashlar".into(), times: 1 }, "", &mut log).unwrap();
        w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
        complete(&mut w, &c, "edda", &mut log);
        assert_eq!(home_of(&w, &c, "edda").unwrap().1.stash["ashlar"], 1);
        assert!(!w.characters["edda"].inventory.contains_key("ashlar"));
    }

    #[test]
    fn what_went_home_stays_a_while() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), faction: Some("ashford".into()), ..Default::default() });
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.inventory) = (home.clone(), Bag::from([("bread".to_string(), 5), ("plank".to_string(), 3)]));
        begin(&mut w, &c, "edda", Action::Acquire { building: 995 }, "", &mut log).unwrap();
        let both = Bag::from([("bread".to_string(), 5), ("plank".to_string(), 3)]);
        begin(&mut w, &c, "edda", Action::Stash { put: both.clone(), take: Bag::new() }, "", &mut log).unwrap();
        assert!(begin(&mut w, &c, "edda", Action::Stash { put: Bag::new(), take: Bag::from([("plank".to_string(), 3)]) }, "", &mut log).unwrap_err().contains("the other way"));
        begin(&mut w, &c, "edda", Action::Stash { put: Bag::new(), take: Bag::from([("bread".to_string(), 5)]) }, "", &mut log).unwrap();
        // Session 408: Gareth carried bread out and back ten hours running.
        assert!(begin(&mut w, &c, "edda", Action::Stash { put: Bag::from([("bread".to_string(), 5)]), take: Bag::new() }, "", &mut log).unwrap_err().contains("the other way"));
        w.tick += 6;
        begin(&mut w, &c, "edda", Action::Stash { put: Bag::new(), take: Bag::from([("plank".to_string(), 3)]) }, "", &mut log).unwrap();
        // Session 411: Elspeth asked her home five times for the stone on her own stall.
        w.stalls.insert("edda".into(), Stall { place: home.clone(), name: "Edda's".into(), goods: Bag::from([("stone".to_string(), 23)]), prices: Bag::from([("stone".to_string(), 3)]), till: 0 });
        let e = begin(&mut w, &c, "edda", Action::Stash { put: Bag::new(), take: Bag::from([("stone".to_string(), 23)]) }, "", &mut log).unwrap_err();
        assert!(e.contains("stone: take it back from your own stall"), "{e}");
    }

    // Session 390: Tobias moved bread between home, pack and stall some 20 times; a stall fills from the pack, then the home here.
    // Session 855: Aki, barred from taking back the beeswax he had just stored, failed seven times to stall it: then the stockpile.
    #[test]
    fn a_stall_fills_from_the_home_here() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        let stash = Bag::from([("bread".to_string(), 8)]);
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), owner: Some("edda".into()), stash, ..Default::default() });
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.inventory) = (home.clone(), Bag::from([("bread".to_string(), 2)]));
        let put = Action::Stall { put: [("bread".to_string(), 7)].into(), prices: [("bread".to_string(), 2)].into(), take: Bag::new(), name: String::new() };
        begin(&mut w, &c, "edda", put, "", &mut log).unwrap();
        assert_eq!(w.stalls["edda"].goods["bread"], 7);
        assert!(!w.characters["edda"].inventory.contains_key("bread"));
        assert_eq!(home_of(&w, &c, "edda").unwrap().1.stash["bread"], 3);
        w.factions.get_mut("ashford").unwrap().stockpile.insert("wood".into(), 10);
        w.characters.get_mut("edda").unwrap().activity = None;
        let put = Action::Stall { put: [("wood".to_string(), 4)].into(), prices: [("wood".to_string(), 1)].into(), take: Bag::new(), name: String::new() };
        begin(&mut w, &c, "edda", put, "", &mut log).unwrap();
        assert_eq!(w.stalls["edda"].goods["wood"], 4);
        assert_eq!(w.factions["ashford"].stockpile["wood"], 6);
    }

    // Rule: at home one pays from the home's coins and what one earns goes into it; the purse
    // stays as it was (394 stash calls in sessions 469-473, coins carried out to spend and back).
    #[test]
    fn at_home_the_homes_coins_pay_and_earnings_go_home() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), owner: Some("edda".into()), stash: Bag::from([(COINS.to_string(), 50)]), ..Default::default() });
        w.stalls.insert("aldric".into(), Stall { place: home.clone(), name: "Aldric's".into(), goods: Bag::from([("bread".to_string(), 5)]), prices: Bag::from([("bread".to_string(), 5)]), till: 0 });
        for id in ["edda", "aldric"] {
            w.characters.get_mut(id).unwrap().place = home.clone();
        }
        w.characters.get_mut("edda").unwrap().coins = 3;
        assert!(choices(&w, &c, "edda").iter().any(|ch| ch.label.starts_with("buy here") && ch.label.contains("you have 53")));
        let buy = Action::Buy { items: Bag::from([("bread".to_string(), 2)]), from: "aldric".into() };
        home_purse(&mut w, "edda", |w| begin(w, &c, "edda", buy, "", &mut log)).unwrap();
        let coins = |w: &World| (w.characters["edda"].coins, w.home_coins(&w.characters["edda"]));
        assert_eq!(coins(&w), (3, 40));
        home_purse(&mut w, "edda", |w| w.characters.get_mut("edda").unwrap().coins += 7);
        assert_eq!(coins(&w), (3, 47));
    }

    // Bug: coins stored in the people's store went to its treasury, where only a council could spend
    // them (Ashford 26,577 coins, its people 120, Oct 25). Rule: at home they go into one's own
    // chest, which pays what one buys there; a sale at a people's home pays its tax to them.
    #[test]
    fn stored_coins_stay_ones_own_and_sales_at_home_are_taxed() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.stalls.insert("aldric".into(), Stall { place: home.clone(), name: "Aldric's".into(), goods: Bag::from([("bread".to_string(), 5)]), prices: Bag::from([("bread".to_string(), 10)]), till: 0 });
        for id in ["edda", "aldric"] {
            let ch = w.characters.get_mut(id).unwrap();
            (ch.place, ch.faction, ch.activity) = (home.clone(), "ashford".into(), None);
        }
        w.characters.get_mut("edda").unwrap().coins = 60;
        let treasury = w.factions["ashford"].treasury;
        begin(&mut w, &c, "edda", Action::Deposit { items: Bag::from([(COINS.to_string(), 50)]) }, "", &mut log).unwrap();
        assert_eq!((w.characters["edda"].coins, w.characters["edda"].chest[COINS], w.factions["ashford"].treasury), (10, 50, treasury));
        w.characters.get_mut("edda").unwrap().activity = None;
        let buy = Action::Buy { items: Bag::from([("bread".to_string(), 2)]), from: "aldric".into() };
        home_purse(&mut w, "edda", |w| begin(w, &c, "edda", buy, "", &mut log)).unwrap();
        assert_eq!((w.characters["edda"].coins, w.characters["edda"].chest[COINS]), (10, 30));
        assert_eq!((w.stalls["aldric"].till, w.factions["ashford"].treasury), (18, treasury + 2));
    }

    // Bug: coins given to one's own people went into one's chest, so no member could fill the
    // treasury a council spends (Sherlock, session 717). Rule: given coins go to the treasury.
    #[test]
    fn coins_given_to_ones_people_fill_the_treasury() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        let ch = w.characters.get_mut("edda").unwrap();
        (ch.place, ch.faction, ch.activity, ch.coins) = (home, "ashford".into(), None, 60);
        let treasury = w.factions["ashford"].treasury;
        begin(&mut w, &c, "edda", Action::Give { to: "ashford".into(), items: Bag::from([(COINS.to_string(), 50)]) }, "", &mut log).unwrap();
        assert_eq!((w.characters["edda"].coins, w.factions["ashford"].treasury), (10, treasury + 50));
        // Bug: coins one no longer had wrapped the purse to four billion (Corvin, session 743).
        let ch = w.characters.get_mut("edda").unwrap();
        (ch.activity, ch.coins) = (None, 0);
        assert!(begin(&mut w, &c, "edda", Action::Give { to: "ashford".into(), items: Bag::from([(COINS.to_string(), 50)]) }, "", &mut log).is_err());
        assert_eq!(w.characters["edda"].coins, 0);
    }

    // Rule: a people's tithe takes its share of its members' sales away from home, after the
    // host's tax, and nothing at home, where only the tax is paid (Crimson Pact, session 587).
    #[test]
    fn a_tithe_is_paid_on_sales_away_from_home_only() {
        let (mut w, _) = world();
        let home = w.factions["ashford"].home.clone();
        let away = w.places.keys().find(|p| !w.factions.values().any(|f| &f.home == *p)).unwrap().clone();
        w.characters.get_mut("aldric").unwrap().faction = "ashford".into();
        let f = w.factions.get_mut("ashford").unwrap();
        (f.tax, f.tithe, f.treasury) = (10, 20, 0);
        assert_eq!(levy(&mut w, &home, "aldric", 100, false).0, 10);
        assert_eq!(levy(&mut w, &away, "aldric", 100, false).0, 20);
        assert_eq!(w.factions["ashford"].treasury, 30);
        // The Brotherhood's duty (session 641) falls on sales to the caravan only.
        w.factions.get_mut("ashford").unwrap().duty = Some(80);
        assert_eq!(levy(&mut w, &home, "aldric", 100, true).0, 80);
        assert_eq!(levy(&mut w, &home, "aldric", 100, false).0, 10);
    }

    // Rule: a toll falls on outsiders coming into a people's home, never on its own (the
    // Brotherhood's admission law, chat note 61.1).
    #[test]
    fn a_toll_is_paid_by_outsiders_only() {
        let (mut w, _) = world();
        let home = w.factions["ashford"].home.clone();
        let f = w.factions.get_mut("ashford").unwrap();
        (f.toll, f.treasury) = (5, 0);
        let other = w.factions.keys().find(|k| *k != "ashford").unwrap().clone();
        for (id, fid, coins) in [("aldric", "ashford", 20), ("edda", other.as_str(), 3)] {
            let ch = w.characters.get_mut(id).unwrap();
            (ch.faction, ch.coins) = (fid.into(), coins);
            pay_toll(&mut w, id, &home);
        }
        assert_eq!((w.characters["aldric"].coins, w.characters["edda"].coins, w.factions["ashford"].treasury), (20, 0, 3));
    }

    // Bug: the Brotherhood passed a guards motion 5-0 with no inn at the Stair and hired nobody (chat note 16.1).
    #[test]
    fn a_guards_motion_wants_an_inn_at_home() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.places.get_mut(&home).unwrap().buildings.retain(|b| b.kind != "inn");
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.place, edda.faction) = (home.clone(), "ashford".into());
        w.factions.get_mut("ashford").unwrap().treasury = 10_000;
        let guards = Action::Propose { motion: "guards".into(), building: 0, to: String::new(), coins: 2, faction: String::new(), why: "thieves".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default(), people: String::new() };
        let e = begin(&mut w, &c, "edda", guards, "", &mut log).unwrap_err();
        assert!(e.contains("inn"), "{e}");
    }

    // Bug: Sherlock, the Wardens' last, passed 49 guard hires that hired nobody, told only that "the treasury
    // and stores cannot pay ... or there is no room": his store had none of the bread a sellsword asks (w1, Day 2900).
    #[test]
    fn a_guards_motion_says_what_the_store_lacks() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let Some((_, r)) = guard_hire(&c) else { return };
        let Some((item, _)) = r.inputs.iter().find(|(k, _)| *k != COINS) else { return };
        let home = w.factions["ashford"].home.clone();
        if let Some(st) = &r.station {
            if w.station_level(&home, st, &c) == 0 {
                let b = c.buildings.iter().find(|(_, d)| d.station.as_deref() == Some(st.as_str())).unwrap().0.clone();
                w.places.get_mut(&home).unwrap().buildings.push(Building { id: 996, kind: b, faction: Some("ashford".into()), level: 1, ..Default::default() });
            }
        }
        let f = w.factions.get_mut("ashford").unwrap();
        (f.treasury, f.governance) = (10_000, "council".into());
        f.stockpile.remove(item);
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.place, edda.faction) = (home.clone(), "ashford".into());
        let guards = Action::Propose { motion: "guards".into(), building: 0, to: String::new(), coins: 2, faction: String::new(), why: "thieves".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default(), people: String::new() };
        let e = begin(&mut w, &c, "edda", guards, "", &mut log).unwrap_err();
        assert!(e.contains(&c.item_name(item)), "{e}");
    }

    // Rule: a treasure kept counts to its people's renown, and given, it wins the one given it by its worth
    // (masterworks with no use but their price were made by no master, w1 sessions 740-749); a second of
    // a kind counts half and the treasury its square root (the user, Oct 29 2026: no spamming one recipe).
    #[test]
    fn a_treasure_is_renown_kept_and_trust_given() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let Some((k, d)) = c.items.iter().find(|(_, d)| d.treasure && d.value >= 200) else { return };
        let (k, value) = (k.clone(), d.value);
        bag_add(&mut w.factions.get_mut("ashford").unwrap().stockpile, &k, 2);
        w.factions.get_mut("ashford").unwrap().treasury = 10_000;
        let renown = value + value / 2 + 100 * crate::state::RENOWN_WEALTH;
        assert_eq!(w.renown("ashford", &c), renown);
        let home = w.factions["ashford"].home.clone();
        assert_eq!(w.banner("ashford", &home, &c), (renown / crate::state::RENOWN_BANNER) as i32);
        let here = w.characters["edda"].place.clone();
        w.characters.get_mut("brann").unwrap().place = here;
        bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, &k, 1);
        let before = w.characters["brann"].mind.relations.get("edda").map_or(0, |r| r.trust);
        hand_over(&mut w, &c, "edda", "brann", &Bag::from([(k.clone(), 1)]), &mut log).unwrap();
        assert_eq!(w.characters["brann"].mind.relations["edda"].trust, (before + (value / crate::state::TREASURE_TRUST) as i32).min(5));
    }

    // Rule: a letter of amends is spent on reading, and wins trust back only up to a fair word,
    // or it would be passed on and on, a charm that buys friendship.
    #[test]
    fn a_letter_of_amends_is_spent_and_stops_at_a_fair_word() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let here = w.characters["edda"].place.clone();
        w.characters.get_mut("brann").unwrap().place = here;
        w.characters.get_mut("brann").unwrap().mind.relations.entry("edda".into()).or_default().trust = -3;
        bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "amends_letter", 3);
        for _ in 0..3 {
            hand_over(&mut w, &c, "edda", "brann", &Bag::from([("amends_letter".to_string(), 1)]), &mut log).unwrap();
        }
        assert_eq!(w.characters["brann"].mind.relations["edda"].trust, AMENDS_TRUST);
        assert_eq!(w.characters["brann"].inventory.get("amends_letter").copied().unwrap_or(0), 0);
    }

    // Rule: a ring is a love token: kept by its receiver, it wins trust past a fair word, but only to fondness.
    #[test]
    fn a_ring_is_kept_and_wins_trust_to_fondness() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let here = w.characters["edda"].place.clone();
        w.characters.get_mut("brann").unwrap().place = here;
        w.characters.get_mut("brann").unwrap().mind.relations.entry("edda".into()).or_default().trust = 2;
        bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "gold_ring", 1);
        hand_over(&mut w, &c, "edda", "brann", &Bag::from([("gold_ring".to_string(), 1)]), &mut log).unwrap();
        assert_eq!(w.characters["brann"].mind.relations["edda"].trust, 3);
        assert_eq!(w.characters["brann"].inventory.get("gold_ring").copied(), Some(1));
        w.characters.get_mut("brann").unwrap().mind.relations.get_mut("edda").unwrap().trust = TOKEN_TRUST;
        bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "gold_ring", 1);
        hand_over(&mut w, &c, "edda", "brann", &Bag::from([("gold_ring".to_string(), 1)]), &mut log).unwrap();
        assert_eq!(w.characters["brann"].mind.relations["edda"].trust, TOKEN_TRUST);
    }

    // Bug: Bloodbriar had to raise a well beside its spring to build at all; the well stood unused and fell (chat note 4.1).
    #[test]
    fn a_spring_serves_as_a_well() {
        let (w, c) = world();
        let edda = &w.characters["edda"];
        assert!(w.has_required("bloodbriar", "well", &c));
        assert!(spare_yield(&w, &c, "bloodbriar", "well").contains("spring"));
        assert!(!build_blocker(&w, &c, edda, "bloodbriar", "tannery").unwrap_or_default().contains("well"));
    }

    // Rule: a council's guards motion hires guards for home from the treasury and stores.
    #[test]
    fn a_council_hires_guards_from_the_treasury() {
        let (mut w, c) = world();
        let Some((kind, r)) = guard_hire(&c) else { return };
        let home = w.factions["ashford"].home.clone();
        if let Some(st) = &r.station {
            if w.station_level(&home, st, &c) == 0 {
                let b = c.buildings.iter().find(|(_, d)| d.station.as_deref() == Some(st.as_str())).unwrap().0.clone();
                w.places.get_mut(&home).unwrap().buildings.push(Building { id: 996, kind: b, faction: Some("ashford".into()), level: 1, ..Default::default() });
            }
        }
        let f = w.factions.get_mut("ashford").unwrap();
        f.treasury = 1000;
        for (k, v) in r.inputs.iter().filter(|(k, _)| *k != COINS) {
            bag_add(&mut f.stockpile, k, v * 2);
        }
        let text = hire_guards(&mut w, &c, "ashford", 1);
        let guards: Vec<&Creature> = w.creatures.iter().filter(|m| m.kind == kind && m.faction.as_deref() == Some("ashford") && m.order == Order::Guard && m.place == home).collect();
        assert_eq!(guards.len(), 1, "{text}");
        assert_eq!(w.factions["ashford"].treasury, 1000 - r.inputs[COINS]);
    }

    // Session 381: Elspeth carried 60 hive frames out of her home and back 13 times to build beside it.
    #[test]
    fn building_and_crafting_draw_on_ones_home_here() {
        let (mut w, c) = world();
        let home = w.factions["ashford"].home.clone();
        w.factions.get_mut("ashford").unwrap().stockpile.remove("plank");
        let stash = Bag::from([("plank".to_string(), 4)]);
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), owner: Some("edda".into()), stash, ..Default::default() });
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.inventory) = (home.clone(), Bag::from([("plank".to_string(), 1)]));
        assert!(consume(&mut w, "edda", &Bag::from([("plank".to_string(), 3)])));
        assert_eq!((w.characters["edda"].inventory.get("plank"), w.places[&home].buildings.last().unwrap().stash["plank"]), (None, 2));
        // Session 462: Corvin Slate, told to take out home stone a craft here already counted, did so six times.
        assert!(!crate::view::missing_sources(&w, &c,&w.characters["edda"], "plank").iter().any(|s| s.starts_with("your home")));
    }

    // Session 579: Brother Malachias's 9 flax in his chest at the Tithe Barn did not count for dipping candles there.
    #[test]
    fn crafting_draws_on_ones_chest_at_home() {
        let (mut w, _) = world();
        w.factions.get_mut("ashford").unwrap().stockpile.remove("plank");
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.inventory, e.chest) = (w.factions["ashford"].home.clone(), Bag::new(), Bag::from([("plank".to_string(), 4)]));
        assert!(consume(&mut w, "edda", &Bag::from([("plank".to_string(), 3)])));
        assert_eq!(w.characters["edda"].chest["plank"], 1);
    }

    // Session 738: Archeon bade Ted take 68 plank from the chest beside him twice, told he carried none.
    #[test]
    fn a_gift_draws_on_ones_chest_at_home() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.factions.get_mut("ashford").unwrap().stockpile.remove("plank");
        w.characters.get_mut("brann").unwrap().place = home.clone();
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.inventory, e.chest) = (home, Bag::new(), Bag::from([("plank".to_string(), 5)]));
        let before = w.characters["brann"].inventory.get("plank").copied().unwrap_or(0);
        begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([("plank".to_string(), 4)]) }, "", &mut log).unwrap();
        assert_eq!((w.characters["brann"].inventory["plank"], w.characters["edda"].chest["plank"]), (before + 4, 1));
        // Asked for more than pack and chest hold, one gives what there is (Oct 29 2026: the chest was left out of it).
        w.characters.get_mut("edda").unwrap().activity = None;
        begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([("plank".to_string(), 3)]) }, "", &mut log).unwrap();
        assert_eq!((w.characters["brann"].inventory["plank"], w.characters["edda"].chest.get("plank").copied().unwrap_or(0)), (before + 5, 0));
    }

    // Session 870: Ilyra stored a grimoire for Seraphine, then could neither take it out nor give it.
    #[test]
    fn a_gift_at_home_draws_on_the_stockpile() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        w.factions.get_mut("ashford").unwrap().stockpile.insert("plank".into(), 3);
        w.characters.get_mut("brann").unwrap().place = home.clone();
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.inventory, e.chest) = (home, Bag::from([("plank".to_string(), 1)]), Bag::new());
        let before = w.characters["brann"].inventory.get("plank").copied().unwrap_or(0);
        begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([("plank".to_string(), 3)]) }, "", &mut log).unwrap();
        assert_eq!((w.characters["brann"].inventory["plank"], w.factions["ashford"].stockpile.get("plank").copied().unwrap_or(0)), (before + 3, 1));
    }

    // Session 705: Will's chest from before his crypt at Bloodbriar could never be opened again.
    #[test]
    fn a_home_takes_in_the_old_chest_there() {
        let (mut w, c) = world();
        let home = w.factions["ashford"].home.clone();
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), owner: Some("edda".into()), ..Default::default() });
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.inventory, e.chest) = (home.clone(), Bag::new(), Bag::from([("thatch".to_string(), 4)]));
        stash(&mut w, &c, "edda", Bag::new(), Bag::from([("thatch".to_string(), 3)]), &mut Log::default()).unwrap();
        assert_eq!((w.characters["edda"].inventory["thatch"], w.characters["edda"].chest.len()), (3, 0));
        assert_eq!(w.places[&home].buildings.last().unwrap().stash["thatch"], 1);
    }

    // Session 266: Brother Malachias stored his food and coin and went begging; a deposit keeps coins
    // back. Session 732: Raivo failed 6 times storing his last ham; it goes in, and leaving takes food.
    #[test]
    fn a_deposit_keeps_coins_back_and_leaving_takes_food() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["ashford"].home.clone();
        let e = w.characters.get_mut("edda").unwrap();
        (e.place, e.asleep, e.activity) = (home.clone(), false, None);
        e.inventory = Bag::from([("bread".into(), 5)]);
        e.coins = 15;
        begin(&mut w, &c, "edda", Action::Deposit { items: Bag::from([("bread".into(), 5), (COINS.into(), 15)]) }, "", &mut log).unwrap();
        assert_eq!((w.characters["edda"].inventory.get("bread"), w.characters["edda"].coins), (None, KEEP_COINS));
        w.characters.get_mut("edda").unwrap().activity = None;
        let to = w.places.keys().find(|p| **p != home && !w.places[*p].hidden && w.route(&home, p, "edda").is_some()).unwrap().clone();
        begin(&mut w, &c, "edda", Action::Move { to }, "", &mut log).unwrap();
        assert_eq!(w.characters["edda"].inventory.get("bread"), Some(&KEEP_FOOD));
    }

    // Session 504: {"hive_frame": 48} picked up none of the 48 Mara's branded hive frames lying there.
    #[test]
    fn a_shortened_name_picks_up_what_lies_there() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let here = w.characters["edda"].place.clone();
        w.places.get_mut(&here).unwrap().ground = Bag::from([("mara_frame".into(), 3)]);
        begin(&mut w, &c, "edda", Action::Pickup { items: Bag::from([("hive_frame".into(), 2)]) }, "", &mut log).unwrap();
        assert_eq!(w.characters["edda"].inventory.get("mara_frame"), Some(&2));
        // Session 513: "Rowena's tally board" came as "rowenas_tally_board", and the apostrophe kept it apart.
        begin(&mut w, &c, "edda", Action::Pickup { items: Bag::from([(find_item(&c, "Mara's branded"), 1)]) }, "", &mut log).unwrap();
        assert_eq!(w.characters["edda"].inventory.get("mara_frame"), Some(&3));
    }

    // Rule: a trap left on the ground springs on whoever lifts it unspotted, and they take nothing
    // (Rufus and Corvin asked for an opener's curse in sessions 694-695).
    #[test]
    fn a_trap_on_the_ground_springs_on_who_lifts_it() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let here = w.characters["edda"].place.clone();
        let other = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        w.characters.get_mut(&other).unwrap().place = here.clone();
        w.characters.get_mut("edda").unwrap().inventory = Bag::from([("curse_box".into(), 1)]);
        begin(&mut w, &c, "edda", Action::Drop { items: Bag::from([("curse_box".into(), 1)]) }, "", &mut log).unwrap();
        w.places.get_mut(&here).unwrap().ground.insert("bread".into(), 2);
        let snared = (0..40).any(|_| {
            let o = w.characters.get_mut(&other).unwrap();
            (o.activity, o.health, o.inventory) = (None, 100.0, Bag::new());
            w.places.get_mut(&here).unwrap().ground = Bag::from([("curse_box".into(), 1), ("bread".into(), 2)]);
            begin(&mut w, &c, &other, Action::Pickup { items: Bag::new() }, "", &mut log).unwrap();
            w.characters[&other].health < 100.0
        });
        assert!(snared && w.characters[&other].inventory.is_empty() && w.places[&here].ground.get("bread") == Some(&2));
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
        // Session 888: Jaquki's and Seraphine's offers sent goods as a list of bags.
        let offer = Choice { label: String::new(), template: json!({"verb":"offer","to":"","give":{},"want":{}}), args: "" };
        let Ok(Action::Offer { give, .. }) = resolve(&offer, &json!({"to":"ilyra","give":[{"coins":30},{"sword":1}],"want":[{"iron hoops":2}]})) else { panic!() };
        assert_eq!((give[COINS], give["sword"]), (30, 1));
        // Sessions 880-891: Mikey's bags came wrapped in "items", Beard's as {"item","count"}.
        let Ok(Action::Offer { give, want, .. }) = resolve(&offer, &json!({"to":"jack","give":{"items":{"iron_shod_wheel":1}},"want":[{"item":"iron ingot","count":2}]})) else { panic!() };
        assert_eq!((give["iron_shod_wheel"], want["iron ingot"]), (1, 2));
        // Session 897: Raivo's wrapped bag had coins beside it, and Jaquki's ballad flag came as a word.
        let Ok(Action::Offer { give, .. }) = resolve(&offer, &json!({"to":"beard","give":{"items":{"tanned_leather":2},"coins":30},"want":{}})) else { panic!() };
        assert_eq!((give["tanned_leather"], give[COINS]), (2, 30));
        let perform = Choice { label: String::new(), template: json!({"verb":"perform","act":"","of":"","mock":false}), args: "" };
        let Ok(Action::Perform { mock, .. }) = resolve(&perform, &json!({"of":"vex","act":"a song","mock":"true"})) else { panic!() };
        assert!(mock);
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
        // Session 888: Jack joined a band with its whole label, "#43106 nick's against ilyra".
        let ch = Choice { label: String::new(), template: json!({"verb":"band","join":0}), args: "join" };
        let Ok(Action::Band { join, .. }) = resolve(&ch, &json!({"join":"#43106 nick's against ilyra"})) else { panic!() };
        assert_eq!(join, 43106);
        // Session 894: Garrick named the building to repair by its kind, "watch post".
        let label = "repair a building here: bread oven #38881 45% (an hour takes 3 stone, 1 wood); watch post #41583 62% (an hour takes 1 plank)".to_string();
        let ch = Choice { label, template: json!({"verb":"repair","building":0,"hours":1}), args: "building, hours" };
        let Ok(Action::Repair { building, .. }) = resolve(&ch, &json!({"building":"watch_post"})) else { panic!() };
        assert_eq!(building, 41583);
        // Session 186: Nella and Hester sent "#8420" to call off their orders.
        let ch = Choice { label: String::new(), template: json!({"verb":"unorder","order":0}), args: "order (#id)" };
        let Ok(Action::Unorder { order }) = resolve(&ch, &json!({"order":"#8420"})) else { panic!() };
        assert_eq!(order, 8420);
    }

    // Bug found in review: "vel" (the faction) resolved to Lord Mordekai Vel.
    #[test]
    fn faction_id_means_the_stockpile() {
        let (w, c) = world();
        let a: Action = serde_json::from_str(r#"{"verb":"give","to":"vel","items":{"bones":1}}"#).unwrap();
        let Action::Give { to, .. } = normalize(&w, &c, a) else { panic!() };
        assert_eq!(to, "vel");
    }

    // Rule: lockpicks open a stockpile for five handfuls, not a pack; a
    // padlock turns away a thief without them, and the picking breaks it.
    #[test]
    fn lockpicks_open_a_stockpile() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["vel"].home.clone();
        w.factions.get_mut("vel").unwrap().stockpile.extend([("bones".into(), 30), ("padlock".into(), 1)]);
        for o in w.characters.values_mut() {
            o.asleep = true;
        }
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.place, edda.asleep) = (home, false);
        let steal = || Action::Steal { from: "vel".into(), items: Bag::from([("bones".to_string(), 20)]) };
        assert!(begin(&mut w, &c, "edda", steal(), "", &mut log).is_err());
        let one = Action::Steal { from: "vel".into(), items: Bag::from([("bones".to_string(), 1)]) };
        assert!(begin(&mut w, &c, "edda", one, "", &mut log).is_err());
        w.characters.get_mut("edda").unwrap().inventory = Bag::from([("picks".to_string(), 1)]);
        // A lock may hold; tried again, it gives.
        while !w.characters["edda"].inventory.contains_key("bones") {
            let e = w.characters.get_mut("edda").unwrap();
            (e.stole, e.activity) = (0, None);
            begin(&mut w, &c, "edda", steal(), "", &mut log).unwrap();
        }
        assert_eq!(w.characters["edda"].inventory.get("bones"), Some(&20));
        assert_eq!(w.factions["vel"].stockpile.get("padlock").copied().unwrap_or(0), 0);
    }

    // Rule: a store's strongest lock is the one picked, and tumblers hold where a padlock gives:
    // stealing 24-38 opened every padlock 95% of the time (session 559).
    #[test]
    fn tumblers_hold_against_a_skilled_thief() {
        let (mut w, c) = world();
        let bag = Bag::from([("padlock".to_string(), 1), ("tumbler_lock".to_string(), 1)]);
        assert_eq!(lock(&bag, &c).as_deref(), Some("tumbler_lock"));
        let e = w.characters.get_mut("edda").unwrap();
        e.inventory = Bag::from([("slip_picks".to_string(), 1)]);
        e.skills.insert("stealing".into(), 35.0 * 35.0);
        let e = &w.characters["edda"];
        assert!(pick_odds(e, &c, 0) > 0.9 && pick_odds(e, &c, tumblers(&c, "tumbler_lock")) < 0.2);
    }

    // Rule: a hideout hides its people at its place from outsiders, not from
    // each other, and its people's store there from thieves.
    #[test]
    fn a_hideout_hides_its_people_and_store() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let home = w.factions["vel"].home.clone();
        let vels: Vec<String> = w.characters.values().filter(|o| o.faction == "vel").map(|o| o.id.clone()).take(2).collect();
        for id in vels.iter().chain(["edda".to_string()].iter()) {
            w.characters.get_mut(id).unwrap().place = home.clone();
        }
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 999, kind: "hideout".into(), faction: Some("vel".into()), ..Default::default() });
        w.factions.get_mut("vel").unwrap().stockpile.insert("bones".into(), 30);
        assert!(present(&w, "edda").iter().all(|o| o.faction != "vel"));
        assert!(present(&w, &vels[0]).iter().any(|o| o.id == vels[1]) && present(&w, &vels[0]).iter().any(|o| o.id == "edda"));
        // Nor do the prompt's hints, its store line or the mirror show them (Oct 29 2026: all three did).
        w.characters.get_mut(&vels[0]).unwrap().inventory.insert("bread".into(), 3);
        w.characters.get_mut("edda").unwrap().hunger = 80.0;
        let prompt = crate::view::day_prompt(&w, &c, &w.characters["edda"], &choices(&w, &c, "edda"));
        assert!(!prompt.contains(&w.characters[&vels[0]].name) && !prompt.contains("30 bone"), "{prompt}");
        let fog = crate::fog::view(&w, &serde_json::to_value(&w).unwrap(), &crate::fog::Eyes::of(&w, Some("ashford")));
        assert!(fog["characters"][&vels[0]].get("place").is_none());
        let steal = Action::Steal { from: "vel".into(), items: Bag::from([("bones".to_string(), 1)]) };
        assert!(begin(&mut w, &c, "edda", steal, "", &mut log).unwrap_err().contains("hideout"));
    }

    // Rule: a carried coffer turns away a thief after coins unless they have
    // lockpicks, which open it once (no five handfuls from a pack) and break it.
    #[test]
    fn a_coffer_keeps_coins() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let vid = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        for o in w.characters.values_mut() {
            o.asleep = true;
        }
        let place = w.characters[&vid].place.clone();
        w.characters.get_mut(&vid).unwrap().inventory = Bag::from([(COINS.to_string(), 100), ("coffer".to_string(), 1)]);
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.place, edda.asleep) = (place, false);
        let steal = |n| Action::Steal { from: vid.clone(), items: Bag::from([(COINS.to_string(), n)]) };
        assert!(begin(&mut w, &c, "edda", steal(5), "", &mut log).is_err());
        w.characters.get_mut("edda").unwrap().inventory = Bag::from([("picks".to_string(), 1)]);
        assert!(begin(&mut w, &c, "edda", steal(40), "", &mut log).is_err());
        // A lock may hold; tried again, it gives.
        while w.characters[&vid].inventory.contains_key("coffer") {
            let e = w.characters.get_mut("edda").unwrap();
            (e.stole, e.activity) = (0, None);
            begin(&mut w, &c, "edda", steal(5), "", &mut log).unwrap();
        }
        assert_eq!(w.characters[&vid].inventory.get("coffer").copied().unwrap_or(0), 0);
    }

    // Bug: "Brann Holt does not carry 7 wheat" failed thefts 20 times (session 189); a thief takes what is there.
    #[test]
    fn a_thief_takes_what_is_there() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let vid = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        for o in w.characters.values_mut() {
            o.asleep = true;
        }
        let place = w.characters[&vid].place.clone();
        w.characters.get_mut(&vid).unwrap().inventory = Bag::from([("wheat".to_string(), 3)]);
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.place, edda.asleep, edda.inventory) = (place, false, Bag::new());
        begin(&mut w, &c, "edda", Action::Steal { from: vid.clone(), items: Bag::from([("wheat".to_string(), 7)]) }, "", &mut log).unwrap();
        assert_eq!(w.characters["edda"].inventory.get("wheat"), Some(&3));
        assert!(begin(&mut w, &c, "edda", Action::Steal { from: vid, items: Bag::from([("wheat".to_string(), 7)]) }, "", &mut log).is_err());
    }

    // Rule: only a cloak hides a thief; iron tools do not.
    #[test]
    fn only_a_cloak_hides() {
        let (mut w, c) = world();
        let edda = w.characters.get_mut("edda").unwrap();
        edda.inventory = Bag::from([("tools".to_string(), 1)]);
        assert!(cloak(edda, &c).is_none());
        edda.inventory.insert("cloak".into(), 1);
        assert_eq!(cloak(edda, &c).map(|t| t.0), Some("cloak"));
    }

    // Rule: fetters keep a captive from travelling, but one wasting with thirst works free (none die bound).
    #[test]
    fn fetters_hold_until_thirst() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.tick = 24 * 5 + 9;
        let place = w.characters["edda"].place.clone();
        let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        let victim = w.characters.get_mut(&v).unwrap();
        (victim.place, victim.asleep, victim.activity, victim.thirst) = (place, true, None, 20.0);
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.asleep, edda.activity, edda.inventory) = (false, None, Bag::from([("fetters".to_string(), 1)]));
        begin(&mut w, &c, "edda", Action::Fetter { target: v.clone() }, "", &mut log).unwrap();
        let to = w.places.keys().find(|p| **p != w.characters[&v].place && w.route(&w.characters[&v].place, p, &v).is_some()).unwrap().clone();
        let victim = w.characters.get_mut(&v).unwrap();
        victim.asleep = false;
        assert!(begin(&mut w, &c, &v, Action::Move { to: to.clone() }, "", &mut log).is_err());
        w.characters.get_mut(&v).unwrap().thirst = 90.0;
        assert!(begin(&mut w, &c, &v, Action::Move { to }, "", &mut log).is_ok());
    }

    // Rule: a company sets off with the one it goes with, the same road and hours, and one who sets
    // off alone leaves the company (Ted and Nick agreed to go to Vel together and never did, session 682).
    #[test]
    fn a_company_sets_off_with_its_leader() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.tick = 24 * 5 + 9;
        let place = w.characters["edda"].place.clone();
        let fid = w.characters["edda"].faction.clone();
        let v = w.characters.values().find(|o| o.id != "edda" && !w.is_hostile(&o.faction, &fid)).unwrap().id.clone();
        for id in ["edda", v.as_str()] {
            let x = w.characters.get_mut(id).unwrap();
            (x.place, x.asleep, x.activity, x.fettered) = (place.clone(), false, None, None);
        }
        begin(&mut w, &c, &v, Action::Follow { target: "edda".into() }, "", &mut log).unwrap();
        assert!(begin(&mut w, &c, "edda", Action::Follow { target: v.clone() }, "", &mut log).is_err());
        let to = w.places.keys().find(|p| **p != place && w.route(&place, p, "edda").is_some()).unwrap().clone();
        begin(&mut w, &c, "edda", Action::Move { to: to.clone() }, "", &mut log).unwrap();
        let (a, b) = (w.characters["edda"].activity.clone().unwrap(), w.characters[&v].activity.clone().unwrap());
        assert!(matches!(&b.action, Action::Move { to: t } if *t == to) && a.ends == b.ends);
        assert_eq!(w.characters[&v].follows, "edda");
        w.characters.get_mut(&v).unwrap().activity = None;
        let back = place.clone();
        w.characters.get_mut(&v).unwrap().place = to.clone();
        begin(&mut w, &c, &v, Action::Move { to: back }, "", &mut log).unwrap();
        assert!(w.characters[&v].follows.is_empty());
    }

    // Rule: a branding iron marks only someone asleep or senseless, and the burn wakes a sleeper.
    #[test]
    fn a_brand_marks_a_sleeper_and_wakes_them() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.tick = 24 * 5 + 9;
        let place = w.characters["edda"].place.clone();
        let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        let victim = w.characters.get_mut(&v).unwrap();
        (victim.place, victim.asleep, victim.activity, victim.caught) = (place, false, None, 0);
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.asleep, edda.activity, edda.inventory) = (false, None, Bag::from([("brand_iron".to_string(), 1)]));
        let brand: Action = serde_json::from_value(json!({"verb": "brand", "target": v})).unwrap();
        assert!(begin(&mut w, &c, "edda", brand.clone(), "", &mut log).is_err());
        w.characters.get_mut(&v).unwrap().asleep = true;
        begin(&mut w, &c, "edda", brand, "", &mut log).unwrap();
        assert!(w.characters[&v].caught == w.tick && !w.characters[&v].asleep);
    }

    // Bug: Brother Malachias set off 7 times for "Viihdyttäjä Aki" to escort him (session 510).
    #[test]
    fn a_move_to_a_person_goes_where_they_are() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.tick = 24 * 5 + 9;
        let here = w.characters["edda"].place.clone();
        let to = w.places.keys().find(|p| **p != here && w.route(&here, p, "edda").is_some()).unwrap().clone();
        let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        let victim = w.characters.get_mut(&v).unwrap();
        (victim.place, victim.activity, victim.faction) = (to.clone(), None, "nobody".into());
        let name = w.characters[&v].name.clone();
        w.characters.get_mut("edda").unwrap().activity = None;
        begin(&mut w, &c, "edda", Action::Move { to: name }, "", &mut log).unwrap();
        assert!(matches!(&w.characters["edda"].activity.as_ref().unwrap().action, Action::Move { to: t } if *t == to));
    }

    // Bug: Velora and Corvin "robbed" Orren as he lay senseless six times in session 494, taking
    // nothing and keeping him down; only killing or capturing is left to do to one lying senseless.
    #[test]
    fn the_senseless_are_not_fought_again() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        let victim = w.characters.get_mut(&v).unwrap();
        victim.place = place;
        victim.activity = Some(Activity { action: Action::Rest { hours: 4 }, label: crate::combat::SENSELESS_LABEL.into(), started: 0, ends: 4, why: String::new(), pending: Bag::new(), spent: Bag::new(), practice: None, crew: false, crew_size: 0, mentor: false });
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.asleep, edda.activity) = (false, None);
        let (ef, vf) = (w.characters["edda"].faction.clone(), w.characters[&v].faction.clone());
        w.factions.get_mut(&ef).unwrap().hostile.push(vf);
        // Severine tried "rob" three times in w1 session 504: the option offered it filled in.
        let finish = choices(&w, &c, "edda").into_iter().filter(|ch| ch.template["verb"] == "attack" && ch.label.contains(&v)).collect::<Vec<_>>();
        assert!(finish.len() == 1 && finish[0].template["mercy"] == "capture", "{:?}", finish.iter().map(|ch| &ch.label).collect::<Vec<_>>());
        let hit = |mercy: &str| Action::Attack { target: v.clone(), stance: "steady".into(), mercy: mercy.into(), spell: String::new() };
        assert!(begin(&mut w, &c, "edda", hit("rob"), "", &mut log).unwrap_err().contains("senseless"));
        assert!(begin(&mut w, &c, "edda", hit("kill"), "", &mut log).is_ok());
    }

    // Rule: hartshorn salts wake a drugged sleeper; without them tend says what it takes.
    #[test]
    fn salts_wake_a_sleeper() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.tick = 24 * 5 + 9;
        let place = w.characters["edda"].place.clone();
        let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        let victim = w.characters.get_mut(&v).unwrap();
        (victim.place, victim.asleep, victim.activity) = (place, true, None);
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.asleep, edda.activity, edda.inventory) = (false, None, Bag::new());
        assert!(begin(&mut w, &c, "edda", Action::Tend { who: v.clone(), wake: true }, "", &mut log).unwrap_err().contains("salts"));
        // Bug: dressing a hurt sleeper's wounds spent the salts and woke him instead.
        w.characters.get_mut(&v).unwrap().health = 50.0;
        w.characters.get_mut("edda").unwrap().inventory = Bag::from([("hartshorn".into(), 1), ("salve".into(), 1)]);
        begin(&mut w, &c, "edda", Action::Tend { who: v.clone(), wake: false }, "", &mut log).unwrap();
        assert!(w.characters[&v].asleep && w.characters[&v].health > 50.0);
        w.characters.get_mut("edda").unwrap().activity = None;
        begin(&mut w, &c, "edda", Action::Tend { who: v.clone(), wake: true }, "", &mut log).unwrap();
        assert!(!w.characters[&v].asleep);
    }

    // Rule: a healer's dressing of someone else's wounds heals more than the remedy would its bearer.
    #[test]
    fn dressing_heals_by_skill() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.tick = 24 * 5 + 9;
        let place = w.characters["edda"].place.clone();
        let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        let hurt = w.characters.get_mut(&v).unwrap();
        (hurt.place, hurt.asleep, hurt.activity, hurt.health, hurt.fever) = (place, false, None, 20.0, None);
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.asleep, edda.activity, edda.inventory) = (false, None, Bag::from([("salve".to_string(), 1)]));
        edda.skills.insert("herbalism".into(), 1e6);
        begin(&mut w, &c, "edda", Action::Tend { who: v.clone(), wake: false }, "", &mut log).unwrap();
        assert!(w.characters[&v].health > 20.0 + c.items["salve"].heal as f32);
    }

    // Rule: a sleeping draught puts its victim to sleep by day, and they wake when it wears off.
    #[test]
    fn draught_sleeper_wakes() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.tick = 24 * 5 + 9;
        for o in w.characters.values_mut() {
            o.asleep = true;
        }
        let place = w.characters["edda"].place.clone();
        let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        let victim = w.characters.get_mut(&v).unwrap();
        (victim.place, victim.asleep, victim.activity) = (place, false, None);
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.asleep, edda.inventory) = (false, Bag::from([("draught".to_string(), 1)]));
        begin(&mut w, &c, "edda", Action::Poison { target: v.clone(), item: String::new() }, "", &mut log).unwrap();
        assert!(w.characters[&v].asleep);
        w.tick += 6;
        complete(&mut w, &c, &v, &mut log);
        assert!(!w.characters[&v].asleep);
    }

    // Rule: a corpse-candle stills only the dead, and a draught only the living (the Brotherhood's proposal, session 584).
    #[test]
    fn corpse_candle_stills_only_the_dead() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.tick = 24 * 5 + 9;
        for o in w.characters.values_mut() {
            o.asleep = true;
        }
        let place = w.characters["edda"].place.clone();
        let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        let victim = w.characters.get_mut(&v).unwrap();
        (victim.place, victim.asleep, victim.activity, victim.species) = (place, false, None, "undead".into());
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.asleep, edda.inventory) = (false, Bag::from([("draught".to_string(), 1), ("corpse_candle".to_string(), 1)]));
        assert!(begin(&mut w, &c, "edda", Action::Poison { target: v.clone(), item: "draught".into() }, "", &mut log).is_err());
        begin(&mut w, &c, "edda", Action::Poison { target: v.clone(), item: "corpse_candle".into() }, "", &mut log).unwrap();
        assert!(w.characters[&v].asleep);
    }

    // Rule: a marsh-fever draught gives a fever, unless the eater carries a fever ward, which it uses up.
    #[test]
    fn fever_draught_and_ward() {
        let (mut w, c) = world();
        let mut log = Log::default();
        for o in w.characters.values_mut() {
            o.asleep = true;
        }
        let place = w.characters["edda"].place.clone();
        let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        let victim = w.characters.get_mut(&v).unwrap();
        (victim.place, victim.asleep, victim.fever, victim.inventory) = (place, false, None, Bag::from([("fever_ward".to_string(), 1)]));
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.asleep, edda.inventory) = (false, Bag::from([("fever_draught".to_string(), 2)]));
        let dose = || Action::Poison { target: v.clone(), item: "fever_draught".into() };
        begin(&mut w, &c, "edda", dose(), "", &mut log).unwrap();
        assert_eq!((w.characters[&v].fever, w.characters[&v].inventory.get("fever_ward")), (None, None));
        begin(&mut w, &c, "edda", dose(), "", &mut log).unwrap();
        assert!(w.characters[&v].fever.is_some());
    }

    // Rule: a theriac turns one sleeping draught and is used up; the next dose takes.
    #[test]
    fn theriac_turns_a_dose() {
        let (mut w, c) = world();
        let mut log = Log::default();
        for o in w.characters.values_mut() {
            o.asleep = true;
        }
        let place = w.characters["edda"].place.clone();
        let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        let victim = w.characters.get_mut(&v).unwrap();
        (victim.place, victim.asleep, victim.activity, victim.inventory) = (place, false, None, Bag::from([("theriac".to_string(), 1)]));
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.asleep, edda.inventory) = (false, Bag::from([("draught".to_string(), 2)]));
        let dose = || Action::Poison { target: v.clone(), item: "draught".into() };
        begin(&mut w, &c, "edda", dose(), "", &mut log).unwrap();
        assert_eq!((w.characters[&v].asleep, w.characters[&v].inventory.get("theriac")), (false, None));
        begin(&mut w, &c, "edda", dose(), "", &mut log).unwrap();
        assert!(w.characters[&v].asleep);
    }

    // Rule: a cipher wheel keeps its bearer's secret from prying, but a loosened tongue still gives it away.
    #[test]
    fn cipher_keeps_a_secret_but_not_a_loose_tongue() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        let victim = w.characters.get_mut(&v).unwrap();
        (victim.place, victim.secret, victim.inventory) = (place, "I poisoned the miller's well.".into(), Bag::from([("cipher_wheel".to_string(), 1)]));
        let found = |w: &mut World, log: &mut Log| (0..20).any(|_| pry(w, &c, "edda", &v, "poisoned well", log).unwrap().contains("miller's well"));
        assert!(!found(&mut w, &mut log));
        w.characters.get_mut(&v).unwrap().loose_until = w.tick + 12;
        assert!(found(&mut w, &mut log));
    }

    // Rule: a carried reply-sealed letter case keeps its bearer's secret wedding from prying, unless the pryer carries a cipher wheel.
    #[test]
    fn a_letter_case_seals_a_secret_wedding() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        let victim = w.characters.get_mut(&v).unwrap();
        (victim.place, victim.spouse, victim.wed_secret, victim.inventory) = (place, "edda".into(), true, Bag::from([("reply_seal_case".to_string(), 1)]));
        let found = |w: &mut World, log: &mut Log| (0..20).any(|_| pry(w, &c, "edda", &v, "married spouse", log).unwrap().contains("is secretly married to"));
        assert!(!found(&mut w, &mut log));
        w.characters.get_mut("edda").unwrap().inventory.insert("cipher_wheel".into(), 1);
        assert!(found(&mut w, &mut log));
    }

    // Rule: a fever event sickens the living at its place, not the dead, who cannot fall ill.
    #[test]
    fn fever_event_takes_the_living() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        for (id, sp) in [("edda", "human"), ("grist", "undead")] {
            let o = w.characters.get_mut(id).unwrap();
            (o.place, o.species, o.fever, o.inventory) = (place.clone(), sp.into(), None, Bag::new());
        }
        let ev: WorldEvent = serde_json::from_value(json!({"text": "A fever.", "place": place, "fever": true})).unwrap();
        world_event(&mut w, &c, &ev, &mut log).unwrap();
        assert!(w.characters["edda"].fever.is_some() && w.characters["grist"].fever.is_none());
    }

    // Rule: tending spends a healing item and a sure hand breaks the fever.
    // Bug (test world): the option says "yourself", and Ivo was told no one by that name lives in the valley.
    #[test]
    fn tend_breaks_fever() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let edda = w.characters.get_mut("edda").unwrap();
        edda.fever = Some(99);
        edda.skills.insert("herbalism".into(), 1e6);
        edda.inventory = Bag::from([("salve".to_string(), 1)]);
        let a = normalize(&w, &c, Action::Tend { who: "yourself".into(), wake: false });
        begin(&mut w, &c, "edda", a, "", &mut log).unwrap();
        assert_eq!((w.characters["edda"].fever, w.characters["edda"].inventory.get("salve")), (None, None));
    }

    // Rule: boots cut a journey; iron tools do not.
    #[test]
    fn boots_shorten_roads_tools_do_not() {
        let (w, c) = world();
        let mut edda = w.characters["edda"].clone();
        edda.inventory = Bag::from([("tools".to_string(), 1)]);
        assert_eq!(journey(&edda, &c, 9), 9);
        edda.inventory.insert("boots".into(), 1);
        assert_eq!(journey(&edda, &c, 9), 6);
    }

    // Rule: a tamed bear carries its tamer twice as fast only with a saddle carried, and goes along.
    #[test]
    fn a_saddled_bear_carries_its_tamer() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let here = w.characters["edda"].place.clone();
        let id = w.next_id;
        w.next_id += 1;
        let f = w.characters["edda"].faction.clone();
        w.creatures.push(Creature { owner: Some("edda".into()), ..Creature::new(id, "tamed_bear", Some(&f), &here) });
        let edda = w.characters.get_mut("edda").unwrap();
        edda.inventory = Bag::new();
        assert_eq!(ride_hours(&w, &c, &w.characters["edda"], 8), 8);
        w.characters.get_mut("edda").unwrap().inventory.insert("saddle".into(), 1);
        assert_eq!(ride_hours(&w, &c, &w.characters["edda"], 8), 4);
        let to = w.distances(&here, "edda").into_keys().find(|p| *p != here).unwrap();
        begin(&mut w, &c, "edda", Action::Move { to: to.clone() }, "", &mut log).unwrap();
        assert_eq!(w.creatures.iter().find(|m| m.id == id).unwrap().heading.as_deref(), Some(to.as_str()));
    }

    // Rule: a sellsword is paid from the purse (coins are not in the pack)
    // and obeys whoever hired them, though they lead nobody.
    #[test]
    fn hired_sellsword_obeys_its_hirer() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "inn".into(), faction: Some("ashford".into()), ..Default::default() });
        let edda = w.characters.get_mut("edda").unwrap();
        edda.coins = 100;
        edda.inventory.insert("bread".into(), 2);
        w.factions.get_mut("ashford").unwrap().treasury = 1000;
        begin(&mut w, &c, "edda", Action::Craft { recipe: "hire_sellsword".into(), times: 1 }, "", &mut log).unwrap();
        w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
        complete(&mut w, &c, "edda", &mut log);
        assert_eq!(w.characters["edda"].coins, 20);
        assert!(can_command(&w, &w.characters["edda"]) && !can_command(&w, &w.characters["brann"]));
    }

    // Rule: a dowsing rod finds a vein in country searched out once its last vein is dug out, and nothing else there.
    #[test]
    fn a_dowsing_rod_finds_a_vein_where_the_country_is_spent() {
        let (mut w, c) = world();
        for r in &c.explore.relics {
            w.relics_found.insert(r.item.clone());
        }
        w.places.get_mut("quarry").unwrap().finds = Some(0);
        w.places.get_mut("quarry").unwrap().found_road = true;
        let edda = w.characters.get_mut("edda").unwrap();
        edda.place = "quarry".into();
        assert!(!dowsable(&w, &c, &w.characters["edda"], "quarry"));
        w.characters.get_mut("edda").unwrap().inventory.insert("dowsing_rod".into(), 1);
        assert!(dowsable(&w, &c, &w.characters["edda"], "quarry"));
        find(&mut w, &c, "quarry", "edda", "Edda", 50);
        assert!(w.places["quarry"].resources.iter().any(|r| r.found && r.def.stock >= 1.0) && w.places["quarry"].ground.is_empty());
        assert!(!dowsable(&w, &c, &w.characters["edda"], "quarry"));
    }

    // Rule: a trap left on the ground fills with the land's food at dawn, not its pearls or gold.
    #[test]
    fn a_trap_left_fills_with_food() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let (pid, before) = w.places.iter().filter(|(_, p)| p.resources.iter().filter(|r| r.def.skill == "fishing").count() == 1).find_map(|(pid, p)| p.resources.iter().find(|r| r.def.item == "fish" && r.building.is_none() && r.def.stock >= 3.0).map(|r| (pid.clone(), r.def.stock))).unwrap();
        w.places.get_mut(&pid).unwrap().ground = Bag::from([("eel_trap".to_string(), 1)]);
        fill_traps(&mut w, &c, &mut log);
        assert_eq!(w.places[&pid].ground.get("fish"), Some(&3));
        assert!(w.places[&pid].resources.iter().any(|r| r.def.item == "fish" && r.def.stock == before - 3.0));
    }

    // Bug (session 231): Rufus starved after giving away, the same hour, the loaf he was handed.
    #[test]
    fn the_starving_eat_what_they_are_handed() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let brann = w.characters.get_mut("brann").unwrap();
        (brann.place, brann.hunger, brann.inventory) = ("ashford".into(), 100.0, Bag::new());
        w.characters.get_mut("edda").unwrap().inventory = Bag::from([("bread".to_string(), 1)]);
        begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([("bread".to_string(), 1)]) }, "", &mut log).unwrap();
        assert!(w.characters["brann"].hunger < 100.0 && w.characters["brann"].inventory.is_empty());
    }

    // Rule: kilju makes anyone drunk and hungover, and the drunkenness wears off for one with no flaw
    // too (easy to break: only a flaw's hunger counted the drunk hours down).
    #[test]
    fn kilju_makes_the_flawless_drunk_and_it_wears_off() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.flaw, edda.thirst, edda.inventory) = (String::new(), 60.0, Bag::from([("water".into(), 1), ("kilju".into(), 1)]));
        // Water goes first, or a store of kilju keeps a whole people hungover.
        crate::sim::auto_consume(edda, &c);
        assert!(edda.drunk == 0 && !edda.inventory.contains_key("water"));
        edda.thirst = 60.0;
        crate::sim::auto_consume(edda, &c);
        assert!(edda.drunk == 4 && edda.boons.contains_key("hangover") && !edda.inventory.contains_key("kilju"));
        for _ in 0..4 {
            indulge(&mut w, &c, "edda", &mut log);
        }
        assert_eq!(w.characters["edda"].drunk, 0);
    }

    // Rule: a vow kept a week weakens a flaw and a second week masters it; a drink taken breaks the
    // vow and makes the flaw strong again (Malachias stopped carrying drink and shook for 22 days).
    #[test]
    fn a_kept_vow_masters_a_flaw_and_a_drink_breaks_it() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.flaw, edda.vowed) = ("drunkard".into(), true);
        for _ in 0..VOW_HOURS {
            indulge(&mut w, &c, "edda", &mut log);
        }
        assert!(w.characters["edda"].eased);
        let edda = w.characters.get_mut("edda").unwrap();
        edda.inventory = Bag::from([("ale".to_string(), 1)]);
        edda.craving = 2 * THIRST_AGAIN;
        indulge(&mut w, &c, "edda", &mut log);
        let edda = w.characters.get_mut("edda").unwrap();
        assert!(!edda.eased && !edda.vowed && edda.drunk > 0);
        (edda.vowed, edda.drunk) = (true, 0);
        for _ in 0..2 * VOW_HOURS {
            indulge(&mut w, &c, "edda", &mut log);
        }
        assert!(w.characters["edda"].flaw.is_empty());
    }

    // Rule: a flaw mastered leaves its virtue, and a virtue not lived fades and then is gone.
    #[test]
    fn a_mastered_fear_leaves_courage_that_fades_unused() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.flaw, edda.eased, edda.vowed) = ("fear".into(), true, true);
        for _ in 0..VOW_HOURS {
            indulge(&mut w, &c, "edda", &mut log);
        }
        assert_eq!(w.characters["edda"].virtue, "courage");
        for _ in 0..14 * 24 {
            indulge(&mut w, &c, "edda", &mut log);
        }
        assert!(w.characters["edda"].fading);
        live(&mut w, &c, "edda", "fight", &mut log);
        assert!(!w.characters["edda"].fading);
        for _ in 0..28 * 24 {
            indulge(&mut w, &c, "edda", &mut log);
        }
        assert!(w.characters["edda"].virtue.is_empty());
    }

    // Bug (Oct 25): engine nudges ran trust past the scale, to -99 in w1; a saved one loads clamped.
    #[test]
    fn trust_stays_within_its_scale() {
        let mut r: Relation = serde_json::from_str(r#"{"trust":-99,"feeling":"","note":""}"#).unwrap();
        assert_eq!(r.trust, -5);
        r.shift(-10);
        assert_eq!(r.trust, -5);
        r.shift(12);
        assert_eq!(r.trust, 5);
    }

    // Bug (session 420): Velora gave to "brotherhood" at its own store three times and was told to deposit there.
    #[test]
    fn a_people_named_in_short_takes_the_gift() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().inventory = Bag::from([("plank".to_string(), 2)]);
        begin(&mut w, &c, "edda", Action::Give { to: "ash".into(), items: Bag::from([("plank".to_string(), 2)]) }, "", &mut log).unwrap();
        assert_eq!(w.factions["ashford"].stockpile.get("plank"), Some(&2));
    }

    // Bug (session 696): Corvin paid Bob the same 143 coins three times in twelve hours.
    #[test]
    fn the_same_gift_is_made_once() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.characters.get_mut("edda").unwrap().coins = 500;
        let pay = || Action::Give { to: "brann".into(), items: Bag::from([(COINS.to_string(), 143)]) };
        begin(&mut w, &c, "edda", pay(), "", &mut log).unwrap();
        let tick = w.tick;
        let e = w.characters.get_mut("edda").unwrap();
        e.activity = None;
        e.thoughts.push_back(Thought { tick, action: "give items or coins to someone here {\"items\":{\"coins\":143},\"to\":\"brann\"}".into(), why: String::new(), failed: None });
        e.mind.plan = "Pay Brann his 143 coins.".into();
        assert!(begin(&mut w, &c, "edda", pay(), "", &mut log).is_err());
        assert_eq!(w.characters["edda"].coins, 357);
        // Sessions 716-720: the plan still said "give", so 39 more tries; it goes with the refusal.
        assert!(w.characters["edda"].mind.plan.is_empty());
        begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([(COINS.to_string(), 7)]) }, "", &mut log).unwrap();
    }

    // Rule: a feast is served at once, filling the guests and winning their trust.
    #[test]
    fn feast_fills_guests_and_wins_trust() {
        let (mut w, c) = world();
        let mut log = Log::default();
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "inn".into(), faction: Some("ashford".into()), ..Default::default() });
        let brann = w.characters.get_mut("brann").unwrap();
        (brann.place, brann.hunger) = ("ashford".into(), 60.0);
        let edda = w.characters.get_mut("edda").unwrap();
        edda.inventory = Bag::from([("flour".to_string(), 12), ("honey".to_string(), 6), ("candle".to_string(), 10), ("water".to_string(), 6)]);
        begin(&mut w, &c, "edda", Action::Craft { recipe: "lay_feast".into(), times: 1 }, "", &mut log).unwrap();
        w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
        complete(&mut w, &c, "edda", &mut log);
        assert_eq!(w.characters["brann"].hunger, 0.0);
        assert_eq!(w.characters["brann"].mind.relations["edda"].trust, 2);
    }

    // Rule: a revel's guests pay the host at the door, as far as their purse goes.
    #[test]
    fn revel_takes_the_door() {
        let (mut w, c) = world();
        let mut log = Log::default();
        let brann = w.characters.get_mut("brann").unwrap();
        (brann.place, brann.coins) = ("ashford".into(), 5);
        let edda = w.characters.get_mut("edda").unwrap();
        edda.skills.insert("performing".into(), 400.0);
        edda.inventory = Bag::from([("ale".to_string(), 12), ("bread".to_string(), 6), ("candle".to_string(), 8), ("tabor".to_string(), 1)]);
        let before = edda.coins;
        begin(&mut w, &c, "edda", Action::Craft { recipe: "hold_revel".into(), times: 1 }, "", &mut log).unwrap();
        w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
        complete(&mut w, &c, "edda", &mut log);
        assert_eq!(w.characters["brann"].coins, 0);
        assert!(w.characters["edda"].coins >= before + 5);
        assert!(w.characters["brann"].asleep);
    }
}
