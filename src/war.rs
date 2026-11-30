//! The tally of a war (grand strategy, the user, Nov 8 and 10 2026): wars ran on for twenty
//! sessions with nothing to end them. Each war between two peoples keeps a score: a foe slain, a
//! wagon taken, a building burnt, land held and a home besieged count for the side that did it. At
//! WIN the leader ends the war on its terms; when both are spent with neither clearly ahead, or after
//! a year at most, it ends by itself. The engine keeps the count; the peoples fight as they did.

use crate::content::Content;
use crate::events::Log;
use crate::state::{World, TRUCE_DAYS};
use std::cmp::Reverse;

/// The lead that ends a war on the leader's terms, and the lead that counts as one at all.
pub const WIN: i32 = 100;
pub const LEAD: i32 = 25;
/// A war lasts a year at most; both sides' weariness (a day each, and their losses) at SPENT ends
/// one that nobody leads.
pub const MAX_DAYS: u64 = 365;
pub const SPENT: u32 = 120;
/// What counts: a foe slain, a wagon taken, a building burnt, each place held, each day of siege.
pub const SLAIN: i32 = 10;
pub const WAGON: i32 = 5;
pub const BURNT: i32 = 3;
pub const HELD: i32 = 15;
/// Peoples at war stand no better than this with each other.
pub const AT_WAR: i32 = -30;
/// Goods a war won without land takes from the loser's store, dearest first: a quarter of a
/// treasury was all it took, and with every treasury near 0 (the Pact's 6 coins, session 1586)
/// a won war came to 1 coin while the Pact's store held the Staff of Power (900c) and its banners.
pub const SPOILS: u32 = 10;

/// What a war won without land takes from `fid`'s store: SPOILS goods, dearest first.
pub fn spoils(world: &World, content: &Content, fid: &str) -> Vec<(String, u32)> {
    let value = |k: &str| content.items.get(k).map_or(0, |d| d.value);
    let mut goods: Vec<(&String, u32)> = world.factions[fid].stockpile.iter().filter(|(k, n)| **n > 0 && value(k) > 0).map(|(k, n)| (k, *n)).collect();
    goods.sort_by_key(|(k, n)| (Reverse(value(k)), Reverse(*n)));
    let mut left = SPOILS;
    goods.into_iter().map_while(|(k, n)| {
        let t = n.min(left);
        left -= t;
        (t > 0).then(|| (k.clone(), t))
    }).collect()
}

/// The war's key ("a|b", in order) and whether `a` is its first side.
fn key(a: &str, b: &str) -> (String, bool) {
    if a < b { (format!("{a}|{b}"), true) } else { (format!("{b}|{a}"), false) }
}

/// `by` did `on` harm worth `n` in their war (nothing, if they are not at war).
pub fn points(world: &mut World, by: &str, on: &str, n: i32) {
    // Harm sours two peoples whether or not they are at war.
    world.relate(by, on, -n);
    if by == on || !world.is_hostile(by, on) {
        return;
    }
    let (k, first) = key(by, on);
    let tick = world.tick;
    let w = world.wars.entry(k).or_insert_with(|| crate::state::War { since: tick, ..Default::default() });
    w.score += if first { n } else { -n };
    w.blows.push((tick, if first { n } else { -n }));
    if w.blows.len() > 20 {
        w.blows.remove(0);
    }
    w.weary[if first { 1 } else { 0 }] += (n / 2).max(1) as u32;
}

/// How a people's war with a foe stands: the tally in its favour (land held counted in) and the war's day.
pub fn standing(world: &World, fid: &str, foe: &str) -> Option<(i32, u64)> {
    let (k, first) = key(fid, foe);
    let w = world.wars.get(&k)?;
    let holds = |a: &str, b: &str| world.places.values().filter(|p| p.owner.as_deref() == Some(b) && p.occupier.as_deref() == Some(a)).count() as i32;
    let score = if first { w.score } else { -w.score } + HELD * (holds(fid, foe) - holds(foe, fid));
    Some((score, (world.tick - w.since) / 24 + 1))
}

/// A line for a people at war, one for each foe: the tally and the day; the night also reads what counts.
pub fn line(world: &World, content: &Content, fid: &str, day: bool) -> Option<String> {
    let foes: Vec<String> = world.factions.get(fid)?.hostile.iter().filter_map(|foe| {
        let (score, days) = standing(world, fid, foe)?;
        let how = match score { 0 => "even".to_string(), s if s > 0 => format!("{s} in your favour"), s => format!("{} against you", -s) };
        // The night sees what winning would take of theirs: a prize to plan for.
        let prize: Vec<String> = if day { vec![] } else { spoils(world, content, foe).iter().take(3).map(|(k, n)| format!("{n} {}", content.item_name(k))).collect() };
        let prize = if prize.is_empty() { String::new() } else { format!(" (their store's dearest: {})", prize.join(", ")) };
        Some(format!("{}: {how}, day {days}{prize}", world.people_name(foe)))
    }).collect();
    if foes.is_empty() {
        return None;
    }
    let rules = if day { String::new() } else {
        format!(" A foe slain counts {SLAIN}, a wagon taken {WAGON}, a building burnt {BURNT}, each place held {HELD}, each day their home is besieged 1. At {WIN} the leader ends the war on its terms (the land it claims of the loser's becomes its own, held or not; with no claim, the {SPOILS} dearest goods of the loser's store and a quarter of its treasury; land held without a claim goes back); a war nobody leads ends when both are spent, and none lasts past {MAX_DAYS} days.")
    };
    Some(format!("Your people's wars stand: {}.{rules}", foes.join("; ")))
}

/// A people's might: its living folk and its guards and minions, as a fight counts them.
pub fn power(world: &World, content: &Content, fid: &str) -> i32 {
    world.characters.values().filter(|c| c.alive && c.faction == fid).map(|c| crate::actions::strength(c, content)).sum::<i32>()
        + world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid)).map(|m| world.minion_strength(m)).sum::<i32>()
}

/// The people half again as mighty as the next, if one is, with its might and the next's (the user,
/// Nov 15 2026: the Pact, twelve living to the Brotherhood's four, "everything goes to them now";
/// the others are to band against the strongest, as in EU4's coalitions, not the strong be held back).
pub fn dominant(world: &World, content: &Content) -> Option<(String, i32, i32)> {
    let mut all: Vec<(i32, &String)> = world.factions.keys().filter(|f| crate::wyrm::of_people(world, f).is_none()).map(|f| (power(world, content, f), f)).collect();
    all.sort_by_key(|x| Reverse(x.0));
    match all.as_slice() {
        [(p, f), (q, _), _, ..] if *q > 0 && *p >= q * 3 / 2 => Some(((*f).clone(), *p, *q)),
        _ => None,
    }
}

/// The night's word on the balance: the strongest is feared, and the others warm to each other.
pub fn balance_line(world: &World, content: &Content, fid: &str) -> String {
    let Some((top, p, q)) = dominant(world, content) else { return String::new() };
    if top == fid {
        return format!("Your people stands mightiest in the valley ({p} in folk and guards, the next {q}): the others fear you, and each day their fear warms them to one another; gifts, trade and treaties with one may keep them apart.\n");
    }
    let foes: Vec<String> = world.factions[&top].hostile.iter().filter(|h| *h != fid).map(|h| world.people_name(h)).collect();
    let foes = if foes.is_empty() { String::new() } else { format!(" At war with it now: {}.", foes.join(", ")) };
    format!("{} stands mightiest in the valley ({p} in folk and guards, the next {q}, yours {}): fear of it warms the other peoples to one another each day, and allied, each comes to the other's defense.{foes}\n", world.people_name(&top), power(world, content, fid))
}

/// Each dawn: wars begun are counted from now, a day wearies both sides, a siege counts, and a war
/// won, spent or a year old ends, with a truce as any peace has.
pub fn dawn(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    // Old grudges and old favours fade: a step toward nothing every seventh day.
    if (tick / 24) % 7 == 0 {
        // Not the grudges against a people that took a home of late (path-ladders §6b).
        let infamous: Vec<String> = world.factions.iter().filter(|(_, f)| f.takings.iter().any(|t| t + crate::state::INFAMY_DAYS * 24 > tick)).map(|(k, _)| k.clone()).collect();
        for (k, r) in world.relations.iter_mut() {
            if *r >= 0 || !k.split('|').any(|f| infamous.iter().any(|i| i == f)) {
                *r -= r.signum();
            }
        }
        world.relations.retain(|_, r| *r != 0);
    }
    // Fear of the mightiest draws the others together, a step a day.
    if let Some((top, _, _)) = dominant(world, content) {
        let rest: Vec<String> = world.factions.keys().filter(|f| **f != top && crate::wyrm::of_people(world, f).is_none()).cloned().collect();
        for (i, a) in rest.iter().enumerate() {
            for b in &rest[i + 1..] {
                world.relate(a, b, 1);
            }
        }
    }
    let pairs: Vec<(String, String)> = world.factions.iter().flat_map(|(a, f)| f.hostile.iter().filter(move |b| a < *b).map(move |b| (a.clone(), b.clone()))).collect();
    world.wars.retain(|k, _| pairs.iter().any(|(a, b)| &key(a, b).0 == k));
    for (a, b) in pairs {
        if !world.factions.contains_key(&b) {
            continue;
        }
        // Peoples at war stand ill however long ago it began: a war older than the count read "stands 0".
        let r = world.relation(&a, &b);
        if r > AT_WAR {
            world.relate(&a, &b, AT_WAR - r);
        }
        let sieged = |f: &str| world.factions[f].besieged as i32;
        let (sa, sb) = (sieged(&a), sieged(&b));
        let w = world.wars.entry(key(&a, &b).0).or_insert_with(|| crate::state::War { since: tick, ..Default::default() });
        w.score += sb - sa;
        w.weary[0] += 1;
        w.weary[1] += 1;
        let (weary, aims) = (w.weary, w.aim.clone());
        let (score, days) = standing(world, &a, &b).unwrap();
        let (won, old, spent) = (score.abs() >= WIN, days > MAX_DAYS, weary[0] >= SPENT && weary[1] >= SPENT);
        if !won && !old && !(spent && score.abs() < LEAD) {
            continue;
        }
        let (names, until) = ((world.people_name(&a), world.people_name(&b)), tick + TRUCE_DAYS * 24);
        let truce = format!("neither may make war on the other until Day {}", until / 24 + 1);
        let text = if score.abs() >= LEAD {
            let (win, lose, aim) = if score > 0 { (&a, &b, &aims[0]) } else { (&b, &a, &aims[1]) };
            let (wn, ln) = if score > 0 { (&names.0, &names.1) } else { (&names.1, &names.0) };
            // The leader's terms: the land it claims of the loser's, held or not, unless it would rather have coin;
            // with no claim, coin. Land held without a claim goes back with the peace (a claim is what a war
            // is for: the user, Nov 10 2026, found it weak while any place held was as good).
            // An ally's claim goes back to the ally (path-ladders §6b: a fallen friend's home won back for it).
            let land = if aim == "tribute" { vec![] } else { world.claimed(win, lose) };
            let terms = match land.is_empty() {
                false => {
                    let mut names = vec![];
                    for (pid, by) in &land {
                        let to = if by == win { String::new() } else { format!(" (back to {})", world.people_name(by)) };
                        let p = world.places.get_mut(pid).unwrap();
                        (p.owner, p.occupier) = (Some(by.clone()), None);
                        names.push(format!("{}{to}", p.name));
                        // The loser keeps a claim to what it lost: a cause to come back for it.
                        world.claims.insert(pid.clone(), lose.to_string());
                    }
                    format!("{wn} win {}, and {ln} keep a claim to it", names.join(", "))
                }
                true => {
                    let coins = world.factions[lose].treasury / 4;
                    let goods = spoils(world, content, lose);
                    world.factions.get_mut(lose).unwrap().treasury -= coins;
                    world.factions.get_mut(win).unwrap().treasury += coins;
                    for (k, n) in &goods {
                        crate::state::bag_take(&mut world.factions.get_mut(lose).unwrap().stockpile, k, *n);
                        *world.factions.get_mut(win).unwrap().stockpile.entry(k.clone()).or_default() += n;
                    }
                    let goods: Vec<String> = goods.iter().map(|(k, n)| format!("{n} {}", content.item_name(k))).collect();
                    let goods = if goods.is_empty() { String::new() } else { format!(" and yield from their store {}", goods.join(", ")) };
                    format!("{ln} pay {wn} {coins} coins from their treasury{goods}")
                }
            };
            format!("The war between {wn} and {ln} ends on {wn}'s terms after {days} days, the tally {} in their favour: {terms}; {truce}.", score.abs())
        } else {
            let why = if old { "a year of war is the most the valley bears" } else { "both peoples are spent and neither leads" };
            format!("The war between {} and {} ends after {days} days with no winner: {why}; {truce}.", names.0, names.1)
        };
        world.peace(&a, &b, until);
        world.wars.remove(&key(&a, &b).0);
        log.push(tick, "council", None, &[], text);
    }
}

/// The voice's wish for a war's end ("pact=land", "=tribute", "=any"), kept with the war.
pub fn aim(world: &mut World, fid: &str, foe: &str, what: &str) {
    let (k, first) = key(fid, foe);
    if let Some(w) = world.wars.get_mut(&k) {
        w.aim[if first { 0 } else { 1 }] = if what == "tribute" || what == "land" { what.to_string() } else { String::new() };
    }
}

/// The court's word on others (Ossi, Nov 30 2026: court never forces another people; asks are asks):
/// "vel=guarantee" swears before the valley to defend Vel (war on it is war with us), "vel=off" takes it
/// back; "vel=embargo pact" asks Vel, an ally or treaty partner, to trade no more with the Pact, and
/// "vel=embargo off" lets it go. Both need a hall of guarantees; it guarantees one people a level.
pub fn court(world: &mut World, content: &Content, fid: &str, text: &str, log: &mut Log) -> Result<String, String> {
    let (other, what) = text.split_once('=').ok_or("say whom and what: vel=guarantee")?;
    let (x, what) = (crate::actions::find_faction(world, other), what.trim().to_lowercase());
    if x == fid || !world.factions.contains_key(&x) {
        return Err(format!("no other people '{other}'"));
    }
    let hall = crate::state::power(world, content, fid, "guarantee");
    if hall == 0 {
        return Err("guarantees and embargo asks are sworn in a hall of guarantees (court 40), and your people keeps none".into());
    }
    let (tick, me, them) = (world.tick, world.people_name(fid), world.people_name(&x));
    let said = match what.split_once(' ').unwrap_or((what.as_str(), "")) {
        ("guarantee", _) => {
            let f = &world.factions[fid];
            if f.guarantees.contains(&x) {
                return Err(format!("{me} already guarantee {them}"));
            }
            if f.guarantees.len() as u32 >= hall || world.is_hostile(fid, &x) {
                return Err(format!("a hall of guarantees swears for one people a level and never for a foe at war ({me} guarantee {})", f.guarantees.len()));
            }
            world.factions.get_mut(fid).unwrap().guarantees.push(x.clone());
            log.push(tick, "council", None, &[], format!("{me} guarantee {them} before the valley: whoever makes war on {them} is at war with {me}."));
            format!("guarantee {them}")
        }
        ("off", _) => {
            world.factions.get_mut(fid).unwrap().guarantees.retain(|g| *g != x);
            log.push(tick, "council", None, &[], format!("{me} no longer guarantee {them}."));
            format!("take back its guarantee of {them}")
        }
        ("embargo", "off") => {
            world.embargoes.remove(&format!("{fid}>{x}"));
            format!("ask {them} no embargo")
        }
        ("embargo", on) => {
            let y = crate::actions::find_faction(world, on);
            let bound = world.factions[fid].allies.contains(&x) || world.treaty(fid, &x).is_some();
            if !bound || y == fid || y == x || !world.factions.contains_key(&y) {
                return Err(format!("an embargo is asked of an ally or treaty partner, on a third people ({them} on '{on}')"));
            }
            world.embargoes.insert(format!("{fid}>{x}"), y.clone());
            let yn = world.people_name(&y);
            log.push_data(tick, "council", None, &[], format!("{me} ask {them} to trade no more with {yn}: an embargo, theirs to agree to, keep in secret breach or refuse."), serde_json::json!({"news_for": x}));
            format!("ask {them} to trade no more with {yn}")
        }
        _ => return Err("guarantee, off, embargo <people> or embargo off".into()),
    };
    Ok(said)
}

/// A people that makes war on one guaranteed is at war with each guarantor too (not one it is the guarantor of).
pub fn guarantors(world: &mut World, by: &str, on: &str, log: &mut Log) {
    let g: Vec<String> = world.factions.iter().filter(|(g, f)| *g != by && f.guarantees.iter().any(|x| x == on) && !f.hostile.iter().any(|h| h == by)).map(|(g, _)| g.clone()).collect();
    for g in g {
        world.war(&g, by);
        log.push(world.tick, "council", None, &[], format!("{} keep their guarantee of {}: they are at war with {}.", world.people_name(&g), world.people_name(on), world.people_name(by)));
    }
}

/// Each dawn an embargo agreed to (the asked people shuns the third's trade) and broken yesterday by trade or gift
/// may come out: the likelier the asker's court (court 40, a tenth more a level).
pub fn embargoes(world: &mut World, content: &Content, log: &mut Log) {
    let day = world.tick / 24;
    world.embargoes.retain(|k, y| k.split_once('>').is_some_and(|(a, b)| [a, b, y.as_str()].iter().all(|f| world.factions.contains_key(*f))));
    for (k, y) in world.embargoes.clone() {
        let (asker, asked) = k.split_once('>').unwrap();
        let agreed = world.factions[asked].toward.get(&y).is_some_and(|t| t.trade == "shun");
        let pair = if asked < y.as_str() { format!("{asked}|{y}") } else { format!("{y}|{asked}") };
        let odds = 0.3 + 0.1 * crate::state::power(world, content, asker, "guarantee") as f32;
        if agreed && world.warmed.get(&pair) == Some(&(day - 1)) && rand::random::<f32>() < odds {
            world.relate(asker, asked, -10);
            let text = format!("{} find out that {} traded with {} yesterday, though they agreed to {}'s embargo.", world.people_name(asker), world.people_name(asked), world.people_name(&y), world.people_name(asker));
            log.push_data(world.tick, "council", None, &[], text, serde_json::json!({"news_for": asker}));
        }
    }
}
