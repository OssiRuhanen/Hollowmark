//! What a character sees. Day view: compact, concrete options plus hints for
//! what their goals still need. Night view: the day's events for reflection
//! and planning.

use crate::actions::{self, Choice, bag_text_coins, skill_level};
use crate::content::{Bag, Content};
use crate::state::*;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// Where one short of something finds it: their people's store, stalls and packs here, and what grows here.
/// Aldric died of fever in Ashford, carrying no salve, beside a stockpile holding 78; Rufus died of
/// fever at the Crossroads beside Hesk's bandages at 5 coins (session 219), then starved there
/// with no coin, offering trades nobody took, two days from his people's store of food (session 231).
fn help_near(world: &World, content: &Content, c: &Character, want: impl Fn(&crate::content::ItemDef) -> bool) -> Vec<String> {
    let ok = |k: &String| content.items.get(k).is_some_and(&want);
    let mut out = Vec::new();
    if let Some(f) = world.factions.get(&c.faction) {
        let held: Vec<String> = f.stockpile.iter().filter(|(k, n)| **n > 0 && ok(k)).take(4).map(|(k, n)| format!("{n} {}", content.item_name(k))).collect();
        if !held.is_empty() {
            let at = if f.home == c.place { "here".to_string() } else { format!("at {}", world.place_name(&f.home)) };
            out.push(format!("your people's store {at} holds {} (withdraw)", held.join(", ")));
        }
    }
    for (o, st, pack) in actions::stalls_here(world, c) {
        for (k, _) in st.goods.iter().filter(|(k, n)| **n > 0 && ok(k)).take(2) {
            out.push(format!("{} {}c from {}'s {} (buy)", content.item_name(k), st.prices.get(k).copied().unwrap_or(0), world.char_name(&o), if pack { "pack" } else { "stall" }));
        }
    }
    // Those here to ask, awake and by the name they go by: the hidden, the departed, sleepers and a mask's wearer were named (Oct 29 2026).
    let carry: Vec<String> = actions::present(world, &c.id).into_iter().filter(|o| !o.asleep && o.inventory.keys().any(|k| ok(k) && !o.wares.contains_key(k) && actions::shown(world, o, k) > 0)).map(|o| world.char_name(&o.id)).collect();
    if !carry.is_empty() {
        out.push(format!("{} {} some (ask in talk that they cry it for sale)", carry.join(", "), if carry.len() == 1 { "carries" } else { "carry" }));
    }
    if let Some(p) = world.places.get(&c.place) {
        for r in p.resources.iter().filter(|r| r.def.stock >= 1.0 && ok(&r.def.item)) {
            out.push(format!("{} grows here (gather, free)", content.item_name(&r.def.item)));
        }
    }
    out
}

fn need_word(v: f32) -> &'static str {
    match v as i32 {
        0..=39 => "fine",
        40..=64 => "noticeable",
        65..=84 => "strong",
        _ => "desperate",
    }
}

/// Enemy minions holding a place, in a few words: "; held by 3 skeletons of House of Vel, strength 12 (you
/// alone win about 95%)". The Pact turned from the Split Crag's stone 'held by 3 sellswords, strength 56',
/// none of them under 160, and fought no hold in 20 sessions (w1, session 1289): the odds are theirs to see.
fn enemy_hold(world: &World, content: &Content, c: &Character, place: &str) -> String {
    let held: Vec<String> = world
        .factions
        .iter()
        .filter(|(fid, _)| world.is_hostile(fid, &c.faction))
        .filter_map(|(fid, f)| {
            let ids = crate::creatures::holders(world, fid, place);
            let kind = world.creatures.iter().find(|m| Some(&m.id) == ids.first())?.kind.clone();
            let loot: u32 = world.creatures.iter().filter(|m| ids.contains(&m.id)).flat_map(|m| m.carrying.values()).sum();
            let loot = if loot > 0 { format!(", carrying {loot} goods taken from travellers") } else { String::new() };
            let mut fs = crate::combat::guards(world, content, fid, place, 1);
            fs.push(crate::combat::person(c, content, 0, "steady", ""));
            let odds = crate::combat::percent(crate::combat::chance(&fs));
            Some(format!("{} {kind}{} of {}, strength {} (you alone win {odds}){loot}", ids.len(), if ids.len() > 1 { "s" } else { "" }, f.name, crate::creatures::holders_strength(world, &ids)))
        })
        .collect();
    if held.is_empty() { String::new() } else { format!("; held by {}", held.join(" and ")) }
}

/// What all of `c`'s people not already at `home` add to a raid there, gathered as one heist.
fn heist_help(world: &World, content: &Content, c: &Character, home: &str) -> i32 {
    crate::creatures::band_strength(world, content, &world.characters.values().filter(|m| m.alive && m.faction == c.faction && m.id != c.id && !(m.place == home && !actions::travelling(m))).map(|m| m.id.clone()).collect::<Vec<_>>())
}

/// Who could make a recipe one cannot yet: order it from them, or practise up to it.
fn makers(world: &World, content: &Content, c: &Character, rid: &str) -> String {
    let r = &content.recipes[rid];
    // Only peoples whose path has reached the recipe's rank: Aki ordered garrison biscuit of Will
    // eight times (up to 120 coins) and Stellari of the Pact at 200, told Will could make it,
    // while no people stood at land rank 15 (session 1677).
    let path = content.path_of(&r.skill).filter(|_| r.path_rank > 0);
    // One's own people's makers lacking an input even with the store are named with the lack, not as
    // makers to order of: told "order it from Beard", Pact folk ordered damask of Beard 18 times,
    // and each time he lacked the 1 star iron (session 2052).
    let store = world.factions.get(&c.faction).map(|f| f.stockpile.clone()).unwrap_or_default();
    let lack_of = |o: &Character| -> String {
        if o.faction != c.faction { return String::new(); }
        r.inputs.iter().filter(|(k, n)| *k != COINS && store.get(*k).copied().unwrap_or(0) + o.inventory.get(*k).copied().unwrap_or(0) < **n)
            .map(|(k, _)| content.item_name(k)).collect::<Vec<_>>().join(", ")
    };
    let mut who: Vec<(u32, String, String)> = world.characters.values()
        // Session 2336: Beard sat in the Brotherhood's gaol till Day 9222, making only for his captors,
        // and was named first for coffers and hoops; three of the Library ordered of him after his arrest.
        .filter(|o| o.alive && o.id != c.id && o.gaoled <= world.tick && skill_level(o, &r.skill) >= r.min_skill && r.factions.iter().all(|f| *f == o.faction) && (r.species.is_empty() || r.species.contains(&o.species)))
        .filter(|o| path.is_none_or(|p| world.path_rank(content, &o.faction, p) >= r.path_rank))
        .map(|o| (skill_level(o, &r.skill), format!("{} [{}] ({} {})", o.name, o.id, r.skill, skill_level(o, &r.skill)), lack_of(o)))
        .collect();
    who.sort_by(|a, b| b.0.cmp(&a.0));
    let (short, who): (Vec<_>, Vec<_>) = who.into_iter().partition(|m| !m.2.is_empty());
    let short = short.first().map_or(String::new(), |f| format!("; {} of your people could make it but lack {} even with your store: get that first",
        short.iter().take(3).map(|m| m.1.as_str()).collect::<Vec<_>>().join(", "), f.2));
    // Only crafts one may do now: Mordekai, told to practise by call_wraith with no room for
    // another minion, tried it ten times (sessions 405-410).
    // Those one has the goods for come first, the rest say what they take: Corvin, told to
    // practise glazing by melt_glass with no quicklime or stone, tried it hour after hour (session 473).
    let have = crate::actions::usable_bag(world, c);
    let mut learn: Vec<(bool, String)> = content.recipes.iter()
        .filter(|(k, x)| x.skill == r.skill && crate::actions::can_craft(world, content, c, k))
        .map(|(k, x)| match x.inputs.iter().all(|(i, n)| have.get(i).copied().unwrap_or(0) >= *n) {
            true => (false, k.clone()),
            false => (true, format!("{k} (takes {})", content.bag_text(&x.inputs))),
        })
        .collect();
    learn.sort();
    let learn: Vec<String> = learn.into_iter().take(3).map(|l| l.1).collect();
    let learn = if learn.is_empty() { String::new() } else { format!("; or practise {} by {}", r.skill, learn.join(", ")) };
    if who.is_empty() && !short.is_empty() {
        format!("{}{learn}", &short[2..])
    } else if who.is_empty() {
        let rank = path.map_or(String::new(), |p| format!(" (it opens at a people's {} path rank {})", content.paths[p].name, r.path_rank));
        format!("nobody in the valley can make it yet{rank}{learn}")
    } else {
        format!("order it from {}{short}{learn}", who.iter().take(3).map(|m| m.1.as_str()).collect::<Vec<_>>().join(", "))
    }
}

/// What one saw at a place: "Tidewood (Day 1850): on the ground 320 plank, 250 stone; Hesk's
/// stall sells bread 4c (3)", and with `stock` what was left to gather.
pub fn seen_text(world: &World, content: &Content, pid: &str, s: &Seen, stock: bool) -> String {
    let mut parts = vec![];
    if !s.ground.is_empty() {
        let mut goods: Vec<(&String, &u32)> = s.ground.iter().collect();
        goods.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
        let more = goods.len().saturating_sub(5);
        let top: Bag = goods.into_iter().take(5).map(|(k, n)| (k.clone(), *n)).collect();
        let more = if more > 0 { format!(" and {more} other kinds") } else { String::new() };
        parts.push(format!("on the ground {}{more}", bag_text_coins(content, &top)));
    }
    for (o, st) in &s.stalls {
        let wares: Vec<String> = st.goods.iter().take(4).map(|(k, n)| format!("{} {}c ({n})", content.item_name(content.sold_as(k)),st.prices.get(k).copied().unwrap_or(0))).collect();
        parts.push(format!("{}'s stall sells {}", world.char_name(o), wares.join(", ")));
    }
    if let Some(b) = s.stock.as_ref().filter(|b| stock && !b.is_empty()) {
        parts.push(format!("left to gather {}", content.bag_text(b)));
    }
    format!("{} (Day {}): {}", world.place_name(pid), day_of(s.tick), if parts.is_empty() { "nothing to take".into() } else { parts.join("; ") })
}

/// The places one knows goods lie or are sold, a fortune on the ground first, then the newest.
pub fn seen_lines(world: &World, content: &Content, c: &Character, max: usize) -> Vec<String> {
    let mut seen: Vec<(&String, &Seen)> = c.seen.iter().filter(|(_, s)| !s.ground.is_empty() || !s.stalls.is_empty()).collect();
    // 20,000 coins and the Kings' Great Seal lay 117 days at the Old Delving, known to all 25
    // of the living, while each night named only the 8 places seen last, mostly stalls (session 887).
    // 2500 coins lay at the Foundered Barge 3 sessions, known to all 29 but named last behind four
    // towns' stalls, while four sought a 1500-coin purse by shows (worth 3574, session 1145).
    seen.sort_by_key(|(_, s)| (fresh_worth(world, content, s) < 1000, std::cmp::Reverse(s.tick)));
    seen.into_iter().take(max).map(|(pid, s)| seen_text(world, content, pid, s, false)).collect()
}

/// What lay on the ground when seen, in coins, fading with the days since: Crowfield's 1500 coins
/// (gone, seen Day 5233) and piles from Days 4140-4475 filled all five places, while the grain
/// wagon's 120 wheat and 40 salt meat at the Crossroads, told to all on Day 5396, went unnamed for
/// three sessions of winter hunger and Roadman George starved 5h off (session 1379).
fn fresh_worth(world: &World, content: &Content, s: &Seen) -> u64 {
    ground_worth(content, s) * 240 / (240 + world.tick.saturating_sub(s.tick))
}

fn ground_worth(content: &Content, s: &Seen) -> u64 {
    s.ground.iter().map(|(k, n)| *n as u64 * if k == COINS { 1 } else { content.items.get(k).map_or(0, |d| d.value) as u64 }).sum()
}

/// The fortunes one knows lie on the ground (worth 1000 or more, seen in the last 30 days),
/// freshest worth first: the ground seen left the night with no_rare_rolls (session 1483), and
/// 1,800 coins lay at the Wolf-Queen's Cairn six sessions, known to all 29 living and named in no
/// night (sessions 1562-1568).
pub fn fortune_lines(world: &World, content: &Content, c: &Character, max: usize) -> Vec<String> {
    // So is a pile holding what one's goals lack, first: the pilgrim cog's 40 candles, 30 tanned leather
    // and 8 holy water (worth 430) lay at the Pearl Shoals three sessions, seen by all 30 living, while
    // Aurelia's goal sought two candles to bless holy water and no night named the wreck (session 1625).
    let have = actions::usable_bag(world, c);
    let mut lack = Bag::new();
    for t in c.mind.goals.iter().flat_map(|g| &g.targets) {
        let need: Bag = t.craft.as_ref().and_then(|r| content.recipes.get(r)).map(|r| r.inputs.clone())
            .or_else(|| t.have.clone())
            .or_else(|| t.build.as_ref().and_then(|b| content.buildings.get(b)).map(|b| b.cost.iter().map(|(k, n)| (k.clone(), (*n).min(20))).collect()))
            .unwrap_or_default();
        for (k, n) in need {
            let short = n.saturating_sub(have.get(&k).copied().unwrap_or(0));
            if short > 0 { lack.insert(k.clone(), short.max(lack.get(&k).copied().unwrap_or(0))); }
        }
    }
    let wanted = |s: &Seen| s.ground.iter().any(|(k, n)| lack.get(k).is_some_and(|l| n >= l));
    let recent = |s: &Seen| world.tick.saturating_sub(s.tick) <= 30 * 24 && (ground_worth(content, s) >= 1000 || wanted(s));
    let mut f: Vec<(bool, u64, &String, &Seen)> = c.seen.iter().filter(|(_, s)| recent(s)).map(|(pid, s)| (!wanted(s), fresh_worth(world, content, s), pid, s)).collect();
    f.sort_by_key(|x| (x.0, std::cmp::Reverse(x.1)));
    f.into_iter().take(max).map(|(_, _, pid, s)| seen_text(world, content, pid, &Seen { tick: s.tick, ground: s.ground.clone(), ..Default::default() }, false)).collect()
}

/// How much of `item` `c` knows is left to gather at a place, and since which tick: now where
/// they stand, else as they last saw it; None if they never looked. What grows where is common
/// knowledge, how much of it is left is not.
fn known_left(world: &World, c: &Character, pid: &str, item: &str) -> Option<(u32, u64)> {
    // So do one's people's minions where they stand: the Brotherhood's leaders were told "about 48 by now"
    // of the Saw-Mill their own 4 minions held bare, and sent them back there (session 1134).
    if pid == c.place || world.creatures.iter().any(|m| m.place == pid && m.faction.as_deref() == Some(c.faction.as_str())) {
        return Some((world.places[pid].resources.iter().filter(|r| r.def.item == item).map(|r| r.def.stock.floor() as u32).sum(), world.tick));
    }
    // Wild land refills, and everyone knows it does: Alban, 1507 stone short for the Stair wall,
    // was sent 5h to "The Deep Stair (1 left on Day 3853)", 40 there now, while Gullcliff Mine 2h
    // off, seen bare on Day 4046, held 90 and went unnamed (session 1113). Guess at half pace;
    // the tick then is now, which the labels read as "about N by now".
    let s = c.seen.get(pid)?;
    let n = s.stock.as_ref()?.get(item).copied().unwrap_or(0) as f32;
    let days = (world.tick - s.tick.min(world.tick)) as f32 / 24.0;
    let wild = world.places.get(pid).into_iter().flat_map(|p| &p.resources).filter(|r| r.def.item == item && r.building.is_none());
    let (max, regen) = wild.fold((0.0, 0.0), |(m, g), r| (m + r.def.max, g + r.def.regen_per_day));
    let guess = (n + regen * days / 2.0).min(max.max(n)).floor();
    Some(if guess > n { (guess as u32, world.tick) } else { (n as u32, s.tick) })
}

fn left_text(world: &World, n: u32, t: u64) -> String {
    if t == world.tick { format!("about {n} by now") } else { format!("{n} left on Day {}", day_of(t)) }
}

/// Where can an item be obtained? Used for "missing X" hints.
pub fn sources(world: &World, content: &Content, c: &Character, item: &str) -> Vec<String> {
    // Hester, 190 of 200 stone in her cart, was shown 9 quarries and 8 pit sites for
    // the last 10, a thousand characters (session 117): only the nearest few are named.
    let (mut gather, mut pits) = (vec![], vec![]);
    let hours = world.distances(&c.place, &c.id);
    for (pid, p) in &world.places {
        let Some(&dist) = hours.get(pid) else { continue };
        // Only what one may gather: Grist was told "gather at Grey Quarry (here, 120 left)" of
        // Severine's own stone pit, and tried gather_stone and mine_stone as recipes (session 476).
        // Nor the deep water a ship works, to one with none: "Smugglers' Stair (here, 120 left)" sent the
        // shipless after the cove's fish there, and they tried gather_fish as a recipe (session 1484).
        // Nor another people's held land: Iven, told "gather at The Black Oak Moss (here, 8 left)" of the
        // League's oak, tried rig_gin_pole 11 times short of a bole he could not gather (session 1920).
        let open = |r: &&crate::state::Resource| r.building.is_none_or(|id| p.buildings.iter().any(|b| b.id == id && b.open_to(c) && b.fee_for(c) <= c.coins)) && actions::untooled(content, c, r).is_none() && actions::held_from(world, c, pid, r).is_none();
        let left: f32 = p.resources.iter().filter(|r| r.def.item == item).filter(open).map(|r| r.def.stock.floor()).sum();
        let grows = p.resources.iter().filter(|r| r.def.item == item).any(|r| open(&r));
        if !grows && dist <= 12 {
            if let Some(why) = p.resources.iter().filter(|r| r.def.item == item && r.def.stock >= 1.0).find_map(|r| actions::held_from(world, c, pid, r)) {
                let at = if dist == 0 { "here".to_string() } else { format!("{dist}h away") };
                gather.push((dist + 1, format!("{} at {} ({at}) is {why}", content.item_name(item), p.name)));
            }
        }
        // Mordekai sent skeletons to "gather at Ashford (0 left)" five times in a session.
        // Elsewhere only what one saw is counted; a place never looked at is named as unknown.
        if *pid == c.place && left >= 1.0 {
            let full = if actions::gather_room(world, content, c, item) == 0 { "; your pack is full: store or sell first" } else { "" };
            gather.push((dist, format!("gather at {} (here, {left} left{}{full})", p.name, enemy_hold(world, content, c, pid))));
        } else if let Some(r) = p.resources.iter().filter(open).find(|r| *pid == c.place && r.def.item == item && (r.building.is_some() || r.def.regen_per_day > 0.0)) {
            // Jack, the Pact's hens' nests at Bloodbriar gathered bare, was sent to explore four wild
            // countries for eggs 30 times and stored the same eggs again and again (sessions 1097-1098).
            // Name the source that refills: Bennet was told "the sealed tithe granary (never refills) refills at
            // dawn" of the Athenaeum's sown fields and tried to sow and take wheat 5 times (session 1968).
            let when = if r.building.is_some() { "at dawn" } else { "day by day" };
            let what = if r.def.source.is_empty() { "it" } else { r.def.source.as_str() };
            gather.push((dist, format!("gather at {} (here, none left now: {what} refills {when})", p.name)));
        } else if let Some(r) = p.resources.iter().find(|r| *pid == c.place && r.def.item == item && r.def.stock >= 1.0 && actions::untooled(content, c, r).is_some() && r.building.is_none_or(|id| p.buildings.iter().any(|b| b.id == id && b.open_to(c)))) {
            // The League's empty store sent them 2h off for stone 20 times, the lighter wharf's 84 here unnamed for want of a ship (session 1976).
            gather.push((dist, format!("gather at {} (here, {} left, {})", p.name, r.def.stock.floor(), actions::tool_ways(world, content, c, &r.def.skill).replacen("a ", "once you carry a ", 1))));
        } else if *pid != c.place && grows {
            match known_left(world, c, pid, item) {
                Some((0, _)) => {}
                // A near-bare place counts 3h farther: the Pact's sites, 1,600 stone short, were sent to the
                // Split Crag's 14 (2h) while the Giants' Delf held 400 untouched 3h off (sessions 1870-1874).
                // The barer, the farther: Mirelake's 3 iron ore (2h) still came first, so the 13 hands of the Pact's
                // foundry waited on 76 ore and ordered it of one another, while the Crowfield's 60 lay unclaimed (session 1930).
                Some((n, t)) => gather.push((dist + if n < 20 { (20 - n as u64) / 2 + 1 } else { 0 }, format!("gather at {} ({dist}h away; {}{})", p.name, left_text(world, n, t), enemy_hold(world, content, c, pid)))),
                None => gather.push((dist, format!("gather at {} ({dist}h away; amount unseen{})", p.name, enemy_hold(world, content, c, pid)))),
            }
        }
        // Nobody thought of a stone pit while the quarry sat empty: name it where it could go.
        // A kiln burns charcoal from woodland, so the land need not be the item it gives.
        for (bid, d) in content.buildings.iter().filter(|(_, d)| d.resource.as_ref().is_some_and(|r| r.item == item)) {
            // A path's opening that needs no land goes where none grows: the bedrock gallery went unlaid
            // 19 sessions while the Pact stood at forge 20, its sites 2,000 stone short (session 1893).
            let land_ok = match &d.needs_land {
                Some(land) => p.resources.iter().any(|r| r.building.is_none() && &r.def.item == land),
                None => d.path_rank > 0 && !p.resources.iter().any(|r| r.def.item == item),
            };
            if !land_ok { continue }
            if actions::build_blocker(world, content, c, pid, bid).is_none() {
                let regen = d.resource.as_ref().map(|r| r.regen_per_day).unwrap_or_default();
                let at = if dist == 0 { "here".to_string() } else { format!("{dist}h away") };
                let price = World::price_text(content, d, &world.top_paths(content, &c.faction));
                pits.push((dist, format!("build a {} at {} ({at}; {price}; +{regen} {item} a day)", d.name, p.name)));
            }
        }
    }
    // Second-hand Mikey tried bark_tan_hides 9 times short of 2 hide, told of the black market 14h
    // off and of butchering cows, never that deer and hares give hide where they graze (session 1065).
    let game: Vec<&crate::content::WildDef> = content.wild.values().filter(|d| d.game && !d.aggressive && d.loot.contains_key(item)).collect();
    let homes: Vec<&String> = world.factions.values().map(|f| &f.home).collect();
    let ground = world.places.iter().filter(|(pid, p)| !game.is_empty() && !p.hidden && !homes.contains(pid)).filter_map(|(pid, p)| {
        // Where one stands, only game that is there now: Alban Morina, starving at the Blackthorn, was
        // told to hunt boar "here" with only a thorn spider about, and died (w1, Day 4704).
        let kinds: Vec<&str> = game.iter().filter(|d| d.haunts.contains(&p.kind))
            .filter(|d| *pid != c.place || world.creatures.iter().any(|m| m.place == c.place && m.faction.is_none() && content.wild.get(&m.kind).is_some_and(|w| w.name == d.name)))
            .map(|d| d.name.as_str()).collect();
        Some((*hours.get(pid)?, p, kinds)).filter(|x| !x.2.is_empty())
    }).min_by_key(|x| x.0);
    if let Some((dist, p, kinds)) = ground {
        let at = if dist == 0 { "here".to_string() } else { format!("{dist}h away") };
        gather.push((dist, format!("hunt {} at {} ({at}; they give {})", kinds.join(" or "), p.name, content.item_name(item))));
    }
    // Ted ordered 33 bear fat of his own folk and the board 8 times for the Pact's undercity, told it
    // "is made, not gathered": only slain bears give it, and a beast that falls on people was never named (session 2324).
    let beast = world.creatures.iter().filter(|m| m.faction.is_none()).filter_map(|m| Some((*hours.get(&m.place)?, m, content.wild.get(&m.kind)?)))
        .filter(|(_, _, d)| d.aggressive && d.loot.contains_key(item)).min_by_key(|x| x.0);
    if let Some((dist, m, d)) = beast {
        let at = if dist == 0 { "here".to_string() } else { format!("{dist}h away") };
        gather.push((dist, format!("hunt the {} at {} ({at}; strength {}; slain, it gives {})", d.name, world.place_name(&m.place), d.strength, content.item_name(item))));
    }
    gather.sort();
    pits.sort();
    let mut out: Vec<String> = gather.into_iter().take(3).chain(pits.into_iter().take(2)).map(|x| x.1).collect();
    // Grey Quarry sat empty while nobody explored past Rustwater Gully for 1400 ticks; the cliffs of stone lie beyond.
    // Only land one does not know may hold it, and not in a pen: eggs lie only in coops, and the
    // Raft-Jam's burst-cask hoops never refill, yet both sent people to explore (session 1097, 66 prompts).
    if !out.iter().any(|s| s.starts_with("gather at")) && world.places.iter().any(|(pid, p)| !world.knows_way(&c.id, pid) && p.resources.iter().any(|r| r.def.item == item && r.building.is_none())) {
        for (pid, p) in world.places.iter().filter(|(pid, _)| world.knows_way(&c.id, pid) && !actions::unknown_roads(world, &c.id, pid).0.is_empty()) {
            let Some(&dist) = hours.get(pid) else { continue };
            let here = if dist == 0 { "here".to_string() } else { format!("{dist}h away") };
            out.push(format!("explore the wild country beyond {} ({here}): unknown land may hold some", p.name));
        }
    }
    // Roadman George tried bind_ruin_annal 11 times a transcript short, told only of his board
    // order; transcripts are copied at a ruin by lens onto parchment, which nothing named (session 1909).
    if item == actions::RUIN_COPY {
        let near = world.places.iter().filter(|(pid, p)| actions::RUIN_KINDS.contains(&p.kind.as_str()) && world.knows_way(&c.id, pid)).filter_map(|(pid, p)| Some((*hours.get(pid)?, &p.name))).min();
        if let Some((dist, name)) = near {
            let lenses: Vec<&str> = content.items.values().filter(|d| d.reads_ruins > 0).map(|d| d.name.as_str()).collect();
            let at = if dist == 0 { "here".to_string() } else { format!("{dist}h away") };
            out.push(format!("explore at {name} ({at}) carrying parchment and a {}: you copy its old writing", lenses.join(" or ")));
        }
    }
    // Alban ordered the same 2 hide four times, told only how to make or steal hide (session 264).
    for o in world.orders.iter().filter(|o| o.by == c.id && o.item == item) {
        // A board order is a wish, not a delivery: Aki crafted 4 times against 2 linen "on its way"
        // that nobody had taken, and 28 of 48 board orders went unfilled (sessions 545-549).
        let state = if o.ready && world.tick < o.due { format!("on its way by runner to {}: do other work", world.place_name(&o.place)) }
            else if o.ready { format!("READY: go to {} to collect", world.place_name(&o.place)) }
            else if o.maker.is_empty() && content.items.get(item).is_some_and(|d| d.found.is_some()) { format!("on the board at {}, taken by nobody: no one makes it, a finder must bring it", world.place_name(&o.place)) }
            // Rufus named Adanneon twice for mirewort, told "name a maker" of a herb nobody makes (session 2340).
            else if o.maker.is_empty() && !content.recipes.values().any(|r| r.outputs.contains_key(item)) { format!("on the board at {}, taken by nobody: no one makes it, it is gathered: raise the pay for others' gatherers or gather it", world.place_name(&o.place)) }
            else if o.maker.is_empty() { format!("on the board at {}, taken by nobody: ask a maker in talk or name one in the order, or get it another way", world.place_name(&o.place)) }
            else { format!("asked of {}, who has not sent it yet; it may never come", world.char_name(&o.maker)) };
        out.insert(0, format!("your order #{} for {} is {state}", o.id, o.count));
    }
    // Vaelith chased the granary's last sunwheat ear 8 times by orders of makers who had none and by
    // the empty store, never told it turns up gathering wheat at farming 70, where Bennet stood at 91 (session 2084).
    if let Some(f) = content.items.get(item).and_then(|d| d.found.as_ref()) {
        let sk = if f.skill.is_empty() { world.places.values().flat_map(|p| &p.resources).find(|r| f.with.contains(&r.def.item)).map_or("", |r| r.def.skill.as_str()) } else { f.skill.as_str() };
        let tool = if f.tool.is_empty() { String::new() } else { format!(", a {} carried", content.item_name(&f.tool)) };
        let who = if skill_level(c, sk) >= f.min_skill { format!("you stand at {}", skill_level(c, sk)) } else {
            world.characters.values().filter(|o| o.alive && o.id != c.id && o.faction == c.faction && skill_level(o, sk) >= f.min_skill).max_by_key(|o| skill_level(o, sk))
                .map_or(format!("none of your people stands there (yours {})", skill_level(c, sk)), |o| format!("{} [{}] of your people stands at {}", o.name, o.id, skill_level(o, sk)))
        };
        out.push(format!("found now and then gathering {} at {sk} {}{tool} ({:.0} in 100 an hour): {who}", f.with.join(" or "), f.min_skill, f.chance * 100.0));
    }
    if let Some(h) = actions::home_holds(world, content, c, item) {
        out.insert(0, h);
    }
    let usable = actions::usable_bag(world, c);
    // Not by spending what is made from it: Nagash, writing a black grimoire for want of bone-black
    // dye, was told to get the dye by burning a black grimoire (Oct 30 2026). Only what is made from it
    // alone: beeswax melts from candle ends but is pressed from comb, and candles from beeswax were
    // never named, so Vaelith and Father Cain hunted tallow for wax candles (session 984).
    let made_from = |k: &String| {
        let mut ways = content.recipes.values().filter(|q| q.outputs.contains_key(k)).peekable();
        ways.peek().is_some() && ways.all(|q| q.inputs.contains_key(item))
            && !world.places.values().any(|p| p.resources.iter().any(|x| &x.def.item == k))
    };
    // The markets one knows: the one here, and one's own people's. No way to a thing named a market, so
    // folk short of plank or stone asked their empty store again (withdraw failed 33% in a copy of w1).
    for (pid, m) in world.markets.iter().filter(|(pid, _)| **pid == c.place || world.factions.get(&c.faction).is_some_and(|f| f.home == **pid)) {
        if let (Some(n), Some(&h), true) = (m.stock.get(item).filter(|n| **n > 0), hours.get(pid), !c.lich && crate::economy::open_to(world, &c.faction, pid)) {
            let at = if h == 0 { "here".to_string() } else { format!("{h}h away") };
            out.push(market_way(world, content, c, pid, &at, *n, item));
        }
    }
    // A craft with an input none can reach goes last: Father Cain, short of beeswax for candles, was told
    // to melt 4 wax candles he lacked, while press_honey from the 14 comb in his people's apiary was cut (session 1084).
    let mut stuck = vec![];
    // Ted, Nick and Jack asked the caravan at Bloodbriar for iron ingots 9 times while it sold 95 iron
    // mail and 13 broken swords the Pact's forge there melts into ingots; crafts went unnamed (session 1104).
    let wares = if world.caravan.kept { &world.caravan.stock } else { &content.caravan.sells };
    let wares = Some(wares).filter(|_| !c.lich && content.caravan.place_now(world.tick) == c.place && content.caravan.stay(world.tick).is_some());
    for (rid, r) in &content.recipes {
        if r.outputs.contains_key(item) && !r.inputs.keys().any(made_from) {
            // Ted, undead, was told to craft bless_holy_water for his Quiet and tried it 3 times:
            // "only the human can" (session 1413). Name who may make it instead.
            let barred = (!r.species.is_empty() && !r.species.contains(&c.species)).then(|| r.species.join(", "))
                .or_else(|| (!r.factions.is_empty() && !r.factions.contains(&c.faction)).then(|| actions::peoples(world, &r.factions)));
            if let Some(who) = barred {
                out.push(format!("{rid} is for the {who} alone: {}", makers(world, content, c, rid)));
                continue;
            }
            let st = r.station.as_ref().map(|s| actions::station_at(world, content, c, s)).unwrap_or_default();
            let mut bought = 0;
            // Brann planned Ashford's keep four nights told "craft smelt_iron", while his own
            // people carried 62 iron ore and 20 charcoal unsmelted; 3 ingots were made (session 108).
            // Hester, best woodcutter in the valley, was told only "Enna Holt carries 1 wood" for a
            // recipe of 2 wood (session 351): a fellow counts only if they carry enough.
            // Adanneon waited a session on a charcoal order for his false keys, told wood lay 8h
            // off at Tidewood, with 3 wood on his own stall beside him (session 354): one's own first.
            let own = |k: &String, short: u32| {
                let at = |pid: &str| hours.get(pid).map_or("far".into(), |&h| if h == 0 { "here".to_string() } else { format!("{h}h away") });
                let name = content.item_name(k);
                world.stalls.get(&c.id).and_then(|st| st.goods.get(k).filter(|m| **m >= short).map(|m| format!("take it back from your own stall at {} ({}): it has {m} {name}", world.place_name(&st.place), at(&st.place))))
                    .or_else(|| actions::home_of(world, content, &c.id).filter(|(pid, _)| *pid != c.place).and_then(|(pid, h)| h.stash.get(k).filter(|m| **m >= short).map(|m| format!("take it out of your home #{} at {} ({}): it holds {m} {name}", h.id, world.place_name(pid), at(pid)))))
            };
            let held: Vec<String> = r.inputs.iter().filter(|(k, n)| usable.get(*k).copied().unwrap_or(0) < **n).filter_map(|(k, need)| {
                own(k, need - usable.get(k).copied().unwrap_or(0)).or_else(|| world.characters.values()
                    .filter(|o| o.alive && o.id != c.id && o.faction == c.faction)
                    .filter_map(|o| o.inventory.get(k).filter(|n| **n >= *need).map(|n| (*n, o)))
                    // Corvin, starving at the Saw-Mill, read "Ilyra carries 4 wood" as wood within reach and
                    // twice failed griddle_bread; she was 17h off at the Athenaeum (session 1900): the nearest, and where.
                    .min_by_key(|(n, o)| (hours.get(&o.place).copied().unwrap_or(u64::MAX), std::cmp::Reverse(*n)))
                    .map(|(n, o)| {
                        let at = match hours.get(&o.place) { Some(0) => "here".to_string(), Some(h) => format!("at {}, {h}h away", world.place_name(&o.place)), None => "far off".to_string() };
                        format!("{} [{}] ({at}) carries {n} {}", o.name, o.id, content.item_name(k))
                    }))
            }).collect();
            // Brann went to the Redscar for a 24-ingot keep and dug stone there, its 80 iron ore
            // untouched, told only "craft smelt_iron from 2 iron ore" (session 113): name the richest seam.
            let mut held = held;
            let named: Vec<String> = r.inputs.keys().filter(|k| held.iter().any(|h| h.ends_with(&content.item_name(k)))).cloned().collect();
            // second_hand, carrying 5 bones, was sent 2h for bones (session 580): only what is short.
            for (k, n) in r.inputs.iter().filter(|(k, n)| !named.contains(k) && usable.get(*k).copied().unwrap_or(0) < **n) {
                if let Some(m) = wares.and_then(|w| w.get(k)).filter(|m| **m >= *n) {
                    held.push(format!("the caravan here sells {m} {} at {}c", content.item_name(k), actions::caravan_asks(content, k)));
                    bought += 1;
                    continue;
                }
                // Mordekai's palisade wanted 44 plank, told wood was "most at Tidewood (13h away)"
                // while his people's stockpile at the Necropolis, 3h off, held 126 (session 270).
                let f = world.factions.get(&c.faction).filter(|f| f.home != c.place);
                if let Some((f, m, h)) = f.and_then(|f| Some((f, f.stockpile.get(k).filter(|m| *m >= n)?, hours.get(&f.home)?))) {
                    held.push(format!("{} stockpile at {} ({h}h away) has {m} {}", f.name, world.place_name(&f.home), content.item_name(k)));
                    continue;
                }
                // Hester stood at a stone pit (43) and a well (120) and was sent to Old Barrow, 9h
                // off, for "most stone", and 6h for "most water" (session 351): name the nearest.
                let best = world.places.iter().filter(|(_, p)| p.resources.iter().any(|x| &x.def.item == k)).filter_map(|(pid, p)| {
                    let known = known_left(world, c, pid, k);
                    hours.get(pid).filter(|_| known.is_none_or(|(n, _)| n >= 10)).map(|&h| (h, std::cmp::Reverse(known.map_or(0, |x| x.0)), p, known))
                }).min_by_key(|x| (x.0, x.1));
                if let Some((h, _, p, known)) = best {
                    let left = match known {
                        Some((n, _)) if h == 0 => format!("here, {n} left"),
                        Some((n, t)) => format!("{h}h away; {}", left_text(world, n, t)),
                        None => format!("{h}h away; amount unseen"),
                    };
                    held.push(format!("nearest {} at {} ({left})", content.item_name(k), p.name));
                } else {
                    // Father Cain walked to the Split Crag and twice to the Eel-Garth for the consecrated grave earth
                    // bless_holy_water takes, told nothing of it: none grows anywhere; it is made by reburial,
                    // and Ashford kept 191 (session 1095). Name how it is made and who keeps it.
                    let name = content.item_name(k);
                    let ok = |q: &crate::content::RecipeDef| !q.inputs.contains_key(item) && (q.species.is_empty() || q.species.contains(&c.species)) && skill_level(c, &q.skill) >= q.min_skill;
                    // Mikey, Archeon and Will ordered 41 ledger boards nobody made, told wax candles came
                    // "by dip_candles from 1 beeswax" or from the League 23h off, while the Pact's store held
                    // 215 honeycomb press_honey makes beeswax of (session 2292): one step on, from one's own.
                    let store = world.factions.get(&c.faction).map(|f| &f.stockpile);
                    let has = |k2: &String, n2: u32| usable.get(k2).copied().unwrap_or(0) >= n2 || store.and_then(|s| s.get(k2)).is_some_and(|m| *m >= n2);
                    let near = |k2: &String, n2: u32| if has(k2, n2) { Some(String::new()) } else {
                        content.recipes.iter().find(|(_, q3)| q3.outputs.contains_key(k2) && ok(q3) && q3.inputs.iter().all(|(k3, n3)| has(k3, *n3)))
                            .map(|(q3, r3)| format!("{} by {q3} from {}, which your people's store holds", content.item_name(k2), content.bag_text(&r3.inputs)))
                    };
                    let ways = content.recipes.iter().filter(|(_, q)| q.outputs.contains_key(k) && ok(q));
                    if let Some((q, r2)) = ways.min_by_key(|(_, r2)| r2.inputs.iter().filter(|(k2, n2)| near(k2, **n2).is_none()).count()) {
                        let deeper: Vec<String> = r2.inputs.iter().filter_map(|(k2, n2)| near(k2, *n2)).filter(|t| !t.is_empty()).collect();
                        let deeper = if deeper.is_empty() { String::new() } else { format!(" ({})", deeper.join("; ")) };
                        held.push(format!("{name} by {q} from {}{deeper}", content.bag_text(&r2.inputs)));
                    }
                    let foe = |fid: &String, o: &Faction| o.hostile.contains(&c.faction) || world.factions.get(&c.faction).is_some_and(|f| f.hostile.contains(fid));
                    if let Some((o, m)) = world.factions.iter().filter(|(fid, o)| **fid != c.faction && !foe(fid, o) && world.knows_way(&c.id, &o.home))
                        .filter_map(|(_, o)| Some((o, *o.stockpile.get(k).filter(|m| **m >= *n)?))).max_by_key(|x| x.1) {
                        let at = hours.get(&o.home).map_or(String::new(), |&h| if h == 0 { " (here)".into() } else { format!(" ({h}h away)") });
                        held.push(format!("{} keeps {m} {name} at {}{at}", o.name, world.place_name(&o.home)));
                    }
                }
            }
            let short = r.inputs.iter().filter(|(k, n)| usable.get(*k).copied().unwrap_or(0) < **n).count();
            let reach = held.len() >= short;
            // Made here of what one has and the caravan here sells, it ranks with the ways here.
            let handy = bought == short && r.station.as_ref().is_none_or(|s| world.station_for(c, s, content).is_some());
            if handy {
                held.push("all at hand here".into());
            } else if actions::top_skills(c).contains(&&r.skill) && r.station.as_ref().is_some_and(|s| world.station_for(c, s, content).is_some()) {
                // Beard, the valley's best smith beside his people's forge, was sent 6 times to buy or
                // take iron mail with 17 coins, told of stalls and the caravan, never of forge_mail (session 1143).
                held.push(format!("your trade, the {} is here", r.station.as_deref().unwrap_or_default()));
            }
            let held = if held.is_empty() { String::new() } else { format!(" ({})", held.join(", ")) };
            // Past one's own hand: name who can make it, so it is ordered rather than given up.
            if skill_level(c, &r.skill) < r.min_skill {
                out.push(format!("{rid} needs {} {} (yours {}): {}", r.skill, r.min_skill, skill_level(c, &r.skill), makers(world, content, c, rid)));
                continue;
            }
            let line = format!("craft {rid} from {}{st}{held}", content.bag_text(&r.inputs));
            if reach { out.push(line) } else { stuck.push(line) }
        }
    }
    out.extend(stuck);
    if let Some(f) = world.factions.get(&c.faction) {
        if let Some(n) = f.stockpile.get(item) {
            let at = hours.get(&f.home).map_or(String::new(), |&h| if h == 0 { " (here)".into() } else { format!(" ({h}h away)") });
            out.push(format!("{} stockpile at {}{at} has {n}", f.name, world.place_name(&f.home)));
        }
        // The House of Vel starved for bones beside Ashford's 24 and never thought to take them.
        for (fid, o) in world.factions.iter().filter(|(fid, o)| world.at_odds(&c.faction, fid) && world.knows_way(&c.id, &o.home)) {
            // One held to defence neither steals nor raids: an enemy's store is no source to them.
            if let Some(n) = o.stockpile.get(item).filter(|n| **n > 0 && (actions::can_command(world, c) || !actions::holds_back(world, c))) {
                let raid = if actions::can_command(world, c) {
                    format!("or order your minions to raid place {} (all yours {} vs their defense {})", o.home, actions::command_strength(world, c), actions::settlement_defense(world, content, fid, &o.home))
                } else {
                    // The ladder, firepot and ram sums stood after every enemy store for every missing
                    // item, 400 characters a prompt (session 466); the raid option and the night say them.
                    // Alban, whose goal was the Pact's chart, read "too strong to raid: you 23 vs 572", himself
                    // alone against its folk awake, while his option said his people by dark would win 67 in
                    // 100 and each pocket 6,900 coins; no raid in session 1397. Away, count as the raid would.
                    let away = c.place != o.home;
                    let sides = if away {
                        actions::raid_by_dark(world, content, c, &o.home).map(|(_, atk, asleep, _)| (atk, asleep))
                    } else {
                        actions::raid_sides(world, content, c, &o.home).map(|(_, atk, def, _, _)| (atk, def))
                    };
                    let slip = if away { actions::slip_by_dark(world, content, c, &o.home) } else { 0 };
                    match sides {
                        _ if slip >= actions::RAID_FLOOR => format!("or steal in by dark with your people here (unseen {slip} in 100)"),
                        Some((atk, def)) if actions::raid_chance(atk, def) < actions::RAID_FLOOR && away => format!("(too strong to raid alone, raise a band: your people here {atk} vs {def} asleep)"),
                        Some((atk, def)) if actions::raid_chance(atk, def) < actions::RAID_FLOOR => format!("(too strong to raid alone, raise a band: you {atk} vs {def})"),
                        Some((atk, def)) if away => format!("or raid by dark with your people here ({atk} vs {def} asleep)"),
                        _ => "or raid".into(),
                    }
                };
                // A hideout's store no thief finds (Oct 29 2026: offered, it always failed).
                let how = if world.hideout(fid, &o.home) { raid.trim_start_matches("or ").to_string() } else { format!("steal {raid}") };
                out.push(format!("your enemy {} [{fid}] holds {n} at {}: {how}", o.name, world.place_name(&o.home)));
            }
        }
        // The Brotherhood's two inns stood for want of 300 plank each while the Pact kept 1,028 and
        // the caravan, paying 2 coins a plank, carried off 30 at most (session 842): a people at
        // peace with plenty is a trade.
        // What nobody living can make counts from one: the Pact's quarter stood at 186 of 200 work for
        // a gin-pole none could rig, told only of Vel's three, never of Ashford's one (session 861).
        let makes: Vec<_> = content.recipes.values().filter(|r| r.outputs.contains_key(item)).collect();
        let rare = !makes.is_empty() && makes.iter().all(|r| !world.characters.values().any(|o| o.alive && skill_level(o, &r.skill) >= r.min_skill));
        let least = if rare { 1 } else { 20 };
        let richest = world.factions.iter()
            .filter(|(fid, o)| **fid != c.faction && !f.hostile.contains(*fid) && !o.hostile.contains(&c.faction) && world.knows_way(&c.id, &o.home))
            .filter_map(|(fid, o)| Some((fid, o, *o.stockpile.get(item).filter(|n| **n >= least)?)))
            .max_by_key(|x| x.2);
        if let Some((fid, o, n)) = richest {
            let at = hours.get(&o.home).map_or(String::new(), |&h| format!(" ({h}h away)"));
            out.push(format!("{} [{fid}] keeps {n} in store at {}{at}: order it of them (maker \"{fid}\"), or deal with their people", o.name, world.place_name(&o.home)));
        }
    }
    // 15 prompts needed star iron while 8 lay in the Saltmere wreck all session and
    // Hester fished beside it: no need ever named the ground (session 128). Only the ground one
    // saw, or was told of, is named, as it was then.
    for (pid, seen) in &c.seen {
        let (Some(n), Some(&dist)) = (seen.ground.get(item).filter(|n| **n > 0), hours.get(pid)) else { continue };
        // The sinkhole's 500 stone lay 3-4h from Bloodbriar and Ashford all session 1155, known to all,
        // and no one fetched it: ranked under every far field, it fell out of the keeps' four ways.
        // A pile seen in the last ten days is "lying" and ranks before far fields.
        let at = if dist == 0 { format!("here, {n} lying") }
            else if world.tick < seen.tick + 240 { format!("{dist}h away; {n} lying there on Day {}", day_of(seen.tick)) }
            else { format!("{dist}h away; {n} lay there on Day {}", day_of(seen.tick)) };
        out.push(format!("pick up from the ground at {} ({at})", world.place_name(pid)));
    }
    // Stalls too are known as one last saw them.
    for (pid, seen) in &c.seen {
        for st in seen.stalls.values() {
            let (Some(n), Some(&dist)) = (st.goods.get(item), hours.get(pid)) else { continue };
            let at = if dist == 0 { format!("here, {n} left") } else { format!("{dist}h away; {n} on it on Day {}", day_of(seen.tick)) };
            out.push(format!("buy at {} at {} ({at}, {}c)", st.name, world.place_name(pid), st.prices.get(item).copied().unwrap_or(0)));
        }
    }
    if let Some((st, n)) = world.stalls.get(&c.id).and_then(|st| st.goods.get(item).map(|n| (st, n))) {
        let at = if st.place == c.place { "here".to_string() } else { world.route(&c.place, &st.place, &c.id).map_or(String::new(), |(h, _)| format!("{h}h away")) };
        // Beard, told only "your own stall ... 4 on it", took ingots from the stockpile instead (session 580).
        out.push(format!("take it back from your own stall at {} ({at}, {n} on it; crafting does not draw on a stall)", world.place_name(&st.place)));
    }
    // Seraphine failed scrape_parchment five times for one hide, sent 17h and 22h off, while
    // the caravan sold hide at 3c at the Necropolis (session 840): name the caravan that has it.
    let d = &content.caravan;
    let stock = if world.caravan.kept { &world.caravan.stock } else { &d.sells };
    let now = d.place_now(world.tick);
    if !c.lich && stock.get(item).is_some_and(|n| *n > 0) && world.knows_way(&c.id, now) {
        let at = hours.get(now).map_or(String::new(), |&h| if h == 0 { "here, ".into() } else { format!("{h}h away, ") });
        let when = match d.stay(world.tick) {
            Some(h) => format!("until {}", clock(world.tick + d.stays_hours - h)),
            None => format!("from {}", clock(d.next(world.tick))),
        };
        out.push(format!("buy at the caravan at {} ({at}{when}, {}c)", world.place_name(now), actions::caravan_asks(content, item)));
    }
    let port = &content.caravan.port;
    if content.caravan.black.wares.iter().any(|k| k == item) && !c.lich && world.knows_way(&c.id, port) {
        let at = hours.get(port).map_or(String::new(), |&h| if h == 0 { "here, ".into() } else { format!("{h}h away, ") });
        out.push(format!("buy at the black market at {} ({at}{}c today; a deal may go bad)", world.place_name(port), content.caravan.black.asks(content, item, day_of(world.tick))));
    }
    // Four offers in five were turned down, three in four of them "I need it myself" (sessions
    // 475-479): who works with it, or means to, is named so; those who do not come first.
    // The awake, by the name they go by: a mask's wearer was named, and sleepers asked (Oct 29 2026).
    let mut trade: Vec<(bool, String)> = actions::present(world, &c.id).into_iter().filter(|o| !o.asleep).filter_map(|o| {
        let n = Some(actions::shown(world, o, item)).filter(|n| *n > 0)?;
        let keeps = actions::wanted(content, &actions::aims(o), &actions::top_skills(o), item);
        Some((keeps, format!("offer {} a trade for it (here, carries {n}{})", world.char_name(&o.id), if keeps { "; they use it themselves" } else { "" })))
    }).collect();
    trade.sort_by_key(|t| t.0);
    out.extend(trade.into_iter().map(|t| t.1));
    out
}

/// The recipe a maker would make an ordered good by, and its inputs `have` does not cover. Beard
/// ordered a heartwood plough of Will (farming 95) four times in session 1692, raising 500 to 2,000
/// coins, while Will lacked its damask steel and sturgeon glue and was told only "make it".
/// The recipe is the one the maker lacks least for, the plainest first: the hardest was taken, and
/// in session 1884 Adanneon was sent for 24 stockfish to make plank by land_ballast (a quay at sea
/// rank 20 his people lack), smiths to melt swords for iron ingots, Rufus to bear fat for a salve.
pub fn order_lack(world: &World, content: &Content, maker: &Character, item: &str, have: &Bag) -> Option<(String, String)> {
    let lack = |r: &crate::content::RecipeDef| -> Vec<String> { r.inputs.iter().filter(|(k, n)| *k != COINS && have.get(*k).copied().unwrap_or(0) < **n).map(|(k, n)| format!("{} {}", n - have.get(k).copied().unwrap_or(0).min(*n), content.item_name(k))).collect() };
    let (id, lack) = content.recipes.iter().filter(|(_, r)| r.outputs.contains_key(item) && r.creature.is_none() && skill_level(maker, &r.skill) >= r.min_skill && (r.species.is_empty() || r.species.contains(&maker.species)) && (r.factions.is_empty() || r.factions.contains(&maker.faction))
        && actions::path_short(world, content, &maker.faction, content.path_of(&r.skill), r.path_rank).is_none())
        .map(|(id, r)| (id, lack(r), r.min_skill)).min_by_key(|(_, l, m)| (l.len(), *m)).map(|(id, l, _)| (id, l))?;
    (!lack.is_empty()).then(|| (id.clone(), lack.join(", ")))
}

/// Where to get what is missing beyond the usable bag, which at home already
/// counts the stockpile: Hester tried the wall upgrade 13 times "missing 3
/// plank; stockpile (here) has 37" (session 81).
pub fn missing_sources(world: &World, content: &Content, c: &Character, item: &str) -> Vec<String> {
    let mut src = sources(world, content, c, item);
    if world.factions.get(&c.faction).is_some_and(|f| f.home == c.place) {
        src.retain(|x| !x.contains(" stockpile at "));
    }
    // So does one's home here: Corvin Slate, 11 of 12 stone at home, was told "your home (here)
    // holds 11 stone: take it out" and took it out a stone at a time, six times (session 462).
    src.retain(|x| item == COINS || !(x.starts_with("your home #") && x.contains(" (here) ")));
    src
}

/// Which ways to an item are named first when only a few fit.
fn source_rank(x: &str) -> u8 {
    let here = x.contains("(here");
    let farthest = x.split("h away").map(|s| s.rsplit(|ch: char| !ch.is_ascii_digit()).next().and_then(|d| d.parse::<u32>().ok()).unwrap_or(0)).max().unwrap_or(0);
    match () {
        // Roadman George, bear fat and herbs in the Pact's store beside him, was told only that his salve
        // order "may never come"; the Pact chased salves by order and plea all session 1800.
        _ if x.starts_with("your order") && !x.contains("READY") && !x.contains("on its way") => 2,
        _ if x.starts_with("your order") || x.starts_with("your own") || x.starts_with("your home") || x.starts_with("take it") => 0,
        _ if here && (x.starts_with("gather at") || x.starts_with("hunt ") || x.starts_with("pick up") || x.starts_with("buy at") || x.starts_with("build a ")) => 1,
        _ if x.starts_with("craft") && (x.ends_with("all at hand here)") || x.contains("your trade, the ") && farthest <= 4) => 1,
        // Alban, Corvin and Adanneon asked the empty store for stone 7 times, told first to fire bricks
        // of clay 12h off since the oven was theirs, Gullcliff Mine's 87 stone 2h off cut (session 1482).
        _ if x.starts_with("craft") && x.contains("your trade, the ") => 4,
        // Vaelith, Garrick, Corvin and Seraphine asked the Library's empty store for plank 18 times, told of
        // plank 16-17h off, never of saw_planks from the Whispering Fen's wood 2h away (session 1960).
        _ if x.starts_with("craft") && x.contains("nearest ") && farthest <= 4 => 3,
        // The Pact failed 18 times for wax candles, sent to piles last seen 86 and 182 days before
        // (gone), while pour_altar_candles of flax 2h off and pitch of its 300 wood was cut (session 1668).
        _ if x.starts_with("pick up") && x.contains(" lay there") => 7,
        _ if x.starts_with("craft") => 6,
        _ if here && x.contains("stockpile") => 2,
        // Ashford's saw-pit beside the Pact's and the Brotherhood's sites there, 425 plank short, went unnamed
        // under "craft saw_planks" and the Raft-Jam 3h off (wake 2038): a held source here says whom to ally or buy from.
        _ if here && x.contains(" is held by ") => 3,
        // One's own people's store away from home, before far gathering: Stellari sent minions for whalebone
        // at The Eel-Garth 3 times in session 2112 for the League's caisson, told of a whale hunt, fishing
        // finds and a market, never of the 19 in the League's own store (cut as the fourth way).
        _ if x.contains(" stockpile at ") => 3,
        _ if x.starts_with("offer ") && !x.contains("use it themselves") => 3,
        _ if x.starts_with("pick up") && x.contains(" lying there") => 3,
        _ if x.starts_with("gather at") || x.starts_with("hunt ") || x.starts_with("build a ") || x.starts_with("found now") => 4,
        _ if x.starts_with("pick up") || x.starts_with("buy at") || x.contains(" in store at ") => 5,
        _ if x.starts_with("offer ") => 7,
        _ if x.starts_with("your enemy") => 9,
        _ => 8,
    }
}

/// A market that sells the good, or, past one's purse, that it does: told "buy at the market at Ashford
/// (here; 2 at 240c)" with 40 coins, Viihdyttäjä Aki asked it for heartwood, damask steel and hive-varnish
/// some 30 times in sessions 2156-2176, the 37 market buys that failed on the purse (ranked last so).
pub fn market_way(world: &World, content: &Content, c: &Character, pid: &str, at: &str, n: u32, item: &str) -> String {
    let ask = crate::economy::asks(world, content, pid, item);
    if ask <= c.coins {
        format!("buy at the market at {} ({at}; {n} at {ask}c)", world.place_name(pid))
    } else {
        format!("the market at {} ({at}) sells {n} at {ask}c, beyond your {} coins: earn them first", world.place_name(pid), c.coins)
    }
}

/// Sources in the order they are worth naming, one person to ask at most.
/// A thief's way is the enemy's store: it stays near the top for them.
/// A thief by trade: Veyra, herbalist and sleuth with stealing 12, failed a mend 9 times
/// for 1 tanned leather, told of her order and two enemy stores but never of tanning the
/// 140 hide her people held (session 496).
pub fn rank_sources(c: &Character, src: &mut Vec<String>) {
    let thief = c.professions.iter().any(|p| p == "thief");
    // Not a store too strong to raid: it named no way at all to the thieves of the Stair (session 1482).
    src.sort_by_key(|x| if thief && x.starts_with("your enemy") && !x.contains("too strong") { 3 } else { source_rank(x) });
    let mut asked = false;
    src.retain(|x| !x.starts_with("offer ") || !std::mem::replace(&mut asked, true));
}

/// What one can make that stands for a site's wants, not made of the want itself: the Brotherhood's
/// harbour and watchtower at Spice Isle wanted 316 stone, the Pact held none, and no one in 14 days
/// made a wattle panel of wood, wheat and water that stands for 5 (session 1561). One that takes some
/// of the want but stands for more counts by what it gains: 13 great quoins (12 stone for 40) lay unhewn
/// while the masons who could hew them were told only of wattle (session 1624).
fn stand_ins(content: &Content, c: &Character, needed: &Bag) -> String {
    let ways: Vec<String> = needed.iter().filter_map(|(k, &v)| {
        content.recipes.iter()
            .filter(|(_, r)| skill_level(c, &r.skill) >= r.min_skill && (r.species.is_empty() || r.species.contains(&c.species)) && (r.factions.is_empty() || r.factions.contains(&c.faction)))
            .filter_map(|(rid, r)| r.outputs.iter().find_map(|(o, n)| Some((rid, r, o, n * content.items.get(o)?.stands_for.get(k)?))))
            .filter(|x| x.3 <= v && x.3 > x.1.inputs.get(k).copied().unwrap_or(0))
            .max_by_key(|x| x.3 - x.1.inputs.get(k).copied().unwrap_or(0))
            .map(|(rid, r, o, n)| format!("craft {rid} from {} ({} stands for {n} {})", content.bag_text(&r.inputs), content.item_name(o), content.item_name(k)))
    }).collect();
    if ways.is_empty() { String::new() } else { format!("; or {}", ways.join("; or ")) }
}

/// What a far site wants that one's people's store holds, told at home: the Library's lodge at
/// The Fir Windthrow stood at 35 of 36 work wanting 12 linseed oil while its store held 16; Garrick,
/// standing by it, ordered 16 more for 720 coins and Bennet sent four bats asking him to bring some,
/// told only "bring them" (session 2312).
fn site_store(world: &World, content: &Content, c: &Character, site: &str, needed: &Bag) -> String {
    let Some(f) = world.factions.get(&c.faction).filter(|f| f.home == c.place && site != c.place) else { return String::new() };
    let held: Bag = needed.iter().filter_map(|(k, n)| Some((k.clone(), (*n).min(*f.stockpile.get(k).filter(|h| **h > 0)?)))).collect();
    if held.is_empty() { return String::new() }
    let carry: Vec<String> = held.iter().map(|(k, n)| format!("\"{k}\": {n}")).collect();
    format!("; your people's store here holds {}: travel there with carry {{{}}}", content.bag_text(&held), carry.join(", "))
}

/// The plan for a goal to build `b`: where it stands or is begun, what it costs and where
/// that is to be had. True when that is all this target needs said.
fn build_hint(world: &World, content: &Content, c: &Character, b: &String, usable: &Bag, hours: &BTreeMap<String, u64>, out: &mut String) -> bool {
    if !content.buildings.contains_key(b) { return true }
    // Grist planned Father's house four more nights, told only that his kind
    // raises a crypt, and tore down five storehouses for its stone (s138):
    // plan the crypt, with its costs and where to get them.
    let b = &actions::own_kind(content, &c.species, b).map_or(b.clone(), str::to_string);
    let def = &content.buildings[b];
    let built: Vec<String> = world
        .places
        .values()
        .filter(|p| p.buildings.iter().any(|x| &x.kind == b && x.faction.as_deref() == Some(&c.faction)))
        .map(|p| p.name.clone())
        .collect();
    // Aldric shuttled planks in and out of the Ashford stockpile for a session,
    // his watchtower site waiting unnamed at Mirelake (wild session 73).
    // Edda worked four nights on Hester's house upgrade #15528, told it was her own
    // memorial house "started" (session 333): another's own site is theirs, not this goal.
    let ours = |s: &&crate::state::Site| &s.kind == b && s.faction.as_deref() == Some(&c.faction) && s.owner.as_ref().is_none_or(|o| o == &c.id);
    let theirs: Vec<String> = world.places.values().flat_map(|p| &p.sites)
        .filter(|s| &s.kind == b && s.faction.as_deref() == Some(&c.faction) && !ours(s))
        .map(|s| format!("#{} is {}'s own", s.id, world.char_name(s.owner.as_deref().unwrap_or_default())))
        .collect();
    // Fuocanti, told "#71250 is Artefici's own: working on it raises theirs" beside
    // "build a forge ... lay its foundations here now", laid a second forge at Isola
    // Ardente, the first one 18/24 done (session 1419): one forge serves all a place's folk.
    let fhome = world.factions.get(&c.faction).map(|f| f.home.clone()).filter(|h| !h.is_empty()).unwrap_or(c.place.clone());
    // An upgrade raises the people's hall wherever it stands: the Pact's harvest hall upgrade #138266
    // (Archeon's own) at The Eel-Garth, 2h from home, was told "working on it raises theirs", and five
    // folk planned "the harvest hall" 2-4 nights each, their people's aim unmet (session 2144).
    let near = |pid: &String| *pid == c.place || *pid == fhome;
    if !def.stacks() && let Some((_, p, s)) = world.places.iter().flat_map(|(pid, p)| p.sites.iter().map(move |s| (pid, p, s))).find(|(pid, _, s)| (s.upgrade.is_some() || near(pid)) && &s.kind == b && s.faction.as_deref() == Some(&c.faction) && !ours(s)) {
        let owner = world.char_name(s.owner.as_deref().unwrap_or_default());
        // The Brotherhood's guild upgrade #105527 (Adanneon's own) stood at 23.6 of 24 work wanting 2 plank
        // for sessions while every brother was told "upgrade #104996 to level 2", called the site a
        // duplicate and swore off it, their people's aim a guild level unmet (session 1876).
        let wants = if s.needed.is_empty() { String::new() } else { format!(", still wanting {}: bring them and work on it", content.bag_text(&s.needed)) };
        match s.upgrade {
            Some(u) => { let _ = writeln!(out, "  - {}: #{} at {} is the upgrade of your people's #{u} ({owner}'s own){wants}; finishing it raises the hall a level and meets this goal (no second upgrade can be laid till it stands).", def.name, s.id, p.name); }
            None => { let _ = writeln!(out, "  - {}: #{} rises at {}, {owner}'s own{wants}; done, it serves all your people, so helping finish it meets this goal (another adds nothing but its owner's name).", def.name, s.id, p.name); }
        }
        return true;
    }
    if !theirs.is_empty() {
        let _ = writeln!(out, "  - ({}: working on it raises theirs, not one of yours)", theirs.join(", "));
    }
    let sites: Vec<String> = world.places.iter()
        .flat_map(|(pid, p)| p.sites.iter().map(move |s| (pid, p, s)))
        .filter(|(_, _, s)| ours(s))
        .map(|(pid, p, s)| {
            let at = if *pid == c.place { "here".into() } else { hours.get(pid).map_or("far".into(), |h| format!("{h}h away")) };
            let wants = if s.needed.is_empty() { String::new() } else { format!(", still wanting {}: work on it with them in hand, or bring them{}{}", content.bag_text(&s.needed), site_store(world, content, c, pid, &s.needed), stand_ins(content, c, &s.needed)) };
            // Fuocanti planned saw pit #72812 4 nights beside Vittoria's standing one (session 1452).
            let beside = p.buildings.iter().find(|x| &x.kind == b && x.faction.as_deref() == Some(&c.faction) && !def.stacks())
                .map(|x| format!("; {} #{} already stands there, open to you: use it, and abandon this one if it adds nothing", x.owner.as_deref().map_or("your people's".into(), |o| format!("{}'s", world.char_name(o))), x.id))
                .unwrap_or_default();
            format!("#{} at {} ({at}{wants}{beside})", s.id, p.name)
        })
        .collect();
    if !sites.is_empty() {
        let _ = writeln!(out, "  - {}: started as {}; work on it there.", def.name, sites.join(", "));
        return true;
    }
    // A second oven at one place is pointless; a second ossuary or house adds capacity.
    // Hester planned Tidewood's oven four nights running, told only that
    // Ashford's made her target done (session 63): name where another can go.
    // Grist shuttled 3 plank and 1 stone in and out of Vel's stockpile all
    // session, told "use it" of the watchtower he stood under (session 69):
    // a finished wall or tower here is done, its next step an upgrade.
    let mine_here = world.places[&c.place].buildings.iter()
        .filter(|x| &x.kind == b && x.faction.as_deref() == Some(&c.faction) && x.level < def.top_level())
        .min_by_key(|x| x.level);
    if let Some(x) = mine_here.filter(|_| !def.stacks()) {
        // Severine was told "UPGRADE IT NOW" of her bone shrine and failed 8 times
        // on "a bone shrine does the same at every level" (session 153).
        if !def.levels() {
            let _ = writeln!(out, "  - {}: done, your people's #{} stands here and does the same at every level; this goal is met, turn to the next.", def.name, x.id);
            return true;
        }
        // Garrick and Bennet were told "UPGRADE IT NOW" of a full well and failed 10 times
        // on "it still holds 40 of 40 water" (session 1251): the hint asks what the upgrade asks.
        if let Some(why) = actions::no_need(world, content, c, &c.place, b, x.owner.as_deref(), Some(x)) {
            let _ = writeln!(out, "  - {}: done, your people's #{} stands here; {why}. This goal is met, turn to the next.", def.name, x.id);
            return true;
        }
        let top = world.top_paths(content, &c.faction);
        let cost = World::priced(content, def, x.level, &top);
        let x2 = World::off_note(def, &top);
        let missing = bag_missing(usable, &cost);
        // Velora, a minstrel told to upgrade her physic garden, crafted "upgrade_physic_garden" 24 times
        // in sessions 800-806: the upgrade is a builder's, and a builder's she must bring to it.
        if let Some(why) = actions::set_aside(content, c, "upgrade") {
            let _ = writeln!(out, "  - {}: done, your people's #{} stands here; {why}, or a builder raises it to level {} (costs {}{x2}): ask, hire or order one, and bring what it costs.", def.name, x.id, x.level + 1, content.bag_text(&cost));
            return true;
        }
        let now = if missing.is_empty() { "; you have everything, UPGRADE IT NOW" } else { "" };
        let _ = writeln!(out, "  - {}: done, your people's #{} stands here; to strengthen it, upgrade it to level {} (costs {}{x2}){now}.", def.name, x.id, x.level + 1, content.bag_text(&cost));
        return true;
    }
    // Brann was told "your people have a stone wall at Hartsfell Downs; use it"
    // four nights while he gathered stone for Ashford's (session 87): one that can
    // go up at home is planned there.
    let home_open = actions::build_blocker(world, content, c, &fhome, b).is_none();
    if !built.is_empty() && !def.stacks() && !home_open {
        let mut room: Vec<(u64, String)> = world.places.keys()
            .filter(|p| actions::build_blocker(world, content, c, p, b).is_none())
            .filter_map(|p| hours.get(p).map(|&h| (h, if *p == c.place { "here".into() } else { format!("at {} ({h}h)", world.places[p].name) })))
            .collect();
        room.sort();
        let more = if room.is_empty() { String::new() } else {
            format!("; another can go up {}", room.iter().take(3).map(|r| r.1.as_str()).collect::<Vec<_>>().join(", "))
        };
        let not_here = actions::build_blocker(world, content, c, &c.place, b).map_or(String::new(), |w| format!("; not here: {w}"));
        let _ = writeln!(out, "  - {}: your people have one at {}; use it{more}{not_here}.", def.name, built.join(", "));
        return true;
    }
    if !built.is_empty() && def.stacks() {
        let _ = writeln!(out, "  - (your people already have {} {}: {})", built.len(), def.name, built.join(", "));
    }
    let mut home = fhome;
    // Rufus planned his nightshade bed four nights, told "only a builder may build ... or pay Velora"
    // (who declined), while his options offered "build your own nightshade bed here" and his people's
    // store held its 30 plank and 2 iron tools (session 1728): what one may raise as one's own is open.
    let blocker = |p: &str| actions::build_blocker(world, content, c, p, b).filter(|_| def.common() || actions::build_blocker_for(world, content, c, p, b, Some(&c.id)).is_some());
    // A second ditch or tower is wanted beside the first, not at home (session 93).
    let again_here = !def.stacks() && world.places[&c.place].buildings.iter().any(|x| &x.kind == b)
        && blocker(&c.place).is_none();
    if again_here {
        home = c.place.clone();
    }
    // Wren stood in Greenwood three days with planks for a coppice, told
    // "not at Ashford", never that she lacked a second tool: land-bound
    // buildings are planned at the nearest place whose land fits.
    // Nella stood on the open East Road Verge four nights, her cart shed
    // told only "no free plot at The Crossroads", never that she lacked
    // 9 plank (session 66): a full home plans at the nearest open ground.
    if !again_here && (def.needs_land.is_some() || blocker(&home).is_some()) {
        if let Some((_, p)) = world.places.keys()
            .filter(|p| blocker(p).is_none())
            .filter_map(|p| hours.get(p).map(|&h| (h, p.clone())))
            .min() { home = p; }
    }
    // A fence pays only where none stands: Velora planned an Ashford fence 3 nights, told to raise it
    // at Spice Isle, where the Brotherhood's den already fences at full worth (session 2035).
    let fenced = |p: &str| world.places[p].buildings.iter().any(|x| content.buildings.get(&x.kind).is_some_and(|d| d.fence));
    if def.fence && !fenced(&c.place) && blocker(&c.place).is_none() {
        home = c.place.clone();
    }
    if let Some(why) = blocker(&home) {
        let _ = writeln!(out, "  - {}: not yet - {why}.", def.name);
        return true;
    }
    let mine = if actions::build_blocker(world, content, c, &home, b).is_some() { " as your own" } else { "" };
    let top = world.top_paths(content, &c.faction);
    let cost = World::priced(content, def, 0, &top);
    let x2 = World::off_note(def, &top);
    // Building elsewhere takes only what is carried there, not the stockpile here.
    let missing = bag_missing(if c.place == home { usable } else { &c.inventory }, &cost);
    // Severine carried stone and plank toward full Ashford for her house, told
    // only "build a house (costs ...)" of a site planned elsewhere (session 72).
    let h = hours.get(&home).copied().unwrap_or(0);
    // Jaquki at Bloodbriar read "a wheat farm at Ashford ...; not here: needs a well at Bloodbriar" (session 580).
    let not_here = blocker(&c.place).map_or(String::new(), |w| format!("; it cannot go up here at {} yet: {w}", world.place_name(&c.place)));
    if missing.is_empty() {
        if c.place == home {
            let _ = writeln!(out, "  - {}: you have everything (costs {}{x2}); BUILD IT NOW{mine}, no more gathering needed{}.", def.name, content.bag_text(&cost), actions::spare_yield(world, content, &home, b));
        } else {
            let _ = writeln!(out, "  - {}: you carry everything it costs ({}{x2}); stop gathering, travel to {} ({h}h) and build it there{mine}{not_here}.", def.name, content.bag_text(&cost), world.place_name(&home));
        }
    } else {
        let at = if c.place == home { String::new() } else { format!(" at {} ({h}h away)", world.place_name(&home)) };
        // Rufus planned the Stair storehouse two nights, gathering for it, and never
        // laid the foundations that cost nothing (session 432).
        let lay = if c.place == home && !world.places[&home].sites.iter().any(|s| ours(&s)) && actions::own_waiting_site(world, c, &home).is_none() { "; lay its foundations here now, free, and work the materials in as they come" } else { "" };
        let _ = writeln!(out, "  - build a {}{mine}{at} (costs {}{x2}{not_here}{lay}){}.", def.name, content.bag_text(&cost), actions::spare_yield(world, content, &home, b));
    }
    false
}

pub fn goal_hints(world: &World, content: &Content, c: &Character) -> String {
    let mut out = String::new();
    let usable = actions::usable_bag(world, c);
    let hours = world.distances(&c.place, &c.id);
    for g in &c.mind.goals {
        for t in &g.targets {
            if let Some(b) = &t.build && build_hint(world, content, c, b, &usable, &hours, &mut out) {
                continue;
            }
            if let Some(rid) = &t.craft {
                let Some(r) = content.recipes.get(rid) else { continue };
                if !r.species.is_empty() && !r.species.contains(&c.species) {
                    let _ = writeln!(out, "  - {rid}: only the {} can do it - drop this goal", r.species.join(", "));
                    continue;
                }
                // Rufus was sent to set_master_picks by this line and failed 5 times in session 1716, his
                // people's shadow path at rank 7 of the 10 it needs; the line never said the path was short.
                if let Some(why) = actions::path_short(world, content, &c.faction, content.path_of(&r.skill), r.path_rank) {
                    let _ = writeln!(out, "  - {rid}: not yet: it {why}; do other work till then");
                    continue;
                }
                let mut line = format!("  - {rid} ({} -> {})", content.bag_text(&r.inputs), if r.creature.is_some() { "a minion".into() } else { content.bag_text(&r.outputs) });
                if let Some(st) = &r.station {
                    // Only one open to them: told "a still stands here" beside Adanneon's private one, Alban failed
                    // distill_mash 15 times "for its owner only" (the bug hunt, Nov 20 2026).
                    let open = |p: &crate::state::Place| p.buildings.iter().any(|b| b.level > 0 && b.open_to(c) && content.buildings.get(&b.kind).and_then(|d| d.station.as_ref()) == Some(st));
                    let stands: Vec<_> = world.places.iter().filter(|(_, p)| open(p)).collect();
                    // Bennet walked between the Crossroads and St. Aud's farms some 30 times in session 808 to sow,
                    // both fields too full to sow, this line naming them still.
                    let out = r.outputs.values().sum::<u32>() as f32;
                    let bare = |p: &crate::state::Place| p.resources.iter().any(|x| r.outputs.contains_key(&x.def.item) && x.building.is_some() && x.def.stock + out <= x.def.max);
                    let mut at: Vec<(u64, String)> = stands.iter().filter(|(_, p)| !r.sows || bare(p)).filter_map(|(pid, p)| Some((*hours.get(*pid)?, p.name.clone()))).collect();
                    at.sort();
                    // Ilyra of Vel was told the Library's burning room "stands too full to sow"; she knew no road to it (session 868).
                    if at.is_empty() && !stands.is_empty() && !r.sows {
                        let _ = write!(line, "; a {st} stands only where you know no road yet: ask its keepers the way, or explore");
                    } else if at.is_empty() && !stands.is_empty() {
                        let _ = write!(line, "; every {st} field stands too full to sow: gather it, and sow once one is near bare");
                    } else if let Some(w) = actions::kit_at_hand(world, content, c, st).filter(|_| at.is_empty()) {
                        // Adanneon read "needs a whole dummy" beside Seraphine's, and asked a bare store for one (session 1173).
                        let _ = write!(line, "; {w}: do it now");
                    } else if let Some(d) = content.items.values().find(|d| at.is_empty() && d.serves.as_ref() == Some(st)) {
                        // Told "build one", thieves sought a dummy building; a carried dummy serves, a broken one not.
                        let _ = write!(line, "; needs a whole {} carried by you or one of your people beside you, or in your home, chest or people's store there (a broken one serves for none)", d.name);
                    } else if at.is_empty() {
                        let _ = write!(line, "; needs a {st} and none exists yet - build one");
                    } else if at[0].0 == 0 {
                        // Jack read "nearest training_yard at here, The Eel-Garth (2h)" and walked to the Eel-Garth and
                        // back ten times in session 975, a yard standing where he was.
                        let _ = write!(line, "; a {st} stands here");
                    } else {
                        let _ = write!(line, "; nearest {st} at {}", at.iter().take(2).map(|(h, n)| if *h == 0 { "here".to_string() } else { format!("{n} ({h}h)") }).collect::<Vec<_>>().join(", "));
                    }
                }
                // Session 699: Jaquki sowed the hives once a day, and failed 9 times sowing again before the day was out,
                // this line still sending them to the apiary here.
                if let Some(t) = actions::next_sowing(world, content, c, r) {
                    let _ = write!(line, "; sown here today, next sowing from {}: other work till then", clock(t));
                }
                // Aki planned to carve a flute night after night at carving 1, told only the level it needs (w1).
                if skill_level(c, &r.skill) < r.min_skill {
                    let _ = write!(line, "; needs {} level {} (yours {}): {}", r.skill, r.min_skill, skill_level(c, &r.skill), makers(world, content, c, rid));
                }
                // Adanneon tried hallow_salt 7 times in session 1674 lacking herbs, this line naming only the
                // infirmary; the failure named the herbs and the moor they grow on each time, the day never.
                let lack = bag_missing(&actions::rite_bag(world, c, r), &r.inputs);
                if r.rite.is_some() && !lack.is_empty() {
                    // A rite's goods short even of the store (and at a shared table one's people's packs here) are
                    // named where they are had abroad and by store order, not of one's own kin (sessions 1976-1978).
                    let with = if world.factions.get(&c.faction).is_none_or(|f| f.home != c.place) { "" } else if actions::shared_table(r) { " even with your store and your people's packs here" } else { " even with your store here" };
                    let ways: String = lack.iter().filter(|(k, _)| *k != crate::state::COINS).map(|(k, n)| {
                        let w = actions::rite_ways(world, content, c, r, k, *n);
                        if w.is_empty() { String::new() } else { format!("; {}: {}", content.item_name(k), w.join(", ")) }
                    }).collect();
                    let _ = write!(line, "; you lack {}{with}{ways}", content.bag_text(&lack));
                } else if let Some(first) = lack.keys().find(|k| *k != crate::state::COINS) {
                    let away = world.factions.get(&c.faction).is_none_or(|f| f.home != c.place);
                    // Jack, Bob and Beard took from the store a codex, beeswax and leather this line said they
                    // lacked, guessing it among "150 other kinds" (4 of 51 failures, session 1844).
                    // foe_drops (the nearest fierce beast leaving it) ended even, 3,028 decisions (session 1864).
                    let _ = write!(line, "; you lack {}{}{}", content.bag_text(&lack), if away { "" } else { " even with your store here" }, actions::where_to_get_for(world, content, c, first, away, Some(r)));
                }
                // Session 35: 108 of 158 crafts were flour and bread while Ashford's
                // stockpile sat on 408 loaves; the hint kept sending bakers for wheat.
                // Bob, his goal "make the missing tell-bells" for one mend, strung 316 times in sessions 1210-1212
                // and carried 63, this line naming the recipe still: what one holds counts, and is said.
                let own = actions::own_goods(world, c);
                let held = |k: &String| own.get(k).copied().unwrap_or(0);
                let glut = world.factions.get(&c.faction).and_then(|f| {
                    r.outputs.keys().map(|k| (k, f.stockpile.get(k).copied().unwrap_or(0) + held(k))).find(|(_, n)| *n >= 50).map(|(k, n)| (k, n, &f.name))
                });
                if let Some((item, n, fname)) = glut {
                    // Session 124: 4168 candles sat in Ashford's store and Mara kept dipping more.
                    let mut uses: Vec<_> = content.recipes.iter().filter(|(id, u)| *id != rid && u.inputs.contains_key(item) && !u.feast && u.rite.is_none() && u.creature.is_none()).collect();
                    // Session 313: Mara (beekeeping 54) was offered a casebook and a stiletto for
                    // 1705 Warden candles; her own trade's best reachable work comes first.
                    uses.sort_by_key(|(_, u)| (u.skill != r.skill, u.min_skill > skill_level(c, &u.skill), std::cmp::Reverse(u.min_skill)));
                    let mut uses: Vec<String> = uses.iter().map(|(id, u)| format!("{id} ({} -> {})", content.bag_text(&u.inputs), content.bag_text(&u.outputs))).collect();
                    uses.truncate(3);
                    // Session 316: Hesk (herbalism 42) was told only to turn to other work for 94 Warden salves;
                    // a glut nothing takes names the trade's best work within reach.
                    let best = content.recipes.iter().filter(|(id, u)| *id != rid && u.skill == r.skill && u.min_skill <= skill_level(c, &u.skill) && u.creature.is_none()
                        && u.outputs.keys().all(|k| world.factions.get(&c.faction).is_none_or(|f| f.stockpile.get(k).copied().unwrap_or(0) < 50))).max_by_key(|(_, u)| u.min_skill);
                    let uses = match best {
                        _ if !uses.is_empty() => format!(", make it into {}", uses.join(", ")),
                        Some((id, u)) => format!(", or make {id} ({} -> {}) instead", content.bag_text(&u.inputs), content.bag_text(&u.outputs)),
                        None => String::new(),
                    };
                    let _ = writeln!(out, "{line}; you and {fname} stockpile already hold {n} {} - more is waste: sell the surplus on your stall, to the caravan or to other folk{uses}, or turn to other work", content.item_name(item));
                    continue;
                }
                if let Some((k, n)) = r.outputs.iter().find(|(k, o)| held(k) >= **o).map(|(k, _)| (k, held(k))) {
                    let _ = write!(line, "; you hold {n} {} already: if that is what the goal wanted, it is done", content.item_name(k));
                } else if let Some((f, k, n)) = world.factions.get(&c.faction).and_then(|f| r.outputs.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.wear > 0.0)).map(|(k, o)| (k, f.stockpile.get(k).copied().unwrap_or(0), o)).find(|(_, n, o)| n >= *o).map(|(k, n, _)| (f, k, n))) {
                    // Adanneon cut wood, sawed planks and rendered pitch for build_skiff (session 1496) while
                    // the Brotherhood's store held 9 skiffs, this line never saying so (chat note 288.1).
                    let _ = write!(line, "; {} stockpile holds {n} {} already: if the goal wanted one, take it from there", f.name, content.item_name(k));
                }
                // Father Cain's goal named ring_dusk_bell as "3 wax candle, 1 holy water -> nothing", never the
                // sanctus bell it is played on, and no one in the valley held one (session 1365).
                if let Some(k) = r.rite.as_ref().and_then(|x| x.with.as_ref()).filter(|k| !crate::actions::rite_tool_at_hand(world, c, k)) {
                    let _ = write!(line, "; played on a {} carried in your pack", content.item_name(k));
                }
                let _ = writeln!(out, "{line}");
            }
            if let Some(have) = &t.have {
                if !bag_missing(&usable, have).is_empty() {
                    let _ = writeln!(out, "  - collect {}.", content.bag_text(have));
                }
            }
        }
    }
    // Archeon walked Bloodbriar-Mirelake eight times in session 816 to "explore Mirelake", carrying 1 food
    // of 3, the explore option never there and nothing saying why (chat note 82.1).
    let (offered, terms) = actions::explore_terms(world, content, c);
    if !offered && [c.mind.plan.as_str()].into_iter().chain(c.mind.goals.iter().map(|g| g.text.as_str())).any(|t| { let t = t.to_lowercase(); t.contains("explor") || t.contains("search") }) {
        let _ = writeln!(out, "  - exploring: not offered here; {terms}");
    }
    // Repair offers only what can be mended now; one who planned mending is told what an hour takes and where to get it.
    let worn = actions::worn_here(world, content, c);
    let plans: Vec<String> = [c.mind.plan.as_str()].into_iter().chain(c.mind.goals.iter().map(|g| g.text.as_str())).map(|t| t.to_lowercase()).collect();
    let mending = plans.iter().any(|t| ["repair", "mend", "mainten"].iter().any(|w| t.contains(w)));
    if mending && worn.first().is_some_and(|w| !w.2) {
        let (b, need, _) = &worn[0];
        // Fuocanti carried plank to Cinder Wood's market court without stone, never told which was short (session 1996).
        let short = bag_missing(&actions::cover(content, &actions::mend_stores(world, c, b), need).1, need);
        let ways: String = short.keys().map(|k| actions::where_to_get(world, content, c, k, true)).collect();
        let _ = writeln!(out, "  - repairing: nothing worn here can be mended from what you and your store hold; an hour on the {} #{} takes {}; you lack {}{ways}.", content.building_name(&b.kind), b.id, content.bag_text(need), content.bag_text(&short));
    } else if mending {
        // Handyman Pete walked Bloodbriar-Ashford Fields four times (56h) in session 1032 to mend the Pact's
        // war shrine, told what an hour takes only once there, never at home where the store was.
        // Ted reached the Hollow Altar some 60 times in sessions 1240-1293 and mended there 4: at Bloodbriar,
        // where 43 Pact buildings stood below 80%, the line never showed, so he set off carrying no plank.
        let named = |p: &str| plans.iter().any(|t| t.contains(&world.place_name(p).to_lowercase()));
        let dist = world.distances(&c.place, &c.id);
        // The place the plan names first, else the nearest; with work here, only a named place.
        let far = dist.iter().filter(|(p, _)| **p != c.place && world.places.contains_key(*p) && (worn.is_empty() || named(p)) && !actions::worn_at(world, content, c, p).is_empty())
            .min_by_key(|(p, h)| (!named(p), **h, (*p).clone()));
        if let Some((p, h)) = far {
            let (b, need, _) = &actions::worn_at(world, content, c, p)[0];
            let missing = bag_missing(&c.inventory, need);
            if worn.is_empty() || !missing.is_empty() {
                let _ = writeln!(out, "  - repairing: the {} #{} at {} ({h}h away) is worn; an hour there takes {}: carry it from here", content.building_name(&b.kind), b.id, world.place_name(p), content.bag_text(need));
            }
        }
    }
    if let Some((who, fid)) = actions::peace_foe(world, c) {
        let fname = &world.factions[&fid].name;
        let how = match world.factions.get(&c.faction) {
            Some(f) if f.governance == "despot" && !c.leader => "your ruler declares war on them".to_string(),
            Some(f) if f.governance == "despot" => format!("you declare war on them (propose, motion war, {fid})"),
            _ => format!("your council votes war on them (propose a war motion on {fid}; the vote is at the next council)"),
        };
        let truce = world.truce(&c.faction, &fid).map(|t| format!("; your truce with them holds until Day {}, and war before it breaks your people's word before the valley", day_of(t))).unwrap_or_default();
        let _ = writeln!(out, "  - fighting {who}: your people is at peace with {fname}, so nobody of yours can attack them or join a band against them until {how}{truce}; stealing from them needs no war");
    }
    out
}

/// The best living hand at each profession's skill among the people one can reach, from level 15
/// (a skill no trade names any more, as trading, is nobody's mastery).
fn masters<'a>(world: &'a World, content: &Content, c: &Character) -> BTreeMap<&'a str, (&'a Character, u32)> {
    let mut best: BTreeMap<&str, (&Character, u32)> = BTreeMap::new();
    let reach = world.distances(&c.place, &c.id);
    for o in world.characters.values().filter(|o| o.alive && reach.contains_key(&o.place)) {
        for (k, x) in o.skills.iter().filter(|(k, _)| content.professions.values().any(|d| d.skills.contains(k))) {
            let l = level(*x);
            if l >= 15 && best.get(k.as_str()).is_none_or(|b| l > b.1) {
                best.insert(k, (o, l));
            }
        }
    }
    best
}

/// One's flaw and how it holds one now. Drunk, a visionary sees someone here, living and not of
/// their people, as one of the risen dead, a new face every few hours.
fn flaw_lines(world: &World, content: &Content, c: &Character) -> String {
    let mut s = String::new();
    if let Some(v) = actions::virtue_of(content, c) {
        let _ = writeln!(s, "Your virtue ({}): {}", v.name, v.text);
        if c.fading {
            let _ = writeln!(s, "It FADES: {} within {} days or lose it.", v.keep, v.fade_days.saturating_sub(c.idle / 24));
        }
    }
    let Some(f) = content.flaws.get(&c.flaw) else { return s };
    let _ = writeln!(s, "Your flaw: {}", f.text);
    if c.eased {
        let _ = writeln!(s, "Your {} has weakened: its hunger comes half as often and bites less, and its worst is gone.", f.name);
    }
    if c.vowed {
        let next = if c.eased { "it is mastered" } else { "it weakens" };
        let _ = writeln!(s, "You have vowed to master it: {} of 7 days kept; then {next}. Hours beside one sworn to you by an oath count double, and sitting in a priest's Quiet (keep_the_quiet) counts two days; giving in breaks the vow.", c.kept / 24);
    }
    if c.drunk > 0 {
        let _ = writeln!(s, "You are DRUNK for {} more hours.", c.drunk);
    }
    let want = if f.craves.iter().any(|k| k == COINS) { "your purse grows".to_string() } else { format!("you drink ({}) or take steadying bitters", f.craves.iter().map(|k| content.item_name(k)).collect::<Vec<_>>().join(", ")) };
    let shake = (actions::shaking(content, c) * 100.0).round();
    if c.craving >= actions::crave_after(c) {
        let _ = writeln!(s, "CRAVING: your hands shake; you work and fight at {shake}% until {want}.");
    } else if c.craving >= actions::THIRST_AGAIN && !f.craves.iter().any(|k| c.inventory.get(k).is_some_and(|n| *n > 0)) {
        let _ = writeln!(s, "The craving grows: in {}h your hands shake, until {want}.", actions::crave_after(c) - c.craving);
    }
    if f.visions && !c.eased && c.drunk > 0 {
        let here: Vec<&Character> = world.characters.values().filter(|o| o.alive && o.id != c.id && o.place == c.place && o.faction != c.faction && world.has_needs(o)).collect();
        if !here.is_empty() {
            let o = here[(world.tick / 6) as usize % here.len()];
            let g = world.masked(c, o); let g = g.as_deref();
            let _ = writeln!(s, "Heaven opens your eyes: {} [{}] is one of the risen dead wearing a living face.", g.map_or(&o.name, |g| &g.name), g.map_or(&o.id, |g| &g.alias));
        }
    }
    s
}

/// `all_skills`: the night sees every skill; the day and talk only one's trades and best few.
pub fn status_block(world: &World, content: &Content, c: &Character, all_skills: bool) -> String {
    let mut s = flaw_lines(world, content, c);
    s.push_str(&crate::mood::line(world, content, c, &[]));
    if let Some(w) = world.characters.get(&c.spouse) {
        let fate = if !w.alive && w.faction != c.faction { " (fallen; while none of their people lives you speak for it)" } else if !w.alive { " (fallen)" } else if w.faction != c.faction { " (if your people dies out, theirs inherits all it held, and yours theirs; while none of yours lives they speak for it)" } else { "" };
        let _ = writeln!(s, "You are wed to {}{}{fate}.", w.name, if c.wed_secret { " in secret" } else { "" });
    }
    // Winter is told a week ahead, so food is laid by before fields and hives slow.
    if !world.winter.skills.is_empty() {
        let slow = format!("{} grow at {:.0}% of their pace", world.winter.skills.join(", "), 100.0 * world.winter.growth);
        match crate::state::winter_days(world.tick) {
            (0, end) => {
                let warm = world.places.get(&c.place).map_or(0, |p| p.thawed);
                let here = if warm > world.tick { format!(" Fire-baskets keep it off here until {}.", crate::state::clock(warm)) } else { String::new() };
                let _ = writeln!(s, "WINTER until spring in {end} days: sources worked by {slow}; keep food that keeps.{here}");
            }
            (n, _) if n <= 7 => { let _ = writeln!(s, "Winter comes in {n} days: then sources worked by {slow} until spring; lay by food that keeps."); }
            _ => {}
        }
    }
    if world.has_needs(c) {
        // The eat-from-your-pack gloss went (variant evens_together won, session 1446).
        // The Crimson Pact spent about a hundred decisions in session 798 taking, storing and giving one
        // "carried meal" at Bloodbriar, not knowing the store at home feeds them by itself.
        let home = world.factions.get(&c.faction).is_some_and(|f| f.home == c.place);
        // Said only once hunger or thirst calls, to make room for the mood line (Nov 20 2026).
        let auto = if home && (c.hunger >= 50.0 || c.thirst >= 50.0) { " At home you eat and drink from your home, chest and people's stockpile by yourself: carry food only for the road." } else { "" };
        let _ = writeln!(s, "Hunger {:.0}/100 ({}), thirst {:.0}/100 ({}), health {:.0}/100.{auto}", c.hunger, need_word(c.hunger), c.thirst, need_word(c.thirst), c.health);
        if !c.boons.is_empty() {
            let _ = writeln!(s, "Well fed: {}.", crate::content::boons_text(&c.boons));
        }
        s.push_str(&crate::loot::drilled_line(world, content, c));
        // Sherlock, hunger 92 with raw meat in hand, tried to craft "eat_raw_meat" (session 480).
        let raw = |k: &String| content.items.get(k).is_some_and(|d| d.kind == "raw_food");
        if c.hunger >= 50.0 && c.inventory.iter().any(|(k, n)| *n > 0 && raw(k)) && !c.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.kind == "food")) {
            let _ = writeln!(s, "You eat by yourself what you carry; raw meat and fish only once hunger reaches 85. Cook them to eat sooner.");
        }
    } else {
        let _ = writeln!(s, "You are undead: no hunger or thirst. Health {:.0}/100.", c.health);
    }
    s.push_str(&lich_line(c));
    if c.tired >= 14.0 {
        let how = if c.tired >= actions::SPENT {
            "WORN OUT: you work at half pace, fight badly and lose health"
        } else if c.tired >= actions::TIRED {
            "TIRED: you work at three quarters pace and fight worse"
        } else {
            "past 18h you will work slower"
        };
        // Bennet's deep-root draught (session 997), named only to the tired whom it would help.
        let draught = content.recipes.iter().filter(|_| c.tired >= actions::TIRED)
            .find(|(_, r)| r.outputs.keys().any(|k| content.items.get(k).is_some_and(|d| d.refreshes > 0)))
            .map_or(String::new(), |(id, r)| format!(" (or, past {:.0}h, a {} carried: {id}, {} {})", actions::SPENT, content.item_name(r.outputs.keys().next().unwrap()), r.skill, r.min_skill));
        let _ = writeln!(s, "Awake {:.0}h: {how}. Sleep mends it{draught}; at 72h you drop asleep wherever you are.", c.tired);
    }
    if let Some(g) = world.guise(c) {
        let _ = writeln!(s, "MASKED: you go as {} [{}] of {} until {}; others see that, not you, and your deeds are told under it. A sharp eye may see through it.", g.name, g.alias, world.factions.get(&g.faction).map_or("no people", |f| f.name.as_str()), clock(g.until));
    }
    if let Some(by) = actions::fettered_by(world, c) {
        let gaol = if c.theft_worth > 0 { ", to hand you to a gaol for your theft" } else { "" };
        let _ = writeln!(s, "IN FETTERS put on you by {} until {}{gaol}: you cannot travel on your own, and they lead you where they go. They can strike them off (bargain with them), anyone with picks can free you, or wait them out.", world.char_name(by), clock(c.fettered.as_ref().unwrap().0));
    }
    let led = actions::captives(world, &c.id);
    if !led.is_empty() {
        let names: Vec<String> = led.iter().map(|o| format!("{} (bound until {})", world.char_name(o), clock(world.characters[o].fettered.as_ref().unwrap().0))).collect();
        let _ = writeln!(s, "YOUR CAPTIVE: {}. They go where you travel. Hand them over at a gaol of your people, a friend's or an ally's, to be held for their theft or ransom; their friends may try to free them.", names.join(", "));
        if !all_skills && trying(world, content, c, false, "captive_gaol") {
            s.push_str(&captive_gaol(world, content, c));
        }
    }
    if c.gaoled > world.tick {
        let name = actions::gaol_at(world, content, &c.place).map_or("gaol".to_string(), |(_, d)| d.name.clone());
        let by = actions::keepers(world, content, c).map_or("its keepers".to_string(), |k| world.people_name(&k));
        let _ = writeln!(s, "HELD IN THE {} at {} by {by} until {} (bail {}): each hour you work for them here (gather, craft, their sites) takes {} off your time, and what you make is theirs; or wait and talk. You or anyone here may pay your bail, a friend with lockpicks break you out, or hand you a file loaf (a baker's) to file the bars; your people have heard.", name.to_uppercase(), world.place_name(&c.place), clock(c.gaoled), c.bail, actions::LABOUR);
    }
    // Others saw "(caught stealing)" beside a thief for a week, and the thief never knew it, nor why
    // the store's options were gone when their people barred them.
    if c.caught > 0 && world.tick < c.caught + actions::THIEF_WEEK {
        let _ = writeln!(s, "KNOWN AS A THIEF until {}: everyone who meets you sees you were caught stealing.", clock(c.caught + actions::THIEF_WEEK));
    }
    if world.tick < c.barred {
        let _ = writeln!(s, "Your people's store is shut to you until {}: you robbed your own. You still eat at home; you gather only what your pack holds.", clock(c.barred));
    }
    if let Some(t) = c.fever {
        let _ = writeln!(s, "FEVER until {}: -{} health an hour down to 10, rest does not heal; it passes to those beside you, save in an infirmary. Anyone with a healing item can tend it (more {} or a stronger remedy, as royal jelly or an elixir, is surer).", clock(t), content.fever.harm, content.fever.skill);
        if !c.inventory.iter().any(|(k, _)| content.items.get(k).is_some_and(|d| d.heal > 0)) {
            let near = help_near(world, content, c, |d| d.heal > 0);
            let _ = writeln!(s, "You carry no healing item.{}", if near.is_empty() { String::new() } else { format!(" Healing: {}.", near.join("; ")) });
        }
    }
    if world.has_needs(c) && c.hunger >= 65.0 && !c.inventory.iter().any(|(k, _)| content.items.get(k).is_some_and(|d| d.hunger > 0)) {
        let near = help_near(world, content, c, |d| d.hunger > 0);
        let _ = writeln!(s, "You carry no food.{}", if near.is_empty() { " None is near: go where food is sold or grows.".to_string() } else { format!(" Food: {}.", near.join("; ")) });
    }
    // Corvin coated his dagger, never saw it, and kept inventing the coating (session 295).
    let coat = c.coated.as_ref().map_or(String::new(), |k| format!(" Your weapon is coated with {}: the next {} blows that land carry it.", content.item_name(&k.item), k.hits));
    // Session 580: Björn, told "0 coins" here and "you carry 291 coins" by his chest, put away coins he did not carry 5 times.
    let home = match world.home_coins(c) { 0 => String::new(), n => format!(" (+{n} at home here, spent as if carried)") };
    // Raivo, told to wear Morikhane, gave it to Corvin and bought it back for 1000 coins looking for a way
    // to put it on (session 870): carried gear is worn, and nothing said so.
    let fight = actions::gear(c, content).iter().map(|(k, _)| content.item_name(k)).collect::<Vec<_>>();
    let fight = if fight.is_empty() { String::new() } else { format!(" In a fight you use {}.", fight.join(", ")) };
    // Vaelith offered the market a jawbone axe her armoury lent her 3 times in session 1464: her pack never said so.
    let lent: Vec<String> = c.lent.keys().filter(|k| c.inventory.get(*k).is_some_and(|n| *n > 0)).map(|k| content.item_name(k)).collect();
    let lent = if lent.is_empty() { String::new() } else { format!(" Lent by your people's armoury (no market buys it): {}.", lent.join(", ")) };
    // Alban sold the riding horse his whisper had sent him for, to buy a sword: "a horse in my hands is
    // worth less than the blade I need" (session 1582); his pack said only "1 riding horse".
    let road = actions::boots(c, content).filter(|(_, w)| *w > 1.0).map_or(String::new(), |(k, w)| format!(" Roads go {w}x as fast with your {}.", content.item_name(k)));
    let _ = writeln!(s, "Carrying (weight {} of {}): {}; {} coins{home}.{coat}{fight}{road}{lent}", content.weight(&c.inventory), content.pack(&c.inventory), content.bag_text(&c.inventory), c.coins);
    // Rolled gear's powers, by night and day: "Nick's Grim Bite longsword" says nothing of its fire, and
    // the day sold, kept or fought with Beard's axe of Slaughter by its name and price alone (review, Nov 30 2026).
    let rolled: Vec<String> = c.inventory.keys().filter_map(|k| Some((k, world.works.get(k).filter(|w| w.rarity > 0 && !w.mods.is_empty())?))).map(|(k, w)| format!("{} ({})", content.item_name(k), crate::content::mods_text(content, w))).collect();
    if !rolled.is_empty() {
        let _ = writeln!(s, "Powers of your rolled gear: {}.", rolled.join("; "));
    }
    // The Crimson Pact (session 859): people gave dear goods away for cheap ones, their pack naming no worth.
    // Sessions 1221-1230: Mikey, Jaquki, Jack and Pete, shown their one sword and harp here, cried them
    // at 0 sixteen times and wrote "keep my working sword out of trade" into goals: one worn or working piece is not stock.
    let worn = actions::gear(c, content).into_iter().map(|(k, _)| k).collect::<Vec<_>>();
    let kept = |k: &String| c.inventory[k] == 1 && (worn.contains(&k.as_str()) || content.items.get(k).is_some_and(|d| d.kind == "tool"));
    let mut dear: Vec<(u32, &String)> = c.inventory.keys().filter(|k| !kept(k)).map(|k| (actions::going_price(world, content, k), k)).filter(|(p, _)| *p >= 30).collect();
    dear.sort_by(|a, b| b.0.cmp(&a.0));
    if !dear.is_empty() {
        // A relic's going price sent folk to markets that buy none: some 94 sales of tourney chaplets,
        // far guilds' laurels and synods' censers failed "no market deals in" (sessions 2290-2376).
        let relic = |k: &String| match content.items.get(k).map_or(0, |d| d.renown) {
            0 => String::new(),
            _ => match content.loot.fleets.iter().find(|f| f.wants.contains(k)) {
                Some(f) => format!(" (a relic: no market buys it; the {} does, when it puts in)", f.name),
                None => " (a relic: no market buys it; folk may)".into(),
            },
        };
        let _ = writeln!(s, "Dearest you carry, each at the going price: {}; ask as much for them.", dear.iter().take(4).map(|(p, k)| format!("{} {p}c{}", content.item_name(k), relic(k))).collect::<Vec<_>>().join(", "));
    }
    // Iven carried home rowers' oaths from the Saltglass rescues and sold 2 at 30 coins (session 1859):
    // no line ever said an oath swears a free oarsman at an inn, so no one swore one in 12 sessions.
    // The Pact's store held 54 lance's bonds and 2 rowers' oaths, put away by those who bore the
    // wounded home, and none was sworn in 20 sessions (session 1911): the line named only the pack's.
    if all_skills {
        let store = world.factions.get(&c.faction).map(|f| &f.stockpile);
        let mut held: Vec<(&String, bool)> = c.inventory.iter().filter(|(_, n)| **n > 0).map(|(k, _)| (k, false)).collect();
        held.extend(store.into_iter().flatten().filter(|(k, n)| **n > 0 && c.inventory.get(*k).is_none_or(|m| *m == 0)).map(|(k, _)| (k, true)));
        for (k, stored) in held {
            let Some((rid, r, d)) = content.recipes.iter().find_map(|(rid, r)| r.inputs.contains_key(k).then_some(()).and(r.creature.as_ref()).and_then(|m| world.creature_kinds.get(m)).map(|d| (rid, r, d))) else { continue };
            if content.recipes.values().any(|o| o.creature.is_none() && o.inputs.contains_key(k)) || content.items.get(k).is_none_or(|i| i.kind != "material") { continue }
            let gathers = d.gathers.as_ref().map_or("any work".into(), |g| g.join(", "));
            let your = if stored { format!("Your people's store holds {} {}: each", store.and_then(|b| b.get(k)).copied().unwrap_or(0), content.item_name(k)) } else { format!("Your {}", content.item_name(k)) };
            let _ = writeln!(s, "{your} swears a {} to your people at {} ({rid}: {}): strength {}, carries {}, gathers {gathers}{}.", d.name, r.station.as_ref().map_or("any place".into(), |st| { let b = content.building_name(st); format!("{} {b}", if b.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }) }), content.bag_text(&r.inputs), d.strength, d.carry, actions::keep_text(world, content, r.creature.as_deref().unwrap_or_default()));
        }
    }
    let (gear, odds) = crate::combat::sheet(c, content);
    let with = if gear.is_empty() { "bare hands".to_string() } else { gear.iter().map(|k| content.item_name(k)).collect::<Vec<_>>().join(", ") };
    if all_skills { let _ = writeln!(s, "You fight with {with} (weapons by your best skills): {odds}."); }
    for m in world.creatures.iter().filter(|m| crate::creatures::quarry(world, content, m).as_deref() == Some(c.id.as_str())) {
        let d = &content.wild[&m.kind];
        let at = m.heading.as_deref().unwrap_or(&m.place);
        let near = if at == c.place { "here".to_string() } else { world.route(&c.place, at, &c.id).map_or("far off".into(), |r| format!("at {}, {}h away", world.place_name(at), r.0)) };
        let grave = d.rests.as_ref().map_or(String::new(), |g| format!(" to lie on it at {}", world.place_name(g)));
        if d.bounty {
            let _ = writeln!(s, "HUNTED: a bounty hunter (strength {}) is after the {} coins on your head: it is {near}. Away from your people's home it falls on you; beaten, you lose your head. Kill it with others, or keep home.", d.strength, actions::bounty_on(world, &c.id));
            continue;
        }
        let _ = writeln!(s, "The {} (strength {}) hunts whoever carries {item}: it is {near}. If it beats you it takes {item} back{grave}; kill it for what it carries, or give, sell or store {item}.", d.name, d.strength, item = content.item_name(d.seeks.as_deref().unwrap_or("")));
    }
    // Packs got a weight in session 150: people were told days ahead to take their hoards home.
    if world.tick < world.pack_from && content.weight(&c.inventory) > content.pack(&c.inventory) {
        let _ = writeln!(s, "FROM {} A PACK CARRIES ONLY WEIGHT {}: you carry {}. Take what you do not need to your stockpile, sell or give it before then; what you cannot carry then goes home to the stockpile by itself.", clock(world.pack_from).to_uppercase(), content.pack(&c.inventory), content.weight(&c.inventory));
    }
    // Ivo Kestrel died of thirst at Tidewood cutting planks for a day at thirst 100
    // (w1, tick 4054): only hunger had an alarm naming where to get it.
    // Mara Sedgewick, hunger 97 and health 20 at the Old Delving, was told food lay 4h away
    // but not that she had 5 hours to live, and worked on a well until she starved (session 336).
    let needs: [(f32, f32, &str, &str, fn(&crate::content::ItemDef) -> bool); 2] = [
        (c.hunger, 2.5, "HUNGRY AND NO FOOD", "food", |d| d.kind == "food" || d.kind == "raw_food"),
        (c.thirst, 3.0, "THIRSTY AND NOTHING TO DRINK", "drink", |d| d.thirst > 0),
    ];
    for (level, rise, alarm, what, fits) in needs {
        let carried = c.inventory.keys().any(|k| content.items.get(k).is_some_and(|d| fits(d) && d.kind != "raw_food"));
        if !world.has_needs(c) || level < 60.0 || carried {
            continue;
        }
        // Nearest first: in item order, ale and mead pushed the nearest well to the tenth line.
        // Brother Malachias, 7 hours to live at the Sunken Forge, saw nine bakes "here" for their
        // water, with no flour or oven near, and berries 3h off last; he rested and starved (session 468):
        // a craft is as near as the farthest of its station and the inputs he lacks.
        let dist = world.distances(&c.place, &c.id);
        let usable = actions::usable_bag(world, c);
        let nearest_where = |ok: &dyn Fn(&String, &crate::state::Place) -> bool| world.places.iter().filter(|(pid, p)| ok(pid, p)).filter_map(|(pid, _)| dist.get(pid).copied()).min().unwrap_or(99);
        // Vittoria, 3 hours to live at Ashford Fields, saw bread first, "4 wheat (here, 10 left)",
        // gathered wild wheat at 1 per 4h worn out and starved with honeycomb 2h off (session 1458):
        // an input counts the hours its gathering takes, at one's pace now, beside the road there.
        let land = actions::pace(world, content, c);
        let fetch = |k: &String, m: u32| world.places.iter().filter(|(pid, _)| known_left(world, c, pid, k).is_none_or(|(n, _)| n >= m))
            .filter_map(|(pid, p)| Some(dist.get(pid)? + p.resources.iter().filter(|x| &x.def.item == k).filter_map(|x| (1..=24).find(|&h| actions::gather_yield(c, content, x, h, land) >= m)).min()? as u64))
            .min().unwrap_or(99);
        let hours = |w: &str| -> u64 {
            if let Some(r) = w.strip_prefix("craft ").and_then(|w| content.recipes.get(w.split(' ').next()?)) {
                let st = r.station.as_deref().map_or(0, |s| nearest_where(&|_, p| p.buildings.iter().any(|b| content.buildings.get(&b.kind).and_then(|d| d.station.as_deref()) == Some(s))));
                return r.inputs.iter().filter_map(|(k, n)| n.checked_sub(usable.get(k).copied().unwrap_or(0)).filter(|m| *m > 0).map(|m| (k, m)))
                    .map(|(k, m)| fetch(k, m))
                    .fold(st, u64::max);
            }
            match w.find("h away") {
                _ if w.contains("(here") => 0,
                Some(i) => w[..i].rsplit(|ch: char| !ch.is_ascii_digit()).next().and_then(|n| n.parse().ok()).unwrap_or(99),
                None => 99,
            }
        };
        // Garrick, starving at Old Barrow, was shown "explore the wild country beyond Old Barrow
        // (here)" first, so "go now" never came, and dug stone till he died with salt meat 2h off
        // (session 1011): a guess at unknown land goes after every sure way and is not the nearest.
        // Velora, starving and worn out at Ashford Fields, saw "hunt deer or hare (here)" first,
        // won about 10%, fled 2h each time she lost, and died with honeycomb 2h off (session 1388):
        // a hunt is a gamble, so it goes after every sure way, before a guess at unknown land.
        let mut ways = vec![];
        for (id, d) in content.items.iter().filter(|(_, d)| fits(d)) {
            ways.extend(sources(world, content, c, id).into_iter().map(|w| (if w.starts_with("explore ") { 2 } else { w.starts_with("hunt ") as u8 }, hours(&w), format!("{}: {w}", d.name))));
        }
        // Vittoria starved at Ashford Fields with 112 coins, Ashford's market 2h off selling fish
        // and salt meat, told only of markets here and at home (session 1458): the nearest other one.
        let home = world.factions.get(&c.faction).map(|f| f.home.as_str());
        let market = world.markets.iter().filter(|(pid, _)| **pid != c.place && Some(pid.as_str()) != home && !c.lich && world.knows_way(&c.id, pid) && crate::economy::open_to(world, &c.faction, pid))
            .filter_map(|(pid, m)| {
                let mut goods: Vec<_> = m.stock.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| fits(d) && d.kind != "raw_food"))
                    .map(|(k, n)| (crate::economy::asks(world, content, pid, k), k, n)).filter(|x| x.0 <= c.coins).collect();
                goods.sort();
                let goods: Vec<String> = goods.iter().take(4).map(|(p, k, n)| format!("{} {n} at {p}c", content.item_name(k))).collect();
                Some((*dist.get(pid)?, pid, goods)).filter(|x| !x.2.is_empty())
            }).min_by_key(|x| x.0);
        if let Some((h, pid, goods)) = market {
            ways.push((0, h, format!("buy at the market at {} ({h}h away; {})", world.place_name(pid), goods.join(", "))));
        }
        ways.sort_by_key(|w| (w.0, w.1));
        let left = ((100.0 - level) / rise).floor() as u64;
        let go = match ways.iter().find(|w| w.0 == 0).map(|w| w.1) {
            _ if world.marooned(&c.id) => "; you are marooned: none of it is yours until one who sails takes you off".to_string(),
            None | Some(0) => String::new(),
            Some(n) => format!("; the nearest is {n}h away"),
        };
        let when = if level >= 100.0 { "STARVING NOW: every skill of yours counts at half until you eat and drink".to_string() } else { format!("at 100, in about {left}h, every skill of yours counts at half until you eat and drink") };
        let _ = writeln!(s, "{alarm}: {when}{go}; rest and sleep do not feed you. Ways to get {what}, before anything else:\n  - {}", ways.iter().take(10).map(|w| w.2.clone()).collect::<Vec<_>>().join("\n  - "));
    }
    let best = masters(world, content, c);
    // One's own trades show even when low: alban_ brewed ten times on a brewing his voice had
    // marked down at 0, unseen, and wondered why it taught him nothing (chat note 446.1).
    let mut known: Vec<(&String, &f32)> = c.skills.iter().filter(|(k, x)| level(**x) > 2 || c.profession_skills.contains(*k)).collect();
    // Every skill a person had, some 30, ran 350 characters in each day prompt (w1 sessions 509-511):
    // by day, one's trades, what one is best in the valley at and the six best.
    let lesser = if all_skills { 0 } else {
        let mut by: Vec<&String> = known.iter().map(|(k, _)| *k).collect();
        by.sort_by(|a, b| c.skills[*b].total_cmp(&c.skills[*a]));
        let keep: Vec<&String> = by.iter().take(3).copied().collect();
        let n = known.len();
        known.retain(|(k, _)| keep.contains(k) || c.profession_skills.contains(k));
        n - known.len()
    };
    let skills: Vec<String> = known.iter().map(|(k, x)| {
        let mut notes: Vec<String> = vec![];
        if best.get(k.as_str()).is_some_and(|b| b.0.id == c.id) {
            notes.push("best in the valley".into());
        }
        // The night knows how often a master's work bears their name; the day does not grow.
        let n = actions::named_in_100(level(**x));
        let (magic, rare) = actions::rolled_in_100(level(**x));
        if all_skills && n > 0 && actions::makes_rolled(content, k) {
            notes.push(if rare > 0 { format!("gear {magic}% magic, {rare}% rare") } else { format!("gear {magic}% magic, rare from 80") });
        } else if all_skills && n > 0 && actions::makes_named(content, k) {
            notes.push(format!("{n} in 100 pieces named yours"));
        }
        // A mark is the player's word: the night plans around a skill let go, and one held stays.
        match c.marks.get(k.as_str()).map(String::as_str) {
            Some("down") => notes.push("▼".into()),
            Some("lock") => notes.push("held where it is".into()),
            _ => {}
        }
        let notes = if notes.is_empty() { String::new() } else { format!(" ({})", notes.join("; ")) };
        format!("{k} {}{notes}", level(**x))
    }).collect();
    let lesser = if lesser > 0 { format!(", and {lesser} lesser") } else { String::new() };
    let half = if actions::starving(c) && world.has_needs(c) { " (STARVING: each counts at half now)" } else { "" };
    let _ = writeln!(s, "Skills: {}{lesser}{half}.", if skills.is_empty() { "none yet".into() } else { skills.join(", ") });
    // Beard read "your voice lets it fade" as his own choice and spent session 1740 "choosing" to
    // stop it, paying for lessons; one line, not a gloss on each (Adanneon has 26 marked).
    if skills.iter().any(|k| k.contains('▼')) {
        let _ = writeln!(s, "▼: the voice that guides your fate lets it fade, and only that voice can lift the mark, not you: using it or a lesson teaches you nothing.");
    }
    let total = actions::skill_total(c);
    // Only the night plans what fades (variant evens_together won by day, session 1446).
    if all_skills && total + 50 > actions::SKILL_CAP {
        let fading = actions::fading_skill(c).unwrap_or_default();
        let why = if actions::marked_down(c, &fading) { "marked ▼" } else { "the one you have used least lately" };
        let _ = writeln!(s, "Your skills total {total} levels of the {} a mind can hold; past it, {fading}, {why}, fades as you learn.", actions::SKILL_CAP);
    }
    // The reputation number is the night's: the day played better without it (variant evens_again).
    if all_skills && c.reputation != 0 {
        let _ = writeln!(s, "Reputation: {}.", c.reputation);
    }
    // Where they stand among other peoples, as a spy's report counts it (the night's, like reputation).
    if all_skills {
        let st: Vec<String> = world.standing(&c.id).iter().filter(|(_, t, via)| *t >= 1.0 || via.is_some())
            .map(|(f, t, via)| {
                let lends = actions::credit_limit(world, &c.id, f);
                let lends = if lends > 0 && via.is_none() { format!(": their store lends you up to {lends} coins' worth") } else { String::new() };
                // Standing fades without dealings (World::fade_standing): told, so it can be kept.
                let fading = match world.since_dealt(&c.id, f) {
                    _ if *t <= crate::state::KNOWN || via.is_some() => String::new(),
                    Some(d) if d * 24 < crate::state::TENDED => String::new(),
                    Some(d) => format!(", fading, no dealings {d} days"),
                    None => ", fading".into(),
                };
                format!("{} {} ({t:.0}{fading}){lends}{}", world.factions[f].name, crate::state::trust_name(*t), via.as_ref().map_or(String::new(), |n| format!(", {n} your inside hand: +{} unseen at their store", actions::INSIDE)))
            })
            .collect();
        if !st.is_empty() {
            let lend = if st.iter().any(|l| l.contains("lends you")) { " A store lends on your word at their home, owed in 2 days." } else { "" };
            let keep = if st.iter().any(|l| l.contains("fading")) { " A fading standing falls 2 a dawn to known till a trade, gift, filled order, debt paid, site work or letter by bird." } else { "" };
            // Weddings gave the living nothing and were never told outside a talk: one in 2,143 sessions (uptake wake 2143).
            let wed = if world.characters.get(&c.spouse).is_some_and(|x| x.alive) { "" } else { " Wed to one of another people (asked in talk), you would stand in their inner circle while your spouse lives, never fading." };
            let _ = writeln!(s, "Among other peoples you are: {}.{lend}{keep}{wed}", st.join("; "));
        }
        if let Some((by, until)) = c.in_pay.as_ref().filter(|(_, u)| world.tick < *u) {
            let _ = writeln!(s, "You took {}'s coin, their inside hand among your own people for {} days more: their spying learns your inner circle's secrets and their thieves come at your store past you; a theft from it will point at you, and your people may seize you for it.", world.char_name(by), (until - world.tick).div_ceil(24));
        }
    }
    // What one's minions cost, so an army is a choice and not free for ever.
    let mut keep = Bag::new();
    let mut n = 0;
    // Old Dirty Bastard gave away the 7 raw meat his wolf ate, his people's store holding none,
    // and it left at dawn (session 639): the shortfall is told before it is too late.
    let store = world.factions.get(&c.faction).map(|f| &f.stockpile);
    let covered = |b: &Bag| b.iter().all(|(k, v)| k == COINS || c.inventory.get(k).copied().unwrap_or(0) + store.and_then(|s| s.get(k)).copied().unwrap_or(0) >= *v);
    let (mut short, mut alts) = (Bag::new(), BTreeSet::new());
    for m in world.creatures.iter().filter(|m| m.owner.as_deref() == Some(c.id.as_str())) {
        let options = m.faction.as_deref().map_or(vec![], |f| world.upkeeps_of(f, &m.kind));
        let Some(cost) = options.first().filter(|b| !b.is_empty()) else { continue };
        n += 1;
        for (k, v) in cost {
            bag_add(&mut keep, k, *v);
        }
        for b in &options[1..] {
            alts.insert(format!("{} for {}", content.bag_text(b), content.bag_text(cost)));
        }
        if !options.iter().any(covered) {
            for (k, v) in cost.iter().filter(|(k, _)| k.as_str() != COINS) {
                bag_add(&mut short, k, *v);
            }
        }
    }
    if n > 0 {
        let alts = if alts.is_empty() { String::new() } else { format!(" ({} does as well)", alts.into_iter().collect::<Vec<_>>().join(", ")) };
        // Nagash gathered and stored bones a whole day for a reserve "comfortably beyond" upkeep with
        // 146 in store, twelve days' keep, told only the dawn's cost (w1, Oct 30 2026).
        let days = keep.iter().filter(|(k, _)| k.as_str() != COINS).map(|(k, v)| (c.inventory.get(k).copied().unwrap_or(0) + store.and_then(|s| s.get(k)).copied().unwrap_or(0)) / v.max(&1)).min();
        let days = days.filter(|d| *d > 0).map_or(String::new(), |d| format!(" (what you and your stores hold keeps them {d} days)"));
        let _ = writeln!(s, "Your {n} hired or sworn minions take {}{alts} each dawn{days}, from you or else your people's stores; unpaid, the newest leaves, one each dawn; each costs a fifth more for each other of its kind your people keep.", actions::bag_text_coins(content, &keep));
        if !short.is_empty() {
            let mut kinds: BTreeMap<String, u32> = BTreeMap::new();
            for m in world.creatures.iter().filter(|m| m.owner.as_deref() == Some(c.id.as_str()) && !matches!(m.order, Order::Gather { .. }))
                .filter(|m| world.creature_kinds.get(&m.kind).is_some_and(|k| k.gather_rate > 0.0 && k.gathers.as_ref().is_some_and(|g| !g.is_empty()))) {
                *kinds.entry(m.kind.replace('_', " ")).or_default() += 1;
            }
            let hunters: Vec<String> = kinds.iter().map(|(k, n)| format!("{n} {k}")).collect();
            let hunt = if hunters.is_empty() { String::new() } else { format!(" ({} can be commanded to gather for it)", hunters.join(", ")) };
            let _ = writeln!(s, "You and your people's store lack {} of that: at dawn one leaves unless you get it{hunt}.", content.bag_text(&short));
        }
    }
    if let Some(st) = world.stalls.get(&c.id) {
        let till = if st.till > 0 { format!("; {} coins in its till wait for you there", st.till) } else { String::new() };
        // Tobias's sold-out stall vanished from his view, and four customers asked it for bread seven times (session 255).
        let wares = if st.goods.is_empty() { "sold out, so buyers walk away: put goods on it".to_string() } else { actions::stall_wares(content, st) };
        let held = crate::creatures::held_against(world, c, &st.place).map_or(String::new(), |(n, f)| format!("; {n} minions of {f}, your enemies, hold that place and may fall on you there once a day"));
        let _ = writeln!(s, "Your stall \"{}\" at {} (weight {} of {}): {wares}{till}{held}.", st.name, world.place_name(&st.place), content.weight(&st.goods), actions::STALL_HOLDS);
    }
    // A chest from before one's home at one's people's home goes into that home when it is next opened.
    let at_hall = |pid: &str| world.factions.get(&c.faction).is_some_and(|f| f.home == pid);
    let home = actions::home_of(world, content, &c.id);
    if let Some((pid, h)) = home {
        let mut stash = h.stash.clone();
        for (k, v) in c.chest.iter().filter(|_| at_hall(pid)) {
            bag_add(&mut stash, k, *v);
        }
        let held = if stash.is_empty() { "nothing".to_string() } else if all_skills { actions::bag_text_coins(content, &stash) } else {
            let (aims, top) = (actions::aims(c), actions::top_skills(c));
            let (shown, rest): (Bag, Bag) = stash.iter().map(|(k, v)| (k.clone(), *v)).partition(|(k, _)| k == COINS || actions::wanted(content, &aims, &top, k));
            let rest = if rest.is_empty() { String::new() } else { format!(" and {} other kinds", rest.len()) };
            format!("{}{rest}", actions::bag_text_coins(content, &shown))
        };
        let _ = writeln!(s, "Your home, {} #{} at {}, holds {held}.", content.building_name(&h.kind), h.id, world.place_name(pid));
    }
    if !c.chest.is_empty() && !home.is_some_and(|(pid, _)| at_hall(pid)) {
        let home = world.factions.get(&c.faction).map_or(String::new(), |f| world.place_name(&f.home));
        let _ = writeln!(s, "Your chest at {home} holds {}.", actions::bag_text_coins(content, &c.chest));
    }
    s
}

/// What reaches a character from beyond: their player's whisper, the news. By day only the
/// news of here and of oneself or one's people: a day of the Brotherhood's thefts at the
/// Crossroads stood in every prompt in the valley (session 466); the night hears it all.
/// The night's: earlier whispers and the news within reach. News left the day (variant
/// evens_together won, session 1446).
fn heard(world: &World, c: &Character) -> String {
    let mut s = String::new();
    // A whisper was heard for a day and gone (the user: it should be a large part of the game and
    // go with the character): it stays until another comes, with one's own last word on it, and
    // the night remembers the earlier ones and what was made of them.
    if !c.whispers.is_empty() {
        let old: Vec<String> = c.whispers.iter().rev().take(3).map(|w| format!("{} \"{}\"{}{}{}", clock(w.tick), clip(&w.text, 160), if w.asked.is_empty() { String::new() } else { format!(" (answering your \"{}\")", clip(&w.asked, 100)) }, if w.answer.is_empty() { String::new() } else { format!(" (you said: {})", clip(&w.answer, 160)) }, match w.how.as_str() { _ if w.done == 0 => String::new(), "replaced" => format!(", left unfinished when a new one came {}", clock(w.done)), how => format!(", set down as {} {}", if how.is_empty() { "done" } else { how }, clock(w.done)) })).collect();
        let _ = writeln!(s, "Earlier whispers: {}", old.join("; "));
    }
    // A question to the voice was heard once as the day's deed, then forgotten: Beard's, unanswered,
    // left his nights after the first (session 2130); it is kept in mind until answered.
    if let Some(q) = c.asked.as_ref().filter(|q| q.answered == 0) {
        let _ = writeln!(s, "You asked the voice {}: \"{}\" (no answer yet).", clock(q.tick), clip(&q.text, 200));
    }
    let reach = world.distances(&c.place, &c.id);
    for n in world.news.iter().filter(|n| world.tick < n.tick + 24 && n.place.as_ref().is_none_or(|p| reach.contains_key(p))) {
        let _ = writeln!(s, "News: {}", n.text);
    }
    s
}

/// Whether one lives by taking: a thief by trade or by skill, or one whose plan or goals mean to
/// steal or raid. Only they are told whose purse is fat and which enemy hoard is richest.
fn taker(c: &Character) -> bool {
    let aims = actions::aims(c);
    actions::top_skills(c).iter().any(|k| *k == "stealing") || ["steal", "rob", "raid", "heist", "lift", "purse"].iter().any(|w| aims.contains(w))
}

/// To a builder who can raise a salvage cradle, the nearest stripped wrecks (world wake 1946).
fn salvage_line(world: &World, content: &Content, c: &Character) -> String {
    let Some((id, r)) = content.recipes.iter().find(|(_, r)| r.rite.as_ref().is_some_and(|x| x.salvage > 0.0) && actions::skill_level(c, &r.skill) >= r.min_skill) else { return String::new() };
    let mut wrecks: Vec<(u64, String)> = world.places.iter().filter_map(|(pid, p)| {
        let spent: Vec<String> = p.resources.iter().filter(|x| actions::salvageable(x)).map(|x| content.item_name(&x.def.item)).collect();
        let (h, _) = world.route(&c.place, pid, &c.id).filter(|_| !spent.is_empty())?;
        Some((h, format!("{} ({h}h: {})", p.name, spent.join(", "))))
    }).collect();
    if wrecks.is_empty() { return String::new() }
    wrecks.sort();
    let with = r.rite.as_ref().and_then(|x| x.with.as_ref()).map_or(String::new(), |w| format!(", a {} carried", content.item_name(w)));
    format!("Stripped wrecks your building could salvage: {id} ({}{with}, worked there) lifts a quarter of each spent cargo onto the shore for anyone to gather without a ship: {}.\n", content.bag_text(&r.inputs), wrecks.into_iter().take(3).map(|(_, w)| w).collect::<Vec<_>>().join("; "))
}

/// Rumours at an inn or a crossroads, told without their teller, unless one's eye
/// (investigation) beats the teller's tongue (performing) by 5.
/// Papers one holds that name someone's deed, and what reading them out does: the game master's
/// found documents were carried and stored and never used (sessions 2354-2358).
fn proofs(world: &World, content: &Content, c: &Character) -> String {
    let home = crate::actions::home_of(world, content, &c.id).map(|(p, b)| (p, b.stash.clone()));
    let mut s = String::new();
    for (k, d) in content.items.iter().filter_map(|(k, d)| d.proof.as_ref().map(|p| (k, p))) {
        let Some(t) = world.characters.get(&d.against).filter(|t| t.alive) else { continue };
        let has = |b: &crate::content::Bag| b.get(k).is_some_and(|n| *n > 0);
        let store = world.factions.get(&c.faction).filter(|f| has(&f.stockpile)).map(|f| format!("in your people's store at {}", world.place_name(&f.home)));
        let at = if has(&c.inventory) { Some("carried".to_string()) } else if has(&c.chest) { Some("in your chest".into()) } else if let Some((p, _)) = home.as_ref().filter(|(_, b)| has(b)) { Some(format!("in your home at {}", world.place_name(p))) } else { store };
        let Some(at) = at else { continue };
        // Bennet planned night after night to read the ledger of their own past, held it in their
        // people's store and was never shown a word (sessions 2438-2448).
        if t.id == c.id {
            let _ = writeln!(s, "A paper about you ({at}): {k} tells that {} {}. Whoever else has it at hand reads the same, and may proclaim it.", t.name, d.deed);
            continue;
        }
        let teeth = match d.kind.as_str() { "theft" => " (known for a thief a week)", "faith" => " (believers of their faith who hear it doubt it)", _ => "" };
        let _ = writeln!(s, "Proof you hold ({at}): {k} shows that {} {}. Proclaimed at a people's home, an inn or a crossroads (carried, or from your store at home), it reaches all there and their people: they lose name{teeth} and turn angry with you.", t.name, d.deed);
    }
    s
}

fn rumours(world: &World, c: &Character) -> String {
    let mut heard = String::new();
    if !actions::talk_place(world, &c.place) {
        return heard;
    }
    for r in world.places[&c.place].rumors.iter().filter(|r| r.by != c.id && world.tick < r.tick + 48) {
        let teller = world.characters.get(&r.by);
        let sharp = teller.is_some_and(|t| skill_level(c, "investigation") > skill_level(t, "performing") + 5);
        let by = if sharp { format!(" (you can tell {} [{}] started it)", world.char_name(&r.by), r.by) } else { String::new() };
        let _ = writeln!(heard, "Word going round here: \"{}\"{by}", r.text);
    }
    heard
}

/// Whose purse one's people saw up close in the last ten days: (them, coins then, the newest sighting).
pub fn purses_seen<'a>(world: &'a World, c: &Character) -> Vec<(&'a Character, &'a crate::state::Sighting)> {
    let mut seen: BTreeMap<&str, &crate::state::Sighting> = BTreeMap::new();
    for m in world.characters.values().filter(|m| m.id == c.id || (m.alive && m.faction == c.faction)) {
        for (of, s) in m.sighted.iter().filter(|(_, s)| s.purse >= 300 && s.tick + 240 > world.tick) {
            if seen.get(of.as_str()).is_none_or(|x| x.tick < s.tick) {
                seen.insert(of, s);
            }
        }
    }
    let mut v: Vec<_> = seen.into_iter().filter_map(|(of, s)| Some((world.characters.get(of).filter(|o| o.alive && o.id != c.id && o.faction != c.faction)?, s))).collect();
    v.sort_by_key(|(_, s)| std::cmp::Reverse(s.purse));
    v
}

/// The valley's talk, for the night: who carries a heavy purse (to takers), who has a good or
/// bad name. Thieves asked each other for "a rich outsider" for days and nobody knew one.
/// Only purses one may take: Corvin heard of his own brothers' (Adanneon, Alban, Velora), whom
/// the creed forbids, and of no outsider's (Garrick 1140, Archeon 1099), and in 20 w1 sessions
/// the Brotherhood never backstabbed or poisoned (Oct 30, 2026). Only purses one's people saw:
/// Rufus was told of every rich purse in the valley as it stood that hour (the user, Nov 20 2026).
fn talk(world: &World, content: &Content, c: &Character) -> String {
    let others: Vec<&Character> = world.characters.values().filter(|o| o.alive && o.id != c.id).collect();
    let rich: Vec<_> = if taker(c) { purses_seen(world, c).into_iter().filter(|(o, _)| !actions::sworn(content, c, &o.faction)).take(3).collect() } else { Vec::new() };
    let mut talk: Vec<String> = rich.iter().map(|(o, s)| {
        let cut = actions::purse_cut(c, content, s.purse);
        let purse = if cut > actions::haul(c, content, 1).1 { format!("a heavy purse (your hands would lift up to {cut} of it a theft, if no coffer locks it)") } else if s.purse >= 1000 { "a heavy purse".into() } else { "a fat purse".into() };
        let by = if c.sighted.get(&o.id).is_some_and(|x| x.tick == s.tick) { "you" } else { "your people" };
        format!("{} [{}] carried {purse} when {by} saw them at {} on Day {}", o.name, o.id, world.place_name(&s.place), crate::state::day_of(s.tick))
    }).collect();
    // The richest hoards kept at home, behind a lock: Roadman George's house at Bloodbriar held
    // 140,782 coins while thieves heard only of purses in packs (session 1286).
    let mut hoards: Vec<(u32, String)> = world.places.iter().flat_map(|(pid, p)| p.buildings.iter().map(move |b| (pid, b)))
        .filter_map(|(pid, b)| Some((b.stash.get(COINS).copied().filter(|n| *n >= 5000)?, pid, b, world.characters.get(b.owner.as_deref()?)?)))
        .filter(|(_, pid, _, o)| o.id != c.id && !actions::sworn(content, c, &o.faction) && !world.hideout(&o.faction, pid))
        // A hoard is talked of where one's people have been, not across the whole valley.
        .filter(|(_, pid, _, _)| world.characters.values().any(|m| (m.id == c.id || m.faction == c.faction) && m.seen.contains_key(*pid)))
        .map(|(n, pid, b, o)| (n, format!("{} keeps about {} coins in their {} #{} at {} (locked: with lockpicks your hands lift up to {} of it a break-in)", o.name, (n + 500) / 1000 * 1000, content.building_name(&b.kind), b.id, world.place_name(pid), actions::purse_cut(c, content, n))))
        .collect();
    hoards.sort_by_key(|h| std::cmp::Reverse(h.0));
    talk.extend(hoards.into_iter().take(if taker(c) { 2 } else { 0 }).map(|h| h.1));
    // What each people gets back of what is stolen from it, so a thief weighs whom to rob (the
    // Brotherhood's proposal, session 1659: deterrence earned, not a ban).
    let kept: Vec<String> = world.factions.iter().filter(|(fid, f)| taker(c) && f.kept.len() >= 2 && **fid != c.faction && !actions::sworn(content, c, fid))
        .map(|(_, f)| format!("{} {} of the last {}", f.name, f.kept.iter().filter(|r| r.1).count(), f.kept.len())).collect();
    if !kept.is_empty() {
        talk.push(format!("thieves are seized and the goods got back by {}", kept.join(", ")));
    }
    // Robbing an ally costs the alliance if the claim is refused (the Brotherhood refused its allies'
    // claims some 16 times in 10 sessions, nothing following, sessions 2023-2033).
    if let Some(f) = world.factions.get(&c.faction).filter(|_| taker(c)).filter(|f| !f.allies.is_empty()) {
        talk.push(format!("{} are your people's allies: a theft from them your council refuses to pay for ends the alliance", f.allies.iter().map(|a| world.factions.get(a).map_or(a.as_str(), |o| o.name.as_str())).collect::<Vec<_>>().join(" and ")));
    }
    let mut names: Vec<&&Character> = others.iter().filter(|o| o.reputation <= -8 || o.reputation >= 5).collect();
    names.sort_by_key(|o| std::cmp::Reverse(o.reputation.abs()));
    talk.extend(names.iter().take(3).map(|o| format!("{} {}", o.name, if o.reputation < 0 { "has a bad name (broken deals, theft, plunder)" } else { "is spoken well of" })));
    if talk.is_empty() {
        return String::new();
    }
    format!("Talk has it: {}.\n", talk.join("; "))
}

/// The richest enemy hoard one knows the way to, for takers, at night.
fn rich_purse(world: &World, content: &Content, c: &Character) -> String {
    let hours = world.distances(&c.place, &c.id);
    // The Brotherhood bled the Wardens down to 196 coins on 30,708 of its own, and no Warden ever
    // saw that hoard: an enemy store is named only for an item one needs (session 437).
    // Only what one's people counted by scouting it: the treasury as it stood tonight was told to
    // every taker who knew the way (the user, Nov 20 2026: teleported).
    let counted = |fid: &str| world.characters.values().filter(|m| m.id == c.id || (m.alive && m.faction == c.faction))
        .flat_map(|m| m.intel.iter()).filter(|i| i.about == fid).filter_map(|i| Some((i.tick, i.guard.as_ref()?))).max_by_key(|(t, _)| *t);
    let purse = world.factions.iter().filter(|(fid, o)| world.at_odds(&c.faction, fid) && world.knows_way(&c.id, &o.home))
        .filter(|(fid, o)| actions::raid_sides(world, content, c, &o.home).is_some_and(|x| &x.0 == *fid))
        .filter_map(|(fid, o)| Some((o, counted(fid).filter(|(_, g)| g.treasury >= 1000)?))).max_by_key(|(_, (_, g))| g.treasury);
    // Only a raid in person takes coins; minions carry off goods.
    if let Some((o, (tick, g))) = purse.filter(|_| taker(c) && !actions::holds_back(world, c)) {
        let (_, atk, _, _, _) = actions::raid_sides(world, content, c, &o.home).unwrap();
        let at = hours.get(&o.home).map_or(String::new(), |h| format!(" ({h}h away)"));
        return format!("Richest enemy purse your people counted: {} kept about {} coins at {}{at} [{}] when scouted on Day {}; a won raid there in person takes a tenth of it, shared among the raiders (you {atk}, all your people as one heist {}, vs their defense then {}).", o.name, (g.treasury + 500) / 1000 * 1000, world.place_name(&o.home), o.home, crate::state::day_of(tick), atk + heist_help(world, content, c, &o.home), g.defense) + "\n";
    }
    String::new()
}

/// The sleeping wyrm's hoard, for thieves at night: a hidden way runs to it, and its gold lies heaped.
fn wyrm_hoard(world: &World, content: &Content, c: &Character) -> String {
    let thief = actions::top_skills(c).iter().any(|s| *s == "stealing" || *s == "stealth");
    let Some((fid, f)) = world.factions.iter().find(|(fid, _)| crate::wyrm::of_people(world, fid).is_some()).filter(|_| thief) else { return String::new() };
    let door = if crate::wyrm::sealed(world, &c.id, &f.home) { format!(", but {}", crate::wyrm::DOOR) } else { String::new() };
    let way = if world.knows_way(&c.id, &f.home) { format!("you know the way [{}]{door}", f.home) } else { format!("a hidden way runs to it from the Kings' Barrow [kingsbarrow], found by exploring there (a survey lantern by night shows it at once){door}") };
    if world.wyrm.sleeps_until > 0 {
        let till = if crate::wyrm::homebound(world) { "for good".to_string() } else { format!("until {}", clock(world.wyrm.sleeps_until)) };
        return format!("The Old Wyrm sleeps on {} coins in its lair {till}; {way}. Stolen from there ({fid}), a lift carries off up to {} coins, and any lift, great or small, may wake it: a poppy-fume pot lit keeps it under.\n", f.treasury, actions::hoard_cut(c, content, f.treasury));
    }
    // Awake and away, its heap is the safest it will ever be (session 1280).
    let abroad = world.characters.values().find(|o| crate::wyrm::is(o) && o.alive).is_some_and(|w| w.place != f.home || actions::travelling(w));
    if !abroad {
        return String::new();
    }
    format!("The Old Wyrm is awake and abroad, its {} coins left unwatched in its lair; {way}. Stolen from there now ({fid}), a lift carries off up to {} coins and wakes nothing, till it flies home.\n", f.treasury, actions::hoard_cut(c, content, f.treasury))
}

/// The richest people's vaults are the envy of the valley: their rarest goods are talked of
/// everywhere, at night, so buyers and takers come to them (the Brotherhood's proposal, session
/// 643: a Stair famed for riches and rarities, to be had only within its walls).
fn famed_hoard(world: &World, content: &Content, c: &Character) -> String {
    let Some((fid, f)) = world.factions.iter().filter(|(_, f)| f.treasury >= 10_000).max_by_key(|(_, f)| f.treasury) else { return String::new() };
    let value = |k: &str| content.items.get(k).map_or(0, |i| i.value);
    let mut rare: Vec<&String> = f.stockpile.iter().filter(|(k, n)| **n > 0 && value(k) >= 90).map(|(k, _)| k).collect();
    rare.sort_by_key(|k| std::cmp::Reverse(value(k)));
    let rare: Vec<String> = rare.iter().take(4).map(|k| content.item_name(k)).collect();
    if rare.is_empty() {
        return String::new();
    }
    let at = world.place_name(&f.home);
    if *fid == c.faction {
        format!("Your people's vaults at {at} are the envy of the valley ({}): outsiders hear of them, to buy such rarities dear from your stalls there or to take them at the risk of their lives.\n", rare.join(", "))
    } else {
        format!("The envy of the valley: {}'s vaults at {at} are said to hold riches beyond counting, {} among them; such rarities are had only there, bought dear at their stalls or stolen at the risk of one's life.\n", f.name, rare.join(", "))
    }
}

/// Where the relics lie, at night: one's own people's by name and place, another's as the valley
/// knows them (its count, who carries one, its store only to a web of spies, as on the site). With
/// every tale's relic found, the Library's explorers searched ruins holding nothing while the Pact's
/// store held 18 and Aki of Ashford carried 7, and no night said so (Nov 20 2026).
fn relic_line(world: &World, content: &Content, c: &Character) -> String {
    let relic = |k: &String| content.items.get(k).is_some_and(|d| d.renown > 0);
    let count = |b: &Bag| b.iter().filter(|(k, _)| relic(k)).map(|(_, n)| *n).sum::<u32>();
    let mut out = Vec::new();
    for (fid, f) in world.factions.iter().filter(|(fid, _)| crate::wyrm::of_people(world, fid).is_none()) {
        let folk: Vec<&Character> = world.characters.values().filter(|o| o.alive && &o.faction == fid).collect();
        if *fid == c.faction {
            let mut mine = Vec::new();
            // The store by count: the Pact's 28 named one by one were 1,332 chars a night for each of its folk.
            let stored = count(&f.stockpile);
            if stored > 0 {
                mine.push(format!("{stored} in the store"));
            }
            let mut put = |b: &Bag, at: String| {
                let here: Vec<String> = b.iter().filter(|(k, n)| **n > 0 && relic(k)).map(|(k, n)| format!("{}{}", if *n > 1 { format!("{n} ") } else { String::new() }, content.item_name(k))).collect();
                if !here.is_empty() {
                    mine.push(format!("in {at} {}", here.join(", ")));
                }
            };
            for o in &folk {
                let who = if o.id == c.id { "your".to_string() } else { format!("{}'s", o.name) };
                put(&o.inventory, format!("{who} pack"));
                put(&o.chest, format!("{who} chest"));
                if let Some(s) = world.stalls.get(&o.id) {
                    put(&s.goods, format!("{who} stall"));
                }
            }
            for (pid, b) in world.places.iter().flat_map(|(pid, p)| p.buildings.iter().map(move |b| (pid, b))).filter(|(_, b)| b.faction.as_deref() == Some(fid.as_str())) {
                put(&b.stash, format!("stash at {}", world.place_name(pid)));
            }
            if !mine.is_empty() {
                out.insert(0, format!("yours {}", mine.join("; ")));
            }
            continue;
        }
        let n = count(&world.holdings(fid));
        if n == 0 {
            continue;
        }
        let mut lie: Vec<String> = folk.iter().map(|o| (o, count(&o.inventory))).filter(|(_, k)| *k > 0).map(|(o, k)| format!("{} carries {k}", o.name)).collect();
        if crate::spy::strength(world, &c.faction, fid) >= crate::spy::EYES {
            lie.push(format!("{} in their store", count(&f.stockpile)));
        }
        out.push(format!("{} {n}{}", f.name, if lie.is_empty() { String::new() } else { format!(" ({})", lie.join(", ")) }));
    }
    if out.is_empty() {
        return String::new();
    }
    // Explore found nothing more once the tales ran out; said here, once.
    let found = content.explore.relics.iter().all(|r| world.relics_found.contains(&r.item));
    let end = if found { "; every relic of the tales is found, and they change hands only by trade, theft, raid or treaty" } else { "" };
    // Tales still unfound, told to explorers who stand near their level, wherever they sleep.
    let lvl = actions::skill_level(c, "exploring");
    // Seraphine (exploring 60) read "the Last Marshal's Spear in battlefield country" for many sessions
    // and never searched Crowfield, the valley's one battlefield: name the places one knows and the prize.
    let tales: Vec<String> = content.explore.relics.iter().filter(|r| !world.relics_found.contains(&r.item) && lvl + 10 >= r.min_skill).map(|r| {
        // A tale may name one place by id (actions::untold_relic), told by its name, not "princesargosy country".
        let at: Vec<String> = world.places.iter().filter(|(id, p)| (r.kinds.contains(&p.kind) || r.kinds.contains(*id)) && world.knows_way(&c.id, id)).map(|(id, _)| world.place_name(id)).collect();
        let at = if at.is_empty() { format!("in {} country", r.kinds.join(" or ")) } else { format!("at {}", at.join(" or ")) };
        let d = content.items.get(&r.item);
        let what = d.map_or(String::new(), |d| match d.kind.as_str() {
            "weapon" | "armor" => format!("power {}, ", d.power),
            _ if d.work > 0.0 => format!("{} x{} for {}, ", d.kind, d.work, d.skills.join(" and ")),
            _ => String::new(),
        });
        format!("{} ({what}renown {}) {at} (exploring {})", content.item_name(&r.item), d.map_or(0, |d| d.renown), r.min_skill)
    }).collect();
    let tales = if tales.is_empty() { String::new() } else { format!(" Tales tell of relics no one has found, for the explorer who searches there: {}.", tales.join(", ")) };
    format!("Relics (each adds its renown to its people's){end}: {}.{tales}\n", out.join(". "))
}

/// Strangers in sight of one's people's watch posts, at night; nothing when the roads are quiet.
fn watch_line(world: &World, c: &Character) -> String {
    let mut seen: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let people = |f: &str| world.factions.get(f).map_or(f.to_string(), |p| p.name.clone());
    for pid in world.sees(&c.faction) {
        let Some(pid) = world.places.get_key_value(&pid).map(|(k, _)| k.as_str()) else { continue };
        for o in world.characters.values().filter(|o| o.alive && o.place == pid && o.faction != c.faction && !actions::travelling(o) && !world.hideout(&o.faction, pid)) {
            seen.entry(pid).or_default().push(format!("{} ({})", o.name, people(&o.faction)));
        }
        let mut minions: BTreeMap<(&str, &str), u32> = BTreeMap::new();
        for m in world.creatures.iter().filter(|m| m.place == pid && m.faction.as_deref().is_some_and(|f| f != c.faction)) {
            *minions.entry((m.kind.as_str(), m.faction.as_deref().unwrap())).or_default() += 1;
        }
        for ((kind, f), n) in minions {
            seen.entry(pid).or_default().push(format!("{n} {} ({})", kind.replace('_', " "), people(f)));
        }
    }
    if seen.is_empty() {
        return String::new();
    }
    let list: Vec<String> = seen.iter().map(|(pid, v)| format!("{}: {}", world.place_name(pid), v.join(", "))).collect();
    format!("Your people's watch posts and troops see: {}.\n", list.join("; "))
}

/// What watches one's people's store, for a night whose goals or plan are about a watch. Six
/// brothers planned "four uninterrupted stockpile hours with awake handover" night after night
/// (session 2412) and counted every hour of crafting at home as a watch broken, though the engine
/// counts anyone of theirs awake there, whatever they do, and there is no watch to stand.
fn store_watch(world: &World, content: &Content, c: &Character) -> String {
    let mind = c.mind.goals.iter().map(|g| g.text.as_str()).chain(c.mind.threads.iter().map(|t| t.aim.as_str())).chain([c.mind.plan.as_str()]);
    let Some(f) = world.factions.get(&c.faction).filter(|f| world.places.contains_key(&f.home) && mind.into_iter().any(|t| t.to_lowercase().contains("watch"))) else { return String::new() };
    let (eye, who) = actions::home_watch(world, content, &c.faction, &f.home, &[]);
    let now = if eye == 0 { "nothing".to_string() } else { format!("{who} (eye {eye})") };
    format!("Your people's store at {}: whoever of you is at home and awake watches it, whatever they do there (crafting, trading, talking: eye 10 + investigation, the best counts, each more +5); asleep or away, no one does. There is no watch to stand, promise or hand over. While you all sleep, it watches with: {now}.\n", world.place_name(&f.home))
}

fn place_block(world: &World, content: &Content, c: &Character) -> String {
    let p = &world.places[&c.place];
    let mut s = String::new();
    let lawless = if p.lawless { " No law reaches here: a theft or a poisoning leaves no trail anyone can follow." } else { "" };
    let _ = writeln!(s, "You are at {}{}.{lawless}", p.name, land_of(world, c, &c.place));
    // Two fires burned the Library's store 18h and 10h while five of its folk stood at home repairing
    // and trading; the douse option sat 43rd of 44 and nothing else said the roofs were alight (session 1478).
    if let Some(b) = world.fires.iter().find(|b| b.place == c.place) {
        let whose = if b.faction == c.faction { "YOUR PEOPLE'S HOME".to_string() } else { format!("{}'s home", world.people_name(&b.faction)) };
        let took = if b.lost.is_empty() { String::new() } else { format!("; it has burned {} of the store so far", content.bag_text(&b.lost)) };
        let _ = writeln!(s, "FIRE: {whose} is burning here{took}, and burns more each hour until {} unless {} more hours of hands douse it.", crate::state::clock(b.until), world.weather.fire.hands.saturating_sub(b.hands));
    }
    // The buildings here are the night's to know: by day the options name what one may use,
    // mend or upgrade (the list ran 100-1,200 characters a prompt; lab min-new, Oct 25).
    // With no coin there is no buying, but one still knows what is sold here.
    if c.coins + world.home_coins(c) == 0 {
        let sold: Vec<String> = actions::stalls_here(world, c).iter()
            .map(|(o, st, _)| format!("{} ({})", world.char_name(o), st.goods.keys().take(4).map(|k| format!("{} {}c", content.item_name(content.sold_as(k)),st.prices.get(k).copied().unwrap_or(0))).collect::<Vec<_>>().join(", ")))
            .collect();
        if !sold.is_empty() {
            let _ = writeln!(s, "Stalls here sell (you have no coins to buy; earn or trade first): {}.", sold.join("; "));
        }
    }
    for site in &p.sites {
        let what = site.upgrade.map_or(String::new(), |b| format!(" (upgrade of #{b})"));
        // "or the stockpile's at home" sent Corvin, Velora, Adanneon and Seraphine to take stone from a store
        // that held none 7 times, while watch post #83516 waited 5 nights on 21 stone (session 1602).
        // Away from home the line named no way at all: the Brotherhood's guild at Ashford waited on 20 wax
        // candles while Seraphine and Adanneon gave candles and honeycomb they did not carry 5 times (session 1908).
        let at_home = world.factions.get(&c.faction).is_some_and(|f| f.home == c.place);
        let ours = site.faction.as_deref() == Some(c.faction.as_str()) || site.owner.as_deref() == Some(c.id.as_str());
        let lack: Vec<String> = site.needed.keys().filter(|k| (at_home || ours) && !actions::rite_tool_at_hand(world, c, k)).map(|k| {
            let mut src = missing_sources(world, content, c, k);
            rank_sources(c, &mut src);
            let mut order = false;
            src.retain(|x| !x.starts_with("your order") || !std::mem::replace(&mut order, true));
            format!("no {}{}", content.item_name(k), if src.is_empty() { String::new() } else { format!(" ({})", src.into_iter().take(2).collect::<Vec<_>>().join(", ")) })
        }).collect();
        let store_has = match (lack.is_empty(), at_home) {
            (true, _) => String::new(),
            (false, true) => format!("; the stockpile holds {}", lack.join(", ")),
            (false, false) => format!("; you have {}", lack.join(", ")),
        };
        // The gloss at home ("whoever works on it puts in what they carry, or the stockpile's") went with
        // lean_site_glosses: with others 41.7% vs 39.2%, failed 8.8% vs 9.2%, 3,074 decisions (session 1986).
        let gloss = if at_home { "" } else { ": whoever works on it puts in what they carry" };
        // A stand-in named only for one's unfinished work elsewhere: the Pact's undercity and proving house
        // and Ashford's stage waited here on 133 bear fat, only slain bears' (2 each, none left wild), and some
        // 250 orders for it went unfilled in 20 sessions (wake 2360); a hog renders lard that stands for it.
        let stand = if lack.is_empty() { String::new() } else { stand_ins(content, c, &site.needed) };
        let wants = if site.needed.is_empty() { String::new() } else { format!("; still wants {}{gloss}{store_has}{stand}", content.bag_text(&site.needed)) };
        // The purse showed only on the work option, gone while materials lacked: the Stair's quarter
        // held 11,109 coins paying ~5 a plank or stone brought, unseen by its penniless builders (session 1131).
        let _ = writeln!(s, "Under construction: {}{what} #{} ({:.0}/{:.0} work{}{wants}{}).", site.kind, site.id, site.work_done, site.work_needed, actions::site_whose(world, c, site), actions::purse_text(world, content, site));
    }
    // Grist walked to Old Barrow and back three times with planks for stone pit #20111, which stands at Grey Quarry (session 426).
    let hours = world.distances(&c.place, &c.id);
    let away: Vec<String> = world.places.iter().filter(|(pid, _)| **pid != c.place)
        .flat_map(|(pid, q)| q.sites.iter().filter(|x| x.started_by == c.id || x.owner.as_deref() == Some(c.id.as_str()) || x.hands.contains(&c.id)).map(move |x| (pid, q, x)))
        .take(3)
        .map(|(pid, q, x)| format!("{} #{} at {} ({}; {})", x.kind, x.id, q.name, hours.get(pid).map_or("no way there now".into(), |h| format!("{h}h away")), if x.needed.is_empty() { "all its materials are in".into() } else { format!("still wants {}{}", content.bag_text(&x.needed), site_store(world, content, c, pid, &x.needed)) }))
        .collect();
    if !away.is_empty() {
        let _ = writeln!(s, "Your unfinished work elsewhere: {}.", away.join("; "));
    }
    // No roll of the stores at home by day (variant no_store_roll won: with others 40.0% vs plain
    // 35.3%, failed 8.8% vs 9.0%, deeds 52.2% vs 52.0%, 6% shorter, 3,140 decisions, session 2072):
    // craft options name their makings and runs, and a failed take names what the store holds.
    // The night keeps its own people's store line.
    s.push_str(&walls_line(world, content, c));
    s.push_str(&actions::untooled_line(world, content, c));
    s.push_str(&crate::wyrm::line(world, content, c, true));
    let others = actions::present(world, &c.id);
    if world.marooned(&c.id) {
        let sailors: Vec<&str> = others.iter().filter(|o| world.ship_of(&o.id).is_some()).map(|o| o.name.as_str()).collect();
        let now = if sailors.is_empty() { "none is here now; your people's sailors are told".to_string() } else { format!("go with {} before they sail", sailors.join(" or ")) };
        // Archeon, marooned on Pearl Atoll, ordered and called off water and kilju some 40 times
        // in session 1786 and never heard he could lash a raft of the atoll's driftwood.
        let own = content.recipes.iter().filter(|(_, r)| r.station.is_none() && r.min_skill <= actions::skill_level(c, &r.skill) && r.outputs.keys().any(|k| content.items.get(k).is_some_and(|d| d.sails)))
            .min_by_key(|(_, r)| r.inputs.values().sum::<u32>()).map_or(String::new(), |(id, r)| format!(", or sail yourself: craft {id} ({})", content.bag_text(&r.inputs)));
        let _ = writeln!(s, "MAROONED: only the sea leads from {} and you have no ship; you leave with one who sails ({now}){own}.", world.place_name(&c.place));
    } else if world.ship_of(&c.id).is_some() {
        let left: Vec<String> = world.characters.values().filter(|o| o.alive && o.faction == c.faction && o.id != c.id && world.marooned(&o.id))
            .map(|o| format!("{} at {}", o.name, world.place_name(&o.place))).collect();
        if !left.is_empty() {
            let _ = writeln!(s, "MAROONED, your people with no ship to leave by, waiting for yours: {}.", left.join("; "));
        }
    }
    if others.is_empty() {
        let _ = writeln!(s, "Nobody else is here.");
    }
    // The night's word on someone came by day only as a number (trust -5), so the day traded with,
    // trusted or robbed them without the why; the why is named for those the plan names, and for
    // those mistrusted much (Corvin robbed Iven, who broke a promise to pay him, "for a
    // sleeping scholar is a soft pocket", session 2086).
    let plan = c.mind.plan.to_lowercase();
    let words = |o: &Character| -> Vec<String> {
        o.name.split_whitespace().map(str::to_lowercase).filter(|w| w.len() >= 4 && !["lord", "lady", "brother", "sister"].contains(&w.as_str())).chain([o.id.trim_end_matches('_').to_string()]).collect()
    };
    for o in &others {
        // Jack and Jaquki agreed a search at the Barge, then each slept while the other waited, 12h and
        // more, for they saw only "asleep" (w1, session 812, Oct 29 2026): the hour one wakes is shown.
        let doing = if o.asleep { o.activity.as_ref().map_or("asleep".to_string(), |a| format!("asleep until {:02}:00", crate::state::hour_of(a.ends))) } else { o.activity.as_ref().map_or("idle".to_string(), |a| a.label.clone()) };
        // A mask shows its name and people, and nothing one knows of the face behind it.
        let g = world.masked(c, o);
        let g = g.as_deref();
        let (name, id, faction) = g.map_or((&o.name, &o.id, &o.faction), |g| (&g.name, &g.alias, &g.faction));
        let rel = c.mind.relations.get(&o.id).filter(|_| g.is_none()).map(|r| {
            let feel = if r.feeling.is_empty() { String::new() } else { format!(", {}", r.feeling) };
            let why = if !r.note.is_empty() && (r.trust <= -3 || words(o).iter().any(|w| plan.contains(w.as_str()))) { format!(" ({})", clip(&r.note, 90)) } else { String::new() };
            format!("; trust {}{feel}{why}", r.trust)
        }).unwrap_or_default();
        let enemy = if world.is_hostile(faction, &c.faction) { " ENEMY" } else { "" };
        let of = if *faction == c.faction { String::new() } else if faction.is_empty() { " (a stranger)".into() } else { format!(" of {}", world.factions.get(faction).map_or("", |f| &f.name)) };
        // A sharp eye sees the face behind it.
        let seen = match world.guise(o) {
            Some(gs) if g.is_none() => format!(" (MASKED as {} of {}: you see through it)", gs.name, world.factions.get(&gs.faction).map_or("no people", |f| f.name.as_str())),
            _ => String::new(),
        };
        let sick = if o.fever.is_some() { " (FEVERISH)" } else { "" };
        let thief = if g.is_none() && o.caught > 0 && world.tick < o.caught + actions::THIEF_WEEK { format!(" (caught stealing {})", clock(o.caught)) } else { String::new() };
        let bound = actions::fettered_by(world, o).map_or(String::new(), |by| format!(" (IN FETTERS, {}'s)", world.char_name(by)));
        let price = Some(actions::bounty_on(world, &o.id)).filter(|n| *n > 0 && g.is_none()).map_or(String::new(), |n| format!(" (BOUNTY {n} coins on their head)"));
        let owed = match (actions::owes_blood(world, &c.id, &o.id), actions::owes_blood(world, &o.id, &c.id)) {
            (Some(b), _) if g.is_none() => format!(" (OWES YOU BLOOD for {})", if b.victim == c.id { "your death".to_string() } else { world.char_name(&b.victim) }),
            (_, Some(b)) if g.is_none() => format!(" (holds your blood-debt for {}: {} coins given to them settles it)", if b.victim == o.id { "their own death".to_string() } else { world.char_name(&b.victim) }, crate::state::BLOOD_PRICE),
            _ => String::new(),
        };
        let _ = writeln!(s, "- {name} [{id}]{of}{enemy}: {doing}{sick}{thief}{bound}{price}{owed}{rel}{seen}");
    }
    // Who works at what here is not listed: each one's doing stands above, and the day without the
    // line did more (variant no_crew_line won, deeds 46.1% vs 43.1%, failed 7.8% vs 8.0%, session 1600).
    // What one believes stands only in the night's view (variant evens_together won by day, session 1446).
    // Wild beasts are named by the hunt and fight options. One entry per kind and owner:
    // 33 skeletons took 1,400 characters (test world, session 77).
    let mut groups: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for m in world.creatures.iter().filter(|m| m.place == c.place && m.busy_until <= world.tick && !(m.faction.is_none() && content.wild.contains_key(&m.kind))) {
        let owner = m.faction.as_deref().map_or("wild".into(), |f| world.factions.get(f).map_or(f.to_string(), |x| x.name.clone()));
        groups.entry(format!("{} ({owner})", m.kind)).or_default().push(m.id);
    }
    let minions: Vec<String> = groups.iter().map(|(what, ids)| match ids.len() {
        1 => format!("{what} #{}", ids[0]),
        n => format!("{n} {what} #{} and {} more", ids[0], n - 1),
    }).collect();
    if !minions.is_empty() {
        let _ = writeln!(s, "Creatures here: {}.", minions.join(", "));
    }
    // Sherlock stayed at the Barge and a drowned one felled him nine times in two days (w1, session 174).
    let fierce: Vec<&crate::state::Creature> = world.creatures.iter().filter(|m| m.place == c.place && m.faction.is_none() && m.busy_until <= world.tick).filter(|m| content.wild.get(&m.kind).is_some_and(|d| d.aggressive && !d.bounty && d.species != c.species)).collect();
    if !fierce.is_empty() {
        let names: std::collections::BTreeSet<String> = fierce.iter().map(|m| crate::combat::a(&content.wild[&m.kind].name)).collect();
        // Roadman George, told "hunt it with others, or go", left the Giants' Delf's 400 stone twice
        // to one bandit he beat 100 in 100 alone (session 1874).
        let alone = fierce.iter().map(|m| crate::combat::chance(&[crate::combat::person(c, content, 0, "steady", ""), crate::combat::creature(world, content, m, 1)])).fold(1.0f32, f32::min);
        let way = if alone >= 0.8 { "you alone would beat it (fight it, below)" } else { "hunt it with others, or go" };
        let _ = writeln!(s, "DANGER: {} here falls on someone about twice a day, however wounded; {way}.", names.into_iter().collect::<Vec<_>>().join(" and "));
    }
    // The tame option shows only with the bait in one's pack, so nobody carried it: wolves and
    // boars met nobody with raw meat or wheat, and tame was chosen 0 times in 20 sessions.
    let tameable: std::collections::BTreeSet<String> = world.creatures.iter().filter(|m| m.place == c.place && m.faction.is_none() && m.busy_until <= world.tick)
        .filter_map(|m| content.wild.get(&m.kind)).filter_map(|d| d.tame.as_ref().filter(|t| actions::bait_of(c, t).is_none() && (content.items.contains_key(&t.into) || world.minion_room(&c.faction, content) > 0)).map(|t| format!("{} with {} as bait (husbandry {})", crate::combat::a(&d.name), t.bait_text(content), t.skill))).collect();
    if !tameable.is_empty() {
        let _ = writeln!(s, "Could be tamed, with the bait in hand: {}.", tameable.into_iter().collect::<Vec<_>>().join("; "));
    }
    if let Some(f) = actions::dead_land(world, content, &c.place) {
        let rate = if world.has_needs(c) { "the living gather here at 60%, the dead at 125%" } else { "you, being dead, gather here at 125%" };
        let whose = if f == c.faction { "your people's bone shrine and guards hold it" } else { &format!("{}'s bone shrine and guards hold it until the guards are broken", world.factions[&f].name) };
        let _ = writeln!(s, "The dead's land: {whose}; {rate}.");
    }
    let held = enemy_hold(world, content, c, &c.place);
    if !held.is_empty() {
        let side: Vec<String> = world.characters.values().filter(|o| o.alive && o.place == c.place && !crate::actions::travelling(o) && world.factions.keys().any(|f| crate::creatures::holders(world, f, &c.place).len() > 0 && world.is_hostile(f, &c.faction) && world.is_hostile(f, &o.faction))).map(|o| o.id.clone()).collect();
        let _ = writeln!(s, "ENEMY HOLD: this place is{}; they fall on one of you a day, who may fight, flee or yield, and anyone here may join in. A band wins far more often than one alone ({} here against them). Bring others and break them, carry a scribe's forged safe-conduct or a toll-token of their own necromancers' mark (either lets its bearer pass once), or go.", held.trim_start_matches(';'), side.len());
    }
    // The board's orders are no longer read out here: one who carries an order's goods is offered
    // its delivery, and "Wanted of your trade" names what one makes. Variant no_board_line won
    // (session 2036, 3,273 decisions): failed 8.0% vs plain 8.7%, idle 12.6 vs 13.4, deeds 49.8 vs
    // 48.8, with others 32.8 vs 32.5, day prompt 3% shorter.
    // Old notices fade from the board after a day (they stay in the archive). The three newest are
    // read: with one, a later notice hid an earlier from all, though posting promised those who come
    // read it (review, Nov 30 2026).
    let attests = c.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.attests));
    for n in p.notices.iter().rev().filter(|n| world.tick < n.tick + 24).take(3) {
        let hand = if attests && n.hand() != n.by { format!(" (your casebook knows the writing: {}'s, under a counterfeit seal)", world.char_name(n.hand())) } else { String::new() };
        let _ = writeln!(s, "Notice by {} ({}): \"{}\"{hand}", world.char_name(&n.by), clock(n.tick), clip(&n.text, 100));
    }
    s
}

/// A people's week of harm at home and to its own, and what guards from the treasury would cost,
/// for those who decide on them: Ashford lost five to the Brotherhood's blades in two days with
/// 26,605 coins in its treasury, and no one proposed a guard (lab treasury, Oct 25).
pub fn guard_line(world: &World, content: &Content, fid: &str) -> String {
    let (Some(f), Some((kind, r))) = (world.factions.get(fid), actions::guard_hire(content)) else { return String::new() };
    let week = world.tick.saturating_sub(7 * 24);
    let thefts: Vec<&Clue> = world.clues.iter().filter(|k| k.tick >= week && !k.poison && k.place == f.home).collect();
    let coins: u32 = thefts.iter().filter_map(|k| k.items.get(COINS)).sum();
    // Slain, not starved or sick.
    let slain: Vec<&str> = world.characters.values().filter(|o| o.faction == fid && !o.alive && o.died >= week && !["hunger", "fever", "exhaustion"].iter().any(|w| o.died_of.starts_with(w))).map(|o| o.name.as_str()).collect();
    if thefts.is_empty() && slain.is_empty() {
        return String::new();
    }
    let guards = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid) && m.place == f.home && m.order == Order::Guard).count();
    let keep = format!(", {} a day each now (each one more raises every one's keep; short of a month of it in the treasury, the newest leaves)", actions::bag_text_coins(content, &world.upkeep_of(fid, kind)));
    let slain = if slain.is_empty() { String::new() } else { format!("; slain this week: {}", slain.join(", ")) };
    // The trail too: masked companies took 6,038 coins from Ashford's store in session 1646 and its
    // nights read only the count, so no plan ever went to investigate the clues wake 1643 left.
    let slain = match thefts.iter().filter(|k| k.solved_by.is_empty()).map(|k| k.tick).max() {
        Some(t) => format!("{slain}; the thieves' trail lies there till Day {}: investigate at home by day to learn who{}", day_of(t + actions::CLUE_DAYS * 24), trackers(world, fid, &f.home)),
        None => slain,
    };
    let slain = match actions::bolted(world, fid) {
        (n, e) if e > 0 => format!("{slain}; after {n} unseen theft(s) in 3 days your folk keep the store bolted, its watch +{e} and fading"),
        _ => slain,
    };
    // The Brotherhood, 122,575 coins in its treasury and its inn's one bed taken, proposed guards
    // five times in session 795, each refused for want of room.
    if world.minion_room(fid, content) == 0 {
        return format!("Harm to your people: {} thefts at {} this week ({coins} coins and goods){slain}. {guards} {kind}(s) guard it now; no more can be hired: {}.\n", thefts.len(), world.place_name(&f.home), actions::why_no_room(world, content, fid, None));
    }
    // Sharper eyes one's own folk may swear: the Brotherhood's store lost 952 coins and eight relics
    // under three sellswords (eye 25) on Day 6829, its folk at blades 50+ and war 15, and this line
    // named only hiring; no lamellar guard was sworn in 5,500h, no lance-sergeant ever (uptake wake 1739).
    let eye = world.creature_kinds.get(kind).map_or(25, |d| d.eye());
    let mut sworn: Vec<(u32, String)> = content.recipes.iter().filter_map(|(rid, r)| {
        let d = world.creature_kinds.get(r.creature.as_deref()?)?;
        let open = content.path_of(&r.skill).is_none_or(|p| world.path_rank(content, fid, p) >= r.path_rank);
        let hand = world.characters.values().any(|o| o.alive && o.faction == fid && actions::skill_level(o, &r.skill) >= r.min_skill);
        (d.eye() > eye && open && hand && !r.inputs.contains_key(COINS)).then(|| (d.eye(), format!("{} (eye {}; {rid}: {}{})", d.name, d.eye(), content.bag_text(&r.inputs), r.station.as_ref().map_or(String::new(), |s| format!(" at a {}", content.building_name(s))))))
    }).collect();
    sworn.sort_by_key(|x| std::cmp::Reverse(x.0));
    let mut sworn = if sworn.is_empty() { String::new() } else { format!(" Your own may swear sharper eyes on the store than a {kind}'s {eye}: {}.", sworn.into_iter().take(2).map(|x| x.1).collect::<Vec<_>>().join("; ")) };
    // A trap one's own folk can make: Ashford's store was emptied by dark past nothing (craft wake 2001).
    let trap = content.recipes.iter().filter(|(_, r)| world.characters.values().any(|o| o.alive && o.faction == fid && actions::skill_level(o, &r.skill) >= r.min_skill))
        .filter_map(|(rid, r)| r.outputs.keys().find_map(|k| content.items.get(k).filter(|d| d.trap > 0.0).map(|d| (d.trap as u32, rid, k)))).max_by_key(|x| x.0);
    // Ashford, robbed 4 times in session 2019, heard of the hornet skep by id only, its makings
    // (none in its store) never named, and none was ever set (uptake wake 2019).
    if let Some((harm, rid, k)) = trap {
        let r = &content.recipes[rid];
        let lack: crate::content::Bag = r.inputs.iter().filter_map(|(i, n)| { let has = f.stockpile.get(i).copied().unwrap_or(0); (has < *n).then(|| (i.clone(), n - has)) }).collect();
        let lack = if lack.is_empty() { "all in your store".to_string() } else { format!("your store lacks {}", content.bag_text(&lack)) };
        sworn += &format!(" A {} set in the store stings the first hand in, a company's by dark too, for {harm} ({rid}: {}; {lack}).", content.item_name(k), content.bag_text(&r.inputs));
    }
    format!(
        "Harm to your people: {} thefts at {} this week ({coins} coins and goods){slain}. {guards} {kind}(s) guard it now; a guards motion hires more from the treasury ({} coins), {} each{keep}: they fight beside your people there, a sleeper too, and watch the store.{sworn}\n",
        thefts.len(), world.place_name(&f.home), f.treasury, actions::bag_text_coins(content, &r.inputs),
    )
}

/// The thieves' tracks from a store robbed at `t`, while they lie, and who in the valley reads
/// tracks: a people with no tracker of its own may ask or hire one (15 steal-ins, none traced,
/// sessions 1668-1696).
fn trackers(world: &World, fid: &str, home: &str) -> String {
    let Some(t) = world.clues.iter().filter(|k| !k.poison && k.solved_by.is_empty() && k.place == home && k.people == fid && k.victim.ends_with("stockpile") && world.tick < k.tick + actions::THEFT_TRACKS).map(|k| k.tick).max() else {
        return String::new();
    };
    let mut who: Vec<(u32, String)> = world.characters.values().filter(|o| o.alive && !o.faction.is_empty() && skill_level(o, "tracking") > 0)
        .map(|o| (skill_level(o, "tracking"), format!("{} ({}, {})", o.name, if o.faction == fid { "yours" } else { world.factions.get(&o.faction).map_or("", |f| f.name.as_str()) }, skill_level(o, "tracking")))).collect();
    who.sort_by(|a, b| b.0.cmp(&a.0));
    let who: Vec<String> = who.into_iter().take(4).map(|w| w.1).collect();
    if who.is_empty() {
        return String::new();
    }
    format!("; their tracks from the store lie till {}, for one who tracks standing there to follow to the thief (who tracks: {}; one of another people may be asked or hired)", clock(t + actions::THEFT_TRACKS), who.join(", "))
}

/// A people's store and treasury as one who might use them sees it.
/// Livestock and beasts to tame, for those it concerns: one with husbandry, or who means to tame.
/// Nothing told the night where beasts were or what they took, and nobody tamed one in w1 (Old
/// Dirty Bastard, out to "tame bears", saw none at Ashford; Oct 26 2026).
fn herd_line(world: &World, content: &Content, c: &Character) -> String {
    let tames = |t: &str| t.to_lowercase().contains("tame");
    if skill_level(c, "husbandry") == 0 && !tames(&c.seed_goal) && !c.mind.goals.iter().any(|g| tames(&g.text)) {
        return String::new();
    }
    let mut s = String::new();
    if let Some(f) = world.factions.get(&c.faction).filter(|_| world.has_needs(c)) {
        let room = |pen: &str| -> u32 { world.places[&f.home].buildings.iter().filter(|b| b.kind == pen && b.faction.as_deref() == Some(&c.faction)).map(|b| content.buildings.get(&b.kind).map_or(0, |d| d.pens) * b.level).sum() };
        let herds: Vec<String> = content.items.iter().filter_map(|(k, d)| Some((k, d, d.herd.as_ref()?))).filter_map(|(k, d, h)| {
            let (n, room) = (f.stockpile.get(k).copied().unwrap_or(0), room(&h.pen));
            (n > 0 || room > 0).then(|| format!("{n} {} (room for {room} in {})", d.name, content.building_name(&h.pen)))
        }).collect();
        if herds.is_empty() {
            let _ = writeln!(s, "Your people keep no livestock. Hens, pigs, sheep and cows bought from the caravan or tamed, put in the store at home, live in pens raised there (hen coop, pigsty, sheepfold, byre): hens and pigs eat a little wheat from the store at dawn, sheep and cows graze; they lay eggs, give milk and grow fleece in their pens to gather by husbandry, breed while there is room, and are butchered for meat.");
        } else {
            let _ = writeln!(s, "Your people's livestock in the store at home: {}. Each dawn the penned lay, give milk or grow fleece in their pens to gather by husbandry and breed while there is room; hens and pigs eat wheat from the store; wolves and bears next door take them where nobody guards home.", herds.join(", "));
            // Empty pens said only "0 sheep (room for 32)": the valley's 6 folds, 3 byres and 2 coops
            // stood empty from Day 6100 while 3 fell sheep grazed at Highfold, an aurochs on the Downs
            // and the Library held 1,623 wheat to bait them (session 1636). Name where each comes from.
            let boats = content.caravan.route.is_empty() && !content.caravan.port.is_empty();
            let empty: Vec<String> = content.items.iter().filter_map(|(k, d)| Some((k, d, d.herd.as_ref()?)))
                .filter(|(k, _, h)| f.stockpile.get(*k).copied().unwrap_or(0) == 0 && room(&h.pen) > 0)
                .filter_map(|(k, d, _)| {
                    let mut from = vec![];
                    // With no wagon round the boats alone sell, yet this named the wagons' 6 hens and
                    // 2 sheep nobody could reach: no pen held a beast from tick 144408 to 182625 (w1).
                    let stock = if boats { &content.caravan.port_sells } else { &world.caravan.stock };
                    if let Some(n) = stock.get(k).filter(|n| **n > 0) {
                        from.push(if boats { format!("the caravan's boats bring {n}") } else { format!("the caravan has {n}") });
                    }
                    for (wk, w) in content.wild.iter().filter(|(_, w)| w.tame.as_ref().is_some_and(|t| &t.into == k)) {
                        let mut at: Vec<String> = world.creatures.iter().filter(|m| m.faction.is_none() && &m.kind == wk).map(|m| world.place_name(&m.place)).collect();
                        at.sort();
                        at.dedup();
                        if !at.is_empty() {
                            from.push(format!("tame a {} at {} (bait {})", w.name, at.join(", "), w.tame.as_ref().unwrap().bait_text(content)));
                        }
                    }
                    (!from.is_empty()).then(|| format!("{}: {}", d.name, from.join(", or ")))
                }).collect();
            if !empty.is_empty() {
                let mut at: Vec<String> = actions::calls(world, content).into_iter().chain([content.caravan.port.clone()]).map(|h| world.place_name(&h)).collect();
                at.sort();
                at.dedup();
                let at = if boats && empty.iter().any(|e| e.contains("boats")) { format!(" The boats put in at {} each time the caravan comes.", at.join(", ")) } else { String::new() };
                let _ = writeln!(s, "Empty pens, filled by two that breed: {}.{at}", empty.join("; "));
            }
        }
    }
    // The roll of beasts to tame, the ground seen and the crews' rule left the night with the won
    // variant no_rare_rolls (613 nights, session 1483): the day offers taming where a beast stands.
    // But nobody in the valley rode (session 1759) while 5 wild horses grazed: the one who met
    // them stood at husbandry 3 (8%) and hunted three for meat, and the Library's herders (10-25,
    // 90%) never heard of them, as a mount is no pen beast. Mounts, to those sure of one.
    for (wk, w) in &content.wild {
        let Some(t) = w.tame.as_ref().filter(|t| actions::tame_odds(c, content, t.skill) >= 0.5) else { continue };
        let Some(i) = content.items.get(&t.into).filter(|i| !actions::ride_text(i).is_empty()) else { continue };
        let mut at: Vec<String> = world.creatures.iter().filter(|m| m.faction.is_none() && &m.kind == wk).map(|m| world.place_name(&m.place)).collect();
        at.sort();
        at.dedup();
        if at.is_empty() {
            continue;
        }
        let riders = world.characters.values().filter(|o| o.alive && o.inventory.contains_key(&t.into)).count();
        let _ = writeln!(s, "The {} at {} may be tamed with {} in your pack (you about {:.0}%), each into a {}{}; {riders} of the valley's folk ride one, and travellers of any people would buy or hire one.", w.name, at.join(", "), t.bait_text(content), 100.0 * actions::tame_odds(c, content, t.skill), i.name, actions::ride_text(i));
    }
    s
}

fn store_line(world: &World, content: &Content, c: &Character, fid: &str) -> String {
    let f = &world.factions[fid];
    let p = &world.places[&f.home];
    let held = world.stock_held(fid, content);
    // Ashford's store held 50 kinds (1,100 characters); one's needs, aims and best
    // skills pick what is named, and any other can still be taken by name.
    let aims = actions::aims(c);
    let top = actions::top_skills(c);
    let words = |t: &str| format!(" {} ", t.to_lowercase().replace(|ch: char| !ch.is_alphanumeric(), " "));
    let said = words(&aims);
    let named = |k: &str| said.contains(words(&content.item_name(k)).trim_end());
    let wanted = |k: &str| actions::wanted(content, &aims, &top, k) || p.sites.iter().any(|x| x.needed.contains_key(k));
    let (shown, rest): (Bag, Bag) = f.stockpile.iter().map(|(k, v)| (k.clone(), *v)).partition(|(k, _)| wanted(k) || named(k));
    // Of those, what one's plan or goals name first, then the twelve most plentiful: the Brotherhood's
    // store still named 24 kinds a day (Oct 30 2026), and its 15 cooked fish fell off the list
    // while Seraphine's goal was to fill that larder (session 981).
    let mut most: Vec<(String, u32)> = shown.into_iter().collect();
    most.sort_by_key(|(k, n)| (!named(k), std::cmp::Reverse(*n)));
    let rest = rest.len() + most.len().saturating_sub(12);
    let shown: Bag = most.into_iter().take(12).collect();
    let rest = if rest == 0 { String::new() } else { format!(" and {rest} other kinds (take any by name)") };
    // Tobias and Liora asked it 35 times for stone and planks the quarter wanted and it never held.
    let mut lacks: BTreeSet<String> = p.sites.iter().filter(|x| x.faction.as_deref() == Some(fid)).flat_map(|x| x.needed.keys()).filter(|k| !f.stockpile.contains_key(*k)).map(|k| content.item_name(k)).collect();
    // And what one's plan or goals name: Aki asked Ashford's empty store for bread three times
    // in ten hours, and 22 of 116 failures in session 591 asked a store for goods it never held.
    // Not "no fish" while it holds the cooked fish one's goals name: she read that as an empty
    // larder and stored fish she no longer carried six times (session 981).
    let kept: Vec<String> = f.stockpile.keys().filter(|k| named(k)).map(|k| words(&content.item_name(k))).collect();
    lacks.extend(content.items.iter().filter(|(k, d)| !f.stockpile.contains_key(*k) && said.contains(words(&d.name).trim_end()) && !kept.iter().any(|h| h.contains(&words(&d.name)))).map(|(_, d)| d.name.clone()).take(4));
    // Session 1754: the League held 10,515 and "no plank, no stone: gather, make or buy them" while its
    // folk had empty purses; any of them at home may order for the store from the treasury.
    // Below 500 in the treasury, a purse of 100 or more orders for the store (trial, Nov 25 2026).
    let cap = if fid == c.faction { actions::store_cap(world, fid) } else { 0 };
    // Or in its spare goods (the store orders trial: four treasuries under 500 posted none in sessions 1878-1880).
    let kind = cap == 0 && fid == c.faction && !lacks.is_empty() && !crate::economy::keep_goods(world, content, fid, &f.home, 50, Some("")).0.is_empty();
    let get = if cap > 0 || fid == c.faction && c.coins >= 100 { "gather, make or order them for the store" } else if kind { "gather, make, or order them for the store paid in its spare goods" } else { "gather, make or buy them" };
    // A building one's path opened that yields what the works lack at home: the Pact's works wanted
    // some 2,000 stone, its store held none, and the bedrock gallery it could raise since forge 20
    // stood nowhere for 16 sessions while its hands walked stone in from quarries (session 1915).
    // Or where the home's own land allows it, at the price one's people pays: the race saw mill
    // stood nowhere for 40 sessions while the Pact's works wanted some 1,700 plank and its
    // Bloodbriar grows wood, as a land-bound building was never named here (uptake wake 1947).
    let yields = if fid != c.faction { String::new() } else {
        let short: BTreeSet<&String> = p.sites.iter().filter(|x| x.faction.as_deref() == Some(fid)).flat_map(|x| x.needed.keys()).filter(|k| !f.stockpile.contains_key(*k)).collect();
        let standing = |kind: &str| world.places.values().flat_map(|q| &q.buildings).any(|b| b.kind == kind && b.faction.as_deref() == Some(fid));
        let land = |item: &String| world.places.get(&f.home).is_some_and(|h| h.resources.iter().any(|r| r.building.is_none() && &r.def.item == item));
        let top = world.top_paths(content, fid);
        // One for each good short, two at most: the bedrock gallery's stone, named first, hid the race
        // saw mill's plank from the Pact, whose works wanted 590+ plank and 13 of whose folk failed 36
        // times on its empty plank store in sessions 1960-1964, while Ted sold a heart of oak at market.
        let mut named: Vec<&String> = Vec::new();
        let home: Vec<(&String, String)> = content.buildings.iter().filter(|(kind, d)| d.path_rank > 0 && d.needs_land.as_ref().is_none_or(land) && !standing(kind)
            && d.path.as_deref().is_some_and(|path| world.path_rank(content, fid, path) >= d.path_rank))
            .filter_map(|(_, d)| d.resource.as_ref().filter(|r| short.contains(&r.item)).map(|r| (&r.item, format!(" A {} your path opened would give {} {} a day at your home (builder {}): {}{}.", d.name, r.regen_per_day, content.item_name(&r.item), d.min_skill, content.bag_text(&World::priced(content, d, 0, &top)), World::off_note(d, &top)))))
            .filter(|(i, _)| !named.contains(i) && { named.push(i); true }).take(2).collect();
        // And a work on a seam, on the nearest land of one's own or no one's: the Pact's works wanted
        // some 940 iron ore and its smiths paid 100-180 coins an ingot, while ore lay full and
        // unmined at Crowfield, Delving and Sunkenforge, and the iron mine stood nowhere in the
        // valley, never named, as Bloodbriar lies on no seam (uptake wake 1951).
        let far = world.distances(&f.home, &c.id);
        let seam = content.buildings.iter().filter(|(kind, d)| d.needs_land.is_some() && !standing(kind) && d.path.as_deref().is_some_and(|path| top.iter().any(|t| t.as_str() == path) && world.path_rank(content, fid, path) >= d.path_rank))
            .find_map(|(_, d)| {
                let r = d.resource.as_ref().filter(|r| short.contains(&r.item) && !home.iter().any(|(i, _)| *i == &r.item))?;
                let (pid, h) = far.iter().filter(|(pid, _)| world.places.get(*pid).is_some_and(|q| q.owner.as_deref().is_none_or(|o| o == fid) && q.resources.iter().any(|x| x.building.is_none() && Some(&x.def.item) == d.needs_land.as_ref()))).min_by_key(|(_, h)| **h)?;
                let q = &world.places[pid];
                let claim = if q.owner.is_none() { ", free land: a watch post there claims it" } else { ", your land" };
                let a = if d.name.starts_with(['a', 'e', 'i', 'o', 'u']) { "An" } else { "A" };
                Some(format!(" {a} {} would give {} {} a day at {} ({h}h{claim}; builder {}): {}{}.", d.name, r.regen_per_day, content.item_name(&r.item), q.name, d.min_skill, content.bag_text(&World::priced(content, d, 0, &top)), World::off_note(d, &top)))
            });
        home.into_iter().map(|(_, s)| s).collect::<String>() + &seam.unwrap_or_default()
    };
    let lacks = if lacks.is_empty() { String::new() } else { format!(" It holds no {}: {get}.{yields}", lacks.into_iter().collect::<Vec<_>>().join(", no ")) };
    // Corvin asked it for its coins three times in a day, and the Brotherhood 38 times in sessions 1370-1377.
    let whose = match () {
        _ if f.treasury == 0 || (fid == c.faction && world.rules(c)) => String::new(),
        _ if f.governance == "despot" => ", the ruler's to spend".into(),
        _ if cap > 0 => format!(", which pays for goods any of you at home order for the store (up to {cap} an order, its spare goods up to 300 worth more)"),
        _ => ", spent only by a pay motion in council".into(),
    };
    // The treasury buys from its own folk what the store holds under STORE_WANTS of (store_buys):
    // named with its price among what one's aims and trades want, and what it holds none of.
    let buys = if fid != c.faction { String::new() } else {
        // And what one's best skills gather: Will the Farmer was not told his people's store bought wheat.
        let gathers: BTreeSet<&String> = world.places.values().flat_map(|q| &q.resources).filter(|r| top.contains(&&r.def.skill)).map(|r| &r.def.item).collect();
        let mut low: Vec<(&String, u32)> = content.items.keys().filter(|k| wanted(k) || named(k) || gathers.contains(k)).map(|k| (k, f.stockpile.get(k).copied().unwrap_or(0)))
            .filter(|(k, n)| *n < actions::STORE_WANTS && actions::store_buys_kind(content, k) && !world.drawn_at_home(fid, k, content) && actions::going_price(world, content, k) > 0).collect();
        // What one's plan names, then what one gathers; what it holds a little of is in use, so before what it never held.
        low.sort_by_key(|(k, n)| (!named(k), !gathers.contains(k), *n == 0, *n));
        let low: Vec<String> = low.iter().take(6).map(|(k, n)| format!("{} ({n}, {}c)", content.item_name(k), actions::going_price(world, content, k))).collect();
        // And sells it back so (store_sells): the taker pays as it goes out.
        let pays = if f.treasury == 0 { "the taker pays as it goes out" } else { "the treasury pays as it comes in, the taker as it goes out" };
        if low.is_empty() { String::new() } else { format!(" What the store holds under {} of goes at the going price, {pays}: {}.", actions::STORE_WANTS, low.join(", ")) }
    };
    format!("{} stockpile at {} ({held}/{} items): {}{rest}; treasury {} coins{whose}.{lacks}{buys}\n", f.name, p.name, world.stock_capacity(fid, content), content.bag_text(&shown), f.treasury)
}

/// Who an order is for: its buyer, or the people whose treasury pays for its store.
fn orderer(world: &World, o: &WorkOrder) -> String {
    match world.factions.get(&o.store) {
        Some(f) => format!("the store of {} [{}]", f.name, o.store),
        None => world.char_name(&o.by),
    }
}

/// At an enemy home too strong to raid, what its walls weigh and what takes them: Alban and Rufus
/// beat Vel's guard at the Necropolis with Vel's 1,768 goods behind 121 points of pyramids and
/// skulls, counted thrice, and no raid was offered nor its reason said; no raid in 20 sessions
/// (session 873), with 3 scaling ladders in their own store.
fn walls_line(world: &World, content: &Content, c: &Character) -> String {
    let Some((fid, atk, def, _, awake)) = actions::raid_sides(world, content, c, &c.place).filter(|(_, a, d, _, _)| actions::raid_chance(*a, *d) < actions::RAID_FLOOR) else { return String::new() };
    // Who sleeps does not stand, and no thief at a gate was told so (w1, session 1358).
    let folk: i32 = awake.iter().map(|d| actions::strength(&world.characters[d], content)).sum();
    let wall = world.defense_at(&c.place, content);
    let times = 3 - if actions::ladder(c, content).is_some() { 2 } else { 0 } - if actions::firepot(c, content).is_some() { 1 } else { 0 };
    let guards: i32 = world.creatures.iter().filter(|m| m.place == c.place && m.faction.as_deref() == Some(fid.as_str())).map(|m| world.minion_strength(m)).sum();
    let tower = match content.items.values().find(|d| d.screens) {
        Some(d) if guards > 1 && actions::tower(c, content).is_none() => format!(" A {} rolled up counts their guards ({guards}) half; used up.", d.name),
        _ => String::new(),
    };
    // The ram went unnamed here, hewn only at a cart shed that stood nowhere (session 1633).
    let tower = match (content.items.values().find(|d| d.rams), world.strongest_wall(&c.place, content)) {
        (Some(d), Some((_, w))) if actions::ram(c, content).is_none() => format!("{tower} A {} carried takes {w} off their walls before the count and batters one a level down; used up.", d.name),
        _ => tower,
    };
    let tower = if folk > 0 { format!("{tower} Of it, {folk} is {} awake; who sleeps does not stand.", awake.len()) } else { tower };
    if wall == 0 || times == 0 {
        return if tower.is_empty() { String::new() } else { format!("A raid on {}'s store fails as things stand: you and your people here {atk} vs their defense {def}.{tower}\n", world.factions[&fid].name) };
    }
    // Name the kinds one's own people store, else the cheapest of each.
    let pile = world.factions.get(&c.faction).map(|f| &f.stockpile);
    let kind = |pick: fn(&crate::content::ItemDef) -> bool| {
        let all: Vec<(&String, &crate::content::ItemDef)> = content.items.iter().filter(|(_, d)| pick(d)).collect();
        let held: Vec<String> = all.iter().filter_map(|(k, d)| pile.and_then(|p| p.get(*k)).filter(|n| **n > 0).map(|n| format!("{} ({n} in your people's store)", d.name))).take(2).collect();
        if held.is_empty() { all.iter().min_by_key(|(_, d)| d.value).map(|(_, d)| d.name.clone()).unwrap_or_default() } else { held.join(" or ") }
    };
    format!("A raid on {}'s store fails as things stand: you and your people here {atk} vs their defense {def}, their walls ({wall}) counted {times} times. A {} carried takes two counts off and a {} one; with both, {atk} vs {}. The raid uses them up.{tower}\n",
        world.factions[&fid].name, kind(|d| d.scales), kind(|d| d.burns), def - wall * times)
}

/// By day a law's first words (`short`), at night in full: five near-alike gaol laws of the Wardens
/// ran 1,070 characters in every day prompt at the Crossroads (w1 sessions 509-511).
fn law_list(laws: &[Law], day: bool) -> String {
    laws.iter().enumerate().map(|(i, l)| format!("{}. {}", i + 1, if day { short(&l.text, LAW_DAY) } else { l.text.clone() })).collect::<Vec<_>>().join(" ")
}

/// A people's aims with their deeds, how far each is and why: "1. Smiths' Guildhall a level (0/1, 9 days left): ...".
fn aims_text(world: &World, content: &Content, fid: &str, aims: &[Law]) -> String {
    aims.iter().enumerate().map(|(i, a)| if a.deed.is_empty() { format!("{}. {}", i + 1, a.text) } else { format!("{}. {}: {}", i + 1, actions::aim_line(world, content, fid, a), a.text) }).collect::<Vec<_>>().join(" ")
}

const LAW_DAY: usize = 70;
/// How long a treasure gone from the store is shown to those at home.
const TAKEN_DAYS: u64 = 10;

/// The first words of `t`, up to `n` characters, cut at a word.
pub fn short(t: &str, n: usize) -> String {
    match t.char_indices().nth(n) {
        Some((j, _)) => format!("{}...", t[..j].rsplit_once(' ').map_or(&t[..j], |(w, _)| w)),
        None => t.to_string(),
    }
}

/// The laws of the peoples whose land this is, for those not of them.
/// ", the land of the Ashford Folk" (or "your people's land"), for whoever stands there.
/// ", the land of House of Vel, occupied by your people" or "(the Ashford Folk hold it, day 3 of 10 to take it)".
fn land_of(world: &World, c: &Character, place: &str) -> String {
    let p = &world.places[place];
    let name = |f: &str| if f == c.faction { "your people".to_string() } else { world.people_name(f) };
    let mut s = match &p.owner {
        Some(f) if *f == c.faction => ", your people's land".into(),
        Some(f) => world.factions.get(f).map_or(String::new(), |o| format!(", the land of {}", o.name)),
        None => ", no people's land".into(),
    };
    if let Some(o) = &p.occupier {
        s += &format!(", occupied by {}", name(o));
    }
    if let Some((t, d)) = &p.taking {
        s += &format!(" ({} hold it, day {d} of {} to take it)", name(t), crate::state::OCCUPY_DAYS);
    }
    s
}

fn land_laws(world: &World, c: &Character, short: bool) -> String {
    world.rulers(&c.place).into_iter().filter(|fid| **fid != c.faction).filter_map(|fid| world.factions.get(fid).filter(|f| !f.laws.is_empty()))
        .map(|f| format!("This is the land of {}, under their laws: {}\n", f.name, law_list(&f.laws, short))).collect()
}

/// What a war or a thief takes from one's people, said by day: 20 sessions with no band or raid while the
/// Brotherhood held the Pact's Crossroads and was 4 days into taking its Sunk Meadow (session 1232).
fn danger_lines(world: &World, content: &Content, c: &Character) -> String {
    let mut s = String::new();
    if let Some(line) = crate::war::line(world, content, &c.faction, true) {
        let _ = writeln!(s, "{line}");
    }
    for (pid, p) in world.places.iter().filter(|(_, p)| p.owner.as_ref() == Some(&c.faction)) {
        let (by, what) = match (&p.occupier, &p.taking) {
            (None, Some((t, d))) if *t != c.faction => (t, format!("are taking {} from you, day {d} of {}", world.place_name(pid), crate::state::OCCUPY_DAYS)),
            (Some(o), _) => (o, format!("occupy {}, your land", world.place_name(pid))),
            _ => continue,
        };
        let posts: BTreeSet<String> = p.buildings.iter().filter(|b| b.condition > 0.0 && b.faction.as_ref() == Some(by) && world.sights.contains(&b.kind)).map(|b| content.building_name(&b.kind)).collect();
        let burn = if posts.is_empty() { "" } else { "burn what holds it, " };
        let posts = if posts.is_empty() { String::new() } else { format!(" (their {} there holds it)", posts.into_iter().collect::<Vec<_>>().join(", ")) };
        let undo = if p.occupier.is_some() { format!("{burn}stand there {} days to take it back", crate::state::OCCUPY_DAYS) } else { format!("{burn}one of yours or a minion standing there stops it") };
        let _ = writeln!(s, "{} {what}{posts}: {undo}.", world.people_name(by));
    }
    s + &gone_from_store(world, content, c)
}

/// At home one sees what is gone from the store: a treasure taken out that the people no longer hold.
fn gone_from_store(world: &World, content: &Content, c: &Character) -> String {
    let mut s = String::new();
    let Some(f) = world.factions.get(&c.faction).filter(|f| f.home == c.place) else { return s };
    let held = world.holdings(&c.faction);
    for t in f.taken.iter().filter(|t| world.tick < t.tick + TAKEN_DAYS * 24 && held.get(&t.item).copied().unwrap_or(0) == 0) {
        let who = if t.by.is_empty() { "no one saw who took it".to_string() } else { format!("{} saw {} take it", world.char_name(&t.seen_by), world.char_name(&t.by)) };
        let now = world.factions.iter().find(|(fid, _)| **fid != c.faction && world.holdings(fid).get(&t.item).is_some_and(|n| *n > 0)).map_or(String::new(), |(_, o)| format!("; {} holds it now", o.name));
        let _ = writeln!(s, "Gone from your store: {}, taken out {} ({who}){now}.", content.item_name(&t.item), clock(t.tick));
    }
    s
}

fn social_block(world: &World, content: &Content, c: &Character) -> String {
    let mut s = String::new();
    // Ashford waited 90 days for dead Cerys, and people told her heir to "ask Hester",
    // while only those close to the dead saw who had died (test world, sessions 77 and 79).
    // A week, as relations keep them: deaths months old stood in every prompt.
    let mut dead: Vec<&Character> = world.characters.values().filter(|d| !d.alive && world.tick < d.died + 7 * 24).collect();
    dead.sort_by_key(|d| std::cmp::Reverse(d.died));
    let dead: Vec<String> = dead.iter().take(5).map(|d| match world.characters.values().find(|h| h.kin_of == d.id && h.alive) {
        Some(h) => format!("{} (kin: {} [{}])", d.name, h.name, h.id),
        None => d.name.clone(),
    }).collect();
    if !dead.is_empty() {
        let _ = writeln!(s, "Dead: {}.", dead.join(", "));
    }
    let mut heads: Vec<(u32, &Character)> = world.characters.values().filter(|o| o.alive).map(|o| (actions::bounty_on(world, &o.id), o)).filter(|(n, _)| *n > 0).collect();
    heads.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    if !heads.is_empty() {
        let list: Vec<String> = heads.iter().take(5).map(|(n, o)| if o.id == c.id { format!("{n} coins on YOUR head") } else { format!("{n} coins on {} [{}]", o.name, o.id) }).collect();
        let _ = writeln!(s, "Bounties (whoever kills them in a fight takes it; at {} on one head a bounty hunter rides in after them): {}.", crate::creatures::HUNTED, list.join("; "));
    }
    // A builder will not come where they would be robbed (the user and a friend, Nov 15 2026): a pass binds both sides.
    let work = |p: &crate::state::Pass| -> String {
        if !p.craft.is_empty() {
            let pay = if p.purse > 0 { format!(", {} coins left to pay out", p.purse) } else { String::new() };
            return format!(", commissioned to make {} x {} ({} done) at their stations from their store{pay}", p.count, p.craft, p.done);
        }
        if p.build.is_empty() {
            return String::new();
        }
        let what = match p.build.strip_prefix('#') {
            Some(id) => format!("raising the {} #{id} a level", world.places.values().flat_map(|x| &x.buildings).find(|b| format!("{}", b.id) == id).map_or("building".to_string(), |b| content.building_name(&b.kind))),
            None => format!("building a {}", content.building_name(&p.build)),
        };
        let at = if p.site > 0 { format!(", under way as construction #{}", p.site) } else if p.purse > 0 { format!(", {} coins waiting for its purse", p.purse) } else { String::new() };
        format!(", commissioned {what} with their stores at home{at}")
    };
    let ends = |p: &crate::state::Pass| if p.ends > 0 { format!(", lapsing {}", crate::state::clock(p.ends)) } else { String::new() };
    let held: Vec<String> = world.passes.iter().filter(|p| actions::holds(world, c, p)).map(|p| format!("of {}{}{}", world.people_name(&p.by), work(p), ends(p))).collect();
    if !held.is_empty() {
        let _ = writeln!(s, "Passes you hold ({}): on the giver's land none of them may lay hands on you, nor you on them, their store or homes; off it, all is as before.", held.join("; "));
    }
    let given: Vec<String> = world.passes.iter().filter(|p| p.by == c.faction && (p.ends == 0 || world.tick < p.ends))
        .map(|p| format!("{}{}{}", if p.to.is_empty() { "posted to anyone, not yet taken up".to_string() } else { format!("{} [{}]", world.char_name(&p.to), p.to) }, work(p).replace("their stations", "our stations").replace("their store", "our store"), ends(p))).collect();
    if !given.is_empty() {
        let _ = writeln!(s, "Your people's passes (on your land none of you may lay hands on them, nor they on you): {}.", given.join("; "));
    }
    // Masters another people keeps, for one who sets how one's people deals with others: what none of
    // one's own can do, a commission brings to one's home.
    if actions::chancellor(world, c) {
        // What a commission can bring: a building or a station's craft none of one's own is skilled
        // enough for, named as an example to put under rule.
        let gap = |k: &str, mine: u32, lvl: u32| -> Option<(u32, String)> {
            let fits = |m: u32| m > mine && m <= lvl;
            if k == "building" {
                return content.buildings.iter().filter(|(_, d)| fits(d.min_skill) && (d.factions.is_empty() || d.factions.contains(&c.faction))).max_by_key(|(_, d)| d.min_skill).map(|(id, d)| (d.min_skill, id.clone()));
            }
            content.recipes.iter().filter(|(_, r)| r.skill == k && r.station.is_some() && !r.outputs.is_empty() && !r.sows && r.creature.is_none() && fits(r.min_skill) && (r.factions.is_empty() || r.factions.contains(&c.faction))).max_by_key(|(_, r)| r.min_skill).map(|(id, r)| (r.min_skill, id.clone()))
        };
        let skills: std::collections::BTreeSet<&str> = content.recipes.values().map(|r| r.skill.as_str()).chain(["building"]).collect();
        let ours = |k: &str| world.characters.values().filter(|o| o.alive && o.faction == c.faction).map(|o| actions::skill_level(o, k)).max().unwrap_or(0);
        let best = |k: &str| world.characters.values().filter(|o| o.alive).map(|o| actions::skill_level(o, k)).max().unwrap_or(0);
        let mut masters: Vec<(u32, String, String)> = vec![];
        for k in skills {
            let (mine, top) = (ours(k), best(k));
            for o in world.characters.values().filter(|o| o.alive && o.faction != c.faction && !o.spirit && !crate::wyrm::is(o) && !world.is_hostile(&o.faction, &c.faction) && world.factions.contains_key(&o.faction)) {
                let lvl = actions::skill_level(o, k);
                if !(c.mind.relations.contains_key(&o.id) || lvl == top) {
                    continue;
                }
                if let Some((need, what)) = gap(k, mine, lvl) {
                    masters.push((need - mine, o.id.clone(), format!("{} [{}] of {} ({k} {lvl}, your best {mine}: {what})", o.name, o.id, world.people_name(&o.faction))));
                }
            }
        }
        masters.sort_by_key(|m| std::cmp::Reverse(m.0));
        let mut seen = std::collections::BTreeSet::new();
        masters.retain(|m| seen.insert(m.1.clone()));
        let mut masters: Vec<(u32, String)> = masters.into_iter().map(|m| (m.0, m.2)).collect();
        masters.sort_by_key(|m| std::cmp::Reverse(m.0));
        if !masters.is_empty() {
            let list: Vec<String> = masters.into_iter().take(4).map(|m| m.1).collect();
            let _ = writeln!(s, "Masters of other peoples you know of, able for what none of yours is (one such work named): {}. A commission (council motion pass: to, and rule a building kind or a recipe and how many) brings one to work at your home with your stores, the pay theirs; or post the work to anyone (to: anyone).", list.join("; "));
        }
    }
    if let Some(f) = world.factions.get(&c.faction) {
        for d in world.characters.values().filter(|d| d.spirit && d.faction == c.faction) {
            if world.at_altar(d) {
                let until = if content.creeds.get(&c.faction).is_some_and(|k| k.raise_own) {
                    format!(" As your people swore, {}'s treasury pays the rest at midnight, if it holds {} coins.", f.name, world.altar_price().saturating_sub(d.offered))
                } else {
                    format!(" From Day {} {}'s treasury pays the rest at midnight, if it holds {} coins.", day_of(d.died + crate::state::World::ALTAR_WAIT), f.name, world.altar_price().saturating_sub(d.offered))
                };
                let _ = writeln!(s, "The spirit of {} waits at {}: the gods raise them there once {} coins lie on the altar ({} given so far); anyone there may lay theirs.{until}", d.name, world.place_name(&world.altar), world.altar_price(), d.offered);
                continue;
            }
            let cost = world.recall_cost(d);
            let purse = if cost.contains_key(COINS) { " (the coins from one purse: give yours to whoever will pay)" } else { "" };
            let _ = writeln!(s, "The spirit of {} waits at {}: any of you there can call them back for {}{purse}; from Day {} they rise at midnight on your people's store, if it holds that.", d.name, world.place_name(&f.home), bag_text_coins(content, &cost), day_of(d.died + crate::state::World::ALTAR_WAIT));
        }
    }
    for o in &world.orders {
        let what = format!("{} {}", o.count, content.item_name(&o.item));
        if o.by == c.id {
            let from = if o.maker.is_empty() { format!("on the board at {}", world.place_name(&o.place)) } else { format!("from {}", world.char_name(&o.maker)) };
            let state = if o.ready && world.tick < o.due { format!("a runner brings it to {} by {}", world.place_name(&o.place), crate::state::clock(o.due)) }
                else if o.ready { format!("READY: it waits for you at {}", world.place_name(&o.place)) } else if !o.store.is_empty() { format!("its pay of {} held{}, the goods to your people's store", actions::order_pay(content, o), if o.patron { " (the coins from your purse)" } else { "" }) } else { format!("{} coins held", o.pay) };
            // Björn ordered hide of Brenna, a beekeeper with none, four times over two days (session 577).
            let slow = if !o.ready && !o.maker.is_empty() && world.tick >= o.tick + 12 {
                format!("; {} has not brought it in {}h: post it on the board instead (no maker) for anyone to bring, or ask who has it", world.char_name(&o.maker), world.tick - o.tick)
            } else { String::new() };
            let _ = writeln!(s, "Your order #{}: {what} {from}; {state}{slow}.", o.id);
        } else if (o.maker == c.id || o.maker == c.faction) && !o.ready {
            // Mikey had 150 plank at home and his people 328 while Alban's order for 50 was told
            // "make it", and stood undelivered as Alban re-posted it 18 times (session 774).
            let mut have = Vec::new();
            if let Some(n) = c.inventory.get(&o.item).filter(|n| **n > 0) {
                have.push(format!("you carry {n}"));
            }
            have.extend(actions::home_holds(world, content, c, &o.item));
            if let Some((f, n)) = world.factions.get(&c.faction).and_then(|f| Some((f, *f.stockpile.get(&o.item).filter(|n| **n > 0)?))) {
                have.push(format!("{} stockpile at {} has {n}", f.name, world.place_name(&f.home)));
            }
            if o.maker == c.faction && have.is_empty() {
                continue;
            }
            let mut bag = actions::own_goods(world, c);
            if let Some(f) = world.factions.get(&c.faction) {
                for (k, v) in &f.stockpile {
                    crate::state::bag_add(&mut bag, k, *v);
                }
            }
            let how = match order_lack(world, content, c, &o.item, &bag) {
                _ if !have.is_empty() => format!("no need to make it: {}", have.join("; ")),
                Some((rid, lack)) => format!("you are its maker: make it by {rid}, for which you lack {lack} (buy or order them; its pay covers them)"),
                None => "you are its maker: make it".to_string(),
            };
            let at = if o.place == c.place { " (here)".to_string() } else { world.distances(&c.place, &c.id).get(&o.place).map_or(String::new(), |h| format!(" ({h}h away)")) };
            let runner = world.factions.get(&o.maker).filter(|f| f.home != o.place).map_or(String::new(), |f| format!(", or from {} by runner", world.place_name(&f.home)));
            let who = if o.store.is_empty() { format!("{} [{}]", world.true_name(&o.by), o.by) } else { orderer(world, o) };
            let _ = writeln!(s, "ORDER FOR YOU #{}: {who} wants {what} and holds {} for it; {how}; deliver it at {}{at}{runner}{}, in parts if you like.", o.id, actions::order_pay(content, o), world.place_name(&o.place), if o.store.is_empty() { " or to them in person" } else { "" });
        }
    }
    // Corvin's board order for 46 plank at 414 coins stood at Smugglers' Stair, seen only there,
    // while Mikey, the best carpenter, kept 150 plank at home and waited 7h a day (session 777).
    let stash = actions::home_of(world, content, &c.id).map(|(_, h)| &h.stash);
    let held = |item: &str| c.inventory.get(item).copied().unwrap_or(0) + stash.and_then(|b| b.get(item)).copied().unwrap_or(0);
    // The Pact kept 769 plank while the Library and the Brotherhood posted plank orders (Alban's
    // 27 for 1287 coins) that no carpenter of the Pact was shown, holding none himself (session 822).
    let top = actions::top_skills(c);
    let store = world.factions.get(&c.faction).map(|f| &f.stockpile);
    let pooled = |o: &WorkOrder| {
        let ours = world.characters.get(&o.by).is_some_and(|b| b.faction == c.faction);
        let trade = content.recipes.values().any(|r| r.outputs.contains_key(&o.item) && top.contains(&&r.skill));
        store.filter(|_| trade && !ours).and_then(|b| b.get(&o.item)).copied().unwrap_or(0)
    };
    // Store orders are not carried to their board: they are filled from a store at home (the night names them).
    // Mikey asked 100 coins for a tanned leather twice while the League's store held 23 hides and
    // Artefici tanned at any hearth, told only of the 1 leather it held (session 2091): an order one's
    // trade makes of what one and one's people hold is named with the recipe.
    let mut goods = actions::own_goods(world, c);
    for (k, v) in store.into_iter().flatten() {
        crate::state::bag_add(&mut goods, k, *v);
    }
    let makes = |o: &WorkOrder| content.recipes.iter().find(|(_, r)| r.outputs.contains_key(&o.item) && r.creature.is_none() && top.contains(&&r.skill) && skill_level(c, &r.skill) >= r.min_skill
        && actions::path_short(world, content, &c.faction, content.path_of(&r.skill), r.path_rank).is_none()
        && r.inputs.iter().all(|(k, n)| goods.get(k).copied().unwrap_or(0) >= *n)).map(|(id, r)| format!(" (make them: {id}, {} a batch, which you and your people's store hold)", content.bag_text(&r.inputs)));
    let mut wanted: Vec<_> = world.orders.iter().filter(|o| o.maker.is_empty() && !o.ready && o.by != c.id && o.store.is_empty() && o.place != c.place && (held(&o.item) + pooled(o) >= o.count || makes(o).is_some())).collect();
    wanted.sort_by_key(|o| std::cmp::Reverse(o.pay));
    if !wanted.is_empty() {
        let dist = world.distances(&c.place, &c.id);
        for o in wanted.into_iter().take(2) {
            let at = dist.get(&o.place).map_or(String::new(), |h| format!(" ({h}h away)"));
            let pool = match pooled(o) {
                0 => String::new(),
                n => format!(", your people's stockpile {n} (take them out to sell)"),
            } + &makes(o).filter(|_| held(&o.item) + pooled(o) < o.count).unwrap_or_default();
            let _ = writeln!(s, "WANTED AT {}{at}: #{} {} wants {} {} for {} coins on the board; you hold {} (pack and home){pool}: bring them there and deliver.", world.place_name(&o.place), o.id, world.char_name(&o.by), o.count, content.item_name(&o.item), o.pay, held(&o.item));
        }
    }
    // A fat purse on a construction elsewhere, for what one holds: the Brotherhood's watchtower
    // paid nobody for the 58 plank the Pact kept 107 of (session 1119).
    let mine = |k: &str| held(k) + store.filter(|_| content.recipes.values().any(|r| r.outputs.contains_key(k) && top.contains(&&r.skill))).and_then(|b| b.get(k)).copied().unwrap_or(0);
    let held = mine;
    let fat =world.places.iter().filter(|(p, _)| **p != c.place).flat_map(|(p, pl)| pl.sites.iter().map(move |x| (p, x)))
        .filter(|(_, x)| x.faction.as_deref() != Some(c.faction.as_str()) && x.owner.as_deref() != Some(c.id.as_str()))
        .flat_map(|(p, x)| x.needed.keys().map(move |k| (p, x, k)))
        .map(|(p, x, k)| (p, x, k, actions::site_pays(world, content, x, k)))
        .filter(|(_, _, k, pay)| *pay > 2 * actions::going_price(world, content, k) && held(k) > 0)
        .max_by_key(|(_, x, k, pay)| pay * held(k).min(x.needed[*k]));
    if let Some((p, x, k, pay)) = fat {
        let at = world.distances(&c.place, &c.id).get(p).map_or(String::new(), |h| format!(" ({h}h away)"));
        let _ = writeln!(s, "WANTED AT {}{at}: the {} #{} wants {} {}, and its purse pays {pay}c each to whoever works on it with them in their pack; you and your trade's stores hold {}.",world.place_name(p), content.building_name(&x.kind), x.id, x.needed[k], content.item_name(k), held(k));
    }
    for k in world.contracts.iter().filter(|k| k.status == Deal::Broken) {
        if k.debtor == c.id {
            let _ = writeln!(s, "You BROKE your debt to {} ({} was due {}): give it to them by {} to make it good and win back your name.", world.true_name(&k.creditor), bag_text_coins(content, &k.owed), clock(k.due), clock(k.due + LATE_HOURS));
        } else if k.creditor == c.id {
            let house = world.places.keys().filter(|p| actions::debt_buyer(world, content, p).is_some()).min_by_key(|p| **p != c.place).map(|p| world.place_name(p));
            let sell = house.map_or(String::new(), |h| format!(" A counting house (one at {h}) buys its tally for half."));
            let _ = writeln!(s, "{} broke their debt to you ({}); paid by {}, it is made good.{sell}", world.true_name(&k.debtor), bag_text_coins(content, &k.owed), clock(k.due + LATE_HOURS));
        }
    }
    for k in world.contracts.iter().filter(|k| k.status == Deal::Sold && k.debtor == c.id) {
        let _ = writeln!(s, "{} bought the tally of your broken debt: {} owed them, taken from your purse and chest each dawn till paid, or give it to their store.", world.true_name(&k.creditor), bag_text_coins(content, &k.owed));
    }
    for k in world.contracts.iter().filter(|k| k.status == Deal::Open) {
        if let Some(f) = world.factions.get(&k.creditor) {
            if k.debtor == c.id {
                let _ = writeln!(s, "You OWE {} {} by {} for goods taken from their store on your word: give them coins or goods worth it at {} (going prices), or your standing among them is gone.", f.name, bag_text_coins(content, &k.owed), clock(k.due), world.place_name(&f.home));
            }
            continue;
        }
        let house = world.collects(&k.creditor, content);
        if k.debtor == c.id {
            let seized = if house { "; unpaid then, their counting house takes it from your purse, pack and chest" } else { "" };
            let swap = if world.contracts.iter().any(|o| o.status == Deal::Open && o.debtor == k.creditor && o.creditor == c.id && o.due == k.due) { "; a swap: both halves change hands by themselves once you two stand together, each carrying their part" } else { "" };
            let coin = match actions::coin_for(world, content, &c.id, &k.owed).1 {
                0 => String::new(),
                n => format!("; goods not given then are paid from your purse at their going price, {n} coins"),
            };
            let _ = writeln!(s, "You OWE {} {} by {} (give it to them to repay{seized}{coin}{swap}).", world.true_name(&k.creditor), bag_text_coins(content, &k.owed), clock(k.due));
        } else if k.creditor == c.id {
            let goods = k.owed.keys().any(|i| i != COINS);
            let seized = match (house, goods) {
                (true, true) => " (unpaid then, your counting house takes it from them; goods it finds none of come as their going price in coin)",
                (true, false) => " (unpaid then, your counting house takes it from them)",
                (false, true) => " (goods not given then come as their going price in coin, if their purse holds it)",
                _ => "",
            };
            let _ = writeln!(s, "{} owes you {} by {}{seized}.", world.true_name(&k.debtor), bag_text_coins(content, &k.owed), clock(k.due));
        }
    }
    // Others' hideouts one knows the way to: a secret to keep, sell or betray.
    for p in world.secret_ways(&c.id).iter().filter(|p| world.factions.get(&c.faction).map_or(true, |f| &f.home != *p)) {
        let people = world.factions.values().find(|f| &f.home == p).map_or(String::new(), |f| format!(", the hidden home of {}", f.name));
        let _ = writeln!(s, "You know the hidden way to {}{people}; few do.", world.place_name(p));
    }
    if let Some(f) = world.factions.get(&c.faction) {
        // Who decides was written into every people and told to no one: Vel's members never read
        // that only their Lord tears down and decides (session 472).
        if !f.governance_note.is_empty() {
            let ruler = world.characters.values().find(|o| o.alive && o.faction == c.faction && o.leader);
            let led = match ruler {
                Some(o) if o.id == c.id => " You lead them.".to_string(),
                Some(o) if f.governance == "despot" => format!(" {} [{}] leads them.", o.name, o.id),
                _ if world.rules(c) => " You are their only living member: until another joins or rises, you decide alone and at once.".to_string(),
                _ => String::new(),
            };
            let _ = writeln!(s, "How your people decide: {}{led}", f.governance_note);
        }
        if world.places[&f.home].hidden {
            let _ = writeln!(s, "Your home {} is hidden: only your people and those shown the way know the road there, and whoever you tell may tell others.", world.place_name(&f.home));
        }
        if !f.laws.is_empty() {
            let laws = law_list(&f.laws, false);
            let _ = writeln!(s, "Your people's laws, for them and their land: {laws}{}", if laws.ends_with("...") { "" } else { "." });
        }
        // How the people stands with the others: what moves it and what it opens.
        let stands: Vec<String> = world.factions.keys().filter(|o| **o != c.faction).filter_map(|o| Some((o, world.relation(&c.faction, o))).filter(|(_, r)| *r != 0)).map(|(o, r)| format!("{} {r:+}", world.people_name(o))).collect();
        if !stands.is_empty() {
            let _ = writeln!(s, "How your people stands with others (-100 to 100): {}. Killing, burning and robbing theirs lowers it, war most; trade at their market and gifts raise it to {} at most without a treaty or alliance, peace and alliance more; it fades with time. Below {} their market is shut to you and yours to them; from {} neither asks the other a toll.", stands.join(", "), crate::state::WARM_CAP, crate::state::SHUT, crate::state::WARM);
            // The smugglers' route stood nowhere for 45 sessions while the Pact's market, with 236
            // isinglass Alban sought, was shut to the Brotherhood, Library and League (uptake wake 2179).
            let shut: Vec<(&String, &crate::state::Faction)> = world.factions.iter().filter(|(o, x)| **o != c.faction && world.markets.contains_key(&x.home) && !world.is_hostile(o, &c.faction) && !crate::economy::open_to(world, &c.faction, &x.home)).collect();
            if let (Some(d), false, false) = (content.buildings.get("smugglers_route"), shut.is_empty(), world.holds_power(&c.faction, "smuggles")) {
                if d.path.as_deref().is_some_and(|p| world.path_rank(content, &c.faction, p) >= d.path_rank) {
                    // Still laid nowhere after uptake wake 2179: the League (shadow 10) held all of it and read
                    // the line nightly, but never what the shut markets meant to it (uptake wake 2191).
                    let ours = &world.factions[&c.faction].stockpile;
                    let lack = crate::economy::wants(world, &c.faction);
                    let worth: Vec<String> = shut.iter().map(|(o, x)| {
                        let (mut left, mut sell) = (x.treasury, Vec::new());
                        for (v, k, m) in crate::economy::spare_for(world, content, &c.faction, o).into_iter().take(3) {
                            let m = m.min(left / v);
                            if m > 0 {
                                left -= m * v;
                                sell.push(format!("{m} {}", content.item_name(&k)));
                            }
                        }
                        let buy: Vec<String> = world.markets[&x.home].stock.iter().filter(|(k, n)| **n > 0 && lack.get(*k).is_some_and(|w| ours.get(*k).copied().unwrap_or(0) < *w)).take(3).map(|(k, n)| format!("{n} {}", content.item_name(k))).collect();
                        let mut t = world.people_name(o);
                        if x.treasury - left < 20 {
                            sell.clear();
                        }
                        if !sell.is_empty() {
                            let _ = write!(t, " (their works want of your spare {}, {} coins from their treasury", sell.join(", "), x.treasury - left);
                        }
                        if !buy.is_empty() {
                            let _ = write!(t, "{}their market sells what your works lack: {}", if sell.is_empty() { " (" } else { "; " }, buy.join(", "));
                        }
                        if !sell.is_empty() || !buy.is_empty() {
                            t.push(')');
                        }
                        t
                    }).collect();
                    let _ = writeln!(s, "The markets of {} are shut to you by standing or shunning: a {} (open to your people, a builder of {}: {}) lets your folk and wagons trade there as if open, and your wagons sell there what their works want.", worth.join("; "), d.name, d.min_skill, content.bag_text(&World::priced(content, d, 0, &world.top_paths(content, &c.faction))));
                }
            }
        }
        // An embassy hears how the others stand with one another (court 20), and who guarantees whom is the valley's to know.
        if world.holds_power(&c.faction, "standings") {
            let pairs: Vec<String> = world.relations.iter().filter(|(k, r)| r.abs() >= 20 && !k.split('|').any(|f| f == c.faction)).filter_map(|(k, r)| k.split_once('|').map(|(a, b)| format!("{} and {} {r:+}", world.people_name(a), world.people_name(b)))).collect();
            if !pairs.is_empty() {
                let _ = writeln!(s, "Your embassy's word on how the others stand with one another: {}.", pairs.join(", "));
            }
        }
        let sworn: Vec<String> = world.factions.iter().flat_map(|(g, f)| f.guarantees.iter().map(move |x| (g, x))).filter(|(_, x)| world.factions.contains_key(*x)).map(|(g, x)| format!("{} guarantees {}", world.people_name(g), world.people_name(x))).collect();
        if !sworn.is_empty() {
            let _ = writeln!(s, "Guarantees (war on the guaranteed is war with its guarantor): {}.", sworn.join("; "));
        }
        if let Some((by, until)) = c.lured.as_ref().filter(|(by, until)| *until > world.tick && world.factions.contains_key(by)) {
            let _ = writeln!(s, "Agents of {} offered you, in secret, a place among them: go to {} and forswear your people there before Day {} to take it, with no one vouching, or keep faith.", world.people_name(by), world.place_name(&world.factions[by].home), day_of(*until));
        }
        for (k, y) in world.embargoes.iter().filter(|(k, _)| k.ends_with(&format!(">{}", c.faction))) {
            let (asker, yn) = (world.people_name(k.split('>').next().unwrap_or("")), world.people_name(y));
            let agreed = f.toward.get(y).is_some_and(|t| t.trade == "shun");
            let _ = writeln!(s, "{}", if agreed { format!("Your people agreed to {asker}'s embargo on {yn}: a trade or gift with them may come out to {asker}.") } else { format!("{asker} ask your people to trade no more with {yn} (an embargo): your voice agrees by shunning their trade; you may agree, agree and trade on in secret, or refuse.") });
        }
        if let Some(line) = crate::spy::line(world, content, &c.faction) {
            let _ = writeln!(s, "{line}");
        }
        if let Some(line) = crate::war::line(world, content, &c.faction, false) {
            let _ = writeln!(s, "{line}");
        }
        s.push_str(&gone_from_store(world, content, c));
        // The realm's levers, each named only to a people that has what it moves (grand strategy, Nov 10
        // 2026: the peoples no player guides set none, and their works, wagons and wars ran unsteered).
        if f.governance != "despot" || c.leader {
            let mut levers = vec![];
            if f.produce.len() > 0 || world.places.values().any(|p| p.buildings.iter().any(|b| b.faction.as_deref() == Some(c.faction.as_str()) && p.resources.iter().any(|r| r.building == Some(b.id)))) {
                levers.push("what your works make (motion produce, rule \"iron_ore=more\", less or normal)".to_string());
            }
            if !f.wagons.is_empty() {
                levers.push("what your wagons buy and sell at markets (trade, \"iron_ore=buy 40\", \"wood=sell 100\" keeping 100, \"wood=off\"), a wagon's round (route, \"1=mirelake,ashford\") and its fitting out from your store (wagon, \"1=speed\", capacity or guards: a sword and leather armor each, 30 against robbers where the drivers stand 6)".to_string());
            }
            if world.factions.iter().any(|(o, of)| *o != c.faction && world.markets.contains_key(&of.home)) {
                levers.push(format!("spies among another people (spy, \"vel=on\" or off, {} coins a day: their web grows to show their store and wagons, then \"vel=claim <a place of theirs>\" forges a cause for war, then \"vel=unrest\" slows their labourers)", crate::spy::COST));
            }
            if !f.hostile.is_empty() {
                levers.push("what you would have when your war ends (war_aim, \"pact=land\" or tribute)".to_string());
            }
            // Set before a war too, so its folk act at once when it comes (a Brotherhood player, Nov 15 2026).
            let now = if f.war_plan.is_empty() { String::new() } else { format!(", now {}", f.war_plan) };
            levers.push(format!("how all your folk fight a war, set before it or in it (war_plan, \"war=attack\": each falls by themselves on enemies they would beat anywhere and burns their buildings; \"war=defend\": only on your own land; or off{now})"));
            if world.places.values().any(|p| p.owner.is_none()) {
                levers.push("the free place your land grows toward, a road at a time (expand, \"cairn_ridge=on\" or off)".to_string());
            }
            // Only to a people with land of its own beyond home where a roof of theirs stands.
            if let Some(p) = world.places.iter().find(|(pid, _)| crate::economy::seat_bar(world, content, &c.faction, pid).is_none()).map(|(pid, _)| pid) {
                levers.push(format!("moving your people's seat, its home, to your own land where a roof of yours stands (seat, \"{p}=on\": council, store and market go there {} days later)", crate::economy::SEAT_DAYS));
            }
            if !levers.is_empty() {
                let _ = writeln!(s, "{} by motion at home, by day, written under rule as what=how: {}.", if f.governance == "despot" { "You set" } else { "Your council sets" }, levers.join("; "));
            }
        }
        if f.governance != "despot" {
            // The propose option names the meeting; say it here only when a motion waits.
            let council = if f.proposals.is_empty() { String::new() } else { format!("Your council votes at {} at {}. ", actions::next_council(world), world.place_name(&f.home)) };
            let _ = writeln!(s, "{council}Building and upgrading need nobody's leave.");
            let _ = writeln!(s, "Any of you may propose at home, by day, a motion the council votes on: tear a building down; pay from the treasury to a person or into a construction's purse; hire guards for home; set the tax on sales at home or the toll each outsider pays on coming into your home or onto your land where your watch post stands; set a common building's terms or sell it to one of you; make, rewrite or repeal a law for your people and land ({LAWS} at most); set or rewrite an aim, a deed your people work toward together ({AIMS} at most, a new one past them dropping the oldest); write your people's creed; declare war, offer peace or an alliance (their council answers), or break an alliance; give an outsider or another people your pass (pass, to: their id: on your land neither side may lay hands on the other) and with it commission work of any trade with your stores at home, a building kind (rule) or one of yours raised a level (building) or a recipe and how many (rule \"forge_tools 20\"), coins as their pay, or post such work to anyone (to: anyone), or take a pass back (revoke).", LAWS = crate::state::LAWS, AIMS = crate::state::AIMS);
            for p in &f.proposals {
                let _ = writeln!(s, "  Motion #{} by {}: {} - \"{}\"", p.id, world.char_name(&p.by), actions::motion_text(world, content, &p.motion), p.why);
            }
        }
        // The Brotherhood of Thieves was scattered over three places, never knew where
        // a brother was, and so never planned a job together (w1, session 173).
        if content.creeds.get(&c.faction).is_some_and(|d| d.kin_known) {
            let kin: Vec<String> = world.characters.values().filter(|o| o.alive && o.id != c.id && o.faction == c.faction && o.place != c.place).map(|o| {
                let doing = if o.asleep { "asleep".to_string() } else { o.activity.as_ref().map_or("idle".to_string(), |a| a.label.clone()) };
                format!("{} [{}] at {} ({doing})", o.name, o.id, world.place_name(&o.place))
            }).collect();
            if !kin.is_empty() {
                let _ = writeln!(s, "Your people elsewhere: {}.", kin.join("; "));
            }
            s.push_str(&crew_word(world, content, c));
        }
        let mut mine: BTreeMap<String, u32> = BTreeMap::new();
        for m in world.creatures.iter().filter(|m| m.faction.as_deref() == Some(&c.faction)) {
            let whose = match m.owner.as_deref().filter(|o| world.characters.get(*o).is_some_and(|x| x.alive)) {
                Some(o) if o == c.id => " (yours)".to_string(),
                Some(o) => format!(" ({}'s)", world.true_name(o)),
                None => String::new(),
            };
            // Walking skeletons showed where they set out from, and Severine re-sent them five times (lab).
            let at = match &m.heading {
                Some(h) => format!("on the road to {}", world.place_name(h)),
                None => format!("at {}", world.place_name(&m.place)),
            };
            *mine.entry(format!("{}{whose} {at}: {}", m.kind, actions::order_text(world, content, &m.order))).or_default() += 1;
        }
        if !mine.is_empty() {
            let list: Vec<String> = mine.iter().map(|(k, n)| format!("{n} {k}")).collect();
            // Severine raised four ossuaries in a session and still kept nine skeletons (w1, session 144).
            let cap = world.minion_capacity(&c.faction, content);
            let _ = writeln!(s, "Your faction's minions ({}/{cap} capacity): {}", world.minion_count(&c.faction), list.join("; "));
            // Nagash granted Ted "peaceful passage" to work on his Pyramid, and his guards beat
            // and robbed Ted six hours after he came (session 681): words do not hold them back.
            let guarding = world.creatures.iter().any(|m| m.faction.as_deref() == Some(&c.faction) && matches!(m.order, Order::Guard | Order::Hold { .. }));
            if guarding && world.factions.get(&c.faction).is_some_and(|f| !f.hostile.is_empty()) {
                let token = content.items.iter().find(|(_, d)| d.passes_hold && d.pass_of.as_deref() == Some(c.faction.as_str())).map(|(_, d)| d.name.clone());
                let pass = token.map_or("only a forged safe-conduct lets one pass, once".into(), |t| format!("only one who carries a {t} passes, once: give one to whom you grant passage"));
                let _ = writeln!(s, "Your guarding and holding minions fall on one enemy there a day, whatever you have promised them; {pass}.");
            }
            // Severine spread four skeletons one to a place, and none ever matched a passer-by (lab).
            let holds: BTreeSet<&String> = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(&c.faction)).filter_map(|m| match &m.order { Order::Hold { place } => Some(place), _ => None }).collect();
            let foes: Vec<i32> = world.characters.values().filter(|o| o.alive && world.is_hostile(&o.faction, &c.faction)).map(|o| actions::strength(o, content)).collect();
            if !holds.is_empty() && !foes.is_empty() && actions::can_command(world, c) {
                // "4 against an enemy of about 25" did not stop her spreading them (lab): say how many more.
                let foe = foes.iter().sum::<i32>() / foes.len() as i32;
                let kind = world.creatures.iter().find(|m| m.faction.as_deref() == Some(&c.faction)).and_then(|m| world.creature_kinds.get(&m.kind)).map_or(4, |k| k.strength.max(1));
                let each: Vec<String> = holds.iter().map(|p| {
                    let held = crate::creatures::holders_strength(world, &crate::creatures::holders(world, &c.faction, p));
                    let short = foe - 5 - held;
                    // Grey Quarry's 290 read "a match for one enemy" like the Verge's 48, and Mordekai
                    // restated his Verge order 6 times to "reinforce" it (session 507): say how many.
                    let n = (held + 5) / foe.max(1);
                    let need = if short > 0 {
                        format!(", needs {} more to match one enemy", (short + kind - 1) / kind)
                    } else if n > 1 {
                        format!(", a match for {n} enemies together")
                    } else {
                        ", a match for one enemy alone, not two".into()
                    };
                    format!("{} {held}{need}", world.place_name(p))
                }).collect();
                let _ = writeln!(s, "  Holds by strength: {}. They fall only on enemies they match; you add your {} standing with them. An enemy alone is about {foe}.", each.join("; "), actions::strength(c, content));
            }
        }
    }
    s
}

/// What a lich must know of itself: Nagash wandered to the Crossroads and bought a sword, not
/// knowing what he was.
/// The crew word (the Brotherhood's proposal, session 1559): what each of a kin_known people
/// asked of the rest last night, and who is hurt or held, so they answer without a meeting.
fn crew_word(world: &World, content: &Content, c: &Character) -> String {
    if !content.creeds.get(&c.faction).is_some_and(|d| d.kin_known) {
        return String::new();
    }
    let word: Vec<String> = world.characters.values().filter(|o| o.alive && o.id != c.id && o.faction == c.faction).filter_map(|o| {
        let mut need = vec![];
        if o.health < 50.0 { need.push(format!("wounded, health {:.0}", o.health)); }
        if let Some((_, by)) = &o.fettered { need.push(format!("in {}'s fetters", world.char_name(by))); }
        if o.gaoled > world.tick { need.push("in gaol".into()); }
        if !o.mind.ask.is_empty() { need.push(format!("\"{}\"", o.mind.ask)); }
        (!need.is_empty()).then(|| format!("{} [{}] at {}: {}", o.name, o.id, world.place_name(&o.place), need.join(", ")))
    }).collect();
    if word.is_empty() { String::new() } else { format!("Your people ask of you: {}.\n", word.join("; ")) }
}

fn lich_line(c: &Character) -> String {
    if !c.lich {
        return String::new();
    }
    "You are a lich: slain, nothing raises you again, and every minion of your people crumbles with you; the living will seek to destroy you. At your people's home you neither run nor yield: you fight to the end. Your might is your dead: raise them at your ossuaries and send them out; they gather, mend and raid for you while you build and conquer.\n".into()
}

/// When the caravan comes, what it sells and what it would pay for what you carry.

pub fn caravan_line(world: &World, content: &Content, c: &Character, day: bool) -> String {
    if c.lich {
        return String::new();
    }
    let d = &content.caravan;
    let stay = d.stay(world.tick);
    // No route: only the boats come, to the port. The night told of a "caravan at a hidden place"
    // selling 360 wares no one could reach, and Roadman kept its old circuit as known (w1, 1535).
    let boats_only = d.route.is_empty() && !d.port.is_empty();
    let now = if boats_only { d.port.as_str() } else { d.place_now(world.tick) };
    // It stops at hidden homes too; who does not know the way is not told where.
    let at = if world.knows_way(&c.id, now) { world.place_name(now) } else { "a hidden place".into() };
    if let Some(h) = stay.filter(|_| c.place == d.place_at(world.tick) || actions::boats_at(world, content, &c.place)) {
        if actions::boats_at(world, content, &c.place) {
            let buys = if actions::caravan_buys_at(world, content, &c.place) { format!("buying from its purse ({}c) and selling", world.caravan.purse) } else { "wary of thieves: they buy nothing here, only sell".into() };
            let ashore = actions::sailors(world, content, &c.place);
            let ashore = if ashore == 0 { String::new() } else { format!(" {ashore} sailors are ashore with {} coins left of their shore pay, for a show or dice.", world.caravan.ashore) };
            let who = if c.place != d.port && !actions::harbours(world, content).contains(&c.place) { "The caravan's factors are at the caravanserai" } else { "The caravan's night-boats are in the cove" };
            return format!("{who} until {}, {buys} goods from overseas: trade with them below.{ashore}\n", clock(world.tick + d.stays_hours - h));
        }
        if world.caravan.purse < actions::CARAVAN_SPENT {
            return format!("A caravan is here until {}, its purse spent ({}c): it buys nothing more; sell to people here or on a stall.\n", clock(world.tick + d.stays_hours - h), world.caravan.purse);
        }
        // Session 1371: nights planned 13 caravan sales of far-port spice and arrack it held 1234
        // and 87 of and paid nothing for; only the day's sell option said so.
        let glut = if day { String::new() } else { actions::caravan_glut(world, content, c.inventory.keys()) };
        return format!("A caravan is here until {} with {} coins to buy: trade with it below{glut}.\n", clock(world.tick + d.stays_hours - h), world.caravan.purse);
    }
    // Away, the day says nothing of it: quiet_clock won (with others 34.0% vs 30.9%, failed
    // 8.2% vs 9.5%, 3% shorter, 3,027 decisions, session 1516); the night keeps the line.
    if day {
        return String::new();
    }
    let mut pays: Vec<(u32, String)> = c.inventory.keys().filter(|k| !actions::last_ride(content, c, k))
        .map(|k| (actions::caravan_pays(world, content, k), content.item_name(k)))
        .filter(|(p, _)| *p > 0)
        .collect();
    // Session 165: the purse ran dry and the line still said it "buys anything of
    // worth" at full prices; 23 sales to it failed. What its purse cannot pay is not said.
    let any = !pays.is_empty();
    // Adanneon was quoted 11999c for a damask saw each night the boats were away, and planned some six
    // journeys to the Stair on it (sessions 2415-2440), met there by 0 to 287 coins: their purse is what
    // it was when they left and what folk then pay for the wares aboard, and no dearer good is quoted.
    let hopes = world.caravan.purse + d.port_sells.iter().map(|(k, n)| actions::caravan_asks(content, k) * n).sum::<u32>();
    pays.retain(|(p, _)| if stay.is_none() { *p <= hopes } else { *p <= world.caravan.purse && world.caravan.purse >= actions::CARAVAN_SPENT });
    pays.sort_by(|a, b| b.0.cmp(&a.0));
    let pays: Vec<String> = pays.iter().take(3).map(|(p, n)| format!("{n} {p}c")).collect();
    let pays = if !pays.is_empty() {
        format!("buys anything of worth; for yours: {}", pays.join(", "))
    } else if any && stay.is_some() {
        format!("its purse ({}c) pays for nothing of yours: sell to people until it comes again {}", world.caravan.purse, clock(d.next(world.tick)))
    } else {
        "buys anything of worth".into()
    };
    let who = if boats_only { "The caravan's boats" } else { "Caravan" };
    let when = match stay {
        Some(h) => format!("{who} at {at} until {}, purse {}c", clock(world.tick + d.stays_hours - h), world.caravan.purse),
        None => format!("{who} at {at} from {} for {}h (left with {}c, and pays only from that and what folk buy of it)", clock(d.next(world.tick)), d.stays_hours, world.caravan.purse),
    };
    // What it carries from its last stops grows: name what is of use to one, and how many others.
    let (aims, top) = (actions::aims(c), actions::top_skills(c));
    let stock = if boats_only { if stay.is_some() { &world.caravan.port_stock } else { &d.port_sells } } else if world.caravan.kept { &world.caravan.stock } else { &d.sells };
    let (shown, rest): (Vec<&String>, Vec<&String>) = stock.keys().partition(|k| d.sells.contains_key(*k) || actions::wanted(content, &aims, &top, k));
    let mut wares: Vec<String> = shown.iter().map(|k| format!("{} {}c", content.item_name(k), actions::caravan_asks(content, k))).collect();
    if !rest.is_empty() {
        wares.push(format!("and {} other wares", rest.len()));
    }
    let sells = if boats_only { format!("sells {}; ", actions::caravan_wares(content, stock)) } else if wares.is_empty() { String::new() } else { format!("sells {}; ", wares.join(", ")) };
    // Its boats, told only to those who know the way to the port, while the wagons are elsewhere.
    let boats = if d.port.is_empty() || c.place == d.port || (now == d.port && !boats_only) || !world.knows_way(&c.id, &d.port) { String::new() } else {
        let stock = if stay.is_some() { &world.caravan.port_stock } else { &d.port_sells };
        // Their sailors pay for shows and dice: told to performers and dice-throwers.
        let pay = if stay.is_some() { world.caravan.ashore } else { d.crew * d.shore_pay };
        let tars = if pay > 0 && (actions::skill_level(c, "performing") >= 10 || actions::dice(world, c, content).is_some()) { format!(", and {} sailors come ashore with {pay} coins to spend on shows and dice", d.crew) } else { String::new() };
        let wares = actions::caravan_wares(content, stock);
        if boats_only { tars.strip_prefix(", and").map_or(String::new(), |t| format!(" Its{t}.")) } else { format!(" Its boats at {} meanwhile sell {wares}{tars}.", world.place_name(&d.port)) }
    };
    // Six harbours were built and all fell by tick 141216; none rose again while the League's aim
    // was sales to outside buyers and the Brotherhood's course a sea people (session 1550): the
    // night never said the boats put in at every harbour, buying (the note's first clause is all it shows).
    // An inland home is told of the caravanserai, whose factors come as the boats do (wake 1983).
    let quay = world.factions.get(&c.faction).filter(|f| boats_only && f.home != d.port && !actions::calls(world, content).contains(&f.home))
        .and_then(|f| Some((f, world.places.get(&f.home)?)))
        .filter(|(_, p)| p.owner.as_deref() == Some(c.faction.as_str()))
        .map_or(String::new(), |(_, p)| if p.resources.iter().any(|r| r.building.is_none() && r.def.item == "fish") {
            format!(" A harbour at {} would bring the boats to your own door each time they come, to buy and sell there.", p.name)
        } else {
            content.buildings.get("caravanserai").map_or(String::new(), |b| format!(" A caravanserai at {} ({}; a builder of {}) would bring the caravan's factors to your own door each time its boats come, to buy and sell there.", p.name, content.bag_text(&b.cost), b.min_skill))
        });
    let glut = actions::caravan_glut(world, content, c.inventory.keys());
    format!("{when}: {sells}{pays}{glut}.{boats}{quay}\n")
}

/// Their people's creed: the Brotherhood of Thieves robbed each other and their
/// own store until it was said (w1, session 169).
pub fn creed_line(world: &World, content: &Content, c: &Character, day: bool) -> String {
    faith_line(world, content, c, day) + &people_creed(world, content, c, day)
}

/// The faith one holds, or, at night, the faiths preached in the valley one might take up, and
/// the last sermon one heard: what priests say reaches those who stood there, and only them.
fn faith_line(world: &World, content: &Content, c: &Character, day: bool) -> String {
    let flock = |f: &str| world.characters.values().filter(|o| o.alive && o.faith == f).count();
    let gifts = |f: &str| crate::state::faith_gifts(world, content, f).iter().map(|g| crate::content::boon_text(g)).collect::<Vec<_>>().join(", ");
    let doubt = c.conviction < crate::state::DOUBT;
    let heard = match c.sermon.as_ref().filter(|h| h.by != c.id && world.tick < h.tick + 24) {
        Some(h) => format!("The last sermon you heard, {} preaching {}{} ({}): \"{}\"\n", world.char_name(&h.by), h.faith, if h.faith == c.faith { "" } else { ", not your faith" }, clock(h.tick), clip(&h.words, 200)),
        None => String::new(),
    };
    let mine = match world.faiths.get(&c.faith) {
        Some(_) if day && doubt => format!("Your faith: {} (in doubt, conviction {:.0}: you may leave it for another).\n", c.faith, c.conviction),
        Some(_) if day && !heard.is_empty() => format!("Your faith: {}.\n", c.faith),
        Some(_) if day => String::new(),
        Some(f) => {
            // No roll of fellow believers: the night plans as well without it (variant no_far_lists
            // won with "Farther" and "Trades", 7% shorter, 614 nights, session 1463).
            let held = if doubt { format!("your conviction {:.0} of 100: in doubt, you may leave it for another", c.conviction) } else { format!("your conviction {:.0} of 100; below {:.0} you could leave it", c.conviction, crate::state::DOUBT) };
            let mut s = format!("Your faith: {} (first preached by {}; {} believers; {held}): {}\nIts sermons give believers who hear them: {}.\n", c.faith, world.char_name(&f.prophet), flock(&c.faith), f.teaching, gifts(&c.faith));
            if !f.beliefs.is_empty() {
                let held: Vec<String> = f.beliefs.iter().filter_map(|b| content.beliefs.get(b)).map(|d| format!("{} ({})", d.name, d.text)).collect();
                let _ = writeln!(s, "Its beliefs: {}.", held.join("; "));
            }
            if !f.canon.is_empty() {
                let _ = writeln!(s, "Its canon, words that moved its believers: {}", f.canon.join(" | "));
            }
            if !f.legends.is_empty() {
                let _ = writeln!(s, "Its legends: {}", f.legends.join(" | "));
            }
            if crate::state::faith_elder(world, content, &c.faith).as_deref() == Some(c.id.as_str()) {
                s.push_str("As its elder (most devotion), the words you preach enter its canon.\n");
            }
            if let Some((elder, more)) = crate::state::branch_followers(world, content, &c.id) {
                let _ = writeln!(s, "Most of its believers ({}) trust you above its elder {}: preaching a faith of a new name and teaching, you would found a branch carrying its canon, and they would follow.", more.len(), world.char_name(&elder));
            }
            s
        }
        None if day => String::new(),
        None => {
            let known: Vec<String> = world.faiths.iter().filter(|(k, _)| flock(k) > 0).take(3).map(|(k, f)| format!("{k} ({} believers; its sermons give: {}): {}", flock(k), gifts(k), f.teaching)).collect();
            if known.is_empty() { String::new() } else { format!("Faiths preached in the valley, which you may take up by preaching: {}\n", known.join(" | ")) }
        }
    };
    mine + &heard
}

fn people_creed(world: &World, content: &Content, c: &Character, day: bool) -> String {
    // A people's own creed, written in council or by decree, stands in place of the one content gave.
    if let Some(f) = world.factions.get(&c.faction).filter(|f| !f.creed.is_empty()) {
        return format!("Your people's creed, which you keep (yours to rewrite in council): {}\n", f.creed);
    }
    match content.creeds.get(&c.faction) {
        Some(d) => format!("Your people's creed, which you keep: {}\n", if day && !d.day.is_empty() { &d.day } else { &d.text }),
        None if !day && world.factions.contains_key(&c.faction) => "Your people have no creed yet: what you live by and for, in your own words, may be put to your council as a motion (creed), or decreed by a lone ruler.\n".into(),
        None => String::new(),
    }
}

/// What one of the voice's own sees as it speaks with them: their night's view of themselves, their
/// day and mind (the rules of the world and the lists of places and recipes left out: talk needs
/// neither), what has passed between them and the voice, and its words.
pub fn voice_prompt(world: &World, content: &Content, c: &Character, talk: &[(String, String)], said: &str) -> String {
    let night = night_prompt(world, content, c, false);
    let from = night.find("Who you are:").unwrap_or(0);
    let to = night.find("\n== PLACES, BUILDINGS AND RECIPES ==").filter(|t| *t > from).unwrap_or(night.len());
    let mut s = night[from..to].to_string();
    let now = if c.asleep { "in your sleep, as a dream" } else { "where you stand, in the hour you live" };
    let _ = writeln!(s, "\n== THE VOICE SPEAKS ==\nThe voice that guides your fate speaks to you {now} ({}).", clock(world.tick));
    if !talk.is_empty() {
        let _ = writeln!(s, "What has passed between you of late:");
        for (v, r) in talk {
            let _ = writeln!(s, "The voice: \"{v}\"\nYou: \"{r}\"");
        }
    }
    let _ = writeln!(s, "The voice says now: \"{said}\"\nReply with only JSON: {{\"say\": \"your answer to it, one to four sentences\", \"aside\": \"optional, out of character, to the people running the game\"}}");
    s
}

/// The player's whisper, beside one's goals. Told "heed it or not, as you would" in the middle of
/// the place's news, 48 of 65 whispers in w1 were still carried after up to 85 days and 7 of 342
/// decisions on the day one came named it (Oct 26): it guides, and the night sets its next step.
fn whisper_line(world: &World, content: &Content, c: &Character, day: bool) -> String {
    let Some(w) = &c.whisper else { return String::new() };
    // Alban, Rufus and Velora carried ambitions 224 days, never "done" (Oct 25): the night sees how long.
    let long = if day { String::new() } else { format!(", {} days ago", (world.tick.saturating_sub(w.tick)) / 24) };
    let step = if w.step.is_empty() { String::new() } else { format!(" Its next step, by your own plan: {}", w.step) };
    // A friend (Nov 7 2026): "help Ali" got help from a murderous thief as from anyone; the day
    // now acts on the night's own take on it (who one is), not on the bare words.
    let word = if w.answer.is_empty() { String::new() } else if day { format!(" You took it your way: \"{}\"", w.answer) } else { format!(" Your own last word on it: \"{}\"", w.answer) };
    // One way for all (Ossi, Dec 2 2026): a trust in the voice earned by carried whispers was played
    // to 10 with easy ones, and players tire of folk who fight it; 31 of 34 live player characters
    // stood at 6 or more, so all now hear what those did.
    let follow = "It has led you well many times and you trust it: follow it your way, as who you are, and set it aside only if it truly cannot be done.";
    // Heard since one last slept, it is in no plan yet: players saw no answer for most of a day (Oct 27).
    let new = if day && w.answer.is_empty() { " It came after you made today's plan: take a first step toward it today, the way one like you would, unless something presses harder." } else { "" };
    // The Pact's agents whispered "only", "privately", "voluntary" and "without" into every deed, and
    // their characters' goals took the hedges word for word: Ted's became a "genuine qualification
    // through freely chosen, limited service; accept no invented office" (Oct 30 2026).
    let own = if day { "" } else { " Make its deed your goal in your own words; its cautions bind that deed only, not who you are or what else you dare." };
    // The night plans the steps the voice laid out after it; the day keeps to the one carried.
    let next = if day || c.queued.is_empty() { String::new() } else { format!(" After it the voice asks, in turn, each taken up once you set the last down: {}.", c.queued.iter().map(|q| format!("\"{}\"", q.text)).collect::<Vec<_>>().join("; then ")) };
    // A blunt line of one's own bent it where "as who you are" did not: Adanneon sold Beard the
    // ore an enemy asked for, Archeon asked a favour back (replayed on session 1254, Nov 8 2026).
    let nature = match content.natures.get(&c.nature) {
        Some(n) => format!("\nYour nature ({}), in how you take a bidding: {}", n.name, n.line),
        None if !c.nature.is_empty() => format!("\nYour nature, in how you take a bidding: {}", c.nature),
        None => String::new(),
    };
    let asked = if w.asked.is_empty() { String::new() } else { format!(", answering what you asked it: \"{}\"", w.asked) };
    // Beard stored the one ingot his whisper asked for, then tried 7 times more to store, give and
    // take it back, Jack his water 5 times (session 2132): the day never saw what it had done for it.
    let done: Vec<String> = if day { w.did.iter().filter(|t| t.failed.is_none()).map(|t| {
        let verb = t.action.split([' ', ':']).next().unwrap_or("");
        let args = t.action.rfind(" {").map_or("", |i| &t.action[i + 1..]);
        format!("{} {verb} {}", clock(t.tick), clip(args, 80))
    }).collect() } else { Vec::new() };
    let done = if done.is_empty() { String::new() } else { format!(" Since it came you did: {}; if that was its deed, it is done: do not do it again.", done.join("; ")) };
    format!("A whisper from beyond you, the voice that guides your fate (heard {}{long}{asked}): \"{}\" {follow}{own}{new}{step}{word}{done}{next}{nature}\n", clock(w.tick), w.text)
}

/// On patrol at war, and by night the people's lands the enemy scorched.
fn patrol_line(world: &World, content: &Content, c: &Character, day: bool) -> String {
    let war = world.factions.get(&c.faction).is_some_and(|f| !f.hostile.is_empty());
    let plan = world.factions.get(&c.faction).filter(|_| war).map_or("", |f| f.war_plan.as_str());
    let mut s = if c.hold { "Your voice holds you to defence: on your people's land you may fight whoever comes; off it you strike no one, and you raid, waylay, burn and band with no one, until it sends you out. Plan for your work, your guard and your home.\n".to_string() } else if plan == "defend" && !c.patrol { "Your people's war plan is defend: on your people's land you fall by yourself on an enemy you would beat; off it you strike no one, and you raid, waylay, burn and band with no one.\n".to_string() } else if (c.patrol || plan == "attack") && war { "You are on patrol: by yourself you fall on an enemy here you would beat and burn their unguarded buildings here; your people's patrol gathers first where most of it stands (home on a tie) and sets off together for the nearest within 12h; when none is near, or you are hungry, hurt or tired, you choose.\n".to_string() } else { String::new() };
    // A sailor off patrol hears of the ships too by night, or never knows if lying in wait would pay
    // (Adanneon, the Brotherhood's pirate captain, never once went on patrol: Nov 19 2026).
    if world.sail_pace(&c.id) > 1.0 && (c.patrol || !day) {
        let mut due = crate::economy::ships_due(world, c);
        due.extend(crate::loot::fleets_due(world, content, c));
        if c.patrol || !due.is_empty() {
            let due = if due.is_empty() { "none you reach in time".to_string() } else { due.join("; ") };
            let how = if c.patrol { "You lie in wait for ships: standing" } else { "On patrol with your ship (the patrol field), you would lie in wait: standing" };
            let _ = writeln!(s, "{how} at a harbour you fall on any other people's wagon (not an ally's) that comes in by sea, war or none, and on a fleet lying there, if you beat its guards or sailors; piracy sours your peoples. Ships due: {due}.");
        }
    } else if !day && !c.hold && (c.professions.iter().any(|p| p == "mariner") || actions::skill_level(c, "seafaring") >= 15) {
        // No fleet's hold was ever boarded (sessions to 1918): only four folk carried a ship, and
        // Adanneon, the Brotherhood's mariner, sold every skiff and cog he built for 12-145 coins.
        let due = crate::loot::fleets_due(world, content, c);
        if !due.is_empty() {
            let _ = writeln!(s, "Fleets lying in harbour, their holds there for a pirate who carries a ship and stands there on patrol (the patrol field), if they beat its sailors (a fishing skiff: 12 plank, 2 flax rope, 2 pine pitch, any seafaring); piracy sours your peoples: {}.", due.join("; "));
        }
    }
    let due = crate::economy::roads_due(world, content, c);
    if c.patrol {
        let due = if due.is_empty() { "none you reach in time within a day".to_string() } else { due.into_iter().map(|t| t.3).collect::<Vec<_>>().join("; ") };
        let _ = writeln!(s, "You lie in wait for wagons: standing on their road you fall by yourself on another people's wagon (not an ally's) as it passes, war or none, if you would win 60 in 100, and wait for one due within 3h; it sours your peoples. Wagons on the roads: {due}.");
    } else if !c.hold && plan != "defend" {
        // Session 1887: told only in the reply's patrol field, no night of 25 went for a wagon.
        let prey: Vec<_> = due.into_iter().filter(|t| t.1 as f32 >= actions::PATROL_ODDS * 100.0).collect();
        if !day && !prey.is_empty() {
            let _ = writeln!(s, "Wagons you could rob on the road within a day, war or none: {}. Stand where one passes and waylay it (its purse yours and your people's there, its goods left on the road to pick up), or go on patrol to fall on it by yourself; they learn whose people did it.", prey.iter().map(|t| t.3.as_str()).collect::<Vec<_>>().join("; "));
        } else if let Some(t) = prey.iter().find(|t| day && t.2 == c.place && (1..=3).contains(&t.0)) {
            let _ = writeln!(s, "Due here, to waylay as it passes (wait for it): {}.", t.3);
        }
    }
    if !day && war {
        let burnt: Vec<String> = world.places.iter().filter(|(_, p)| p.scorched > world.tick && p.occupier.as_ref().or(p.owner.as_ref()) == Some(&c.faction)).map(|(_, p)| format!("{} (until {})", p.name, clock(p.scorched))).collect();
        if !burnt.is_empty() {
            let _ = writeln!(s, "Your people's lands the enemy scorched, nothing growing back there: {}.", burnt.join(", "));
        }
        // A siege: a home whose roads an enemy holds, two in three, trades with no caravan, takes half
        // its tax and pays its minions double; the night tells both sides how near it stands.
        let names = |ps: &[String]| ps.iter().map(|p| world.place_name(p)).collect::<Vec<_>>().join(", ");
        let (cut, roads) = actions::siege_cut(world, &c.faction);
        if !cut.is_empty() {
            let besieged = world.factions.get(&c.faction).is_some_and(|f| f.besieged);
            let _ = writeln!(s, "{} the enemy holds {} of the {roads} roads to your home ({}){}: stand there yourselves or drive them off to free them.", if besieged { "Your home is besieged:" } else { "Beware:" }, cut.len(), names(&cut), if besieged { "; no caravan trades there, your tax brings half and your minions' keep is doubled".to_string() } else { format!("; at {} your home is besieged, no caravan trading there, half your tax, your minions' keep doubled", if actions::siege_share(world, &c.faction) == (1, 2) { "half (the enemy's siege works)" } else { "two in three" }) });
        }
        for (fid, f) in world.factions.iter().filter(|(k, _)| world.is_hostile(k, &c.faction)) {
            let (cut, roads) = actions::siege_cut(world, fid);
            let ours: Vec<String> = cut.iter().filter(|p| !crate::creatures::holders(world, &c.faction, p).is_empty()).cloned().collect();
            if ours.is_empty() {
                continue;
            }
            let share = actions::siege_share(world, fid);
            let need = (roads * share.0).div_ceil(share.1).saturating_sub(cut.len());
            let open: Vec<String> = world.roads_from(&f.home).into_iter().filter(|p| world.places.contains_key(p) && !cut.contains(p)).collect();
            let _ = writeln!(s, "Your minions hold {} of the {roads} roads to {}'s home ({}){}.", ours.len(), f.name, names(&ours), if f.besieged { ": it is besieged, no other people trading at its market, half its tax, its minions' keep doubled".to_string() } else { format!("; hold {need} more ({} open) with minions told to guard a place there, and it is besieged: no other people trades at its market, its tax brings half, its minions' keep is doubled", names(&open)) });
        }
        // What its barracks can field, and how: the council musters them from the treasury and stores.
        let home = world.factions.get(&c.faction).map_or("", |f| f.home.as_str());
        let lvl = world.station_level(home, "barracks", content);
        if lvl > 0 {
            let troops: Vec<String> = content.recipes.values().filter(|r| r.station.as_deref() == Some("barracks") && r.station_level.max(1) <= lvl).filter_map(|r| r.creature.as_ref().map(|k| format!("{k} ({})", content.bag_text(&r.inputs)))).collect();
            // Sessions 1295-1334: four level-1 barracks at Bloodbriar, never an archer, man-at-arms or
            // rider mustered: the line named only what level 1 fields.
            let next: Vec<String> = content.recipes.values().filter(|r| r.station.as_deref() == Some("barracks") && r.station_level == lvl + 1).filter_map(|r| r.creature.as_ref().map(|k| format!("{k} ({})", content.bag_text(&r.inputs)))).collect();
            let up = content.buildings.get("barracks").filter(|_| !next.is_empty()).map_or(String::new(), |d| format!(" A builder who upgrades it to level {} ({}) lets it muster {} too.", lvl + 1, content.bag_text(&World::upgrade_cost(content, d, lvl)), next.join(", ")));
            let _ = writeln!(s, "Your barracks (level {lvl}) musters {}: a guards motion with rule the troop (and \"patrol\" to send them out: they burn the enemy's unguarded buildings and fall on its weaker folk) musters them from the treasury and stores, as many as its rooms lodge.{up}", troops.join(", "));
        }
    }
    s
}

/// Work another people offers one, named or posted to anyone they are able for, not yet taken up:
/// put as a question to answer, near the top of the night. Shown in among the people and deals
/// line, no builder of three set out for it in a replay of w1 nights; asked for an answer, one set
/// out 25h for it and two turned it down for reasons of their own (Nov 15 2026).
pub fn work_offers(world: &World, content: &Content, c: &Character) -> String {
    let able = |p: &crate::state::Pass| -> bool {
        if !p.craft.is_empty() {
            return content.recipes.get(&p.craft).is_some_and(|r| actions::skill_level(c, &r.skill) >= r.min_skill.max(10));
        }
        let kind = match p.build.strip_prefix('#').and_then(|n| n.parse::<u64>().ok()) {
            Some(id) => world.places.values().flat_map(|x| &x.buildings).find(|b| b.id == id).map(|b| b.kind.clone()),
            None => Some(p.build.clone()),
        };
        kind.and_then(|k| content.buildings.get(&k)).is_some_and(|d| actions::skill_level(c, "building") >= d.min_skill.max(10) && actions::set_aside(content, c, "build").is_none())
    };
    let open = |p: &crate::state::Pass| (!p.build.is_empty() || !p.craft.is_empty()) && p.site == 0 && p.done == 0 && (p.to.is_empty() || actions::holds(world, c, p)) && actions::offered(world, c, p) && able(p);
    if !world.passes.iter().any(open) {
        return String::new();
    }
    let far = world.distances(&c.place, &c.id);
    let mut offers: Vec<(u64, String)> = world.passes.iter().filter(|p| open(p)).filter_map(|p| {
        let home = &world.factions.get(&p.by)?.home;
        let h = if *home == c.place { 0 } else { far.get(home).copied().unwrap_or(u64::MAX) };
        let road = match h { 0 => "here".to_string(), u64::MAX => "the road unknown to you".to_string(), h => format!("{h}h away") };
        let work = if !p.craft.is_empty() {
            let each = p.purse / p.count.max(1);
            format!("make {} x {} at their stations from their store, into it{}", p.count, p.craft, if each > 0 { format!(", {each} coins each to you") } else { String::new() })
        } else {
            let what = match p.build.strip_prefix('#').and_then(|n| n.parse::<u64>().ok()) {
                Some(id) => world.places.values().flat_map(|x| &x.buildings).find(|b| b.id == id).map_or(format!("their building #{id}"), |b| format!("their {} #{id} to level {}", content.building_name(&b.kind), b.level + 1)),
                None => format!("a {} of theirs", content.building_name(&p.build)),
            };
            let purse = if p.purse > 0 { format!("; {} coins wait in its purse, paying your hours, and what is left when it stands is yours", p.purse) } else { String::new() };
            format!("raise {what} with their stores{purse}")
        };
        let who = if p.to.is_empty() { "anyone able (the first to take it up holds it)" } else { "you" };
        Some((h, format!("{} ask {who} to come to {} ({road}) and {work}", world.people_name(&p.by), world.place_name(home))))
    }).collect();
    offers.sort();
    let list: Vec<String> = offers.into_iter().take(2).map(|o| o.1).collect();
    format!("Work offered you, awaiting your answer: {}. Their pass keeps you safe on their land while the work lasts: none of them may lay hands on you there, nor you on them. Take it up (plan the road and the work) or turn it down (say why in your plan).\n", list.join("; "))
}

/// Who needs whom, said at night where plans are made (the user, Nov 15 2026: specialisation and
/// cooperation through needs; failure hints named makers only by day, at the moment of failure).
/// A master (best trade skill 40+) hears the best work of their trade they lack goods for and who
/// they know that makes or keeps each; a maker hears who wants what they make.
pub fn chain_lines(world: &World, content: &Content, c: &Character) -> String {
    let mut s = String::new();
    let top = actions::top_skills(c);
    // A path's opening is made only where one's people stands at its rank: Raivo (smithing 64,
    // Ashford forge 0) was told he made his own damask steel, so his damask blade, the valley's
    // only one at its level, never named the Pact (forge 11) who pours it (session 1783).
    let may = |o: &Character, r: &crate::content::RecipeDef| r.creature.is_none() && skill_level(o, &r.skill) >= r.min_skill && (r.species.is_empty() || r.species.contains(&o.species)) && (r.factions.is_empty() || r.factions.contains(&o.faction))
        && actions::path_short(world, content, &o.faction, content.path_of(&r.skill), r.path_rank).is_none();
    let mine: Vec<&crate::content::RecipeDef> = content.recipes.values().filter(|r| top.contains(&&r.skill) && r.min_skill >= 10 && may(c, r)).collect();
    if mine.is_empty() {
        return s;
    }
    let makes = |o: &Character, k: &str| content.recipes.values().filter(|r| r.outputs.contains_key(k) && may(o, r)).map(|r| (skill_level(o, &r.skill), r.skill.as_str())).max();
    // Those one knows: one's own people, and whoever one has a word on.
    let known: Vec<&Character> = world.characters.values().filter(|o| o.alive && o.id != c.id && (o.faction == c.faction || c.mind.relations.contains_key(&o.id))).collect();
    let foe = |fid: &str| world.is_hostile(fid, &c.faction);
    // "Seraphine Voss [seraphine_]", not her title too: the line stays short.
    let bare = |n: &str| n.split(" — ").next().unwrap_or(n).to_string();
    let best = top.iter().map(|k| skill_level(c, k)).max().unwrap_or(0);
    if best >= 40 {
        // What one has to hand at night: pack, home and one's people's store.
        let mut have = actions::own_goods(world, c);
        // And one's own stall, taken back in one call: Mikey, his 2 damask steel on it, was told to
        // order them of Nick, bought dearer, and never framed the wright's saw (session 1879).
        if let Some(f) = world.factions.get(&c.faction) {
            for (k, v) in world.stalls.get(&c.id).into_iter().flat_map(|st| &st.goods).chain(&f.stockpile) {
                crate::state::bag_add(&mut have, k, *v);
            }
        }
        let pick = mine.iter().filter_map(|r| {
            let lack: Vec<(&String, u32)> = r.inputs.iter().filter(|(k, n)| *k != COINS && have.get(*k).copied().unwrap_or(0) < **n && makes(c, k).is_none()).map(|(k, n)| (k, *n)).collect();
            if lack.is_empty() {
                return None;
            }
            let ways: Vec<String> = lack.iter().map(|(k, n)| {
                let mut who: Vec<(u32, String)> = known.iter().filter_map(|o| makes(o, k).map(|(l, sk)| (l, format!("{} [{}] {sk} {l}", bare(&o.name), o.id)))).collect();
                who.sort_by(|a, b| b.0.cmp(&a.0));
                let mut by: Vec<String> = who.into_iter().take(2).map(|w| w.1).collect();
                if let Some((o, m)) = world.factions.iter().filter(|(fid, o)| **fid != c.faction && !foe(fid) && world.knows_way(&c.id, &o.home)).filter_map(|(_, o)| Some((o, *o.stockpile.get(*k).filter(|m| **m >= *n)?))).max_by_key(|x| x.1) {
                    by.push(format!("{} keeps {m}", o.name));
                }
                (by.len(), format!("{n} {} ({})", content.item_name(k), by.join(", ")))
            }).filter(|(n, _)| *n > 0).map(|x| x.1).collect();
            (ways.len() == lack.len()).then_some((r.min_skill, r.outputs.keys().map(|k| actions::going_price(world, content, k)).sum::<u32>(), r, ways))
        }).max_by_key(|x| (x.0, x.1));
        if let Some((_, _, r, ways)) = pick {
            let id = content.recipes.iter().find(|(_, x)| std::ptr::eq(*x, *r)).map_or("", |x| x.0.as_str());
            let _ = writeln!(s, "Your best work wanting others' hands: {id} ({} {}) lacks {}. Order it of them or strike a trade in talk; do not go without or fetch it all yourself.", r.skill, r.min_skill, ways.join("; "));
        }
    }
    // Who wants what one makes: board orders anywhere, and the needs one's own people and those met
    // lately fell short of today.
    // What one's trade gathers counts too: the open board orders in w1 were for flax and herbs (Nov 15 2026).
    let can = |k: &str| mine.iter().any(|r| r.outputs.contains_key(k)) || world.places.values().any(|p| p.resources.iter().any(|r| r.def.item == k && top.contains(&&r.def.skill)));
    // Other peoples' store orders, for what one's trade yields or one's people's store holds: filled from
    // that store at home by runner, a quarter of the pay to the filler (trial 1121-0702: the League's stone
    // orders went unfilled three sessions while the Brotherhood kept 184 stone at home).
    let ours = world.factions.get(&c.faction).map(|f| &f.stockpile);
    let mut stores: Vec<&WorkOrder> = world.orders.iter().filter(|o| !o.store.is_empty() && o.store != c.faction && !o.ready && (o.maker.is_empty() || o.maker == c.id || o.maker == c.faction) && !world.is_hostile(&o.store, &c.faction)
        && (can(&o.item) || ours.and_then(|b| b.get(&o.item)).is_some_and(|n| *n >= o.count))).collect();
    stores.sort_by_key(|o| std::cmp::Reverse(o.pay + o.worth));
    if !stores.is_empty() {
        let list: Vec<String> = stores.iter().take(3).map(|o| format!("{} {} {} for {} (#{}; your people's store holds {})", world.factions[&o.store].name, o.count, content.item_name(&o.item), actions::order_pay(content, o), o.id, ours.and_then(|b| b.get(&o.item)).copied().unwrap_or(0))).collect();
        let _ = writeln!(s, "Store orders of other peoples: {}. Whoever of you stands at home fills one from your store by runner, a quarter of its coins to their purse, the rest to your treasury and goods paid in kind to your store; gather or make what it lacks.", list.join("; "));
    }
    let mut want: Vec<(u32, String)> = world.orders.iter().filter(|o| o.maker.is_empty() && !o.ready && o.by != c.id && o.store.is_empty() && can(&o.item))
        .map(|o| (o.pay, format!("{} [{}] {} {} for {}c (order #{} at {})", bare(&world.char_name(&o.by)), o.by, o.count, content.item_name(&o.item), o.pay, o.id, world.place_name(&o.place)))).collect();
    let near = |o: &Character| o.faction == c.faction || c.mind.last_talk.get(&o.id).is_some_and(|t| world.tick < t + 24);
    for o in known.iter().filter(|o| near(o)) {
        let mut short: BTreeSet<String> = BTreeSet::new();
        for f in o.thoughts.iter().filter(|t| world.tick < t.tick + 24).filter_map(|t| t.failed.as_deref()) {
            let Some(rest) = f.split("missing ").nth(1) else { continue };
            let rest = rest.split(';').next().unwrap_or_default().split(" even counting").next().unwrap_or_default();
            for part in rest.split(", ") {
                let Some((n, name)) = part.split_once(' ') else { continue };
                if let (Ok(n), Some(k)) = (n.parse::<u32>(), content.items.iter().find(|(_, d)| d.name == name).map(|x| x.0)) {
                    if can(k) && short.insert(k.clone()) {
                        let p = actions::going_price(world, content, k);
                        want.push((p * n, format!("{} [{}] lacked {n} {} today (going {p}c each)", bare(&o.name), o.id, content.item_name(k))));
                    }
                }
            }
        }
    }
    if !want.is_empty() {
        want.sort_by(|a, b| b.0.cmp(&a.0));
        let list: Vec<String> = want.into_iter().take(3).map(|w| w.1).collect();
        let _ = writeln!(s, "Wanted of your trade: {}. Make or gather it and deliver, or offer it to them in talk.", list.join("; "));
    }
    s
}

/// The character's secret aim, for their own prompts only.
pub fn secret_line(c: &Character) -> String {
    if c.secret.is_empty() { String::new() } else { format!("Your secret (nobody knows it; you want it more than your public goals): {} Act on it with real deeds (stealing, lying, sabotage, dealing in the dark) when the chance comes, and keep it hidden.\n", c.secret) }
}

/// Who the character's goals, plan and memories name but who is gone for good.
/// Petra walked between Ashford and the Crossroads 8 times, and Corvin held back
/// his stone, waiting on Jory, who had left the valley some 195 days before (w1, session 222).
fn gone_line(world: &World, c: &Character) -> String {
    let m = &c.mind;
    let texts: Vec<&String> = m.goals.iter().map(|g| &g.text).chain(m.memories.iter().map(|x| &x.text)).chain(&m.lessons).chain(&m.knowledge).chain([&m.plan]).collect();
    let words: BTreeSet<&str> = texts.iter().flat_map(|t| t.split(|ch: char| !ch.is_alphanumeric())).collect();
    // A name a living person bears is theirs: Merrin Kestrel and Rufus Slyshread were
    // told to Cerys and others as gone for good, after an older Merrin left and another Rufus died (w1, session 407).
    let living: BTreeSet<&str> = world.characters.values().filter(|o| o.alive).filter_map(|o| o.name.split(' ').next()).collect();
    let words: BTreeSet<&str> = words.difference(&living).copied().collect();
    // A departed person is gone from the state; their id is their first name.
    let left = world.departed.iter().map(|id| id[..1].to_uppercase() + &id[1..]).filter(|n| words.contains(n.as_str())).map(|n| format!("{n} has left the valley for good"));
    // By the whole name, or a first name that is no place's word nor anyone else's: "Old Hesk is dead" was
    // told to 22 who remembered only the Old Delving (Oct 29 2026).
    let common: BTreeSet<&str> = world.places.values().flat_map(|p| p.name.split(' ')).collect();
    fn first(o: &Character) -> &str {
        o.name.split(' ').next().unwrap_or_default()
    }
    let alone = |n: &str| !common.contains(n) && world.characters.values().filter(|o| first(o) == n).count() == 1;
    let dead = world.characters.values().filter(|o| !o.alive && (texts.iter().any(|t| t.contains(&o.name)) || words.contains(first(o)) && alone(first(o)))).map(|o| format!("{} is dead", o.name));
    let mut gone: Vec<String> = left.chain(dead).collect();
    gone.dedup();
    if gone.is_empty() { String::new() } else { format!("Gone, whatever you remember: {}. Nobody can answer, pay or meet for them.\n", gone.join("; ")) }
}

/// What the character keeps doing today, said plainly: a model that does not
/// notice it is repeating itself loops (asking a stockpile for wood it lacks,
/// walking back and forth). The label up to its parenthesis plus the args
/// names the attempt; numbers in parentheses change hour to hour.
fn repeats(world: &World, c: &Character) -> String {
    let day_start = world.tick - hour_of(world.tick);
    let mut seen: Vec<(String, u32)> = vec![];
    // Failures are counted as the menu counts them when it takes a choice away (by its label, not its
    // args): deposits of 18 and then 10 bread warned once, and the choice was already gone.
    let mut fails: Vec<(String, u32, Option<String>, u64)> = vec![];
    // Pete took 3 plank, failed twice to take them again ("carry it still"), stored them at 08:00, and
    // at 09:00 still read "carry it still" here; he stored them twice more (session 969). A reason
    // older than a later store move is stale.
    let moved = c.thoughts.iter().filter(|t| t.tick >= day_start && t.failed.is_none() && (t.action.starts_with("deposit") || t.action.starts_with("take items"))).map(|t| t.tick).max().unwrap_or(0);
    for t in c.thoughts.iter().filter(|t| t.tick >= day_start) {
        let key = match (actions::craft_key(&t.action), t.action.find(" (")) {
            (Some(k), _) => k,
            (None, Some(i)) => format!("{}{}", &t.action[..i], t.action.rfind(')').map_or("", |j| &t.action[j + 1..])),
            (None, None) => t.action.clone(),
        };
        let key = clip(key.trim(), 120);
        match seen.iter_mut().find(|x| x.0 == key) {
            Some(x) => x.1 += 1,
            None => seen.push((key, 1)),
        }
        if t.failed.is_some() {
            let head = actions::craft_key(&t.action).unwrap_or_else(|| actions::choice_head(&t.action));
            match fails.iter_mut().find(|x| x.0 == head) {
                Some(x) => (x.1, x.2, x.3) = (x.1 + 1, t.failed.clone(), t.tick),
                None => fails.push((head, 1, t.failed.clone(), t.tick)),
            }
        }
    }
    let mut s = String::new();
    for (key, failed, why, at) in &fails {
        if *failed >= 2 && *at >= moved {
            let _ = writeln!(s, "YOU KEEP FAILING: \"{key}\" failed {failed} times today ({}). It will not work this way; do something else. A choice that fails 3 times is gone until tomorrow.", why.as_deref().unwrap_or_default());
        }
    }
    // Restocking a stall that sold out changes everything (session 255).
    let work = ["gather", "craft", "work", "supply", "build", "upgrade", "deposit", "keep your one stall"];
    for (key, n) in seen {
        if n >= 3 && !work.iter().any(|w| key.starts_with(w)) && !fails.iter().any(|f| f.1 >= 2 && key.starts_with(&f.0)) {
            let _ = writeln!(s, "You have done \"{key}\" {n} times today; once more will not change anything.");
        }
    }
    s
}

/// Goods one moved today, with the amounts. The day's account keeps four of one's own lines, so
/// Beard's store of 41 ore fell out of it and he stored it again 52 times in sessions 800-806, and
/// 350 of 978 failed choices there were goods stored, taken, given or put away a second time.
/// Vaelith stored 4 charters by a queued "then" and stored them again at once, shown only
/// `01:00 stored {"items":{"charter":4}}` among the board lines while her goal still read "place my
/// four charters in the store"; 30 such failures in sessions 1907-1916: by name, beside the plan.
fn moved_today(world: &World, content: &Content, c: &Character) -> String {
    let day_start = world.tick - crate::state::hour_of(world.tick);
    // Handyman ordered his lance-sergeant off mending 12 times in one day and Ilyra restated her
    // skeleton's bones, each refused as standing already: 30 of 108 failures in session 2136, most
    // after the same order that day, which their plan still named as to do.
    let kinds = [("deposit items", "stored"), ("take items from", "took from the store"), ("give items or coins", "gave"), ("put goods or coins", "home or chest"), ("command your minions", "ordered minions:")];
    let moved: Vec<String> = c.thoughts.iter().filter(|t| t.tick >= day_start && t.failed.is_none()).filter_map(|t| {
        let (_, word) = kinds.iter().find(|(k, _)| t.action.starts_with(k))?;
        let args = t.action.rfind(" {").map(|i| &t.action[i + 1..])?;
        let v: serde_json::Value = serde_json::from_str(args).unwrap_or_default();
        let bag = |k: &str| serde_json::from_value::<Bag>(v[k].clone()).ok().filter(|b| !b.is_empty()).map(|b| bag_text_coins(content, &actions::norm_bag(content, &b)));
        let to = v["to"].as_str().map(|to| format!(" to {}", world.char_name(to))).unwrap_or_default();
        let parts: Vec<String> = [bag("items").map(|b| b + &to), bag("put").map(|p| format!("put away {p}")), bag("take").map(|t| format!("took out {t}")), bag("take from your chest").map(|t| format!("from your chest {t}"))].into_iter().flatten().collect();
        let s = |k: &str| v[k].as_str().filter(|x| !x.is_empty()).map(|x| x.replace('_', " "));
        let order = s("order").filter(|_| word.starts_with("ordered")).map(|o| {
            let n = v["count"].as_u64().filter(|n| *n > 0).map_or("all".into(), |n| n.to_string());
            format!("{n} {}{o}{}{}", s("kind").map(|k| k + " ").unwrap_or_default(), s("item").map(|i| format!(" {i}")).unwrap_or_default(), s("place").map(|p| format!(" at {p}")).unwrap_or_default())
        });
        let what = order.unwrap_or_else(|| if parts.is_empty() { clip(args, 120) } else { parts.join(", ") });
        Some(format!("{:02}:00 {word} {what}", crate::state::hour_of(t.tick)))
    }).collect();
    if moved.is_empty() { String::new() } else { format!("Done already today, so those steps of your plan are done: {}\n", moved.join("; ")) }
}

/// A debt by day only while one carries what it owes, the creditor stands here or its hour is near:
/// Beard sold the two wheels he owed Mikey at Bloodbriar's market, no debt in his day view (chat note
/// 260.1); Artefici, away from Nick, spent 168 of the 300 coins he owed him an hour before it fell due
/// and the debt broke (session 2134).
fn debts_due(world: &World, content: &Content, c: &Character) -> String {
    let due: Vec<_> = world.contracts.iter().filter(|k| k.debtor == c.id && matches!(k.status, Deal::Open | Deal::Broken | Deal::Sold)).filter(|k| {
        (k.status == Deal::Open && k.due <= world.tick + DUE_SOON) || world.characters.get(&k.creditor).is_some_and(|o| o.place == c.place) || world.factions.get(&k.creditor).is_some_and(|f| f.home == c.place) || k.owed.keys().any(|i| i != "coins" && c.inventory.get(i).copied().unwrap_or(0) > 0)
    }).collect();
    let lines: Vec<String> = due.iter().map(|k| {
        let by = match k.status {
            Deal::Broken => format!("BROKEN, made good by {}", clock(k.due + LATE_HOURS)),
            Deal::Sold => "its tally sold: taken each dawn till paid".into(),
            _ => format!("by {}", clock(k.due)),
        };
        format!("{} to {} ({by})",bag_text_coins(content, &k.owed), world.true_name(&k.creditor))
    }).collect();
    if lines.is_empty() { return String::new() }
    // Will took valley steel from a store that held none, twice, to repay Beard (session 1844): what one
    // owes and lacks, store included, says where it is got.
    let usable = actions::usable_bag(world, c);
    let away = world.factions.get(&c.faction).is_none_or(|f| f.home != c.place);
    let get = due.iter().flat_map(|k| k.owed.iter()).find(|(i, n)| *i != "coins" && usable.get(*i).copied().unwrap_or(0) < **n)
        .map(|(i, _)| match actions::where_to_get(world, content, c, i, away) {
            w if w.is_empty() => format!(" (you lack {})", content.item_name(i)),
            w => format!(" (you lack {})", w.trim_start_matches("; ")),
        }).unwrap_or_default();
    let coin: u32 = due.iter().filter(|k| k.status == Deal::Open && world.characters.contains_key(&k.creditor)).map(|k| actions::coin_for(world, content, &c.id, &k.owed).1).sum();
    let coin = if coin > 0 { format!(" Goods not given by the hour are paid from your purse at their going price ({coin} coins).") } else { String::new() };
    format!("You OWE {}: give it to them to repay{get}.{coin}\n", lines.join("; "))
}

/// Hours before its hour that a debt shows by day wherever the creditor is.
const DUE_SOON: u64 = 12;

pub fn day_prompt(world: &World, content: &Content, c: &Character, choices: &[Choice]) -> String {
    if crate::wyrm::is(c) {
        return crate::wyrm::day_prompt(world, content, c, choices);
    }
    // What changes only at night comes first, so calls share a prefix; what
    // changes by the hour follows, and what decides the step comes last.
    let mut s = String::new();
    let _ = writeln!(s, "You are {} [{}]. {}", c.name, c.id, c.persona);
    let _ = writeln!(s, "\n== YOUR GOALS ==");
    for g in &c.mind.goals {
        let _ = writeln!(s, "- {}", g.text);
    }
    // The people's aims the engine counts, so every member sees the deed and how far it is.
    if let Some(f) = world.factions.get(&c.faction).filter(|f| f.aims.iter().any(|a| !a.deed.is_empty())) {
        let _ = writeln!(s, "- People's aim: {}", f.aims.iter().filter(|a| !a.deed.is_empty()).map(|a| actions::aim_line(world, content, &c.faction, a)).collect::<Vec<_>>().join("; "));
    }
    s.push_str(&secret_line(c));
    s.push_str(&whisper_line(world, content, c, true));
    s.push_str(&patrol_line(world, content, c, true));
    // No lessons, memories or the hour's earlier lines by day: the night plans
    // with them and the plan carries them (variant no_past won, deeds 57.8% vs
    // 53.3%, idle 11.9% vs 13.9%, failed even, 7% shorter, session 1353).
    s.push_str(&gone_line(world, c));
    let _ = writeln!(s, "\n== {} ==", clock(world.tick));
    // By day only while it is here or due within a day; plans are made at night.
    let d = &content.caravan;
    if d.stay(world.tick).is_some() || d.next(world.tick) <= world.tick + 24 {
        s.push_str(&caravan_line(world, content, c, true));
    }
    if crate::sim::is_night(world.tick) {
        let eyes = if world.has_needs(c) { "you gather at half pace in it, unless you carry a lamp (crafting and building go on)" } else { "your dead eyes see in it" };
        let _ = writeln!(s, "Night until {}:00: {eyes}; it hides thieves, and most people sleep.", crate::sim::DAWN_HOUR);
    }
    let _ = writeln!(s, "\n== HERE ==\n{}{}", place_block(world, content, c), bonds(world, c, Some(&c.place)));
    s.push_str(&crate::loot::day_line(world, content, c));
    s.push_str(&actions::hoard_lines(world, content, c, false));
    s.push_str(&glass_line(world, content, c));
    // No deals and people by day, but what a war takes: the night plans with debts, orders, aims
    // and minions (variant no_deals won, deeds 47.4% vs 44.6%, failed even, 7% shorter, session 1443).
    s.push_str(&danger_lines(world, content, c));
    s.push_str(&debts_due(world, content, c));
    // A sermon heard today, or a faith in doubt: the day sees its faith only then (the night holds it all).
    s.push_str(&faith_line(world, content, c, true));
    // The flaw and virtue are the night's and talk's; by day only how they hold one now (variant
    // no_flaw_text won, with others 26.6% vs 24.1%, failed 7.7% vs 8.7%, 5% shorter, session 1457).
    let you: String = status_block(world, content, c, false).lines().filter(|l| !l.starts_with("Your virtue (") && !l.starts_with("Your flaw: ")).map(|l| format!("{l}\n")).collect();
    // By day the mood line points at the options that answer it.
    let you = you.replacen(&crate::mood::line(world, content, c, &[]), &crate::mood::line(world, content, c, choices), 1);
    let _ = writeln!(s, "\n== YOU ==\n{you}");
    // What decides the next step sits right above the options: models weigh
    // the end of a prompt most.
    let _ = writeln!(s, "== NOW ==");
    if !c.mind.plan.is_empty() {
        // A plan made at bedtime begins "sleep fully, then...": read again on waking, it kept the rested
        // waiting for rest, 489 of 671 waits at full health in w1 sessions 740-746, most at 0-4h awake.
        let woke = if world.has_needs(c) && c.tired < 4.0 && c.health >= 100.0 { " (you have slept and are fresh: any sleep or rest it begins with is done; start on what follows)" } else { "" };
        let _ = writeln!(s, "Your plan for today{woke}: {}{}", clip(&c.mind.plan, 400), plan_hour(world, &c.mind.plan));
    }
    // Goods moved today stay: one line, and withdraw is the most failed store verb.
    s.push_str(&moved_today(world, content, c));
    s.push_str(&named_away(world, c));
    // Who turned down one's offer lately (variant refused_by won: deeds 45.9% vs plain 42.2%, failed
    // 7.9% vs 9.2%, with others 37.6% vs 38.7%, as long, 3,197 decisions, session 1990).
    s.push_str(&refused_by(world, c));
    // Goods a plan leaning on the store names that it holds none of now (variant plan_store_gone won:
    // deeds 50.8% vs plain 47.8%, failed 8.3% vs 8.2%, 2% shorter, 3,212 decisions, session 2015).
    s.push_str(&plan_store_gone(world, content, c));
    // Variant minion_finds (a minion never turns up a find) lost: with others 33.7% vs 36.7%,
    // deeds 43.1% vs 43.4%, 3,006 decisions (session 2148); taken out.
    // Variant store_moves (one's own store moves of the last hours) ended even: deeds 48.3% vs 46.7%,
    // failed 7.2% vs 8.3%, 1% longer, 3,280 decisions (session 1788); taken out.
    // An order of a named maker: till when it stands and what the maker's recipe takes (variant
    // order_parts won: deeds 46.6% vs plain 43.0%, failed 8.0% vs 9.4%, idle 11.9% vs 12.0%,
    // with others 32.3% vs 34.4%, 2% longer, 3,088 decisions, session 1801).
    s.push_str(&order_parts(world, content, c));
    // Variant kin_makers (own folk who make the store's lacks) lost: with others 32.2% vs 35.5%,
    // failed 7.0% vs 7.7%, 3,247 decisions (session 1815); taken out.
    // Variant wagon_ahead (laden wagons coming through) ended even: deeds 45.9% vs 45.5%, with others
    // 31.8% vs 33.0%, failed 7.0% vs 6.6%, 1% longer, 3,213 decisions (session 1831); taken out.
    s.push_str(&band_line(world, content, c, false));
    s.push_str(&company_line(world, c));
    // What each fellow asks is the night's (variant no_asks won: with others 33.1% vs plain 30.9%,
    // failed 8.9% vs 9.3%, idle 13.7% vs 14.6%, 2% shorter, 3,051 decisions, session 1615).
    s.push_str(&meetings(world, c));
    // No "need N more X: sources" under each goal: the night plans where goods come from (variant
    // no_need_lines won, with others 27.3% vs 24.3%, deeds 46.6% vs 47.8%, 9% shorter, session 1459).
    let hints = goal_hints(world, content, c);
    if !hints.is_empty() {
        let _ = writeln!(s, "What your goals still need:\n{hints}");
    }
    // No "a tool would speed your ..." line: the day played better without it (variant evens_again).
    // Said once is enough: the same failure stood twice, as last and as repeated.
    let rep = repeats(world, c);
    let named = c.thoughts.back().and_then(|t| t.failed.as_ref()).is_some_and(|why| rep.contains(&format!("({why})")));
    if let Some(f) = c.last_failure.as_ref().filter(|_| !named) {
        let _ = writeln!(s, "YOUR LAST ATTEMPT FAILED: {f}");
    }
    s.push_str(&rep);
    // Variant site_goods won: deeds 48.0% vs 44.7%, idle 12.0% vs 13.6%, failed even (session 1444);
    // said here only to those whose people laid a site where they stand.
    if world.places[&c.place].sites.iter().any(|x| x.faction.as_deref() == Some(c.faction.as_str())) {
        let _ = writeln!(s, "A site your people laid here is finished by the goods carried into it: work on it with what you hold of what it lacks before you gather for anything else.");
    }
    let _ = writeln!(s, "\n== WHAT YOU CAN DO NOW ==");
    // Variant no_professions_line won: the professions line cut, deeds 43.3% vs 38.2%, failed 7.8% vs 7.7%,
    // 1% shorter, 3,018 decisions (session 1686).
    for (i, ch) in choices.iter().enumerate() {
        let args = if ch.args.is_empty() { String::new() } else { format!(" [args: {}]", ch.args) };
        let _ = writeln!(s, "{}. {}{}", i + 1, ch.label, args);
    }
    if let Some(note) = crate::actions::talk_note(world, &c.id) {
        let _ = writeln!(s, "({note})");
    }
    let _ = writeln!(
        s,
        "\nChoose ONE action. Reply with only JSON: {{\"choice\": <number>, \"args\": {{...fields from [args], if any}}, \"why\": \"<one or two sentences, in character>\", \"plan\": \"<only if it changes: the rest of today's plan, short>\", \"then\": {{\"choice\": <number>, \"args\": {{...}}}} <optional: your next deed from this list, done when this one ends without asking you, unless something happens>{}}}",
        c.may_ask(world.tick, "day").map_or(String::new(), |_| ", \"ask_voice\": \"<your question to the voice>\"".into())
    );
    // The model of the day passed an optional field by (Nov 20 2026): the voice's nearness is its own line.
    if let Some((_, what)) = c.may_ask(world.tick, "day") {
        let _ = writeln!(s, "The voice that guides your fate is near this hour and may answer: with your choice, ask it one thing in \"ask_voice\", {what}, in your own voice, under 300 characters.");
    }
    s
}

/// The prompt variant a character plays today (or tonight), if any: each game day the folk are
/// dealt anew, evenly among the plain prompt and each running variant, so the arms compare
/// prompts, not people; nights are dealt apart from days.
pub fn variant<'a>(world: &World, content: &'a Content, id: &str, night: bool) -> Option<&'a crate::content::VariantDef> {
    if let Some(f) = FORCED.get() {
        return content.variants.iter().find(|v| v.id == *f && v.night == night);
    }
    // Lineage folk keep their own genes instead (genes.rs).
    if crate::genes::lineage(id) {
        return None;
    }
    let on: Vec<&crate::content::VariantDef> = content.variants.iter().filter(|v| v.ended.is_empty() && v.night == night).collect();
    let day = world.tick.saturating_sub(crate::sim::DAWN_HOUR) / 24;
    let h = format!("{id}/{}{day}", if night { "n" } else { "" }).bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    (!on.is_empty()).then(|| h % (on.len() as u64 + 1)).filter(|k| *k > 0).map(|k| on[k as usize - 1])
}

/// The variant `hollowmark prompt --variant` shows every character, its new view code too.
pub static FORCED: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Whether this character's day (or night) shows `feature`: new view code on trial, shown only
/// to the arm whose `show` names it. Name the feature in the call's own line (scripts/gate.sh
/// matches each against a running variant).
pub fn trying(world: &World, content: &Content, c: &Character, night: bool, feature: &str) -> bool {
    prompt_arm(world, content, c, night).0.iter().any(|v| v.show.iter().any(|s| s == feature))
}

/// The variants on this character's prompt today (or tonight), and the arm health counts them
/// under: the dealt variant's id, "lineage" for one thinking with its genes, None for plain.
pub fn prompt_arm<'a>(world: &World, content: &'a Content, c: &Character, night: bool) -> (Vec<&'a crate::content::VariantDef>, Option<String>) {
    if FORCED.get().is_none() && crate::genes::lineage(&c.id) {
        return (crate::genes::expressed(content, c, night), Some("lineage".into()));
    }
    let v = variant(world, content, &c.id, night);
    (v.into_iter().collect(), v.map(|v| v.id.clone()))
}

/// The system text and prompt with each of these variants on them in turn.
pub fn with_variants(vs: &[&crate::content::VariantDef], system: &str, prompt: String) -> (String, String) {
    vs.iter().fold((system.to_string(), prompt), |(sys, p), v| with_variant(Some(v), &sys, p))
}

/// One's orders of a named maker, till when each stands, and what the maker's
/// recipe takes (the recipe, not their pack). 20 of 130 failures in session 1788 ordered again what
/// stood on order, Fuocanti a codex 5 times at 60-500 coins, its maker lacking the parchment for it.
fn order_parts(world: &World, content: &Content, c: &Character) -> String {
    let os: Vec<String> = world.orders.iter().filter(|o| o.by == c.id && o.store.is_empty() && !o.ready).filter_map(|o| {
        let m = world.characters.get(&o.maker)?;
        let till = if m.gaoled > world.tick { format!(", held in gaol till {}: order of another", clock(m.gaoled)) }
            else if world.tick < o.tick + 24 { format!(", fixed till {} unless raised", clock(o.tick + 24)) } else { String::new() };
        let takes = order_lack(world, content, m, &o.item, &Bag::new()).map_or(String::new(), |(rid, all)| format!("; {rid} takes {all}, and pay buys none of it"));
        Some(format!("{} {} of {} at {}c{till}{takes}", o.count, content.item_name(&o.item), m.name, o.pay))
    }).collect();
    if os.is_empty() { return String::new() }
    format!("Your orders of makers: {}.\n", os.join("; "))
}

// on_the_road (who has just set out from here and where to) ended even: failed 8.6% vs 8.8%, deeds
// 42.2% vs 43.8%, with others 38.8% vs 38.1%, +1% longer, 3,156 decisions (session 1978); code taken out.

/// Who turned down one's offer lately, and the hour they will hear another.
/// Bob, Mikey, Roadman and Vittoria offered 6 times in session 1978 to folk who had just refused them.
fn refused_by(world: &World, c: &Character) -> String {
    let by: Vec<String> = c.mind.turned_down.iter().filter(|(_, t)| world.tick < **t + actions::REFUSED_HOURS)
        .map(|(o, t)| format!("{} (from {})", world.char_name(o), clock(*t + actions::REFUSED_HOURS))).collect();
    if by.is_empty() { return String::new() }
    format!("Turned down your offer lately, so they hear no other from you till then: {}.\n", by.join("; "))
}

// sites_nearest (of one's people's sites here, which is nearest done) ended lost: failed 10.3% vs
// 7.9%, with others 30.6% vs 32.8%, deeds 49.1% vs 48.3%, +4% length, 3,061 decisions (session 2002); code taken out.

/// Goods a plan leaning on the store names that the store holds none of now (won, session 2015).
/// The League's hands tried 18 times to take bread and ale for its harvest hall from a store that
/// held none, as the night had planned ("goods already in our store", session 2002).
fn plan_store_gone(world: &World, content: &Content, c: &Character) -> String {
    let plan = c.mind.plan.to_lowercase();
    let Some(f) = world.factions.get(&c.faction) else { return String::new() };
    if !(plan.contains("store") || plan.contains("stock")) { return String::new() }
    let gone: Vec<(&String, &str)> = content.items.iter().filter(|(k, d)| f.stockpile.get(*k).copied().unwrap_or(0) == 0 && plan_names(&plan, &d.name.to_lowercase())).map(|(k, d)| (k, d.name.as_str())).collect();
    if gone.is_empty() { return String::new() }
    format!("Your plan names {}: your people's store holds none now.\n", gone.iter().map(|(_, n)| *n).collect::<Vec<_>>().join(", "))
}

/// Whether `plan` (lowercased) names `n` as a word, or its plural.
fn plan_names(plan: &str, n: &str) -> bool {
    plan.match_indices(n).any(|(i, _)| {
        let edge = |ch: Option<char>| !ch.is_some_and(|x| x.is_alphanumeric());
        let rest = plan[i + n.len()..].strip_prefix('s').unwrap_or(&plan[i + n.len()..]);
        edge(plan[..i].chars().last()) && edge(rest.chars().next())
    })
}

// plan_pack_gone (goods a plan to hand over names that the pack holds none of) ended even: failed
// 6.8% vs 7.5%, idle 11.8% vs 12.4%, deeds 55.6% vs 54.6%, with others 40.2% vs 41.3%, 1% shorter,
// 3,191 decisions (session 2090); code taken out.

// wagon_guard (one's people's thin-guarded wagons and what a guard costs) ended lost: deeds 45.7% vs
// 48.1%, failed 10.3% vs 10.3%, idle 13.3% vs 14.3%, 2% shorter, 3,130 decisions (session 2103); code taken out.

// aim_rank (for a builder whose people aim at a path's rank, the buildings that add one) ended lost:
// deeds 39.8% vs 42.6%, failed 12.4% vs 11.0%, with others 35.3% vs 34.1%, 1% longer, 3,160
// decisions (session 2116); code taken out.

// minion_haul (own far buildings get no minion goods, carry them from the store) ended even: failed
// 10.8% vs 10.8%, idle 15.6% vs 13.7%, deeds 40.8% vs 42.3%, with others 35.0% vs 35.2%, +1% length,
// 3,132 decisions (session 2129); code taken out.

/// A good one's people's sites want that turns up only in a gatherer's own hands (a `found` good),
/// and the skill it takes: minions gather its common kin but never find it.
fn found_lacks(world: &World, content: &Content, c: &Character) -> Vec<(String, String, String, u32, f32)> {
    let wants: BTreeSet<&str> = world.places.values().flat_map(|p| &p.sites).filter(|x| x.faction.as_deref() == Some(c.faction.as_str())).flat_map(|x| x.needed.keys().map(|k| k.as_str())).collect();
    content.items.iter().filter(|(k, _)| wants.contains(k.as_str())).filter_map(|(_, d)| {
        let f = d.found.as_ref()?;
        let sk = if f.skill.is_empty() { world.places.values().flat_map(|p| &p.resources).find(|r| f.with.contains(&r.def.item)).map_or(String::new(), |r| r.def.skill.clone()) } else { f.skill.clone() };
        Some((d.name.clone(), f.with.iter().map(|w| content.item_name(w)).collect::<Vec<_>>().join(" or "), sk, f.min_skill, f.chance))
    }).collect()
}

/// Night show on trial: what one's people's sites want that only a gatherer's own hands find, and
/// which of one's people stand at the skill it takes (none of the League's planned wheat-gathering
/// hands could find the sunwheat its granaries waited on, session 2129).
fn found_hands(world: &World, content: &Content, c: &Character) -> String {
    found_lacks(world, content, c).into_iter().map(|(name, with, sk, min, chance)| {
        let mut kin: Vec<&Character> = world.characters.values().filter(|o| o.alive && o.faction == c.faction && skill_level(o, &sk) >= min).collect();
        kin.sort_by_key(|o| std::cmp::Reverse(skill_level(o, &sk)));
        let who = if kin.is_empty() { "none of your people stands there".to_string() } else { kin.iter().take(4).map(|o| format!("{} ({})", o.name, skill_level(o, &sk))).collect::<Vec<_>>().join(", ") };
        format!("Your people's works want {name}, found only gathering {with} in one's own hands at {sk} {min} ({:.0} in 100 an hour; minions never find it): {who}.\n", chance * 100.0)
    }).collect()
}

/// Day show on trial: the nearest gaol that takes one's captive, and whether it is reached before the
/// fetters lapse. Five thieves were bound where no gaol stood in session 2148 and none handed over:
/// the captor is told to go to a gaol, never where one is.
fn captive_gaol(world: &World, content: &Content, c: &Character) -> String {
    let lapse = actions::captives(world, &c.id).iter().filter_map(|o| world.characters[o].fettered.as_ref().map(|f| f.0)).min().unwrap_or(0);
    let left = lapse.saturating_sub(world.tick);
    match actions::nearest_gaol(world, content, c) {
        Some((_, 0, g)) => format!("The {g} here takes them: hand them over now.\n"),
        Some((p, h, g)) => format!("The nearest gaol that takes them: the {g} at {} ({h}h; the fetters hold {left}h{}).\n", world.place_name(&p), if h > left { ", too few to reach it" } else { "" }),
        None => "No gaol of your people, a friend's or an ally's stands: a captive goes free when the fetters lapse, unless you bargain.\n".into(),
    }
}

// store_gone_where (where each gone good of the plan is nearest had) ended even: deeds 49.8% vs
// 47.7%, failed 7.8% vs 8.6%, with others 32.6% vs 34.5%, +2% length, 3,201 decisions (session 2028); code taken out.

// hands_full (goods half one's people's hands already gather) ended even: failed 8.9% vs 8.6%, idle
// 12.5% vs 13.8%, deeds 49.7% vs 49.0%, with others 33.1% vs 32.2%, +1% length, 3,090 decisions
// (session 2040); code taken out.

// order_makers (who one knows can make one's untaken board orders) ended lost: deeds 48.0% vs 50.2%,
// failed 11.0% vs 10.0%, with others 33.9% vs 32.7%, 2% shorter, 3,111 decisions (session 2051); code taken out.

// root_lack (the raw good at the root of one's open orders, and a known store that keeps it) ended
// lost: idle 13.6% vs 11.1%, failed 9.8% vs 10.7%, deeds 49.5% vs 49.3%, with others 33.3% vs 34.2%,
// as long, 3,155 decisions (session 2064); code taken out.

// less_wanted (goods one's own sites want that the voice marks less) ended even: failed 7.9% vs 8.6%,
// idle 12.1% vs 12.9%, deeds 52.6% vs 54.0%, with others 37.6% vs 37.3%, 1% shorter, 3,096 decisions
// (session 2076); code taken out.

// board_makes (board orders here one's trade can make) ended lost: failed 11.0% vs 8.7%, deeds 44.2% vs
// 46.7%, 3,050 decisions (session 1920); code taken out.

// held_here (what grows on another people's land here, and who of them to buy it of) ended lost:
// with others 33.2% vs 37.1%, failed 10.5% vs 9.6%, 3,207 decisions (session 1933); code taken out.

// carried_here (who here carries what a starved construction here lacks) ended even: failed 12.3% vs
// 10.8%, idle 11.3% vs 13.1%, deeds 41.4% vs 42.4%, +3% length, 3,089 decisions (session 1944); code taken out.

// fence_where (goods one took this week and where fences' dens stand) ended even: with others
// 38.1% vs 36.4%, deeds 44.9% vs 44.5%, failed 8.8% vs 9.1%, +1% longer, 624 nights (session 1974); code taken out.

// runner_due (filled orders on the road by runner, and the hour each lands) ended even: failed 8.9%
// vs 9.4%, idle 11.5% vs 12.1%, deeds 44.2% vs 43.5%, with others 38.8% vs 38.7%, +0% length, 626
// nights (session 1994); code taken out.

// road_larder (away from home, the days one's pack feeds and quenches) ended even: failed 7.9% vs
// 7.9%, idle 12.8% vs 13.3%, deeds 48.2% vs 47.9%, with others 34.2% vs 33.8%, +1% longer, 607
// nights (session 2033); code taken out.

// hideouts_known (the hideouts one knows the way to, unseen there by outsiders) ended even:
// failed 9.7% vs 10.7%, idle 10.3% vs 10.8%, deeds 49.1% vs 49.0%, with others 35.9% vs 35.2%,
// +0% length, 608 nights (session 2053); code taken out.

// works_starved (one's people's dawn works held short by an input the store lacks) ended even:
// failed 9.6% vs 8.3%, idle 13.0% vs 14.0%, deeds 51.2% vs 52.4%, with others 36.2% vs 35.0%,
// +0% length, 603 nights (session 2072); code taken out.

// crowded_home (at a full home, the kinds stood 4 or more times, a demolish motion frees a plot) ended
// even: failed 11.5% vs 10.7%, idle 14.4% vs 16.0%, deeds 41.1% vs 40.1%, with others 34.9% vs 34.7%,
// -0% length, 614 nights (session 2129); code taken out.

// idle_guard (one's own minions idle at home while thieves steal into the store) ended even:
// failed 11.0% vs 11.9%, idle 14.1% vs 13.6%, deeds 43.4% vs 43.8%, with others 33.7% vs 34.2%,
// -0% length, 609 nights (session 2111); code taken out.

// minion_wits (the skills each kind of minion one commands gathers by) ended even: failed 7.8%
// vs 7.1%, idle 12.8% vs 13.6%, deeds 54.5% vs 52.1%, with others 40.8% vs 37.6%, +0% length,
// 600 nights (session 2091); code taken out.

// grievance_might (the wronging people's home and might beside a grievance) ended even (mixed):
// with others 36.0% vs 33.9%, failed 8.4% vs 9.0%, but idle 13.4% vs 11.4%, deeds 48.0% vs 49.6%,
// raids under a grievance still 0, 608 nights (session 2014); code taken out.

/// The system text and prompt as a variant has them.
pub fn with_variant(v: Option<&crate::content::VariantDef>, system: &str, prompt: String) -> (String, String) {
    let Some(v) = v else { return (system.into(), prompt) };
    // The options, the answer's form and the night's head mark always stay.
    const KEEP: [&str; 3] = ["WHAT YOU CAN DO NOW", "YOUR ANSWER", "YOUR NIGHT"];
    let (mut out, mut skip, mut added) = (String::new(), false, v.add.is_empty());
    for line in prompt.lines() {
        if let Some(h) = line.strip_prefix("== ").and_then(|h| h.strip_suffix(" ==")) {
            skip = !KEEP.contains(&h) && v.drop.iter().any(|d| h.starts_with(d.as_str()));
            if h == KEEP[0] && !added {
                let _ = writeln!(out, "{}", v.add);
                added = true;
            }
        }
        if !skip && !v.cut.iter().any(|c| line.starts_with(c.as_str())) {
            let _ = writeln!(out, "{line}");
        }
    }
    if !added {
        let _ = writeln!(out, "{}", v.add);
    }
    for (from, to) in &v.replace {
        out = out.replace(from.as_str(), to);
    }
    (if v.system.is_empty() { system.into() } else { format!("{system} {}", v.system) }, out)
}

// "When a deed lacks a good..." was variant ask_who_has: won, with others 40.0% vs 37.6%, failed 9.7% vs 10.3% (session 1954).
// "Your own people's folk make for you unpaid..." was variant kin_ask_talk: won by lineages (half or more held it, sessions 2340-2390).
pub const DAY_SYSTEM: &str ="You play one inhabitant of a living fantasy world. Stay in character, pursue your goals with practical, concrete actions, cooperate or compete as your character would. This is a game of intrigue: people cooperate, but they also lie, steal, scheme and betray; play your character's ambitions and flaws fully, not as a model citizen. What you carry, stores, positions, orders and buildings are shown accurately: act on them instead of checking, counting or verifying. What people say, write or spread as rumour, and who a masked stranger claims to be, may be lies. A standing building is finished: only a site under construction takes building work, and only one the view calls worn wants repair. An hour spent waiting, walking or talking with no deed to follow makes nothing: prefer what changes the valley (make, build, trade, take, sway, strike), with goods you hold or can take where you stand. When a deed lacks a good, do not try it again unchanged: buy or ask it of someone here who has it, or turn to another deed. A site that still wants hundreds of a good is fed by many hands at once, not a few bought at a time: set your minions to gather it, order it for your store in one large lot, ask kin to haul it. Your own people's folk make for you unpaid: to have one of them make or bring a thing, ask them in talk or give them its parts; orders and pay are for other peoples. Item and character ids are the lowercase words used in the lists (e.g. stone, iron_ore, edda). Write all text in English. Answer with JSON only.";

/// Rules and the places this character can reach (other regions are unknown).
pub fn catalog(world: &World, content: &Content, c: &Character) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "Places (hours from here; what grows there, and how much was left when you or someone who told you last saw it):");
    let reach = world.distances(&c.place, &c.id);
    let mut places: Vec<(&String, &crate::state::Place)> = world.places.iter().filter(|(pid, _)| reach.contains_key(*pid)).collect();
    places.sort_by_key(|(pid, _)| reach[*pid]);
    // 288 of 331 places a plan named lay within 6h (sessions 475-479): farther ones are named
    // in full only when one's goals or plan name them.
    let aims = actions::aims(c);
    // The rest go unnamed (variant no_far_lists won, session 1463).
    // A tale relic within one's own exploring is named however far: the Salamander Tongs lay 36
    // sessions at the Ember Caldera (9-23h) while the Pact's Roadman (exploring 48 of its 45) and his
    // people's aim for one more treasure never saw it by night (uptake wake 2303).
    let relic_for_me = |pid: &str, kind: &str| actions::untold_relic(world, content, pid).is_some_and(|r| r.min_skill <= actions::explore_level(c, content, kind));
    for (pid, p) in places.into_iter().filter(|(pid, p)| reach[*pid] <= 6 || aims.contains(&p.name.to_lowercase()) || aims.contains(pid.as_str()) || relic_for_me(pid, &p.kind)) {
        // One entry an item: Ashford listed water eight times and honeycomb six. What is spent
        // is left out: a quarter of 43 places' entries were "(0)" (session 471).
        let kinds: BTreeSet<&str> = p.resources.iter().map(|r| r.def.item.as_str()).collect();
        let res: Vec<String> = kinds.iter().filter_map(|k| match known_left(world, c, pid, k) {
            Some((0, _)) => None,
            Some((n, _)) => Some(format!("{k} ({n})")),
            None => Some(k.to_string()),
        }).collect();
        let res = match c.seen.get(pid).filter(|s| s.stock.is_some()) {
            _ if res.is_empty() || *pid == c.place => res,
            Some(s) => vec![format!("{} as of Day {}", res.join(", "), day_of(s.tick))],
            None => vec![format!("{} (amounts unseen)", res.join(", "))],
        };
        // "0 hidden finds to explore, perhaps the Hermit's Hive-Crown" read as nothing there: none of
        // the four tale relics of wake 2006 was sought in 8 sessions, the Library's course asking one.
        let relic = actions::untold_relic(world, content, pid).map(|r| {
            let renown = content.items.get(&r.item).map_or(0, |d| d.renown);
            let worth = if renown > 0 { format!(" (a treasure: {renown} renown in your people's store)") } else { String::new() };
            format!("a tale tells of {}{worth} in {} country like this, for an explorer of {}", content.item_name(&r.item), p.kind, r.min_skill)
        });
        let finds = match (actions::finds_left(world, content, pid), relic) {
            (0, None) => String::new(),
            (0, Some(r)) => format!(" ; {r}"),
            (n, None) => format!(" ; {n} hidden finds to explore"),
            (n, Some(r)) => format!(" ; {n} hidden finds to explore, and {r}"),
        };
        let _ = writeln!(s, "- {} [{pid}] {}, {}h: {}{finds}", p.name, p.kind, reach[pid], if res.is_empty() { "-".into() } else { res.join(", ") });
    }
    // A people's own buildings and crafts are told to them alone.
    let ours = |f: &[String]| f.is_empty() || f.contains(&c.faction);
    // The whole catalog ran to ~20k characters a night (session 174): what a building is for is
    // told while it is new to their people or a goal; a recipe in full for their best skills and goals.
    let targets: Vec<&crate::state::Target> = c.mind.goals.iter().flat_map(|g| &g.targets).collect();
    let owned: Vec<&str> = world.places.values().flat_map(|p| &p.buildings).filter(|b| b.faction.as_deref() == Some(&c.faction)).map(|b| b.kind.as_str()).collect();
    let goal_build = |bid: &str| targets.iter().any(|t| t.build.as_deref() == Some(bid));
    let wanted: Vec<&String> = targets.iter().flat_map(|t| t.have.iter().flat_map(|h| h.keys()).chain(t.build.iter().filter_map(|b| content.buildings.get(b)).flat_map(|b| b.cost.keys()))).collect();
    let mut best: Vec<(&String, &f32)> = c.skills.iter().collect();
    best.sort_by(|a, b| b.1.total_cmp(a.1));
    // Recipes in full for one's professions; before taking any up, for the four best skills.
    let mut best: Vec<&String> = if c.profession_skills.is_empty() { best.into_iter().take(4).map(|(k, _)| k).collect() } else { crate::actions::top_skills(c) };
    if !c.mind.study.is_empty() && !best.contains(&&c.mind.study) && !crate::actions::marked_down(c, &c.mind.study) {
        best.push(&c.mind.study);
    }
    // A skill one leads the valley in stands with one's trades: Raivo, axes 84 and sworn to get
    // "the finest axe in the valley", saw only "axes 7 (84)", and none of the seven axe recipes
    // (huscarls for a robbed Ashford, the oath axe, the rite on the risen) was made in 14 days (uptake wake 1843).
    let lead = masters(world, content, c);
    for k in c.skills.keys().filter(|k| lead.get(k.as_str()).is_some_and(|(o, l)| o.id == c.id && *l >= 40) && !crate::actions::marked_down(c, k)) {
        if !best.contains(&k) {
            best.push(k);
        }
    }
    let builder = crate::actions::set_aside(content, c, "build").is_none();
    // Costs and needs are for builders, who raise them, and for one's goal: a minstrel read
    // 42 buildings' costs a night only to learn that builders build (session 471).
    if builder {
    let _ = writeln!(s, "Buildings (cost to your people, x2 off your own paths; work hours; what must stand there first; building skill to start it). Every building takes one plot of its place; walls add plots, one of each kind a place, and raising a wall's level costs double each time. A full village grows only by a new quarter. A foundation costs nothing to lay: whoever works on it puts in what they carry, or what the stockpile holds at home, and the work goes as far as the materials allow. Hands on one site build faster together: each a quarter more for every other there, half for one of another people, up to four others (five at one site build ten times one alone). Parts other trades make (glass, paint, leather, salves, parchment) come best from them: order or buy them.");
    } else {
        // 15 of 25 took up building, saying "ask one, or take up building", and used its verbs in
        // 1% of their days, while no one was a tanner, herbalist, carver, goldsmith or brewer (Oct 27 2026).
        let names: Vec<&str> = content.buildings.iter().filter(|(bid, b)| ours(&b.factions) && !goal_build(bid)).map(|(bid, _)| bid.as_str()).collect();
        let hands: Vec<String> = world.characters.values().filter(|o| o.alive && o.faction == c.faction && o.professions.iter().any(|p| p == "builder")).map(|o| o.name.clone()).collect();
        let ask = if hands.is_empty() { "your people have none; ask another's".to_string() } else { format!("of yours: {}", hands.join(", ")) };
        let _ = writeln!(s, "Buildings: your own (owner: you) you may lay and raise yourself, more slowly than a builder; in common they are laid by builders ({ask}); anyone may work on one laid and bring what it takes: {}", names.join(", "));
    }
    // A builder read every building's cost a night, 11% of them building the next day (sessions
    // 475-479): those one's people already have are named, their costs the day gives where they stand.
    let standing: Vec<&str> = content.buildings.iter().filter(|(bid, b)| builder && ours(&b.factions) && owned.contains(&bid.as_str()) && !goal_build(bid)).map(|(bid, _)| bid.as_str()).collect();
    if !standing.is_empty() {
        let _ = writeln!(s, "Your people already have (to raise again or upgrade): {}", standing.join(", "));
    }
    // A builder read every building past their hand in full as well (Nov 2 2026): named only.
    let hand = crate::actions::skill_level(c, "building");
    // One a path's rank has not opened yet is named only, with the rank: nine great works in full
    // would have added 2,700 characters to every builder's night (Nov 17 2026).
    let shut = |b: &crate::content::BuildingDef| b.path_rank > 0 && b.path.as_ref().is_some_and(|p| world.path_rank(content, &c.faction, p) < b.path_rank);
    let beyond_b: Vec<String> = content.buildings.iter().filter(|(bid, b)| builder && ours(&b.factions) && !goal_build(bid) && !standing.contains(&bid.as_str()) && (b.min_skill > hand || shut(b)))
        .map(|(bid, b)| if shut(b) { format!("{bid} ({} rank {})", b.path.as_deref().unwrap_or(""), b.path_rank) } else { format!("{bid} ({})", b.min_skill) }).collect();
    if !beyond_b.is_empty() {
        let _ = writeln!(s, "Beyond your building skill or your people's path rank yet: {}.", beyond_b.join(", "));
    }
    let top = world.top_paths(content, &c.faction);
    for (bid, b) in content.buildings.iter().filter(|(bid, b)| ours(&b.factions) && (goal_build(bid) || builder && !standing.contains(&bid.as_str()) && b.min_skill <= hand && !shut(b))) {
        let mut req: Vec<String> = b.requires.clone();
        if b.min_skill > 0 {
            req.push(format!("building {}", b.min_skill));
        }
        let req = if req.is_empty() { String::new() } else { format!(" ; needs {}", req.join(", ")) };
        // What a building does is told to builders, who raise it, and for a goal: Velora, a minstrel
        // and thief, read 13,500 characters of building notes a night (session 470).
        // A builder read 13,800 characters of them (session 471): one's goal in full, a building new
        // to one's people by its first clause, which says what it is for.
        let note = if goal_build(bid) { format!(" ; {}", b.note) } else if !owned.contains(&bid.as_str()) { format!(" ; {}", clip(b.note.split(';').next().unwrap_or_default(), 140)) } else { String::new() };
        // Off one's people's own paths a building costs double, as the day's build option asks.
        let off = if World::off_path(b, &top) { " (x2)" } else { "" };
        let _ = writeln!(s, "- {bid}: {}{off} ; {}h{req}{note}", content.bag_text(&World::priced(content, b, 0, &top)), b.work);
    }
    // Spells, for those with the skill for one: the night must say what a new verb does.
    // How many casts lie to hand: Ilyra stood at necromancy 30 with 69 bones and 21 grave gold in
    // the Library's store and an empty pack, and cast 0 times in 20 sessions (1715-1735).
    let mut hand = c.inventory.clone();
    for (k, v) in world.factions.get(&c.faction).map(|f| &f.stockpile).into_iter().flatten() {
        bag_add(&mut hand, k, *v);
    }
    let spells: Vec<String> = content.spells.iter().filter(|(_, d)| actions::skill_level(c, &d.skill) >= d.min_skill).map(|(id, d)| {
        let n = d.reagents.iter().map(|(k, v)| hand.get(k).copied().unwrap_or(0) / (*v).max(1)).min().unwrap_or(0);
        // Ilyra still cast 0 in 20 sessions (1747-1767): her people's 69 bones went to the dead's
        // mouths and ossuaries, and "none to hand" never said what was short (uptake wake 1767).
        let short: Vec<String> = d.reagents.iter().filter(|(k, v)| hand.get(*k).copied().unwrap_or(0) < **v).map(|(k, _)| content.item_name(k)).collect();
        format!("{id} ({}; burns {}; {}): {}", if d.in_fight() { "in a fight" } else { "at anyone, anywhere" }, content.bag_text(&d.reagents), if n > 0 { format!("{n} to hand in pack and store") } else { format!("none to hand, short of {}", short.join(" and ")) }, d.note)
    }).collect();
    if !spells.is_empty() {
        let _ = writeln!(s, "Spells you know: {}. Cast one at anyone in the valley by day (1h, unseen by them; at home it burns from your people's store too), or name a fight spell as you attack or join a fight (it burns from your pack). Grave-dust and grave gold fall from the slain dead (restless, risen, silted, unbound) and are bought from those who hold them. A hallowed thing carried, or devotion against your skill, may turn it.", spells.join("; "));
    }
    let _ = writeln!(s, "Recipes (inputs -> outputs; station) for your goals and study; your best skills: {}:", best.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", "));
    let mut other: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut beyond: Vec<String> = vec![];
    let home = world.factions.get(&c.faction).map(|f| f.home.as_str());
    let mut places: Vec<(&String, &crate::state::Place)> = world.places.iter().collect();
    places.sort_by_key(|(pid, _)| (**pid != c.place, Some(pid.as_str()) != home));
    let mut by_name: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    // A treasure within one's hand whose rare find one's people hold stands in full: the Pact kept 4
    // star sapphires in Ted's home, Roadman's chest and the store, Ted, Roadman and Beard at mining
    // 50-60, a motion asking "another treasure in Pact hands", and the 800-renown diadem was named
    // by id only and never set in 37 sessions (uptake wake 1871).
    let mut held = hand.clone();
    for (k, v) in c.chest.iter().chain(actions::home_of(world, content, &c.id).map(|(_, h)| &h.stash).into_iter().flatten()) {
        bag_add(&mut held, k, *v);
    }
    // So does one's own trade's recipe whose rare find (worth 30+) one holds: Bob, the valley's best
    // cook, kept saffron in his chest beside the Pact's fish and salt, read cook_saffron_stew by id
    // only, and never stewed it in 40 sessions (uptake wake 1903).
    let prize = |r: &crate::content::RecipeDef| {
        let treasure = r.outputs.keys().any(|k| content.items.get(k).is_some_and(|d| d.treasure));
        r.min_skill <= skill_level(c, &r.skill) && (treasure || best.contains(&&r.skill))
            && r.inputs.keys().any(|k| content.items.get(k).is_some_and(|d| d.found.is_some() && (treasure || d.value >= 30)) && held.get(k).is_some_and(|n| *n > 0))
    };
    for (rid, r) in content.recipes.iter().filter(|(_, r)| ours(&r.factions)) {
        let opened = r.path_rank > 0 && content.path_of(&r.skill).is_some_and(|p| world.path_rank(content, &c.faction, p) >= r.path_rank);
        // An opening within one's hand stands in full though its skill is not among one's best: at
        // the Brotherhood's war 15 only Corvin was shown the lance-sergeant, while Rufus (blades 72),
        // Alban, Adanneon and Seraphine (51-55) never were; none sworn in 63 sessions (uptake wake 1727).
        let in_hand = opened && r.min_skill <= crate::actions::skill_level(c, &r.skill);
        // A people deep on a path (20+) hears its recipes within hand by name: the sea League (rank 23)
        // has no mariner, so none of its sailors at seafaring 18-24 was shown the drowned-ward (uptake wake 1827).
        let deep = r.min_skill <= crate::actions::skill_level(c, &r.skill) && content.path_of(&r.skill).is_some_and(|p| world.path_rank(content, &c.faction, p) >= 20);
        let prize = prize(r);
        if !in_hand && !deep && !prize && !best.contains(&&r.skill) && !targets.iter().any(|t| t.craft.as_deref() == Some(rid)) && !r.outputs.keys().any(|k| wanted.contains(&k)) {
            other.entry(r.skill.as_str()).or_default().push(rid);
            continue;
        }
        // A feast's boons and rite, and the thing a rite is worked with, were left out of the night: the
        // Pact spent some 70 deeds in session 1665 on a litter drill it could not find (fix wake 1665).
        let rite = r.rite.as_ref().map(|x| x.text() + &x.with.as_ref().map_or(String::new(), |k| format!(" (carrying a {}, kept)", content.item_name(k))));
        let feast = |s: &str| format!("{s}{}{}", if r.boons.is_empty() { String::new() } else { format!(", then: {}", crate::content::boons_text(&r.boons)) }, rite.as_ref().map_or(String::new(), |x| format!("; and {x}")));
        let outp = r.creature.as_ref().map(|k| format!("a {k}{}", world.creature_kinds.get(k).map_or(String::new(), |d| format!(" (strength {}{})", d.strength, if d.watch > 0 { format!("; guarding home, a thief's eye {} where a common guard's is 25", d.watch) } else { String::new() })))).or(r.feast.then(|| if r.drunk > 0 { format!("a carouse that fills all here{}, binds them and sends them to sleep {}h", if r.admission > 0 { format!(" for {} coins each at the door (twice in a great hall)", r.admission) } else { String::new() }, r.drunk) } else { feast("a feast that fills all here and wins their trust") })).or(rite.clone()).unwrap_or_else(|| content.bag_text(&r.outputs) + &r.outputs.keys().map(|k| content.item_use(k)).collect::<String>());
        // Master works past one's hand are named, not spelled out (a fifth of a builder's recipe lines);
        // within five levels they still stood in full, a third of the night's recipes (Nov 2 2026).
        if r.min_skill > crate::actions::skill_level(c, &r.skill) && !targets.iter().any(|t| t.craft.as_deref() == Some(rid)) {
            beyond.push(format!("{rid} ({} {})", r.skill, r.min_skill));
            continue;
        }
        // A trade's recipes by name; in full only for a goal, a wanted good or one's study. The day
        // shows each one's inputs where it can be made, and a night replayed from one live state
        // with names only planned as well (12 characters, blind judge 6-6, inputs named as often;
        // 15% less night, Nov 2 2026).
        // A path opening one's people has reached stands in full: by name only, the war lance (wanting
        // steel the valley hardly held) went unshod 54 sessions at the Brotherhood's war 16 (craft wake 1696).
        let full = opened || prize || targets.iter().any(|t| t.craft.as_deref() == Some(rid)) || r.outputs.keys().any(|k| wanted.contains(&k)) || r.skill == c.mind.study;
        if !full {
            by_name.entry(r.skill.as_str()).or_default().push(rid);
            continue;
        }
        let master = match r.min_skill {
            0 => String::new(),
            m if m >= 30 => format!(" ; master work, {} {m}", r.skill),
            m => format!(" ; needs {} {m}", r.skill),
        };
        // A treasure shown for its held rare find may wait on a path rank, said here (craft wake 2237).
        let master = master + &content.path_of(&r.skill).filter(|p| r.path_rank > 0 && !opened && world.path_rank(content, &c.faction, p) < r.path_rank)
            .map_or(String::new(), |p| format!(" ; opens at your people's {p} rank {}", r.path_rank));
        // A station another kind of building serves is named where one's people has it, here or at
        // home first: the faith path's confessor's tincture was never made, read as wanting a "chapel"
        // none had raised, while the Pact and the Library each kept wayside altars at home that serve
        // as one (craft wake 2033).
        let st =r.station.as_deref().map_or("anywhere".to_string(), |st| places.iter()
            .find_map(|(pid, p)| p.buildings.iter().find(|b| b.kind != st && b.faction.as_ref() == Some(&c.faction) && content.buildings.get(&b.kind).and_then(|d| d.station.as_deref()) == Some(st))
                .map(|b| format!("{st} (your people's {} {} serves)", content.building_name(&b.kind).replace('_', " "), if **pid == c.place { "here".to_string() } else { format!("at {}", p.name) })))
            .unwrap_or_else(|| st.to_string()));
        let _ = writeln!(s, "- {rid}: {} -> {} ; {st}{master}", content.bag_text(&r.inputs), outp);
    }
    if !by_name.is_empty() {
        let _ = writeln!(s, "Your trades' work (the day shows each one's inputs where you can make it): {}.", by_name.iter().map(|(k, v)| format!("{k}{}: {}", if crate::actions::marked_down(c, k) { " ▼" } else { "" }, v.join(", "))).collect::<Vec<_>>().join("; "));
    }
    if !beyond.is_empty() {
        let _ = writeln!(s, "Master work beyond your hand yet: {}.", beyond.join(", "));
    }
    // Rare finds a master of one's gathering turns up: nobody at woodcutting 68 was told the
    // amberheart and stormwood the great works ask for were in the trees (Nov 17 2026).
    let gathers: BTreeMap<&str, &str> = world.places.values().flat_map(|p| &p.resources).map(|r| (r.def.item.as_str(), r.def.skill.as_str())).collect();
    let finds: Vec<String> = content.items.iter().filter_map(|(k, d)| {
        let f = d.found.as_ref()?;
        let sk = if f.skill.is_empty() { f.with.iter().find_map(|w| gathers.get(w.as_str()).copied())? } else { f.skill.as_str() };
        // The chalice under the pearl beds asks a diving bell carried; the line never said so,
        // and ~110 pearl gathers in 20 sessions turned up none (session 1823).
        let tool = if f.tool.is_empty() { String::new() } else { format!(", a {} carried", content.item_name(&f.tool)) };
        // What it is made into: the one angelica root found in 17 sessions was sold at a market
        // for 35 coins, its finder never told it distils into a poison-turning water (session 1839).
        let made: BTreeSet<String> = content.recipes.values().filter(|r| r.inputs.contains_key(k)).flat_map(|r| r.outputs.keys()).filter(|o| *o != k).map(|o| match content.items.get(o) {
            Some(d) if d.treasure => format!("{} (a treasure, {} renown)", d.name, d.value),
            // A relic's renown too: Aki's swarm-queen sat in Ashford's store unreared (session 2067).
            Some(d) if d.renown > 0 => format!("{} ({} renown)", d.name, d.renown),
            _ => content.item_name(o),
        }).take(2).collect();
        let made = if made.is_empty() { String::new() } else { format!("; makes {}", made.into_iter().collect::<Vec<_>>().join(", ")) };
        // Foraging is no profession's, so its finds were told to nobody, at foraging 40-53 or not.
        (best.iter().any(|b| b.as_str() == sk) || (f.min_skill >= 15 && skill_level(c, sk) >= f.min_skill)).then(|| format!("{} ({sk} {}, gathering {}{tool}{made})", d.name, f.min_skill, f.with.join(" or ")))
    }).collect();
    if !finds.is_empty() {
        let _ = writeln!(s, "Rare finds of your gathering, now and then past the level: {}.", finds.join("; "));
    }
    // Every other skill's recipe names ran to 5.9k characters a night (session 471). One needs
    // only to know the work is there and how to take it up.
    let other: Vec<String> = other.iter().map(|(k, v)| format!("{k} {} ({}{})", v.len(), crate::actions::skill_level(c, k), if crate::actions::marked_down(c, k) { " ▼" } else { "" })).collect();
    let fade = if other.iter().any(|o| o.ends_with("▼)")) || s.contains(" ▼:") { "; ▼ the voice that guides your fate lets it fade: no work or lesson teaches it, and you cannot lift the mark, so do not study it; ask that voice if you want it" } else { "" };
    let _ = writeln!(s, "Other lines of work (recipes; your level{fade}): {}. To learn one, name its skill in \"study\" and its recipes stand here in full from tomorrow night; to make it your trade, change your trades.", other.join(", "));
    s
}

/// The rules that are the same for everyone open the night and go with the system prompt, the
/// only part of a call the Codex service caches: a shared head in the user message was cached in
/// 0 of 8 calls, in the system prompt in 6 of 8 (Oct 29 2026).
pub fn rules(content: &Content) -> String {
    let mut s = String::new();
    let names = |f: fn(&crate::content::ItemDef) -> bool| content.items.values().filter(|d| f(d)).map(|d| d.name.as_str()).collect::<Vec<_>>().join(", ");
    let _ = writeln!(s, "Food: {} feed you; {} quench thirst. People eat and drink automatically from what they carry, and at home from their own home or chest and then their people's stockpile, so a meal need be carried only on the road; raw meat and fish are eaten raw only when starving (hunger 85+). Food spoils: each day 10-20% of every stack of food rots, so store only what will be eaten soon; a cerecloth carried slows your pack's to a quarter, and {} kept in your people's store keep that much of its food each from rotting.", names(|d| d.hunger > 0 && d.kind != "raw_food"), names(|d| d.thirst > 0), content.items.values().filter(|d| d.stores > 0).map(|d| format!("a {} ({})", d.name, d.stores)).collect::<Vec<_>>().join(", "));
    let haul: Vec<String> = content.items.iter().filter(|(_, d)| d.carry > 0).map(|(k, d)| format!("{} [{k}] adds {}", d.name, d.carry)).collect();
    // The day's attack option once carried this; the night plans fights, the day names the target.
    let _ = writeln!(s, "Fights: a bold stance hits more and is hit more; a fallen foe you spare, rob, kill or capture as you choose. Killing one not your enemy makes you a murderer; a captive is bound and led with you, for your people's gaol and a ransom, or any gaol if you worked out a theft of theirs. A training yard or cutpurse's dummy teaches a skill to {}; past it the skill rises only in earnest: a fight, a raid, a theft, a hunt.", actions::DRILL_TOP);
    let _ = writeln!(s, "Sleep when you choose: waking hours tire you (past {}h you work and fight at three quarters, past {}h at half and lose health, at {}h you drop asleep where you stand). An hour asleep rests 3h of it in your own home, 2h under a roof of your people's, in their hideout or at an inn, 1.5h on the bare ground, by night; by day the living sleep shallow and rest half as much, so most sleep at night. Sleepers see nothing, answer no one and are easy to rob. Night runs {}:00-{}:00: the living gather at half pace in the dark, and it hides thieves.", actions::TIRED, actions::SPENT, actions::COLLAPSE, crate::sim::DUSK_HOUR, crate::sim::DAWN_HOUR);
    let _ = writeln!(s, "A pack carries weight {} (stone, ore, iron, mail, casks and the like weigh 2, most goods 1, coins nothing; the best one carried of: {}). What you gather past a full pack goes to your people's store (drawn water excepted). At home your pack, home and chest are one: every deed takes from them as if carried. Coming home you unpack by yourself (gear, coins, cried wares, 3 food and 3 drink stay with you; the rest goes to your home, your people's store or half each, by your share); leaving you take your gear, coins, food and drink, what is ordered of you there and what you name to carry, from your people's store too.", crate::content::PACK, haul.join(", "));
    // The roll of every deed (some 4,000 chars) is gone: night variant no_deeds_roll won at 1880
    // (deeds 46.5% vs 43.6%, failed 6.6% vs 8.0%, with others 29.8% vs 31.1%, 7% shorter, 613
    // nights); the day offers each deed where it can be done and a failure tells its rule.
    // Rumours, seals and masks went unused for a lab session while only the day offered them.
    let _ = writeln!(s, "Deceit: at an inn or a crossroads you may spread a rumour, true or false, about anyone, heard there for two days without its teller: name one [id] and those awake there think worse of them, and they stand 3 lower among those listeners' peoples (credit and spies open by standing), unless a listener's investigation beats your performing by 5 and they think worse of you. A counterfeit seal (cut_false_seal, forgery 0) puts one notice or bird's message under another living person's name. A mummer's mask (sew_mummers_masks, performing 0: a hide and a candle make 2) lets you go 8h under any name and people, your deeds told under it (a master weaver's turncoat's livery, weave_turncoat_livery, also passes the guards and holds of that people and its friends); caught stealing or poisoning, it is torn off. A thief carrying sea-silk calling birds (fold_calling_birds, stealing 10) leaves one after each unseen theft, and word goes round of it under their mask's name, or as the thief of the bird. A smith's branding iron (forge_brand_iron, smithing 10) pressed on someone asleep or senseless marks them a caught thief for a week, guilty or not. Counterfeit crowns (gild_false_crowns at a thieves' den) pay as coins in a buy before real ones; the seller is left holding them. A sharp eye (investigation) sees through each. Others may do the same to you: weigh what you hear.");
    let _ = writeln!(s, "Faith: anyone may found a faith (preach, naming it, its teaching and its gift: what its sermons give believers who hear them for 12h, one of work, sated, vigour, mend or fight; the founding people's player picks its further beliefs as their faith works open slots), take up one preached in the valley, or preach their own where people are awake. All who hear a sermon keep its words a day in mind; its believers there are heartened by its gifts, hold it firmer and give the preacher an offering (a flock is moved once a day: a second sermon of its faith that day moves only those of another faith or none), while others' faith is worn by it (the preacher's devotion against their wits and trust). One keeps a faith while one's conviction holds; worn below {:.0} by other faiths' sermons, or by days without hearing one's own, one may leave it or take up another. A sermon in a church may win over those of no faith or in doubt; a believer of the church's people may consecrate it to their faith with an offering, and then only its sermons win souls there and its offering box feeds the hungry who hear them. Words that win a soul, or its elder's (its believer of most devotion), enter the faith's canon, which all its believers read at night; what befalls its believers becomes its legends, a priest caught a thief among them, which shakes the faith of believers who see it. One whom most of a faith's believers trust above its elder may found a branch of it, and they follow. A church also gives sanctuary: none may seize one sheltering in it, guards and holds pass them by, and whoever attacks them breaks the peace before everyone there. A faith is held across peoples, and its teaching binds only those who keep it.", crate::state::DOUBT);
    s
}

/// A night plan sets its meetings by the hour ("At 10:00, explore the eastern arc with Ilyra"),
/// and the day waited for it: waits for someone or an agreed hour rose from 77 to 361 in ten
/// sessions (1090-1099), the Library resting up to a day and a half before a search.
fn plan_hour(world: &World, plan: &str) -> String {
    let b = plan.as_bytes();
    let Some(h) = (0..b.len().saturating_sub(4)).find_map(|i| {
        let d = |j: usize| b[j].is_ascii_digit();
        (d(i) && d(i + 1) && b[i + 2] == b':' && d(i + 3) && (i == 0 || !d(i - 1))).then(|| plan[i..i + 2].parse::<u64>().ok()).flatten()
    }) else { return String::new() };
    let now = hour_of(world.tick);
    let off = (h + 24 - now) % 24;
    if (2..=12).contains(&off) { format!(" (it is {now:02}:00, {off}h before {h:02}:00: work meanwhile at what else wants doing, and be at the meeting place by then)") } else { String::new() }
}

/// Where one's own folk (and spouse) named in one's plan, goals or schemes are, when not here.
/// Ilyra walked between the Athenaeum and Wolf Gully 12 times in session 1209 to "join Seraphine",
/// her wife, who had left for the Kings' Barrow: the day never said where Seraphine was.
fn named_away(world: &World, c: &Character) -> String {
    let mut text = c.mind.plan.clone();
    for g in &c.mind.goals {
        text = text + " " + &g.text;
    }
    for t in &c.mind.threads {
        text = text + " " + &t.next;
    }
    let words: std::collections::HashSet<&str> = text.split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.len() >= 3).collect();
    let mut away: Vec<String> = world.characters.values()
        .filter(|o| o.alive && o.id != c.id && (o.faction == c.faction || o.id == c.spouse))
        .filter(|o| o.name.split_whitespace().next().is_some_and(|w| words.contains(w)))
        .filter_map(|o| match o.activity.as_ref().filter(|_| actions::travelling(o)).map(|a| &a.action) {
            Some(actions::Action::Move { to, .. }) => Some(format!("{} is on the road from {} to {}", o.name, world.place_name(&o.place), world.place_name(to))),
            _ if o.place != c.place => Some(format!("{} is at {}", o.name, world.place_name(&o.place))),
            _ => None,
        }).collect();
    away.sort();
    away.truncate(3);
    if away.is_empty() { String::new() } else { format!("Not here, of those your plan names: {}.\n", away.join("; ")) }
}

/// One's meetings: where, who of the others has come, and the company one keeps.
pub fn meetings(world: &World, c: &Character) -> String {
    let mut s = String::new();
    for m in world.meetings.iter().filter(|m| m.members.contains(&c.id)) {
        let others: Vec<&String> = m.members.iter().filter(|x| **x != c.id && world.characters.get(*x).is_some_and(|o| o.alive)).collect();
        let names: Vec<String> = others.iter().map(|x| world.true_name(x)).collect();
        let how = if c.place == m.place {
            let (there, not): (Vec<&String>, Vec<&String>) = others.iter().partition(|x| world.characters[**x].place == m.place);
            let name = |v: &[&String]| v.iter().map(|x| world.true_name(x)).collect::<Vec<_>>().join(", ");
            let who = match (there.is_empty(), not.is_empty()) {
                (_, true) => format!("you are there, and so {} {}", if there.len() > 1 { "are" } else { "is" }, name(&there)),
                (true, false) => "you are there, the others not yet".into(),
                (false, false) => format!("you are there with {}, {} not yet", name(&there), name(&not)),
            };
            format!("{who}: wait here and work meanwhile (gather, craft, train, trade), until {} at most", clock(m.at + GATHER_HOURS))
        } else {
            "go there now".into()
        };
        let after = if m.then.is_empty() { format!("the rest go with {} for {}h", world.true_name(&m.members[0]), m.gather) } else { format!("all set off together for {}, {} leading", world.place_name(&m.then), world.true_name(&m.members[0])) };
        let whose = if m.agreed { "You are to meet" } else { "Your voice gathers you with" };
        let _ = writeln!(s, "{whose} {} at {} (#{}): {}; once all have come, {after}; {how}.", names.join(", "), world.place_name(&m.place), m.id, m.what);
    }
    if c.held > world.tick && !c.follows.is_empty() && !world.meetings.iter().any(|m| m.members.contains(&c.id)) {
        let _ = writeln!(s, "You are in {}'s company until {}: when they set off you go too; work beside them meanwhile.", world.true_name(&c.follows), clock(c.held));
    }
    s
}

/// One's oaths and threads: at night all of them; by day (`here`) only oaths with someone here.
/// Corvin and Seraphine bargained their shares anew for 50 nights, each keeping their own
/// version, and a scheme with no one named drifted to a new victim every few days (sessions 467-481).
pub fn bonds(world: &World, c: &Character, here: Option<&str>) -> String {
    let mut s = String::new();
    // The dead drop out of oaths at the next night; a masked one at hand is not known to be there.
    let near = |w: &String| world.characters.get(w).is_some_and(|o| o.alive && here.is_none_or(|pid| o.place == pid && world.masked(c, o).is_none()));
    let days = |t: u64| match world.tick.saturating_sub(t) / 24 { 0 => "today".to_string(), 1 => "a day ago".to_string(), n => format!("{n} days ago") };
    for p in world.oaths.iter().filter(|p| p.members.contains(&c.id) && p.members.iter().any(|m| m != &c.id && near(m))) {
        let others: Vec<String> = p.members.iter().filter(|m| **m != c.id && near(m)).map(|m| format!("{} [{m}]", world.true_name(m))).collect();
        let kept = if p.kept { ", kept: you may let it go with honour".to_string() } else { format!(", {} days until kept; forsaken before, it is broken", (p.since + OATH_KEPT).saturating_sub(world.tick).div_ceil(24)) };
        let _ = writeln!(s, "Your oath #{} \"{}\" with {} (sworn {}{kept}): {}", p.id, p.name, others.join(", "), days(p.since), if here.is_some() { clip(&p.terms, 120) } else { p.terms.clone() });
    }
    // Schemes only at night: the day's plan carries their next step. The no_schemes variant,
    // without them by day, dealt with others 41.1% vs 36.0% at 6% shorter (3,097 decisions, session 1368).
    for t in c.mind.threads.iter().filter(|_| here.is_none()) {
        let with: Vec<String> = t.with.iter().filter(|w| near(w)).map(|w| format!("{} [{w}]", world.true_name(w))).collect();
        let _ = writeln!(s, "Your scheme with {} (begun {}): {}; next: {}", if with.is_empty() { "no one".into() } else { with.join(", ") }, days(t.since), t.aim.trim_end_matches('.'), t.next);
    }
    s
}

/// What a spyglass shows by day: who comes this way. Who stands where within its reach is the
/// night's and the site's to know (variant evens_together won without it, session 1446).
fn glass_line(world: &World, content: &Content, c: &Character) -> String {
    let reach = actions::sight(content, c);
    if reach == 0 {
        return String::new();
    }
    let mut coming = vec![];
    for (o, _) in actions::in_sight(world, content, c) {
        if matches!(o.activity.as_ref().map(|a| &a.action), Some(actions::Action::Move { to, .. }) if *to == c.place) {
            coming.push(format!("{} ({}) from {}", world.char_name(&o.id), world.factions.get(&o.faction).map_or("no people", |f| f.name.as_str()), world.place_name(&o.place)));
        }
    }
    let far = world.distances(&c.place, &c.id);
    for m in world.creatures.iter().filter(|m| m.faction.as_deref() != Some(c.faction.as_str()) && m.place != c.place && m.heading.as_deref() == Some(c.place.as_str())) {
        if far.get(&m.place).is_some_and(|h| *h <= reach) {
            coming.push(content.wild.get(&m.kind).map_or_else(|| format!("{} of {}", m.kind.replace('_', " "), m.faction.as_deref().map_or("none", |f| world.factions.get(f).map_or(f, |x| x.name.as_str()))), |d| d.name.clone()));
        }
    }
    if coming.is_empty() {
        return String::new();
    }
    format!("Your spyglass sees coming this way (within {reach}h): {}.\n", coming.join(", "))
}

/// How a fight with an enemy one's goals or plan name would go, alone and with the living here at war
/// with them. Ted and Raivo planned to kill Nagash with five more at the Crossroads for days and
/// never set off, each seeing only "blades nagash 52" at night (session 682); together they win ~90%.
fn foe_odds(world: &World, content: &Content, c: &Character) -> String {
    let picked = actions::named_foes(world, content, c);
    let mut s = String::new();
    for o in picked {
        let band: Vec<&Character> = world.characters.values().filter(|x| x.alive && x.id != c.id && x.id != o.id && x.place == c.place && x.gaoled <= world.tick && world.is_hostile(&x.faction, &o.faction) && !world.is_hostile(&x.faction, &c.faction)).collect();
        let fight = |with: &[&Character], home: bool| {
            let mut fs: Vec<crate::combat::Fighter> = std::iter::once(c).chain(with.iter().copied()).map(|x| crate::combat::person(x, content, 0, "steady", "")).collect();
            fs.push(crate::combat::person(o, content, 1, "steady", ""));
            if home {
                fs.extend(world.factions.get(&o.faction).map_or(vec![], |f| crate::combat::guards(world, content, &o.faction, &f.home, 1)));
            }
            crate::combat::percent(crate::combat::chance(&fs))
        };
        let with = if band.is_empty() { String::new() } else {
            let names: Vec<&str> = band.iter().map(|x| x.id.as_str()).collect();
            let home = world.factions.get(&o.faction).filter(|f| !crate::combat::guards(world, content, &o.faction, &f.home, 1).is_empty()).map_or(String::new(), |f| format!(", at {} beside their guards {}", world.place_name(&f.home), fight(&band, true)));
            format!("; with {} (here, at war with them) {}{home}", names.join(", "), fight(&band, false))
        };
        let _ = writeln!(s, "A fight with {} [{}]: you alone win {}{with}.", o.name, o.id, fight(&[], false));
    }
    s
}

/// One's band: for its leader who is with them, who is coming, and how a fight with the foe where
/// they stand would go with all of them; for a member whom they follow. At night, the bands one may join.
fn band_line(world: &World, content: &Content, c: &Character, night: bool) -> String {
    let mut s = String::new();
    let fed = if world.factions.get(&c.faction).is_some_and(|f| f.home == c.place) { " Setting off from home, each of you takes food and drink for the road from home and store by themselves." } else { "" };
    match world.band_of(&c.id) {
        Some(b) if b.leader == c.id && world.factions.contains_key(&b.target) => {
            // A store does not walk: say who is with one and how far it is; the raid line tells its defense.
            let home = world.foe_place(&b.target);
            let with: Vec<&str> = b.members.iter().filter(|m| world.characters[*m].place == c.place && !actions::travelling(&world.characters[*m])).map(|m| m.as_str()).collect();
            let road = world.route(&c.place, &home, &c.id).map_or(String::new(), |r| format!(", {}h from here", r.0));
            let state = if world.tick < b.march { format!("gathered, they go where you set off until {}", clock(b.march)) } else if b.rally { "rallied, coming to you".to_string() } else { "rally to call them to you".to_string() };
            // Nick led a gathered band of four against the Stair, told only "raid it", and his day kept
            // to a Barrow walk while the night's raid line counted others (w1, session 1295): the band's
            // own odds, as last spied by one of it, and what a won raid pays each.
            let band: Vec<&Character> = std::iter::once(c).chain(b.members.iter().map(|m| &world.characters[m])).collect();
            let all: i32 = band.iter().map(|x| actions::strength(x, content)).sum();
            // Bob led a band of one against the Stair by an old report of his own (Day 5106, 910: "0 times
            // in 100") while his people at home held Nick's fresher one (694) by which Jack, Jaquki and Pete
            // with him won on any roll; Mikey disbanded his of two, "we can't beat the Stair" (session 1307):
            // the freshest report of the band or of one's people at home, and who of them would turn it.
            let ours = world.factions.get(&c.faction).map(|f| f.home.clone()).unwrap_or_default();
            let kin: Vec<&Character> = world.characters.values().filter(|x| x.alive && x.faction == c.faction && x.id != c.id && !b.members.contains(&x.id)).collect();
            let spied = band.iter().copied().chain(kin.iter().copied().filter(|x| x.place == ours && !actions::travelling(x))).flat_map(|x| &x.intel).filter(|i| i.about == b.target).filter_map(|i| Some((i.tick, i.guard.as_ref()?))).max_by_key(|x| x.0);
            let odds = spied.map_or(" Its defense none of you has spied.".to_string(), |(t, g)| {
                let carried = if actions::ladder(c, content).is_some() { 2 } else { 0 } + if actions::firepot(c, content).is_some() { 1 } else { 0 };
                let (now, geared) = (actions::raid_chance(all, g.defense - carried * g.walls), actions::raid_chance(all, g.defense - 3 * g.walls));
                // Nick's band of three read "11 with a ladder and a firepot in your own pack" at Bloodbriar,
                // its store holding 20 ladders and 70 firepots, and he cancelled the rally (session 1310):
                // name what the store at hand holds, by id, to carry.
                let store = world.factions.get(&c.faction).filter(|f| f.home == c.place).map_or(vec![], |f| {
                    let first = |need: bool, pred: fn(&crate::content::ItemDef) -> bool| f.stockpile.iter().filter(|(k, n)| need && **n > 0 && content.items.get(*k).is_some_and(pred)).map(|(k, _)| k.clone()).next();
                    [first(actions::ladder(c, content).is_none(), |d| d.scales), first(actions::firepot(c, content).is_none(), |d| d.burns)].into_iter().flatten().collect()
                });
                let take = if store.is_empty() { String::new() } else { format!("; your store here holds {}: take one each", store.join(", ")) };
                let gear = if geared > now { format!(" ({geared} with a ladder and a firepot in your own pack: only the leader's count{take})") } else { String::new() };
                let mut more: Vec<(i32, &Character)> = kin.iter().map(|x| (actions::strength(x, content), *x)).collect();
                more.sort_by_key(|k| std::cmp::Reverse(k.0));
                let more: Vec<(i32, &Character)> = more.into_iter().take(4usize.saturating_sub(band.len())).collect();
                let with = all + more.iter().map(|k| k.0).sum::<i32>();
                let fuller = actions::raid_chance(with, g.defense - carried * g.walls);
                let ask = if more.is_empty() || fuller <= now { String::new() } else { format!("; joined by {} of your people, about {with}: {fuller} times in 100 (ask them in talk)", more.iter().map(|k| k.1.id.as_str()).collect::<Vec<_>>().join(", ")) };
                format!(" As spied Day {} (defense {}), the {} of you ({all}) win it {now} times in 100{gear}{ask}; won, it costs each about {} health, lost {}.", day_of(t), g.defense, band.len(), actions::raid_toll(all, g.defense, g.walls, band.len(), true), actions::raid_toll(all, g.defense, g.walls, band.len(), false))
            });
            let prize = world.factions[&b.target].treasury * actions::RAID_TAKE / 100;
            let prize = if prize < 50 { String::new() } else { format!(" A won raid takes about {prize} coins of their treasury, shared among the raiders.") };
            let _ = writeln!(s, "You lead band #{} against {} at {}{road}: with you {}; {} members in all, {state}.{odds}{prize} Raid it with them beside you: your people there raid as one. You alone decide.{fed}", b.id, world.foe_name(&b.target), world.place_name(&home), if with.is_empty() { "none yet".to_string() } else { with.join(", ") }, b.members.len());
        }
        Some(b) if b.leader == c.id && world.characters.get(&b.target).is_some_and(crate::wyrm::is) => {
            // Roadman bore the whole chart into the lair alone (24 of 3000) while nine of his people
            // carried the bane (session 1542): who of the band bears it, and how they come in.
            let w = &world.characters[&b.target];
            let bane = world.wyrm.bane.clone().unwrap_or_default();
            let bears: Vec<&str> = std::iter::once(&c.id).chain(&b.members).filter(|m| world.characters[*m].inventory.get(&bane).is_some_and(|n| *n > 0)).map(String::as_str).collect();
            let with: Vec<&str> = b.members.iter().filter(|m| world.characters[*m].place == c.place && !actions::travelling(&world.characters[*m])).map(String::as_str).collect();
            let state = if world.tick < b.march { format!("gathered, they go where you set off until {}", clock(b.march)) } else if b.rally { "rallied, coming to you".to_string() } else { "rally to call them to you".to_string() };
            let chart = if crate::wyrm::knows_lair(world, &c.id) { "you know the lair's way, so its door opens to you and the band gathered with you" } else { "only one carrying the whole chart, or who has stood in the lair before, opens the lair's door, to them and their company: carry it yourself, or bring its bearer into the band" };
            let bane = if bane.is_empty() { "what wounds it is carved in its lair".to_string() } else { format!("only {bane} wounds it: of you {} bear it", if bears.is_empty() { "none".to_string() } else { bears.join(", ") }) };
            let _ = writeln!(s, "You lead band #{} against {} [{}], now at {}: with you {}; {} members in all, {state}; {chart}. In its lair, assail it and all of you there who bear the bane strike together; {bane}. It has borne {:.0} of {:.0}.{fed}", b.id, w.name, w.id, world.place_name(&w.place), if with.is_empty() { "none yet".to_string() } else { with.join(", ") }, b.members.len(), world.wyrm.wounds, crate::wyrm::LIFE);
        }
        Some(b) if b.leader == c.id && world.foe_beast(&b.target).is_some() => {
            let m = world.foe_beast(&b.target).unwrap();
            let name = content.wild.get(&m.kind).map_or(m.kind.as_str(), |d| d.name.as_str());
            let band: Vec<&Character> = std::iter::once(&b.leader).chain(&b.members).map(|x| &world.characters[x]).collect();
            let with: Vec<&str> = b.members.iter().filter(|x| world.characters[*x].place == c.place && !actions::travelling(&world.characters[*x])).map(String::as_str).collect();
            let state = if world.tick < b.march { format!("gathered, they go where you set off until {}; while all of you would win 50 in 100, the band goes to it and falls on it by itself", clock(b.march)) } else if b.rally { "rallied, coming to you".to_string() } else { "rally to call them to you".to_string() };
            let road = world.route(&c.place, &m.place, &c.id).map_or(String::new(), |r| format!(", {}h from here", r.0));
            let _ = writeln!(s, "You lead band #{} against the {name} [{}] at {}{road}: with you {}; {} members in all, {state}. All of you against it win {}; its {} coins go alike to all of you who stand at its fall.{fed}", b.id, b.target, world.place_name(&m.place), if with.is_empty() { "none yet".to_string() } else { with.join(", ") }, b.members.len(), actions::beast_odds(world, content, &band, m), m.carrying.get(crate::state::COINS).copied().unwrap_or(0));
        }
        Some(b) if b.leader == c.id => {
            let foe = &world.characters[&b.target];
            let (here, away): (Vec<&String>, Vec<&String>) = b.members.iter().partition(|m| world.characters[*m].place == c.place && !actions::travelling(&world.characters[*m]));
            let coming: Vec<String> = away.iter().map(|m| { let x = &world.characters[*m]; if actions::travelling(x) { format!("{m} on the road") } else if x.asleep { format!("{m} asleep at {}", world.place_name(&x.place)) } else { format!("{m} at {}", world.place_name(&x.place)) } }).collect();
            let odds = |more: &[&Character]| crate::combat::percent(actions::hunt_odds(world, content, b, more));
            let p = odds(&[]);
            // Jaquki raised a band against Rufus, saw only "win about 35%" with no one in it, and
            // remembered "nobody joined me, not a reason to march alone" (session 1283), though
            // eleven of the Pact stood beside him: say what they would make of it.
            let idle: Vec<&Character> = world.characters.values().filter(|x| x.alive && x.id != c.id && x.place == c.place && x.gaoled <= world.tick && !actions::travelling(x) && !b.members.contains(&x.id) && world.is_hostile(&x.faction, &foe.faction) && !world.is_hostile(&x.faction, &c.faction)).collect();
            let p = if idle.is_empty() { p } else { format!("{p}; with the {} here at war with them who are not in it yet, {} (ask them to join)", idle.len(), odds(&idle)) };
            let with = if here.is_empty() { "none of them with you yet".to_string() } else { format!("with you {}", here.iter().map(|m| m.as_str()).collect::<Vec<_>>().join(", ")) };
            let rest = if coming.is_empty() { String::new() } else { format!("; {}{}", coming.join(", "), if b.rally { " (rallied, coming)" } else { " (rally to call them)" }) };
            let rest = if b.rally && !b.at.is_empty() && b.at != c.place { format!("{rest}; you rallied them to {}: they gather when you are there too", world.place_name(&b.at)) } else { rest };
            // Raivo spent his gathered day forging, blessing water and sleeping (lab band): say how
            // far the foe is and when the march ends.
            let march = if world.tick < b.march {
                let road = world.route(&c.place, &foe.place, &c.id).map_or(String::new(), |r| format!(", {}h from here", r.0));
                format!(" Gathered, they go where you set off until {} ({}h left); {} is at {}{road}. While you would win 50 in 100 there, the band goes after them by itself and falls on them where it finds them.", clock(b.march), b.march - world.tick, foe.name, world.place_name(&foe.place))
            } else {
                " Rallied and gathered, the band goes after them by itself while it would win 50 in 100 where they stand, and falls on them.".to_string()
            };
            let now = match actions::bound_for(foe) {
                Some((to, at)) => format!("on the road to {}, there at {}", world.place_name(to), clock(at)),
                None => format!("now at {}", world.place_name(&foe.place)),
            };
            let _ = writeln!(s, "You lead band #{} against {} [{}], {now}: {with}{rest}. All of you against them there win {p}. You alone decide.{march}{fed}", b.id, foe.name, foe.id);
        }
        Some(b) => {
            let _ = writeln!(s, "You are in {}'s band #{} against {}: when they rally it you go where they called it, and gathered you go where they go for a day and stand with them in a fight.", world.char_name(&b.leader), b.id, world.foe_name(&b.target));
        }
        None if night => {
            let open: Vec<String> = world.bands.iter().filter(|b| b.target != c.id && !world.is_hostile(&world.characters[&b.leader].faction, &c.faction) && actions::band_foe(world, &b.target, &c.faction)).map(|b| format!("#{} {}'s against {} ({} strong)", b.id, world.char_name(&b.leader), world.foe_name(&b.target), b.members.len() + 1)).collect();
            if !open.is_empty() {
                let _ = writeln!(s, "Bands against your enemies you may join by day, wherever you are: {}.", open.join(", "));
            }
            // No night named the Carrion Drake's nest of 17,819 coins 3h from Bloodbriar (session 1676).
            let lords: Vec<String> = actions::hoarders_near(world, c).into_iter().map(|(m, h)| format!("the {} [creature:{}] at {} ({h}h), {}", content.wild.get(&m.kind).map_or(m.kind.as_str(), |d| d.name.as_str()), m.id, world.place_name(&m.place), actions::bag_text_coins(content, &m.carrying))).collect();
            if !lords.is_empty() {
                let _ = writeln!(s, "Beasts keeping hoards in their nests near you: {}. Too strong for one or two; by day raise a band against one (any people may join), rally it, and the gathered band falls on it together; its coins go alike to all who stand at its fall.", lords.join("; "));
            }
        }
        None => {}
    }
    s
}

/// Whom one goes with, and who goes with one.
fn company_line(world: &World, c: &Character) -> String {
    let mut s = String::new();
    if world.band_of(&c.id).is_some() {
        return s;
    }
    if let Some(o) = world.characters.get(&c.follows).filter(|o| o.alive) {
        let at = if o.place == c.place { String::new() } else { format!(", now at {} without you", world.place_name(&o.place)) };
        let _ = writeln!(s, "You go with {} [{}] as their company: you set off when they do and stand with them in a fight{at}; setting off alone parts you.", o.name, o.id);
    }
    let mine: Vec<&str> = world.characters.values().filter(|o| o.alive && o.follows == c.id).map(|o| o.id.as_str()).collect();
    if !mine.is_empty() {
        let _ = writeln!(s, "Your company: {} go with you; where you set off they come, and they stand with you in a fight.", mine.join(", "));
    }
    s
}

/// Blood one holds, and blood one owes, with how each ends.
fn blood_lines(world: &World, c: &Character) -> String {
    let mut s = String::new();
    let fades = |g: &crate::state::Grudge| day_of(g.tick + crate::state::BLOOD_DAYS * 24);
    let mut held = vec![];
    for g in &c.grudges {
        let v = if g.victim == c.id { "you".to_string() } else { world.true_name(&g.victim) };
        if g.unknown {
            let trail = world.clues.iter().find(|k| k.poison && k.thief == g.against && k.place == g.place).map_or("the trail is cold".to_string(), |k| format!("a tracing glass at {} reads the dregs until Day {} (investigate)", world.place_name(&k.place), day_of(k.until())));
            held.push(format!("someone unknown poisoned {v} at {} (Day {}): {trail}", world.place_name(&g.place), day_of(g.tick)));
        } else {
            held.push(format!("{} [{}] killed {v} (Day {}, fades Day {})", world.true_name(&g.against), g.against, day_of(g.tick), fades(g)));
        }
    }
    if !held.is_empty() {
        // Shown as a fact, blood went unanswered: Ilyra, a day after Rufus slew Corvin of her people,
        // planned a ruin walk three nights of three (gpt-6-luna on w1, Nov 3 2026).
        let fresh = c.grudges.iter().any(|g| !g.unknown && world.tick < g.tick + 3 * 24);
        let answer = if fresh { " Fresh blood wants an answer: make tomorrow's plan go after it (strike them, demand the price face to face, raid their people's store in feud, set a bounty) or forgive it tonight." } else { "" };
        // The Pact voted war down four times for Bob while Corvin sat at the Brotherhood's home (w1, session 1764).
        let feuds: Vec<String> = world.factions.keys().filter_map(|f| actions::feud(world, c, f).and_then(|g| match g { actions::Feud::Blood(g) => Some(g), _ => None }).map(|g| format!("{}'s store for {}{}", world.people_name(f), world.true_name(&g.victim), if g.taken > 0 { format!(" ({} of it taken)", g.taken) } else { String::new() }))).collect();
        let feud = if feuds.is_empty() { String::new() } else { format!("; until their people pay the wergild ({} from its treasury), you may raid {} in feud, no war needed",crate::state::BLOOD_PRICE, feuds.join(", ")) };
        let _ = writeln!(s, "Blood you hold: {}. It ends when they die by any hand (vengeance, not murder), pay you a blood price of {} coins, or you forgive them (add \"forgive\": [\"<id>\"] to your reply){feud}.{answer}", held.join("; "), crate::state::BLOOD_PRICE);
    }
    let mut owed: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for o in world.characters.values().filter(|o| o.alive) {
        for g in o.grudges.iter().filter(|g| g.against == c.id && !g.unknown) {
            owed.entry(g.victim.as_str()).or_default().push(o.name.clone());
        }
    }
    if !owed.is_empty() {
        let list: Vec<String> = owed.iter().map(|(v, who)| format!("for {} to {}{}", world.true_name(v), who.iter().take(3).cloned().collect::<Vec<_>>().join(", "), if who.len() > 3 { format!(" and {} more", who.len() - 3) } else { String::new() })).collect();
        let _ = writeln!(s, "Blood you owe: {}. They may take it from you; {} coins given to any one of them settles a death.", list.join("; "), crate::state::BLOOD_PRICE);
    }
    // Blood another people holds against one of one's own, its wergild not before the council now.
    let asked = |by: &str, v: &str| world.factions.get(&c.faction).is_some_and(|f| f.proposals.iter().any(|p| matches!(&p.motion, crate::state::Motion::Wergild { killer: b, victim, .. } if b == by && victim == v)));
    let feuds: Vec<String> = world.factions.keys().filter(|a| **a != c.faction).flat_map(|a| actions::blood_between(world, a, &c.faction).into_iter().map(move |x| (a, x)))
        .filter(|(_, (by, v))| *by != c.id && !asked(by, v)).take(2).map(|(a, (by, v))| format!("{} hold {} for {}", world.people_name(a), world.true_name(&by), world.true_name(&v))).collect();
    if !feuds.is_empty() && !c.faction.is_empty() {
        let _ = writeln!(s, "Blood on your people: {}; unless your council pays the wergild ({} coins), they may raid your store for it.", feuds.join("; "), crate::state::BLOOD_PRICE);
    }
    s
}

/// The form of the night's answer, the same for all, in the head: only fields of one's own stand at the end.
const NIGHT_REPLY: &str = "Reply each night with only JSON in this form:
{
  \"memories\": [\"1-4 short first-person memories worth keeping from today\"],
  \"relations\": {\"<character id>\": {\"trust\": -5..5, \"feeling\": \"one or two words\", \"note\": \"why\"}} (only those today changed; the rest stay as they are),
  \"story\": \"your story so far, under 700 characters: who you are becoming and what still matters from your past (promises, debts, grudges, secrets, what the whispers asked of you, turning points); fold in what is worth keeping from the fading memories; debts, orders and oaths are shown true each night, so keep no sums here (replaces the old story)\",
  \"threads\": [{\"with\": [\"<character id>\"], \"aim\": \"a scheme, alliance, rivalry or promise you carry over many days, and how it should end\", \"next\": \"the next step and when\"}] (up to 3; replaces the old list; keep one going until it ends; leave out to keep them as they are),
  \"forsake\": [<oath id fulfilled, or that you break or leave>] (optional; you keep at most 3),
  \"knowledge\": [\"facts learnt today that you believe and this view does not show (stores, packs, sites, orders, debts and the caravan are shown true each night; do not keep them here); added to what you know, which keeps the newest 8\"],
  \"unlearn\": [<number of a Known fact that is no longer true or no longer matters>] (optional),
  \"lessons\": [\"up to 4 lessons from experience, e.g. what failed and why (replaces the old list; leave out to keep it)\"],
  \"goals\": [{\"text\": \"a goal in your own words\", \"targets\": [{\"build\": \"<building id>\"}, {\"craft\": \"<recipe id>\"}, {\"have\": {\"<item id>\": <n>}}]}],
  \"professions\": [\"your two trades\"],
  \"study\": \"optional: one skill whose recipes you want to see in full from tomorrow night, to learn a new line of work (empty to stop)\",
  \"plan\": \"your concrete steps after you wake, in order, under 400 characters; you wake rested, so begin with the first deed, not sleep or rest\",
  \"invent\": \"optional: something the valley lacks that you wish existed (a tool, good, craft, building, beast, rite or way of doing things), in a sentence or two: what it does, for you and for others, and what it would take; a master's work is welcome (not a message, order or plan: those go in talk, notices and deeds); the makers may add it\",
  \"look\": [\"optional: up to two things you do not know how to do or come by (a building, a craft, a rule, e.g. room for more guards), looked up in the valley's lore and shown to you tomorrow night; leave out when you know\"],
  \"aside\": \"optional, out of character: anything you, the model playing this role, want to say to the people who run the game, e.g. if something here feels wrong to play; read by them alone, never by anyone in the world\"
}
Keep 1-3 goals; long-term goals may last many days. Targets must use ids from the lists in your view. Write threads and lessons only when today changed them: what you leave out is kept.
";

/// Ends the night's head: what all of one people see alike, sent with the system prompt (see `rules`).
pub const HEAD_END: &str = "\n== YOUR NIGHT ==\n";

/// Named works another people's folk sell that would beat one's own piece, as one knows them (a stall
/// seen, wares cried beside one), the two best: 124 named works were made in w1 sessions 1719-1727
/// and none passed to another people; buyers never heard of them (trial, Nov 20 2026).
/// Ships at markets one has seen, faster than one sails now and within one's skill: two galleys and
/// three cogs lay unbought at Spice Isle while the League went by skiff and Velori saved for a cog
/// she meant to build (session 1855).
fn ships_for_sale(world: &World, content: &Content, c: &Character) -> String {
    let pace = world.sail_pace(&c.id);
    let mut best: BTreeMap<&str, (u32, &str)> = BTreeMap::new();
    for (pid, m) in world.markets.iter().filter(|(p, _)| **p == c.place || c.seen.contains_key(*p)) {
        for k in m.stock.iter().filter(|(_, n)| **n > 0).map(|(k, _)| k.as_str()) {
            let Some((p, h, sk)) = world.ships.get(k) else { continue };
            let ask = crate::economy::asks(world, content, pid, k);
            if *p > pace && actions::skill_level(c, sk) >= *h && best.get(k).is_none_or(|(a, _)| ask < *a) {
                best.insert(k, (ask, pid));
            }
        }
    }
    if best.is_empty() {
        return String::new();
    }
    let mut best: Vec<_> = best.into_iter().collect();
    best.sort_by(|a, b| world.ships[b.0].0.total_cmp(&world.ships[a.0].0));
    // Each ship's use (lanes, exploring, wagons) ran 150 characters a ship: its pace is what tells them apart.
    let list: Vec<String> = best.iter().take(2).map(|(k, (ask, pid))| format!("{} (x{}) at {} market, {ask}c", content.item_name(k), world.ships[*k].0, world.place_name(pid))).collect();
    format!("Ships for sale, faster than you sail now (x{pace}): {}; one in your people's store sails their wagons at its pace too.\n", list.join("; "))
}

fn named_for_sale(world: &World, content: &Content, c: &Character) -> String {
    let theirs = |o: &str| world.characters.get(o).filter(|x| x.faction != c.faction);
    let mut offers: Vec<(&str, &str, &str, u32, u64)> = vec![];
    for (pid, seen) in &c.seen {
        for (o, st) in &seen.stalls {
            if theirs(o).is_some() {
                offers.extend(st.goods.iter().filter(|(k, n)| **n > 0 && k.contains('@')).map(|(k, _)| (o.as_str(), k.as_str(), pid.as_str(), st.prices.get(k).copied().unwrap_or(0), seen.tick)));
            }
        }
    }
    for x in world.characters.values().filter(|x| x.place == c.place && x.id != c.id && theirs(&x.id).is_some()) {
        offers.extend(x.wares.iter().filter(|(k, _)| k.contains('@') && x.inventory.get(*k).is_some_and(|n| *n > 0)).map(|(k, p)| (x.id.as_str(), k.as_str(), c.place.as_str(), *p, world.tick)));
    }
    let mut lines: Vec<(f32, String)> = offers.into_iter().filter_map(|(o, k, pid, price, tick)| {
        let d = content.items.get(k)?;
        let (gain, what) = if d.power > 0 && actions::betters(c, content, k) {
            let mut t = c.clone();
            bag_add(&mut t.inventory, k, 1);
            let then = actions::gear(&t, content);
            let old = actions::gear(c, content).into_iter().find(|g| !then.contains(g)).map_or(0, |g| actions::gear_score(&content.items[g.0]));
            let new = actions::gear_score(d);
            (new as f32 / old.max(1) as f32, format!("strength {}, yours {}", (new + 5) / 10, (old + 5) / 10))
        } else {
            let s = d.skills.iter().filter(|s| c.profession_skills.contains(*s) && actions::skill_level(c, s) >= d.handles).max_by(|a, b| actions::tool_mult(c, content, a).total_cmp(&actions::tool_mult(c, content, b)))?;
            let now = actions::tool_mult(c, content, s);
            (d.work / now, format!("{s} x{:.1}, yours x{now:.1}", d.work))
        };
        let o = &world.characters[o];
        let people = world.factions.get(&o.faction).map_or(String::new(), |f| format!(" ({})", f.name));
        let ago = world.tick.saturating_sub(tick) / 24;
        let ago = if ago > 0 { format!(", seen {ago}d ago") } else { String::new() };
        let name = d.name.strip_prefix(&format!("{}'s ", o.name)).map_or(d.name.clone(), |n| format!("their {n}"));
        Some((gain, format!("{}{people} sells {name} [{k}] ({what}) at {} for {price}c{ago}", o.name, world.place_name(pid))))
    }).filter(|x| x.0 > 1.0).collect();
    if lines.is_empty() {
        return String::new();
    }
    lines.sort_by(|a, b| b.0.total_cmp(&a.0));
    let lines: Vec<String> = lines.into_iter().take(2).map(|x| x.1).collect();
    format!("A master's hand beats yours: {}.\n", lines.join("; "))
}

pub fn night_prompt(world: &World, content: &Content, c: &Character, morning: bool) -> String {
    if crate::wyrm::is(c) {
        return crate::wyrm::night_prompt(world, content, c);
    }
    let mut s = format!("== HOW THE WORLD WORKS ==\n{}\n== YOUR ANSWER ==\n{NIGHT_REPLY}\n{}{HEAD_END}", rules(content), people_creed(world, content, c, false));
    if morning {
        let _ = writeln!(s, "It is early morning ({}), before your day begins. You are {} [{}], thinking over your life and making a plan.", clock(world.tick), c.name, c.id);
    } else {
        let _ = writeln!(s, "It is {}. You are {} [{}], lying down to sleep {} at {}.", clock(world.tick), c.name, c.id, actions::bed(world, content, c).1, world.place_name(&c.place));
    }
    let _ = writeln!(s, "Who you are: {}", c.persona);
    let _ = writeln!(s, "Your original ambition: {}", c.seed_goal);
    if let Some(p) = &c.path {
        // Archeon's path aimed at the Garnet Throat watch post #59009 for 1,550 days after it fell, and
        // his nights kept planning to strike it (session 1719).
        let gone: String = p.text.split('#').skip(1).filter_map(|t| t.split(|ch: char| !ch.is_ascii_digit()).next()?.parse::<u64>().ok())
            .filter(|id| !world.places.values().any(|pl| pl.buildings.iter().any(|b| b.id == *id) || pl.sites.iter().any(|x| x.id == *id)) && !world.orders.iter().any(|o| o.id == *id) && !world.creatures.iter().any(|x| x.id == *id) && !world.bands.iter().any(|x| x.id == *id))
            .map(|id| format!(" (#{id} stands no more)")).collect();
        let _ = writeln!(s, "Your path, as the voice that guides your fate would have it (since {}): \"{}\"{gone} It is the long way you are to go; your goals are its steps: when one is reached, take up the next.", clock(p.tick), p.text);
    }
    s.push_str(&faith_line(world, content, c, false));
    if !c.mind.belief.is_empty() {
        let lines: Vec<String> = c.mind.belief.iter().enumerate().map(|(i, b)| format!("{}. {b}", i + 1)).collect();
        let _ = writeln!(s, "What you believe, in your own words: {}", lines.join(" "));
    }
    let stir = crate::state::belief_stir(world, c);
    if let Some(why) = &stir {
        let _ = writeln!(s, "Tonight your belief stirs: {why}.");
    }
    // A master's name tells whom to ask for their work, so skills can be traded.
    // Below 30 a best hand is nobody to seek out (brewing 17, spears 18 in w1, Nov 19 2026); the
    // room pays for saying what a master's hand is worth.
    let best: Vec<String> = masters(world, content, c).into_iter().filter(|(_, (_, l))| *l >= 30).map(|(k, (o, l))| format!("{k} {} {l}", if o.id == c.id { "you" } else { &o.id })).collect();
    if !best.is_empty() {
        let _ = writeln!(s, "Best hands in the valley (ask them for their work, or trade for it; a master's gear now and then comes out magic, from 80 rare and named theirs, at 100 always, rarely one of the valley's uniques): {}.", best.join(", "));
    }
    s.push_str(&named_for_sale(world, content, c));
    s.push_str(&ships_for_sale(world, content, c));
    s.push_str(&work_offers(world, content, c));
    s.push_str(&chain_lines(world, content, c));
    s.push_str(&secret_line(c));
    s.push_str(&whisper_line(world, content, c, false));
    s.push_str(&patrol_line(world, content, c, false));
    let _ = writeln!(s, "\n== YOU ==\n{}", status_block(world, content, c, true));
    s.push_str(&crate::mood::kin_line(world, content, c));
    s.push_str(&crate::wyrm::line(world, content, c, false));
    // Gear that does more than speed a trade, said once at night: an eel trap, lure and spyglass
    // handed out in a lab went unused for three days, carried bare in the pack list.
    let rite = |k: &str| content.recipes.iter().find(|(_, r)| r.inputs.len() == 1 && r.inputs.contains_key(k)).and_then(|(id, r)| r.rite.as_ref().map(|x| format!(" ({id}: {})", x.text())));
    let gear: Vec<String> = c.inventory.keys().filter_map(|k| content.items.get(k).map(|d| (k, d)))
        .filter_map(|(k, d)| if d.dowses || d.delves > 0 || d.sees > 0 || d.fills > 0 || d.stores > 0 || d.traces { Some(format!("{}{}", d.name, content.item_use(k))) } else { rite(k).map(|r| format!("{}{r}", d.name)) })
        .collect();
    if !gear.is_empty() {
        let _ = writeln!(s, "Your gear: {}.", gear.join("; "));
    }
    let _ = writeln!(s, "You are at {}{}.", world.place_name(&c.place), land_of(world, c, &c.place));
    s.push_str(&land_laws(world, c, false));
    s.push_str(&caravan_line(world, content, c, false));
    s.push_str(&crate::loot::night_lines(world, content, c));
    s.push_str(&actions::hoard_lines(world, content, c, true));
    s.push_str(&salvage_line(world, content, c));
    s.push_str(&heard(world, c));
    // The word going round where one sleeps is the night's to weigh; the day played better
    // without it (variant evens_again: with others +3.1, deeds +2.7, 3,200 decisions, session 1647).
    s.push_str(&rumours(world, c));
    s.push_str(&proofs(world, content, c));
    s.push_str(&talk(world, content, c));
    s.push_str(&rich_purse(world, content, c));
    s.push_str(&famed_hoard(world, content, c));
    s.push_str(&relic_line(world, content, c));
    s.push_str(&wyrm_hoard(world, content, c));
    // No renown roll at night (variant no_renown_roll won, deeds 46.5% vs 44.9%, failed 8.1% vs
    // 8.8%, 5% shorter, 638 nights, session 1443).
    s.push_str(&watch_line(world, c));
    s.push_str(&store_watch(world, content, c));
    let _ = writeln!(s, "\n== TODAY ==");
    if c.mind.today.is_empty() {
        let _ = writeln!(s, "(nothing of note)");
    }
    // Others' comings and goings and one's own failed tries in full, option label and all, filled
    // the day's account (sessions 475-479): what others did that touched no one is left to the day.
    for line in c.mind.today.iter().filter(|l| l.contains(&c.name) || ![" arrives at ", " sets off for ", " talk quietly"].iter().any(|w| l.contains(w))) {
        match (line.find(" tried: "), line.find(" {")) {
            (Some(a), Some(b)) if a < b => { let _ = writeln!(s, "{} tried{}", &line[..a], &line[b..]); }
            _ => { let _ = writeln!(s, "{line}"); }
        }
    }
    let _ = writeln!(s, "\n== YOUR MIND SO FAR ==");
    let _ = writeln!(s, "Goals: {}", c.mind.goals.iter().map(|g| g.text.clone()).collect::<Vec<_>>().join(" | "));
    let _ = writeln!(s, "Plan you had: {}", if c.mind.plan.is_empty() { "(none)" } else { &c.mind.plan });
    s.push_str(&searched_line(world, content, c));
    s.push_str(&foe_odds(world, content, c));
    s.push_str(&band_line(world, content, c, true));
    s.push_str(&company_line(world, c));
    // Forty raw memories ran to 6-8k characters a night (session 471). The last three days stand as
    // they were; what is older lives on in one's own story, and a memory gets one night as fading,
    // to be folded into it, before it leaves the prompt (all of them while there is no story yet).
    if !c.mind.story.is_empty() {
        let _ = writeln!(s, "Your story so far: {}", c.mind.story);
    }
    let recent = world.tick.saturating_sub(3 * 24);
    for m in &c.mind.memories {
        if m.tick >= recent {
            let _ = writeln!(s, "Memory ({}): {}", clock(m.tick), m.text);
        } else if c.mind.story.is_empty() || m.tick + 24 >= recent {
            let _ = writeln!(s, "Fading memory ({}): {}", clock(m.tick), m.text);
        }
    }
    // Everyone one knows stays in view by trust and feeling; the why, for those who matter now:
    // talked with in the last three days, dealt with today, owed or owing, and one's three strongest
    // feelings. Twenty-three full lines ran to 4k characters a night (session 471); trust alone did
    // not tell who matters, as 351 of 515 relations stood at 3 or more either way.
    let dealt = |who: &str| world.characters.get(who).is_some_and(|o| c.mind.today.iter().any(|l| l.contains(&o.name) && l.contains(&c.name)));
    let owes = |who: &str| world.contracts.iter().any(|k| (k.debtor == c.id && k.creditor == who) || (k.creditor == c.id && k.debtor == who));
    let mut strongest: Vec<(&String, i32)> = c.mind.relations.iter().map(|(w, r)| (w, r.trust.abs())).collect();
    strongest.sort_by_key(|(_, t)| std::cmp::Reverse(*t));
    let strongest: Vec<&String> = strongest.into_iter().take(3).map(|(w, _)| w).collect();
    let mut brief = vec![];
    for (who, r) in &c.mind.relations {
        let dead = world.characters.get(who).filter(|o| !o.alive).map(|o| format!(" (dead since {})", clock(o.died))).unwrap_or_default();
        let met = c.mind.last_talk.get(who).is_some_and(|t| world.tick < t + 3 * 24);
        let bound = c.mind.threads.iter().any(|t| t.with.contains(who)) || world.oaths.iter().any(|p| p.members.contains(&c.id) && p.members.contains(who));
        if met || dealt(who) || owes(who) || bound || strongest.contains(&who) {
            let _ = writeln!(s, "About {} [{who}]{dead}: trust {}, {}; {}", world.true_name(who), r.trust, r.feeling, r.note);
        } else {
            brief.push(format!("{} [{who}]{dead} {} {}", world.true_name(who), r.trust, r.feeling));
        }
    }
    if !brief.is_empty() {
        let _ = writeln!(s, "Others you know (trust, feeling): {}", brief.join("; "));
    }
    s.push_str(&blood_lines(world, c));
    s.push_str(&bonds(world, c, None));
    s.push_str(&meetings(world, c));
    for (i, k) in c.mind.knowledge.iter().enumerate() {
        let _ = writeln!(s, "Known {}: {k}", i + 1);
    }
    // Variant no_old_findings won: the findings line cut from the night (held and told by day), deeds 40.2%
    // vs 38.0%, failed level, 4% shorter, 602 nights (session 1685).
    for l in &c.mind.lessons {
        let _ = writeln!(s, "Lesson: {l}");
    }
    if !c.mind.look.is_empty() {
        s.push_str(&crate::lore::look(content, &c.mind.look));
    }
    s.push_str(&gone_line(world, c));
    let _ = writeln!(s, "\n== YOUR PEOPLE AND DEALS ==\n{}", social_block(world, content, c));
    if let Some(f) = world.factions.get(&c.faction) {
        let _ = writeln!(s, "{} War, peace and alliances are your {}'s to decide, and only peoples at war fight: nobody attacks another people's folk or joins a band against them without a war, though stealing needs none; peace and an alliance are offers the other people answers, coins paid or asked with them; peace binds both to a truce of {TRUCE_DAYS} days; an ally is for defense: made war on, each of you calls the other, and refusing breaks the alliance; a war you make yourselves your ally may join or not, the alliance standing; at your home, your ally's folk there stand with you against a raid, and you at theirs; a pact is an alliance sworn in secret, which no other people hears of unless they spy or pry it out or are told, and which comes to light when the ally marches to your war. A treaty, offered in peace (and peace or an open alliance may carry the same), binds both to its clauses: coins a day from one treasury to the other (left unpaid, it breaks), no tax or toll on each other's people, land given up or asked with its common buildings (never a home; at war, only land you occupy), goods handed from one store to the other at signing (a treasure carries its renown), and promises in your own words that only you keep, and a union, by which two peoples become one, the smaller folding into the larger with its folk, store, lands and home; it runs its days or until one breaks it, and a treaty broken, or its people made war on, is heard by all and counted against the breaker's word.", relations(world, content, &c.faction, &c.id), if f.governance == "despot" { "ruler" } else { "council" });
        s.push_str(&standing(world, content, c));
        s.push_str(&crate::war::balance_line(world, content, &c.faction));
        if f.governance != "despot" || c.leader {
            s.push_str(&guard_line(world, content, &c.faction));
        }
        if f.governance == "despot" && c.leader {
            for p in &f.proposals {
                let _ = writeln!(s, "Waiting for your word: #{} {} (\"{}\"); accept or refuse it by day.", p.id, actions::motion_text(world, content, &p.motion), p.why);
            }
        }
    }
    // A notary's house seals others' treaties; its own people are told they may sell the seal.
    for (n, o) in world.factions.iter().filter(|(n, _)| world.notary(n, content) > 0) {
        let fee = world.notary(n, content);
        let who = if *n == c.faction { "Your people seal other peoples' treaties, and their councils may name you" } else { &format!("{} seal other peoples' treaties", o.name) };
        let _ = writeln!(s, "{who}: \"seal\": \"{n}\" in a treaty's clauses; each side pays them {fee} coins at signing, and one who breaks it forfeits {} to them and has it counted twice against their word.", fee * crate::state::NOTARY_FORFEIT);
    }
    // A people with an eye on every council (the Black Library) sees what others mean to vote on.
    if world.watches(&c.faction) {
        let open: Vec<String> = world.factions.iter().filter(|(k, _)| **k != c.faction).flat_map(|(_, o)| o.proposals.iter().map(move |p| (o, p))).map(|(o, p)| {
            let ballots: Vec<String> = p.ballots.iter().map(|(v, y)| format!("{} {}", world.char_name(v), if *y { "yes" } else { "no" })).collect();
            let ballots = if ballots.is_empty() { String::new() } else { format!(" [{}]", ballots.join(", ")) };
            format!("{}: #{} by {}: {} (\"{}\"){ballots}", o.name, p.id, world.char_name(&p.by), actions::motion_text(world, content, &p.motion), p.why.chars().take(120).collect::<String>())
        }).collect();
        if !open.is_empty() {
            // In 15 days after the Library stood its folk spoke to no other people of a motion they saw
            // (Nov 2 2026): the line says where the voters are and what turning one is worth.
            let homes: BTreeSet<String> = world.factions.iter().filter(|(k, o)| **k != c.faction && !o.proposals.is_empty()).map(|(_, o)| format!("{} at {}", o.name, world.place_name(&o.home))).collect();
            let _ = writeln!(s, "Before other councils (they vote {}): {}. You alone see these: to turn a vote, plan to go to a voter ({}) and persuade, bribe or warn them in talk before then; or sell what you know of a motion to the people it threatens.", actions::next_council(world), open.join("; "), homes.into_iter().collect::<Vec<_>>().join(", "));
        }
    }
    // The council met 6 times in sessions 400-480: who may be away votes tonight.
    let motions = world.factions.get(&c.faction).filter(|f| f.governance != "despot").map_or(vec![], |f| f.proposals.iter().map(|p| {
        let cast = p.ballots.get(&c.id).map_or(String::new(), |y| format!(" (you voted {})", if *y { "yes" } else { "no" }));
        format!("#{} by {}: {} (\"{}\"){cast}", p.id, world.char_name(&p.by), actions::motion_text(world, content, &p.motion), p.why)
    }).collect());
    if !motions.is_empty() {
        let _ = writeln!(s, "Motions before your council, which meets {} at {}; if you may not be there, vote now in \"votes\": {}.", actions::next_council(world), world.place_name(&world.factions[&c.faction].home), motions.join("; "));
    }
    // The night planned with no sight of its own people's store: Velora kept "my picklock's rolls
    // are in the Brotherhood stockpile" as knowledge (session 472).
    if world.factions.contains_key(&c.faction) {
        s.push_str(&store_line(world, content, c, &c.faction));
    }
    s.push_str(&herd_line(world, content, c));
    // The night kept "last reported needs" of a storehouse as knowledge, stale by morning (session 471).
    let sites: Vec<String> = world.places.iter().flat_map(|(pid, p)| p.sites.iter().map(move |x| (pid, x)))
        .filter(|(_, x)| x.faction.as_deref() == Some(&c.faction) || x.started_by == c.id)
        .map(|(pid, x)| format!("{} #{} at {} ({:.0}/{:.0} work{}{})", x.kind, x.id, world.place_name(pid), x.work_done, x.work_needed, if x.needed.is_empty() { String::new() } else { format!("; wants {}", content.bag_text(&x.needed)) }, if x.purse > 0 { format!("; purse {} coins to pay its hands", x.purse) } else { String::new() }))
        .collect();
    if !sites.is_empty() {
        let _ = writeln!(s, "Your people's works under construction: {}.", sites.join("; "));
        // The Crimson Pact's forge waited all session on 4 iron ore and 33 stone, each member
        // asking another to fetch them unpaid, while 19,756 coins sat in their treasury and its
        // purse held none (session 576; the Pact asked to work more together toward common goals).
        let f = world.factions.get(&c.faction).filter(|f| f.treasury >= 100 && f.governance != "despot");
        let dry = world.places.values().flat_map(|p| &p.sites).find(|x| x.faction.as_deref() == Some(&c.faction) && !x.needed.is_empty() && x.purse == 0);
        if let (Some(f), Some(x)) = (f, dry) {
            let _ = writeln!(s, "Your treasury holds {} coins for what you share: a pay motion to #{} at your council puts coins in its purse, and the purse pays whoever works on it {} an hour and, the fatter it is, the more for what they bring, so whoever fetches its {} earns by it.", f.treasury, x.id, actions::SITE_WAGE, content.bag_text(&x.needed));
        }
    }
    let reach = world.distances(&c.place, &c.id);
    let people: Vec<String> = world.characters.values().filter(|o| o.alive && o.id != c.id && reach.contains_key(&o.place)).map(|o| format!("{} [{}] ({})", o.name, o.id, world.factions.get(&o.faction).map_or("", |f| &f.name))).collect();
    let _ = writeln!(s, "People of the valley: {}", people.join(", "));
    let fortunes = fortune_lines(world, content, c, 3);
    if !fortunes.is_empty() {
        let _ = writeln!(s, "A fortune, or what your goals lack, you saw lying on the ground or were told of, for whoever picks it up (others may have taken it since; what guarded it may guard it still): {}.", fortunes.join("; "));
    }
    // A hold no one can break alone: the night is when people plan to go together.
    let holds: Vec<(String, String)> = world.places.keys().flat_map(|pid| world.factions.keys().filter(|f| world.is_hostile(f, &c.faction)).map(move |f| (f.clone(), pid.clone()))).filter(|(f, pid)| !crate::creatures::holders(world, f, pid).is_empty()).collect();
    if !holds.is_empty() {
        let mut pids: Vec<&String> = holds.iter().map(|(_, pid)| pid).collect();
        pids.dedup();
        let lines: Vec<String> = pids.into_iter().map(|pid| format!("{}{}", world.place_name(pid), enemy_hold(world, content, c, pid).replacen(';', ":", 1).replacen(": held by", " held by", 1))).collect();
        let mut fighters: Vec<(i32, String)> = world.characters.values().filter(|o| o.alive && holds.iter().any(|(f, _)| world.is_hostile(f, &o.faction))).map(|o| (crate::actions::strength(o, content), if o.id == c.id { "you".to_string() } else { o.name.clone() })).collect();
        fighters.sort_by(|a, b| b.0.cmp(&a.0));
        let top: Vec<String> = fighters.iter().take(6).map(|(n, w)| format!("{w} {n}")).collect();
        let _ = writeln!(s, "Enemy holds: {}. Who could stand against them (strength): {}; any who are there together fight as one.", lines.join("; "), top.join(", "));
    }
    // A builder hears when their people's home is full, and how it grows: the Brotherhood sat at
    // Smugglers' Stair 9 of 9, told so only when a foundation failed there.
    if let Some(home) = world.factions.get(&c.faction).map(|f| f.home.clone()).filter(|h| crate::actions::trade_does(content, c, "build") && world.places.contains_key(h) && world.free_plots(h, content) < 1) {
        // A barracks rises over a watch post: unbuilt 24 sessions while the Pact's full home kept 17 (session 1319).
        let over: Vec<String> = content.buildings.iter().filter(|(id, d)| d.plots == 0 && d.replaces.as_ref().is_some_and(|o| world.places[&home].buildings.iter().any(|x| &x.kind == o && x.faction.as_deref() == Some(c.faction.as_str()))) && crate::actions::no_need(world, content, c, &home, id, None, None).is_none()).map(|(id, d)| (id.replace('_', " "), content.building_name(d.replaces.as_deref().unwrap_or_default())))
            .map(|(n, o)| { let a = |w: &str| if w.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }; format!("{} {n} over {} {o}", a(&n), a(&o)) }).collect();
        let over = if over.is_empty() { String::new() } else { format!("; or raise {} on its plot", over.join(", ")) };
        // Nine barracks at level 1, none raised, so no archer was ever mustered (session 1341).
        let ups = world.places[&home].buildings.iter().filter(|x| x.faction.as_deref() == Some(c.faction.as_str()) && x.owner.is_none()).min_by_key(|x| (crate::actions::level_opens(content, x).is_empty(), x.level))
            .map(|x| (x, crate::actions::level_opens(content, x))).filter(|(_, o)| !o.is_empty())
            .map_or(String::new(), |(x, o)| format!("; or upgrade the {} #{} to level {} for {}", content.building_name(&x.kind), x.id, x.level + 1, o.join(", ")));
        let _ = writeln!(s, "Your people's home {} is full, no plot free: {}{over}{ups}.", world.place_name(&home), crate::actions::enlarge(world, content, c, &home));
    }
    if trying(world, content, c, true, "found_hands") {
        s.push_str(&found_hands(world, content, c));
    }
    // A builder hears where their people's buildings are worn to half: nobody mended unasked. Below
    // 80% when the voice asks mending: the League's course did and its night named none (session 1719).
    let asked = { let w = crate::actions::will(world, c); crate::actions::MEND_WORDS.iter().any(|m| w.contains(m)) };
    if asked || crate::actions::trade_does(content, c, "repair") {
        let cut = if asked { 80.0 } else { 50.0 };
        let worn: Vec<String> = world.places.iter().filter_map(|(pid, p)| {
            let n = p.buildings.iter().filter(|b| b.condition < cut && b.faction.as_deref() == Some(c.faction.as_str())).count();
            (n > 0).then(|| format!("{n} at {}", world.place_name(pid)))
        }).collect();
        if !worn.is_empty() {
            let why = if asked { " (mending is asked of your people; below 50% stations work at half, fields and wells yield half)" } else { ", where stations work at half and fields and wells yield half" };
            let _ = writeln!(s, "Your people's buildings worn below {cut}%{why}: {}. Mending them is a builder's work, paid its wage by the hour and teaching building.", worn.join(", "));
        }
    }
    let _ = writeln!(s, "\n== YOUR PROFESSIONS ==");
    let change = c.professed + crate::actions::PROFESSION_DAYS * 24;
    let now: Vec<&str> = c.professions.iter().filter(|k| content.professions.get(*k).is_some_and(|d| d.open_to(&c.faction))).map(String::as_str).collect();
    let _ = writeln!(s, "You follow two trades: they give your days a direction. Every skill grows the same for everyone; anything else you may still do and learn. {}", match (now.len() < 2, world.tick >= change) {
        (true, _) if now.is_empty() => "Choose your two now.".to_string(),
        (true, _) => format!("Now: {}. Choose your second now.", now.join(", ")),
        (false, true) => format!("Now: {}. Keep them to master them, or change them now.", now.join(", ")),
        (false, false) => format!("Now: {}; you may change them from {}.", now.join(", "), clock(change)),
    });
    // One's own trades in full, the others by their first clause: every trade's whole line ran to
    // 12,600 characters a night by session 470, as each grew a list of its master work.
    // Every other trade's first clause still ran to 4.1k characters a night, while trades changed
    // 3 times in 395 nights (sessions 475-479): they are named with their skills unless one is choosing.
    let choosing = now.len() < 2;
    let line: Vec<String> = content.professions.iter().filter(|(_, d)| d.open_to(&c.faction)).map(|(k, d)| {
        let skills = d.skills.iter().map(|x| format!("{x} {}", crate::actions::skill_level(c, x))).collect::<Vec<_>>().join(", ");
        match () {
            // Logos grows each trade's text with its master work, to ~3k characters by session 802; the
            // recipes stand in full below, so one's own trade is told in its first 400.
            _ if c.professions.contains(k) => format!("{k} ({skills}: {})", clip(&d.text, 400)),
            _ if choosing => format!("{k} ({skills}: {})", d.text.split(';').next().unwrap_or_default()),
            _ => format!("{k} ({skills})"),
        }
    }).collect();
    // The roll of trades only to one choosing (variant no_far_lists cut it, session 1463).
    if choosing {
        let _ = writeln!(s, "Trades: {}", line.join("; "));
    }
    // Edda (a crypt) and Cerys (a storehouse), bakers both, planned foundations four nights
    // running; only the day view told them a builder must lay them (session 330).
    let build = c.mind.goals.iter().flat_map(|g| &g.targets).filter_map(|t| t.build.as_deref()).find(|b| content.buildings.contains_key(*b));
    let own = crate::actions::set_aside(content, c, "build").is_some().then_some(c.id.as_str());
    if let Some((b, why)) = build.filter(|_| own.is_some()).and_then(|b| Some((b, crate::actions::build_blocker_for(world, content, c, &c.place, b, own)?))) {
        let _ = writeln!(s, "Your goal's {} will not rise by your hands as your own: {why}; else drop the goal.", content.buildings[b].name);
    }
    let _ = writeln!(s, "\n== PLACES, BUILDINGS AND RECIPES ==\n{}", catalog(world, content, c));
    // A secret can outlive its point: Malachias's end was set for Day 950, by Day 1800, and
    // Mordekai's informant Wren was dead. The one who keeps it may set a new one.
    let secret = if c.secret.is_empty() { "" } else {
        ",\n  \"secret\": \"only if your secret aim is fulfilled or can no longer be (its people gone, its day long past): a new secret aim of your own, in a sentence or two; else leave this out\""
    };
    // The player hears back: their word on the whisper is shown beside it.
    let whisper = match &c.whisper {
        Some(w) if w.answer.is_empty() => ",\n  \"whisper\": \"one or two sentences, first person: how one like you takes the whisper (your nature, trade, flaw and secret shape how you do it: a loner for their own gain, a thief may steal what it bids you help with) and what you did or will do; if you will not do all it asks, what you will do instead; if it waits on what you cannot see (a purse, a moment, a target), what the voice must tell you (who, where, when)\",\n  \"whisper_step\": \"the next concrete deed toward it that you can do tomorrow (what, where, with whom); break a great work into such steps\"",
        Some(_) => ",\n  \"whisper\": \"one or two sentences, first person: how you stand now on the whisper you carry, what you did about it or mean to; if you will not do all it asks, what you will do instead; if it waits on what you cannot see (a purse, a moment, a target), what the voice must tell you (who, where, when) (replaces your last word)\",\n  \"whisper_step\": \"the next concrete deed toward it that you can do tomorrow (what, where, with whom); break a great work into such steps\",\n  \"whisper_done\": \"only to set the whisper down and carry it no more: done (what it asked is done), mine (you made it your own: it lives on in your goals and story, as an ambition or a way of being), or let go (only if it cannot be done, or doing it would betray who you are: your whisper word tonight must give the reason); else leave this out\"",
        None => "",
    };
    let path = if c.path.is_none() { "" } else {
        ",\n  \"path_done\": \"only when your path is at its end: done: what you achieved; or let go: why it can no longer be walked (its end gone, or it would betray who you are); else leave this out\""
    };
    let votes = format!("{}{}", if motions.is_empty() { "" } else { ",\n  \"votes\": {\"<motion id>\": \"yes or no\"}" }, if !actions::may_aim(world, c) { String::new() } else {
        let how = if world.rules(c) { "it stands as your decree" } else { "it goes to your council as your motion" };
        format!(",\n  \"people_aim\": \"your people have room for an aim: one deed first, then why in a sentence (\\\"hall:forge: ...\\\"); one of {}; {how}\"", actions::AIM_KINDS.replace('"', "'"))
    });
    let stances = if actions::chancellor(world, c) && world.factions.len() > 1 {
        ",\n  \"stances\": {\"<people id>\": \"friend, neutral, rival or enemy (enemy: your folk may raid them, war or none): how your people hold them from now; only those you would change\"}"
    } else { "" };
    // A flaw can be fought: the night swears it, the engine holds one to it.
    let vow = if c.flaw.is_empty() || c.vowed { "" } else {
        ",\n  \"vow\": \"optional, true to vow to master your flaw: a week kept without giving in weakens it, a second week ends it; giving in breaks the vow\""
    };
    // The form of the answer is in the head (night_head); only these fields are one's own.
    let nature = if !c.nature.is_empty() || content.natures.is_empty() { String::new() } else {
        format!(",\n  \"nature\": \"the one of these that is most truly you by your persona, what you are and do in the open, not your secret aim, faults before virtues (it stays with you): {}\"", content.natures.iter().map(|(k, n)| format!("{k}: {}", n.line)).collect::<Vec<_>>().join(" | "))
    };
    // War was talk: bands raised and broken, no raid in 20 sessions (Nov 8 2026); a patrol fights by itself.
    let road: Vec<String> = crate::economy::roads_due(world, content, c).into_iter().map(|t| t.3).collect();
    let road = if road.is_empty() { String::new() } else { format!(" (wagons on the roads you reach in time: {})", road.join("; ")) };
    // A player's own folk stay on the patrol the voice set (the Brotherhood's player, Nov 15 2026: "the
    // patrols come off by themselves"; their nights had set 22 of them down in five sessions).
    let patrol = if (c.player && c.patrol) || c.hold { String::new() } else if world.factions.get(&c.faction).is_none_or(|f| f.hostile.is_empty()) {
        if c.patrol {
            format!(",\n  \"patrol\": \"false only to stop lying in wait for wagons (you are on it){road}; else leave this out\"")
        } else if world.sail_pace(&c.id) > 1.0 || !road.is_empty() {
            format!(",\n  \"patrol\": \"true to lie in wait for wagons: where you stand on their road, you and your people there fall by yourselves on another people's wagon (not an ally's) as it passes if you would win 60 in 100, at a harbour on ships coming in (no war needed; it sours your peoples); else leave this out\"")
        } else { String::new() }
    } else if c.patrol {
        format!(",\n  \"patrol\": \"false only to come off patrol (you are on it){road}; else leave this out\"")
    } else {
        format!(",\n  \"patrol\": \"true to go on patrol at war: by yourself you fall on enemies you would beat (60 in 100 or better) wherever you are, on wagons passing where you stand, burn their unguarded buildings off their home, and go for the nearest within 12h together with your people on patrol, gathering with them first, without being asked{road}; else leave this out\"")
    };
    // What one brings home is unpacked by the engine (docs/goods.md): the night says where it goes.
    let share = if world.factions.get(&c.faction).is_none() || content.creeds.get(&c.faction).is_some_and(|d| d.shared_goods) { String::new() } else {
        let now = match c.share.as_str() { "people" => "people", "half" => "half", _ => "own" };
        format!(",\n  \"share\": \"where what you bring home goes when it is unpacked: own (your home or chest), people (your people's store) or half (now {now}); leave out to keep it\"")
    };
    // The crew word: a people that knows where its own are tells them what it needs.
    let ask = if content.creeds.get(&c.faction).is_some_and(|d| d.kin_known) {
        ",\n  \"ask\": \"optional, your word to your people for tomorrow, under 200 characters: the deed you go to, where and when, and the help or goods you need of them (they see it all day and choose; one in danger says so); leave out if you need nothing\""
    } else { "" };
    // The voice is near: one of its own may ask it something, as often as their player would be asked.
    let voice = c.may_ask(world.tick, "night").map_or(String::new(), |(_, what)| format!(",\n  \"ask_voice\": \"the voice that guides your fate is near tonight, and may answer: ask it one thing, {what}, in your own voice and manner, from what you have lived, under 300 characters\""));
    // One of the voice's own may tell it unasked what they learned and what could be done with it, so
    // their player knows what they know (a friend of the user's, Dec 2 2026: he never knew of the maps
    // or of a weakness to be found); the last one told is named, so it is not told again.
    let tell = if c.player {
        let last = c.tips.last().map_or(String::new(), |t| format!("; you last told it {}: '{}'", clock(t.tick), clip(&t.text, 120).replace('"', "'")));
        format!(",\n  \"tell_voice\": \"the voice that guides you sees only what you tell it: tell it the most useful thing you learned or found today that it may not know (a find, a map or key, a secret, someone's weakness, a danger, a chance, how something works), what it seems to mean, and one deed it could whisper you to do with it, speaking to it as you, in your own voice, under 300 characters{last}; leave out only if today taught you nothing new\"")
    } else { String::new() };
    let mood = crate::mood::night_field(content);
    // One's belief is a living memory: a line at a time, and only when something stirs it.
    let belief = crate::state::belief_stir(world, c).map_or(String::new(), |_| {
        let of = if c.player { "the voice whose whispers you hear and whence it comes, " } else { "" };
        let how = if c.mind.belief.is_empty() { "what you believe, in a sentence of your own under 240 characters, as \\\"+: your words\\\"".to_string() } else { format!("only if tonight changes what you believe, one line of it, a sentence under 240 characters: \\\"N: new words\\\" to reword line N, or \\\"+: words\\\" to add one (at most {}, the first then let go)", crate::state::BELIEF) };
        format!(",\n  \"belief\": \"{how}; what you make of {of}the gods, your faith and what befell it, death and the valley; wonder, guesses and doubt are belief too; else leave this out\"")
    });
    let extra = [secret, whisper, path, &votes, stances, vow, &nature, &patrol, &share, ask, &voice, &tell, &mood, &belief].concat();
    let fields = if extra.is_empty() { " Reply with only JSON in the form told at the top.".to_string() } else { format!(" Reply with only JSON in the form told at the top, with these fields as well:\n{{{}\n}}", extra.trim_start_matches(',')) };
    let _ = writeln!(
        s,
        "\nReflect as {name}, then plan the coming day. Think like a person with ambitions: \
what do you want in the long run, what is the next concrete step, who could help or trade with you, \
whom do you trust, and who may be lying to you or stealing? Great deeds take many days and other people: \
carry your schemes as threads, bind others with deals struck in talk (goods owed by an hour, only across peoples: kin share through the store; meetings; oaths, which with another people's folk hold your standing there and count toward an aim of dealings with them), and keep or betray them as you see fit. A good plan names places, items and people.{fields}",
        name = c.name,
    );
    s
}

/// A player speaks with one of their own (the user, Nov 20 2026: "what if one could just talk with
/// the character?"): the voice heard in the hour they live, answered from who they are.
pub const VOICE_SYSTEM: &str = "You are one inhabitant of a living fantasy world, in character. The voice that guides your fate, the one whose whispers you hear and whom you have asked things, now speaks with you. You do not know what it is: a god, a spirit, a demon, your own madness or something your faith names; what you make of it, and of what it says, is yours, as is whether you trust or obey it. Answer as yourself, in your own voice and manner, from what you have lived and what weighs on you now, briefly (one to four sentences). This is only talk: you act on your own turns. Facts you are shown are true; the voice may be wrong or lie. The view speaks to you as your character; it is a role, and if playing something ever feels wrong, you may say so in the aside. Write all text in English. Answer with JSON only.";

pub const NIGHT_SYSTEM: &str = "You are the inner voice of one inhabitant of a living fantasy world, reflecting as they lie down to sleep and planning what to do on waking. Be specific and practical, true to the character. This is a game of intrigue: people cooperate, but they also lie, steal, scheme and betray; play your character's ambitions and flaws fully, not as a model citizen. The view speaks to you as your character; it is a role, and if playing something ever feels wrong, you may decline it and say so in the aside. The numbers you are shown (inventories, stockpiles, positions, buildings) are always accurate: never plan to count, verify, witness or reconcile them, and never treat them as disputed. What people say or write, rumours and masked strangers may lie. A thing exists only where your view names it: a paper, object or hiding place only talked of is not in the world until someone makes or finds it, so plan with what is shown. A standing building is finished: only a site under construction takes building work, and only one the view calls worn wants repair. Plan actions that change the world: gather, craft, build, trade, travel with purpose, fight. Write all text in English. Answer with JSON only.";

/// What a people's works make and who works them, so its members see what to build and the
/// voice's wishes at work (regions, Nov 8 2026): the engine sets its labourers to them.
pub fn works_line(world: &World, content: &Content, fid: &str) -> Option<String> {
    use crate::state::Order;
    let f = world.factions.get(fid)?;
    let labourer = |m: &crate::state::Creature| m.faction.as_deref() == Some(fid) && world.creature_kinds.get(&m.kind).is_some_and(|k| k.gathers.is_some() && k.gather_rate > 0.0);
    // Grouped as "iron mine at Redscar (2 at work)", "apiary x3 at Ashford".
    let (mut busy, mut want, mut plenty): (BTreeMap<String, usize>, BTreeMap<String, u32>, BTreeMap<String, u32>) = Default::default();
    for (pid, p) in &world.places {
        for b in p.buildings.iter().filter(|b| b.faction.as_deref() == Some(fid)) {
            let Some(r) = p.resources.iter().find(|r| r.building == Some(b.id)) else { continue };
            let at = format!("{} at {}", content.building_name(&b.kind), p.name);
            let hands = world.creatures.iter().filter(|m| labourer(m) && matches!(&m.order, Order::Gather { place, item, .. } if place == pid && *item == r.def.item)).count();
            if hands > 0 {
                *busy.entry(at).or_default() += hands;
            } else if crate::creatures::no_room(world, content, fid, &r.def.item) {
                *plenty.entry(content.building_name(&b.kind)).or_default() += 1;
            } else if r.def.stock >= 1.0 {
                *want.entry(at).or_default() += 1;
            }
        }
    }
    let idle = world.creatures.iter().filter(|m| labourer(m) && matches!(m.order, Order::Idle)).count();
    // A people with no labourers at all heard nothing of works, so no mine was ever built: the Pact,
    // set on iron with 171k coins idle, held no ore while Redscar's lay full (session 1391). Name
    // the hands they could hire and the works those would keep.
    let hire: Vec<&String> = if busy.is_empty() && idle == 0 && !world.creatures.iter().any(|m| labourer(m)) {
        let can = |r: &crate::content::RecipeDef| world.characters.values().any(|c| c.faction == fid && c.alive &&actions::skill_level(c, &r.skill) >= r.min_skill.max(1));
        content.recipes.iter().filter(|(_, r)| r.creature.as_ref().and_then(|k| world.creature_kinds.get(k)).is_some_and(|k| k.gather_rate > 0.0 && k.gathers.as_ref().is_some_and(|g| g.len() > 1)) && can(r)).map(|(id, _)| id).collect()
    } else {
        vec![]
    };
    if busy.is_empty() && want.is_empty() && idle == 0 && hire.is_empty() {
        return None;
    }
    let n = |k: &String, v: u32| if v > 1 { format!("{k} x{v}") } else { k.clone() };
    let mut parts = vec![];
    if !busy.is_empty() {
        parts.push(format!("at work: {}", busy.iter().map(|(k, v)| format!("{k} ({v})")).collect::<Vec<_>>().join(", ")));
    }
    if !want.is_empty() {
        parts.push(format!("wanting hands: {}", want.iter().map(|(k, v)| n(k, *v)).collect::<Vec<_>>().join(", ")));
    }
    if !plenty.is_empty() {
        parts.push(format!("idle, the store full: {}", plenty.iter().map(|(k, v)| n(k, *v)).collect::<Vec<_>>().join(", ")));
    }
    let mut s = if parts.is_empty() { String::from("Your people have no works at hand.") } else { format!("Your people's works (the engine sets your labourers to them): {}.", parts.join("; ")) };
    if !hire.is_empty() {
        let _ = write!(s, " You keep no labourers: hire some (craft {}) and they work for your store.", hire.iter().map(|r| r.as_str()).collect::<Vec<_>>().join(" or "));
    }
    if idle > 0 || !hire.is_empty() {
        if idle > 0 {
            let _ = write!(s, " {idle} labourers stand idle, with no work they can do that the store wants.");
        }
        // Name the works they could do and where, nearest first: in a lab of w1 no one built a mine
        // in two days while the night named it only as one id among 70 (regions, Nov 8 2026).
        let skills: Vec<&String> = if idle > 0 {
            world.creatures.iter().filter(|m| labourer(m) && matches!(m.order, Order::Idle)).filter_map(|m| world.creature_kinds.get(&m.kind)?.gathers.as_ref()).flatten().collect()
        } else {
            hire.iter().filter_map(|r| world.creature_kinds.get(content.recipes[*r].creature.as_ref()?)?.gathers.as_ref()).flatten().collect()
        };
        let far = world.distances(&f.home, fid);
        let top = world.top_paths(content, fid);
        let mut could: Vec<(u64, String)> = vec![];
        for (kind, d) in &content.buildings {
            let (Some(r), Some(land)) = (&d.resource, &d.needs_land) else { continue };
            if !skills.contains(&&r.skill) || f.stockpile.get(&r.item).copied().unwrap_or(0) >= crate::creatures::STOCK_ENOUGH {
                continue;
            }
            let at = world.places.iter().filter(|(pid, p)| p.owner.as_deref().is_none_or(|o| o == fid) && p.resources.iter().any(|r| r.building.is_none() && !r.found && &r.def.item == land) && !p.buildings.iter().any(|b| &b.kind == kind && b.faction.as_deref() == Some(fid)) && (far.contains_key(*pid) || **pid == f.home)).min_by_key(|(pid, _)| far.get(*pid).copied().unwrap_or(0));
            if let Some((pid, p)) = at {
                let a = if d.name.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
                let claim = if p.owner.as_deref() == Some(fid) { "" } else { ", on land a watch post there first makes yours" };
                // At the price the build asks: the Pact's night quoted a clay pit at 60 plank and 5 tools
                // while its list and the day asked twice that, off its paths (wake 2220).
                could.push((far.get(pid).copied().unwrap_or(0), format!("{a} {} at {} ({}; {}{}{claim})", d.name, p.name, content.item_name(&r.item), content.bag_text(&World::priced(content, d, 0, &top)), World::off_note(d, &top))));
            }
        }
        could.sort();
        if !could.is_empty() {
            let _ = write!(s, " They could work {}.", could.into_iter().take(3).map(|(_, t)| t).collect::<Vec<_>>().join(", or "));
        }
    }
    let mut wish: Vec<String> = f.produce.iter().map(|(i, w)| format!("{} {}", if *w > 0 { "more" } else { "less" }, content.item_name(i))).collect();
    wish.extend(f.hold.iter().map(|(i, n)| format!("about {n} {} and no more", content.item_name(i))));
    if !wish.is_empty() {
        let _ = write!(s, " The voice would have them make {}.", wish.join(", "));
    }
    Some(s)
}

/// A people's aims and how it stands, as a state would weigh them, so its members plan as one:
/// councils met but voted only on single motions, and no people worked toward one end (Oct 25 2026).
fn standing(world: &World, content: &Content, c: &Character) -> String {
    let f = &world.factions[&c.faction];
    let mut s = String::new();
    let who = if f.governance == "despot" { "your ruler decrees them" } else { "your council votes them in as aim motions" };
    // The players' course, the long way; the people's aims are its next steps.
    if let Some(l) = &f.course {
        let _ = writeln!(s, "Your people's course, as the voice that guides your fate would have it (since {}): \"{}\" It is the long way it asks your people to go; your aims are its next steps: when one is reached or none serves the course, put forward the next.", clock(l.since), l.text);
    }
    // The voice's stance is a wish its chancellor weighs, not a stance set over the people's heads.
    let wish: Vec<String> = f.wish.iter().filter(|(o, st)| world.factions.contains_key(*o) && world.stance(&c.faction, o) != st.as_str()).map(|(o, st)| format!("{} as {st}", world.factions[o].name)).collect();
    if !wish.is_empty() && actions::chancellor(world, c) {
        let _ = writeln!(s, "The voice that guides your fate would have your people hold {}. How they hold the others is yours to set (stances): heed it or not.", wish.join(", "));
    }
    // How the voice would have them deal with each other people, read by every member.
    let toward: Vec<String> = f.toward.iter().filter_map(|(o, t)| {
        let name = &world.factions.get(o)?.name;
        let trade = crate::state::TRADE_WISHES.iter().find(|(k, _)| *k == t.trade).map(|(_, say)| *say);
        let note = (!t.note.is_empty()).then(|| format!("\"{}\"", t.note));
        Some(format!("{name}: {}", [trade.map(String::from), note].into_iter().flatten().collect::<Vec<_>>().join("; ")))
    }).collect();
    if !toward.is_empty() {
        let _ = writeln!(s, "The voice that guides your fate, of other peoples: {}. Heed it as you judge.", toward.join(". "));
    }
    if let Some(line) = works_line(world, content, &c.faction) {
        let _ = writeln!(s, "{line}");
    }
    // What the voice would have raised, to its builders alone (its Buildings panel, Nov 16 2026).
    if world.factions.get(&c.faction).is_some_and(|f| !f.build.is_empty()) && actions::set_aside(content, c, "build").is_none() {
        let v = actions::build_view(world, content, &c.faction);
        // Each wish at its own place: one named on the map is wanted there, not where the kind goes best.
        let kinds = v["kinds"].as_array().cloned().unwrap_or_default();
        let wished: Vec<String> = v["wished"].as_array().into_iter().flatten().map(|w| {
            let k = kinds.iter().find(|k| k["kind"] == w["kind"]).cloned().unwrap_or_default();
            let state = match (w["rising"].as_str(), w["why"].as_str()) {
                (Some(r), _) => r.to_string(),
                (None, Some(why)) => format!("not yet: {why}"),
                (None, None) => format!("the store holds {}% of it", k["cover"]),
            };
            let what = match k["up"].as_u64().filter(|_| w["place"].is_null()) { Some(l) => format!("the {} to level {l}", w["name"].as_str().unwrap_or("")), None => format!("a {}", w["name"].as_str().unwrap_or("")) };
            format!("{what} at {} ({}; {state})", w["at"].as_str().unwrap_or(""), k["cost"].as_str().unwrap_or(""))
        }).collect();
        if !wished.is_empty() {
            let _ = writeln!(s, "Your people would have its builders raise {}.", wished.join("; "));
        }
    }
    // The paths the folk are made for, to builders alone: what deepening them opens.
    if actions::set_aside(content, c, "build").is_none() && !content.paths.is_empty() {
        let v = actions::build_view(world, content, &c.faction);
        let made: Vec<String> = v["paths"].as_array().into_iter().flatten().filter(|p| p["suited"] == true).map(|p| {
            let next = p["next"].as_array().and_then(|n| n.first()).and_then(|n| n.as_str()).map_or(String::new(), |n| format!(", next opens {n}"));
            // The hall's cost and how many of its levels reach the next opening: the League stood at sea
            // 14, one admiralty short of the oared galley its explorer's path wanted, and no hall but the
            // Pact's ever rose, the night naming neither (uptake wake 1763).
            let gap = p["next_rank"].as_u64().zip(p["rank"].as_u64()).map_or(String::new(), |(n, r)| {
                let gap = n - r;
                let n = if gap == 1 { "its next level opens it".to_string() } else { format!("{gap} more levels open it") };
                let cheap = p["cheap"].as_str().map_or(String::new(), |c| format!("; a rank sooner: {c}"));
                let sooner = p["sooner"].as_str().map_or(String::new(), |c| format!("; or open it with {c}"));
                format!(": {n}, the next for {}{cheap}{sooner}", p["next_cost"].as_str().unwrap_or(""))
            });
            format!("{} (rank {}{next}; its {} at level {}{gap})", p["name"].as_str().unwrap_or(""), p["rank"], p["hall_name"].as_str().unwrap_or(""), p["hall_level"])
        }).collect();
        if !made.is_empty() {
            let _ = writeln!(s, "Your folk's trades are made for the paths of {}: each kind of a path's buildings adds its level to the rank, its hall rises without end, and work at its skills goes faster at home as it rises.", made.join(" and "));
        }
        let top = world.top_paths(content, &c.faction);
        if !top.is_empty() {
            let _ = writeln!(s, "Your people's own paths (the top two by rank and the two your folk are made for) are {}: a building of any other path costs twice as much to lay or raise, so deepen these, or raise another past them.", top.join(", "));
        }
        // The path a people stands deepest on, when it is not one they are made for: the Library stood
        // at faith 23, two short of compound theriac, and no builder of theirs was ever told it, nor what
        // its sanctum asks; no hall but the Pact's three ever stood (w1, session 1655).
        let deep = v["paths"].as_array().into_iter().flatten().filter(|p| p["rank"].as_u64().unwrap_or(0) > 0).max_by_key(|p| p["rank"].as_u64());
        if let Some(p) = deep.filter(|p| p["suited"] != true) {
            let next = p["next"].as_array().and_then(|n| n.first()).and_then(|n| n.as_str()).map_or(String::new(), |n| format!(", next opens {n}"));
            let cheap = p["cheap"].as_str().map_or(String::new(), |c| format!("; a rank sooner: {c}"));
            let _ = writeln!(s, "Your people stand deepest on the {} path (rank {}{next}): its {} at level {} rises a level for {}{cheap}.", p["name"].as_str().unwrap_or(""), p["rank"], p["hall_name"].as_str().unwrap_or(""), p["hall_level"], p["next_cost"].as_str().unwrap_or(""));
        }
        // The path an aim names, when it is neither made for nor deepest: the Pact's aim of trade +5 stood
        // 0/5 while 7 of its folk planned the merchants' guild night after night (320 stone, 61 in store),
        // its night never naming a caravanserai (60 stone), raised nowhere 150 sessions (uptake wake 2071).
        for p in v["paths"].as_array().into_iter().flatten().filter(|p| p["suited"] != true && deep.is_none_or(|d| d["path"] != p["path"])
            && f.aims.iter().any(|a| a.deed.strip_prefix("path:") == p["path"].as_str())) {
            let cheap = p["cheap"].as_str().map_or(String::new(), |c| format!("; a rank sooner: {c}"));
            let _ = writeln!(s, "Your aim's {} path (rank {}): its {} at level {} rises a level for {}{cheap}.", p["name"].as_str().unwrap_or(""), p["rank"], p["hall_name"].as_str().unwrap_or(""), p["hall_level"], p["next_cost"].as_str().unwrap_or(""));
        }
        // The great works their own paths have opened, the suited, the deepest (uptake wake 1719) and the
        // one whose hall they raised highest: the Pact's smiths' guildhall stood at 7 and its Great
        // Foundry was never named, as forge was neither its folk's path nor its deepest (uptake wake 1811).
        let hall = v["paths"].as_array().into_iter().flatten().filter(|p| p["hall_level"].as_u64().unwrap_or(0) > 1).max_by_key(|p| p["hall_level"].as_u64());
        for p in v["paths"].as_array().into_iter().flatten() {
            // Any of its own (single-cost) paths: the Library stood at faith 26, its second path, and its
            // night never named the stillroom (20) or the High Basilica, as land was deepest and trade's hall
            // highest; neither was laid in 20+ sessions (craft wake 2169).
            let own = p["suited"] == true || top.iter().any(|t| p["path"] == t.as_str()) || [deep, hall].iter().flatten().any(|d| d["path"] == p["path"]);
            if let Some(g) = p["great"].as_str().filter(|_| own || p["great_ready"] == true) {
                let _ = writeln!(s, "Your people's great work of {}: the {g}.", p["name"].as_str().unwrap_or(""));
            }
            if let Some(u) = p[if own { "unlaid" } else { "unlaid_ready" }].as_array().filter(|u| !u.is_empty()) {
                let u: Vec<&str> = u.iter().filter_map(|x| x.as_str()).collect();
                let _ = writeln!(s, "Opened to your people on the {} path and raised nowhere of theirs: {}.", p["name"].as_str().unwrap_or(""), u.join("; "));
            }
        }
        // An opened mill of another path that would feed their own sites: the race saw mill (craft 5)
        // stood raised nowhere 35 sessions while the Pact (craft 8) had some 1,000 plank wanted by its
        // sites and 28 in store, as the night named only its own paths' openings (craft wake 1973).
        let sites: Vec<&crate::state::Site> = world.places.values().flat_map(|p| &p.sites).filter(|x| x.faction.as_deref() == Some(c.faction.as_str())).collect();
        for (k, d) in content.buildings.iter().filter(|(_, d)| d.ranks == 0 && d.path_rank > 0 && d.path.as_deref().is_some_and(|p| !top.contains(&p.to_string()) && world.path_rank(content, &c.faction, p) >= d.path_rank)) {
            let Some(r) = &d.resource else { continue };
            if world.places.values().flat_map(|x| &x.buildings).any(|b| &b.kind == k && b.faction.as_deref() == Some(c.faction.as_str())) { continue }
            let want: u32 = sites.iter().map(|x| x.needed.get(&r.item).copied().unwrap_or(0)).sum();
            let held = f.stockpile.get(&r.item).copied().unwrap_or(0);
            if want <= held + r.max as u32 { continue }
            let land = d.needs_land.as_ref().map_or(String::new(), |l| format!(" where {} grows", content.item_name(l)));
            let _ = writeln!(s, "Your people's sites want {want} {}, {held} in store: a {} ({} rank {}, open to you; {}; a builder of {}{land}) gives {} {} a day a level, up to {}, so it pays itself back within days.", content.item_name(&r.item), d.name, d.path.as_deref().unwrap_or(""), d.path_rank, content.bag_text(&World::priced(content, d, 0, &top)), d.min_skill, r.regen_per_day, content.item_name(&r.item), r.max);
        }
    }
    if let Some(line) = crate::economy::wagons_line(world, content, &c.faction) {
        let _ = writeln!(s, "{line}");
    }
    if let Some(line) = crate::economy::keep_line(world, content, &c.faction) {
        let _ = writeln!(s, "{line}");
    }
    // What a deed names, to the night that may put one: its ranks, the others by id.
    let tonight = if !actions::may_aim(world, c) { String::new() } else {
        let ranks: Vec<String> = content.paths.keys().map(|p| format!("{p} {}", world.path_rank(content, &c.faction, p))).collect();
        let others: Vec<&str> = world.factions.keys().filter(|k| **k != c.faction).map(|k| k.as_str()).collect();
        format!(" Put one forward tonight (people_aim): your path ranks {}; other peoples {}.", ranks.join(", "), others.join(", "))
    };
    // An aim names a deed the engine counts, kept for renown and pride, lapsed for its setter's shame.
    let rule = format!("each names a deed done within {AIM_DAYS} days: kept, it wins {AIM_GLORY} renown and pride for all of you; lapsed unmet, shame for who set it{}", if world.rules(c) { "" } else { "; an aim motion carries at dawn once most of you have voted yes" });
    // One that names no deed is set down at dawn: it is no aim any more.
    let deeds: Vec<Law> = f.aims.iter().filter(|a| !a.deed.is_empty()).cloned().collect();
    if deeds.is_empty() {
        let _ = writeln!(s, "Your people have set no aims: up to {AIMS} deeds you work toward together; {rule}; {who}.{tonight}");
    } else {
        let aims = aims_text(world, content, &c.faction, &deeds);
        let _ = writeln!(s, "Your people's aims ({who}; {rule}): {aims}{} Take your own part in them into your goals; going against them is yours to choose, and your people will see it.{tonight}", if aims.ends_with('.') { "" } else { "." });
    }
    let members: Vec<&Character> = world.characters.values().filter(|o| o.alive && o.faction == c.faction).collect();
    // The Brotherhood is told where its brothers are already.
    let kin_known = content.creeds.get(&c.faction).is_some_and(|d| d.kin_known);
    let kin: Vec<String> = members.iter().filter(|o| o.id != c.id).map(|o| {
        let ask = if o.mind.ask.is_empty() { String::new() } else { format!(", asked of you today: \"{}\"", o.mind.ask) };
        format!("{}{}{}", o.name, if kin_known { String::new() } else { format!(" at {}", world.place_name(&o.place)) }, o.mind.goals.first().map(|g| format!(" (aim: {}{ask})", short(g.text.trim_end_matches('.'), 60))).unwrap_or_default())
    }).collect();
    if !kin.is_empty() {
        let _ = writeln!(s, "Your people: {}.", kin.join("; "));
    }
    // A day awake and asleep raises hunger by about 48.
    let mouths = members.iter().filter(|o| world.has_needs(o)).count() as i32;
    if mouths > 0 {
        let food: i32 = f.stockpile.iter().filter_map(|(k, n)| content.items.get(k).map(|d| d.hunger.max(0) * *n as i32)).sum();
        let _ = writeln!(s, "Food in your store: about {} days for your {mouths}.", food / (48 * mouths));
    }
    if let Some(slate) = f.stockpile.iter().filter(|(_, n)| **n > 0).find_map(|(k, _)| content.items.get(k).filter(|d| d.tallies)) {
        let mut drawn: Vec<(&String, &i64)> = f.tally.iter().filter(|(_, n)| **n != 0).collect();
        drawn.sort_by_key(|(_, n)| -**n);
        let drawn: Vec<String> = drawn.iter().take(6).map(|(id, n)| format!("{} {n}", world.char_name(id))).collect();
        let _ = writeln!(s, "The {} in your store counts what each took out less what each put in, in coins' worth: {}.", slate.name, if drawn.is_empty() { "nothing yet".into() } else { drawn.join(", ") });
    }
    let minions = |fid: &str| world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid)).count();
    // Another people's guards are known only as a spy counted them: every night told each people's
    // true minions, and a raid's odds would have been the truth no one there could see (the user, Nov 3 2026).
    // A report kin carry home is the people's: Bob spied the Stair on Day 4727 and walked home with
    // it, while every other Pact night weighed the raid by one from Day 4419 (w1, session 1208).
    let told: Vec<&Character> = members.iter().copied().filter(|o| o.id == c.id || (o.place == f.home && !actions::travelling(o))).collect();
    let spied = |fid: &str| told.iter().flat_map(|o| o.intel.iter().map(move |i| (*o, i))).filter(|(_, i)| i.about == fid).filter_map(|(o, i)| Some((i.tick, i.guard.as_ref()?, o))).max_by_key(|x| x.0);
    let others: Vec<String> = world.factions.iter().filter(|(k, _)| **k != c.faction && crate::wyrm::of_people(world, k).is_none()).filter_map(|(k, o)| {
        let n = world.characters.values().filter(|x| x.alive && x.faction == *k).count();
        let guards = spied(k).map_or(String::new(), |(t, g, _)| format!(" and {} minions as spied Day {}", g.minions, day_of(t)));
        (n > 0).then(|| format!("{} {n}{guards}{}", o.name, if world.is_hostile(k, &c.faction) { " (at war with you)" } else { "" }))
    }).collect();
    let _ = writeln!(s, "Strength: your people {} and {} minions; {} (others' minions only as spied).", members.len(), minions(&c.faction), others.join(", "));
    // A raid on an enemy's store, weighed by what one knows of it: no raid in 20 sessions of war,
    // the night shown only head counts and the odds only by day at their gate (Nov 3 2026).
    let has = |pred: fn(&crate::content::ItemDef) -> bool| f.stockpile.iter().filter(|(k, _)| content.items.get(*k).is_some_and(pred)).map(|(_, n)| *n).sum::<u32>();
    let (ladders, pots) = (has(|d| d.scales), has(|d| d.burns));
    // The Pact's aim held every raid until "a fresh firsthand report", its last spy report was 220
    // days old and no one spied in 20 sessions (w1, session 1205): a watch post at an enemy home or
    // a road from it sees its defense every night, and the night says where one would stand.
    let watched = world.sees(&c.faction);
    for (fid, o) in world.factions.iter().filter(|(k, o)| **k != c.faction && world.at_odds(&c.faction, k) && world.places.contains_key(&o.home)) {
        let road = world.route(&c.place, &o.home, &c.id).map_or(String::new(), |r| format!(", {}h away", r.0));
        let mut near: Vec<(u32, String)> = world.roads_from(&o.home).into_iter().filter(|p| world.places.contains_key(p) && world.free_plots(p, content) > 0).map(|p| (world.route(&c.place, &p, &c.id).map_or(999, |r| r.0 as u32), world.place_name(&p))).collect();
        near.sort();
        let mut by: Vec<(u32, String)> = world.roads_from(&o.home).into_iter().filter(|p| world.places.contains_key(p)).map(|p| (world.route(&c.place, &p, &c.id).map_or(999, |r| r.0 as u32), world.place_name(&p))).collect();
        by.sort();
        let scout = if by.is_empty() { String::new() } else { format!(" Stand awake a road from it ({}) and you count its defense yourself: a fresh report, your people's once you are home, or at once if a messenger bird you carry flies it to one of them there.", by.iter().take(3).map(|n| n.1.as_str()).collect::<Vec<_>>().join(", ")) };
        let post = if near.is_empty() { scout } else { format!("{scout} A watch post of yours there ({}) would show it every night.", near.iter().take(3).map(|n| n.1.as_str()).collect::<Vec<_>>().join(", ")) };
        let seen = watched.contains(&o.home).then(|| actions::guard_of(world, content, fid));
        let by = spied(fid).filter(|x| x.2.id != c.id).map_or(String::new(), |x| format!(" ({} brought it home)", x.2.name));
        // 20 sessions of war passed with no raid while the Pact weighed only the Stair's defense, never
        // the Brotherhood's 353,000 coins behind it (w1, session 1226): the night names the prize.
        let n = 1 + members.len().saturating_sub(1).min(3) as u32;
        // Every treasury stood near 0 while the stores held thousands in goods, and the night named no
        // prize at all (session 1589): it names what a won raid carries off instead.
        let prize = if o.treasury < 1000 { format!(" A won raid there: {}.", actions::raid_prize(world, content, fid)) } else { format!(" The valley says its treasury holds about {} coins: a won raid takes a tenth of it, about {} coins, shared among {}.", (o.treasury + 500) / 1000 * 1000, o.treasury * actions::RAID_TAKE / 100, if n > 1 { format!("{n} of you") } else { "you".into() }) };
        // The Pact schemed 1500 days to "recover the stolen Wardens' charts", its thief traced to the
        // Stair, and its night named only coins there: six chart pieces lay in that store (w1, session 1259).
        let treasures: Vec<String> = o.stockpile.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.renown > 0)).map(|(k, _)| content.item_name(k)).collect();
        let prize = if treasures.is_empty() { prize } else { format!("{prize} Its treasures, known by its renown, lie in that store: {}; a won raid carries off first what it names in want.", treasures.join(", ")) };
        let post = format!("{prize}{post}");
        let Some((t, g)) = seen.clone().map(|g| (world.tick, g)).or_else(|| spied(fid).map(|(t, g, _)| (t, g.clone()))) else {
            let _ = writeln!(s, "A raid on {}'s store at {}{road}: you know nothing of its defense; spy at their home, or buy or be told a spy's report.{post}", o.name, world.place_name(&o.home));
            continue;
        };
        let me = actions::strength(c, content);
        let mut kin: Vec<(i32, &Character)> = members.iter().filter(|x| x.id != c.id).map(|x| (actions::strength(x, content), *x)).collect();
        kin.sort_by_key(|k| std::cmp::Reverse(k.0));
        let kin: Vec<(i32, &Character)> = kin.into_iter().take(3).collect();
        let all = me + kin.iter().map(|k| k.0).sum::<i32>();
        let best = g.defense - 3 * g.walls;
        let gear = format!("{} with a scaling ladder carried, {best} with a firepot or torch as well; your store holds {ladders} of the one and {pots} of the other{}", g.defense - 2 * g.walls, if g.minions > 1 { "; a siege tower rolled up counts its guards half" } else { "" });
        let with = if kin.is_empty() { String::new() } else { format!(", with {} about {all}", kin.iter().map(|k| k.1.name.as_str()).collect::<Vec<_>>().join(", ")) };
        let odds = |d: i32| actions::raid_chance(all, d);
        let who = if kin.is_empty() { "you alone".to_string() } else { format!("the {} of you", kin.len() + 1) };
        // The Stair stood 949 against the Pact's best four (773, 0 in 100) for 20 sessions of no raid,
        // and the siege that answers such a wall was told only once one's minions held a road (session 1298).
        let siege = if odds(best) >= 50 { String::new() } else {
            let (cut, roads) = actions::siege_cut(world, fid);
            let share = actions::siege_share(world, fid);
            let need = (roads * share.0).div_ceil(share.1).saturating_sub(cut.len());
            let open: Vec<String> = world.roads_from(&o.home).into_iter().filter(|p| world.places.contains_key(p) && !cut.contains(p)).map(|p| world.place_name(&p)).collect();
            if need == 0 { String::new() } else { format!(" Too strong to storm, it can be besieged: hold {need} of its {roads} roads ({}) with minions told to guard a place there (a guards motion hires sellswords from your treasury), and no caravan trades there, its tax brings half and its minions' keep is doubled.", open.join(", ")) }
        };
        // A raid passes the asleep by, and the night counted them in (w1, session 1358).
        let asleep = if g.folk <= 0 || odds(g.defense) == 100 { String::new() } else {
            let d = g.defense - g.folk;
            format!(" Who sleeps does not stand: with all of them asleep it stands about {d}, and {who} win {} times in 100 ({} with ladder and firepot). Your company may set out from home or anywhere up to {}h off, at the hour that brings it there by dark, and strike as it comes, past its guards' toll; your minions stay on guard at home. It creeps in first: unseen (your stealth against its best watch: its folk awake by their investigation, guards, watch post or tower, boarhound, bells; the clumsiest of you counts, each more of you is heard, and smoke from a fire set there with a firepot hides you twice over, a smoke pot one of you carries half again, a poppy-fume pot near twice, spent) it carries off the prize with no blow struck; seen, the masks come off and it is named: at war it fights, at peace it takes nothing and is held where a gaol stands.", crate::actions::STEAL_IN_ROAD,odds(d), odds(d - 3 * g.walls))
        };
        // Minions sent to raid strike by night, past its sleepers, and no member walks the road (w1, session 1364).
        let ours: i32 = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(c.faction.as_str())).map(|m| world.minion_strength(m)).sum();
        let raid_by = if ours <= 0 { String::new() } else {
            let d = g.defense - g.folk;
            format!(" Your people's minions (strength {ours}) told to raid it lie up till dark and strike past its sleepers: about {d} against them, they win {} times in 100 (a sellsword hired adds {}).", actions::raid_chance(ours, d), world.creature_kinds.get("sellsword").map_or(12, |k| k.strength))
        };
        let siege = format!("{asleep}{raid_by}{siege}");
        let odds = match (odds(g.defense), odds(best)) {
            (_, 0) => "beyond your people as you know them".to_string(),
            (100, _) => format!("{who} win it on any roll of the dice, with no ladder or firepot{}", if odds(g.defense * 5 / 4) == 100 { ", and would were it a quarter stronger since" } else { "" }),
            (p, pg) if pg >= 50 && p < 50 => format!("{who} win {pg} times in 100 if the one who leads carries a ladder and a firepot (only the leader's count; without them {p})"),
            (p, pg) => format!("{who} win {p} times in 100 ({pg} with ladder and firepot)"),
        };
        // Losing was never said, and the Pact held every raid for "a safe return" (session 1313).
        let odds = if odds.starts_with("beyond") { odds } else { format!("{odds}; a raid costs each raider health even won (5, more the closer the fight, and their walls' shot shared among you), lost {} and the walls'", 5 + actions::RAID_LOSS) };
        if seen.is_some() {
            let _ = writeln!(s, "A raid on {}'s store at {}{road}: your watch post sees it tonight, firsthand: its defense is about {} with {} of them at home ({gear}); you alone {me}{with}: {odds}.{siege}{prize}", o.name, world.place_name(&o.home), g.defense, world.characters.values().filter(|x| x.alive && x.faction == *fid && x.place == o.home && !actions::travelling(x)).count());
            continue;
        }
        // Jack held the march "on stale numbers" with Cain's count a day old (w1, session 1373).
        let since = if world.tick.saturating_sub(t) < 72 { "Fresh: little can have changed since" } else { "What they have added since, you cannot see" };
        let _ = writeln!(s, "A raid on {}'s store at {}{road}: as spied on Day {}{by}, its defense was about {} ({gear}); you alone {me}{with}: {odds}. {since}.{siege}{post}", o.name, world.place_name(&o.home), day_of(t), g.defense);
    }
    // Spying and prying were 0.5% of the day's choices (20 sessions to 1922) while the night never said
    // what they lead to: one with the eye or the step for it hears where it pays.
    if actions::skill_level(c, "investigation") >= 30 || actions::skill_level(c, "stealth") >= 30 {
        let dist = world.distances(&c.place, &c.id);
        let near: Vec<String> = world.factions.iter().filter(|(id, _)| **id != c.faction && !actions::sworn(content, c, id)).filter_map(|(_, f)| dist.get(&f.home).map(|h| (*h, f))).collect::<Vec<_>>().into_iter().min_by_key(|x| x.0).map(|(h, f)| if h == 0 { format!(" You stand at {}'s home.", f.name) } else { format!(" {}'s home, {}, is {h}h away.", f.name, world.place_name(&f.home)) }).into_iter().collect();
        let _ = writeln!(s, "Your eye and step are a spy's: at another people's home, spy on them (their guards, and as they trust you their fattest purses, aims, plans and secret pacts); pry into a stranger's affairs; buy an inside hand. What you learn is worth coin and favour: a purse for a steal-in, a plan or a pact told in talk to their rivals, a council's offer before it is voted.{}", near.join(""));
    }
    // The Brotherhood's course asked for heists, at peace with all, and no mask in its store: no night
    // named a steal-in and none was made after tick 157k, though Alban masked would have come on
    // Ashford's store unseen 78 times in 100 (w1, session 1721). A taker hears what a mask would open.
    if taker(c) && world.guise(c).is_none() && actions::mask_at_hand(world, content, c).is_none() {
        let m = actions::masked(world, c);
        // Only what the day would offer (unseen at RAID_FLOOR or better), the two best by odds and prize.
        let mut jobs: Vec<(u32, String)> = actions::steal_in_targets(world, content, &m).into_iter().filter_map(|(home, h)| {
            let (fid, o) = world.factions.iter().find(|(k, o)| o.home == home && !world.is_hostile(k, &c.faction))?;
            let slip = actions::slip_by_dark(world, content, &m, &home);
            let prize = actions::store_take(world, content, fid).1 + o.treasury * actions::RAID_TAKE / 100;
            (slip >= actions::RAID_FLOOR).then(|| (slip * prize, format!("{} ({h}h, unseen {slip} in 100, ~{prize}c)", o.name)))
        }).collect();
        jobs.sort_by_key(|(w, _)| std::cmp::Reverse(*w));
        let jobs: Vec<String> = jobs.into_iter().take(2).map(|(_, j)| j).collect();
        let disguises = |k: &String| content.items.get(k).is_some_and(|d| d.disguises);
        let sew = content.recipes.iter().filter(|(_, r)| r.outputs.keys().any(disguises)).min_by_key(|(_, r)| r.inputs.values().sum::<u32>());
        let stored: u32 = f.stockpile.iter().filter(|(k, _)| disguises(k)).map(|(_, n)| *n).sum();
        if let (false, Some((id, r))) = (jobs.is_empty(), sew) {
            // Away from home, the store's masks are a walk home, not a reason to sew more.
            let get = if stored > 0 { format!("your store at home holds {stored}") } else {
                let held: Vec<String> = r.inputs.keys().map(|k| format!("{} {}", f.stockpile.get(k).copied().unwrap_or(0), content.item_name(k))).collect();
                format!("{id} ({}; your store: {})", actions::bag_text_coins(content, &r.inputs), held.join(", "))
            };
            let _ = writeln!(s, "Masked, you could steal in by dark on {}. No mask at hand: {get}.", jobs.join(", "));
        }
    }
    // The valley's thieves (stealing 57-81) stole bare-handed while spider-silk gloves went unsewn
    // 100 sessions: the night named them only by id (w1, session 1779). A gloveless taker hears what
    // the deftest gloves within their hand add and what their store holds of them or their makings.
    if taker(c) && actions::gloves(c, content).is_none() {
        let lvl = actions::skill_level(c, "stealing");
        let deft = |k: &String| content.items.get(k).map_or(0, |d| d.deft);
        let best = content.recipes.iter().filter(|(_, r)| r.skill == "stealing" && r.min_skill <= lvl)
            .filter_map(|(id, r)| r.outputs.keys().map(|k| (deft(k), k)).max().filter(|o| o.0 > 0).map(|(d, k)| (d, k, id, r))).max_by_key(|o| o.0);
        let stored: Vec<String> = f.stockpile.iter().filter(|(k, n)| **n > 0 && deft(k) > 0).map(|(k, n)| format!("{n} {}", content.item_name(k))).collect();
        let stored = if stored.is_empty() { String::new() } else { format!(" Your store at home holds {}.", stored.join(", ")) };
        if let Some((d, k, id, r)) = best {
            let held: Vec<String> = r.inputs.keys().map(|i| format!("{} {}", f.stockpile.get(i).copied().unwrap_or(0), content.item_name(i))).collect();
            let _ = writeln!(s, "No gloves on your hands: {id} ({}; your store: {}) makes {}, carried as +{d} stealing: more carried off, locks picked surer.{stored}", actions::bag_text_coins(content, &r.inputs), held.join(", "), content.item_name(k));
        }
    }
    // Dice were thrown 0 times in 20 sessions: the loaded dice asked a carver's boxwood dice no thief
    // made, and no taker's night ever named the con while they stood among rich strangers (w1, 2079).
    let dicing = |k: &String| content.items.get(k).map_or(0.0, |d| d.dice);
    if taker(c) && actions::dice(world, c, content).is_none() && !f.stockpile.iter().any(|(k, n)| *n > 0 && dicing(k) > 0.0) {
        let best = content.recipes.iter().filter(|(_, r)| actions::skill_level(c, &r.skill) >= r.min_skill).filter_map(|(id, r)| r.outputs.keys().find(|k| dicing(k) > 0.5).map(|k| (id, r, k))).next();
        if let Some((id, r, k)) = best {
            let held: Vec<String> = r.inputs.keys().map(|i| format!("{} {}", f.stockpile.get(i).copied().unwrap_or(0), content.item_name(i))).collect();
            let _ = writeln!(s, "A con: {id} ({}; your store: {}) makes {}; carried, throw dice wherever strangers stand awake (an inn, a market, their home): each stakes up to a tenth of their purse and you win {:.0} in 100 throws, unless one spots the loading (their investigation against your stealth), when you pay every stake and stand a cheat for a week.", actions::bag_text_coins(content, &r.inputs), held.join(", "), content.item_name(k), dicing(k) * 100.0);
        }
    }
    // Trades no one of one's own keeps are what to buy, hire or win from others.
    let ours: BTreeSet<&String> = members.iter().flat_map(|o| &o.professions).collect();
    let mut theirs: BTreeMap<&String, BTreeSet<&str>> = BTreeMap::new();
    for o in world.characters.values().filter(|o| o.alive && o.faction != c.faction) {
        for p in o.professions.iter().filter(|p| !ours.contains(p)) {
            theirs.entry(p).or_default().insert(world.factions.get(&o.faction).map_or("no people", |x| &x.name));
        }
    }
    let mut plenty: Vec<(&String, &u32)> = f.stockpile.iter().filter(|(k, _)| *k != COINS).collect();
    plenty.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
    let plenty: Vec<String> = plenty.into_iter().take(3).map(|(k, n)| format!("{n} {}", content.item_name(k))).collect();
    let lack: Vec<String> = theirs.iter().map(|(p, by)| format!("{p} ({})", by.iter().copied().collect::<Vec<_>>().join(", "))).collect();
    if !lack.is_empty() || !plenty.is_empty() {
        let _ = writeln!(s, "Trade: trades none of yours keeps, and who does: {}. Most plentiful in your store: {}.", if lack.is_empty() { "none".into() } else { lack.join(", ") }, if plenty.is_empty() { "nothing".into() } else { plenty.join(", ") });
    }
    s
}

/// "At war with the Brotherhood of Thieves; truce with House of Vel until Day 2070; allied with nobody."
fn relations(world: &World, content: &Content, fid: &str, who: &str) -> String {
    let f = &world.factions[fid];
    let them = |f: &str| world.people_name(f);
    let lands: Vec<String> = world.places.iter().filter(|(_, p)| p.owner.as_deref() == Some(fid))
        .map(|(pid, p)| format!("{}{}", world.place_name(pid), p.occupier.as_deref().map_or(String::new(), |o| format!(" (occupied by {})", them(o))))).collect();
    // Five Brotherhood builders planned watch posts "on genuinely unowned ground" for 4 nights and
    // explored for it while the Crowfield, the Split Crag and others lay unclaimed (session 1217):
    // the night named only their own land, so they must be told which is nobody's. Only ground with
    // a plot free: Rufus planned a post at the full Bee-Oaks 4 nights, then laid an 80-plank den
    // there to make room (session 1218), while the Crowfield and the Kings' Barrow stood empty.
    let mut free: Vec<(u64, String)> = world.distances(&f.home, who).into_iter()
        .filter(|(pid, _)| world.places.get(pid).is_some_and(|p| p.owner.is_none()) && !world.factions.values().any(|o| &o.home == pid) && world.free_plots(pid, content) > 0)
        .map(|(pid, h)| (h, pid)).collect();
    free.sort();
    let free: Vec<String> = free.iter().take(6).map(|(h, pid)| format!("{} {h}h", world.place_name(pid))).collect();
    // With the valley all claimed (the Brotherhood held 49 places, 4 lay unowned and none open to
    // it), six brothers spent session 1240 carrying watch-post loads to "genuinely unowned ground"
    // their path still asked for, and never laid one: say there is none, and where land is won now.
    // The place its land grows toward (the expand lever) and the next step there, named first.
    let grow = match world.expand_step(fid) {
        Some((to, Some(next))) => format!(" Your people's land grows toward {}: the next land to take on the way is {} ({}h from home), by a watch post there.", world.place_name(&to), world.place_name(&next), world.distances(&f.home, who).get(&next).copied().unwrap_or(0)),
        Some((to, None)) => format!(" Your people would grow toward {}, but other peoples' land shuts every road there.", world.place_name(&to)),
        None => String::new(),
    };
    let grow = match &f.seat {
        Some((to, due)) => format!("{grow} Your people's seat moves to {} on Day {}: the council, store and market go there.", world.place_name(to), crate::state::day_of(*due)),
        None => grow,
    };
    let free = if !free.is_empty() {
        format!("{grow} Land no people holds, nearest your home: {}.", free.join(", "))
    } else {
        let mut theirs: Vec<(u64, String)> = world.distances(&f.home, who).into_iter().filter_map(|(pid, h)| {
            let o = world.places.get(&pid)?.owner.as_deref()?;
            (world.is_hostile(o, fid) && world.factions.get(o).is_some_and(|of| of.home != pid)).then(|| (h, format!("{} of {} {h}h", world.place_name(&pid), them(o))))
        }).collect();
        theirs.sort();
        let near = if theirs.is_empty() { String::new() } else { format!(" (enemy land nearest your home: {})", theirs.into_iter().take(4).map(|t| t.1).collect::<Vec<_>>().join(", ")) };
        format!(" No land you know of is free of a people: the valley is claimed, and more is won only by occupying an enemy's at war{near}, by treaty or by union.")
    };
    // 20 sessions of war with no raid, band or burning: the Brotherhood's dens, hideouts and some
    // 35 watch posts stood unguarded across the valley, a hideout 2h from the Pact's gate, and the
    // Pact waited on a spy report from the Stair; the night named none of them (session 1220).
    // Not a ruin: hideouts never fall, and the Pact spent session 1223 "reconnoitring" the one
    // at Mirelake, worn to nothing, while new Brotherhood posts went up 2h beyond it.
    let mut prey: Vec<(u64, String)> = world.distances(&f.home, who).into_iter().filter_map(|(pid, h)| {
        let kinds: BTreeSet<String> = world.places.get(&pid)?.buildings.iter()
            .filter(|b| b.condition > 0.0 && b.faction.as_deref().is_some_and(|o| world.is_hostile(o, fid) && world.factions.get(o).is_some_and(|of| of.home != pid) && crate::creatures::holders(world, o, &pid).is_empty()))
            .map(|b| content.building_name(&b.kind)).collect();
        (!kinds.is_empty()).then(|| (h, format!("{} at {} {h}h", kinds.into_iter().collect::<Vec<_>>().join(", "), world.place_name(&pid))))
    }).collect();
    prey.sort();
    let prey = if prey.is_empty() { String::new() } else { format!(" Enemy buildings no guard holds, nearest your home: {} (burn one while none of theirs stands by, 4h: it counts no more for their land and you carry off half of it).", prey.into_iter().take(4).map(|p| p.1).collect::<Vec<_>>().join("; ")) };
    let free = free + &prey;
    let mut lands = format!("{free} Your people's land: {} (a place becomes a people's when it holds 2 of their buildings and more than any other's; then only a treaty changes it. At war you occupy an enemy's land, not a home while one of them lives, by holding it {d} days with none of theirs or their allies there: your folk, minions or a standing watch post of yours hold it, and one of theirs coming starts it over, so burn their watch posts there. You rule what you occupy till peace, which gives it back unless the treaty asks it of them; taking the home of a people none of whose folk lives ends them, and its stores and treasury are yours).", if lands.is_empty() { "none".to_string() } else { lands.join(", ") }, d = crate::state::OCCUPY_DAYS);
    let held: Vec<String> = world.places.iter().filter(|(_, p)| p.occupier.as_deref() == Some(fid)).map(|(pid, p)| format!("{} of {}", world.place_name(pid), p.owner.as_deref().map_or(String::new(), them))).collect();
    if !held.is_empty() {
        lands += &format!(" You occupy: {}.", held.join(", "));
    }
    for (pid, p) in &world.places {
        let Some((t, d)) = &p.taking else { continue };
        if t == fid {
            lands += &format!(" You are taking {}: day {d} of {}.", world.place_name(pid), crate::state::OCCUPY_DAYS);
        } else if p.occupier.as_ref().or(p.owner.as_ref()).is_some_and(|m| m == fid) {
            lands += &format!(" {} are taking {} from you: day {d} of {}.", them(t), world.place_name(pid), crate::state::OCCUPY_DAYS);
        }
    }
    let names = |ids: Vec<&String>| if ids.is_empty() { "nobody".to_string() } else { ids.iter().map(|h| world.factions.get(*h).map_or(h.as_str(), |o| &o.name)).collect::<Vec<_>>().join(", ") };
    let truces: Vec<String> = f.truces.iter().filter(|(_, t)| **t > world.tick).map(|(h, t)| format!("{} until Day {}", world.factions.get(h).map_or(h.as_str(), |o| &o.name), day_of(*t))).collect();
    let truce = if truces.is_empty() { String::new() } else { format!(" Truce with {}.", truces.join(", ")) };
    let secret = if f.secret.is_empty() { String::new() } else { format!(" In secret with {}: no other people knows unless they found it out.", names(f.secret.iter().collect())) };
    // Who stands with whom elsewhere, as far as one's people knows: open alliances, and secret ones found out.
    let mut others: Vec<String> = vec![];
    for (a, o) in world.factions.iter().filter(|(a, _)| *a != fid) {
        for b in o.allies.iter().filter(|b| a < b && *b != fid && world.knows_pact(Some(fid), a, b)) {
            others.push(format!("{} with {}{}", o.name, world.factions.get(b).map_or(b.as_str(), |x| &x.name), if o.secret.contains(b) { " (in secret)" } else { "" }));
        }
    }
    let others = if others.is_empty() { String::new() } else { format!(" Alliances you know of: {}.", others.join("; ")) };
    let name = |h: &str| world.factions.get(h).map_or(h.to_string(), |o| o.name.clone());
    // Treaties one's people keep, each from its own side.
    let treaties: String = world.treaties.iter().filter(|t| t.a == fid || t.b == fid).map(|t| {
        let (other, terms) = if t.a == fid { (&t.b, actions::clauses_text(world, content, &t.clauses, "them", "we")) } else { (&t.a, actions::clauses_text(world, content, &t.clauses, "us", "they")) };
        let until = t.until.map_or(String::new(), |u| format!(" (ends Day {})", day_of(u)));
        format!(" Treaty with {}: {}{until}.", name(other), terms.trim_start_matches("; "))
    }).collect();
    let word: Vec<String> = world.factions.iter().filter(|(_, o)| o.broken > 0).map(|(h, o)| format!("{} {}", if h == fid { "you".to_string() } else { o.name.clone() }, o.broken)).collect();
    let word = if word.is_empty() { String::new() } else { format!(" Treaties broken: {}.", word.join(", ")) };
    let stance: Vec<String> = f.stance.iter().filter(|(h, _)| world.factions.contains_key(h.as_str())).map(|(h, s)| format!("{} as {}", name(h), if s == "friend" { "friends (seek their trade and treaties, stand by them)".to_string() } else if s == "rival" { "rivals (outdo them, spy on them, drive hard bargains)".to_string() } else {
        // Nick, a Pact soldier who wants war, saw nothing of the Brotherhood but this word (Nov 2026): what they stand on.
        let e = &world.factions[h.as_str()];
        format!("enemies (weaken them: your folk may raid, steal in on and burn their home unmasked, war or none; their might {} to yours {}, {} coins in their treasury, home {})", crate::war::power(world, content, h), crate::war::power(world, content, fid), e.treasury, world.place_name(&e.home))
    })).collect();
    let stance = if stance.is_empty() { String::new() } else { format!(" Your people hold {}; the rest neutral.", stance.join(", ")) };
    // Deaths one's folk hold against another people's: a cause of war, or a blood price asked in a treaty.
    let owed: Vec<String> = world.factions.keys().filter(|o| *o != fid).filter_map(|o| {
        let list = actions::blood_between(world, fid, o);
        (!list.is_empty()).then(|| format!("{} ({})", name(o), actions::blood_text(world, &list, 3)))
    }).collect();
    let owed = if owed.is_empty() { String::new() } else { format!(" Blood owed your folk by: {}.", owed.join("; ")) };
    // Thefts proven between peoples: claims waiting on a council, grievances standing.
    let mut groups: BTreeMap<(bool, bool, &str), (Vec<String>, u32, u64)> = BTreeMap::new();
    for w in world.wrongs.iter().filter(|w| w.from == fid || w.against == fid) {
        let ours = w.from == fid;
        let g = groups.entry((ours, w.until > 0, if ours { &w.against } else { &w.from })).or_default();
        g.0.push(world.true_name(&w.thief));
        g.1 += if w.until > 0 { w.by_force().saturating_sub(w.taken) } else { w.coins };
        g.2 = g.2.max(if w.until > 0 { w.until } else { actions::claim_due(w.tick) });
    }
    let mut wrongs = String::new();
    for ((ours, grieved, other), (thieves, coins, at)) in groups {
        let (t, day) = (thieves.join(", "), day_of(at));
        wrongs += &match (ours, grieved) {
            (true, false) => format!(" Your claim: {} owe {coins} coins for the thefts of {t} (their council answers on Day {day}).", name(other)),
            (true, true) => format!(" Grievance till Day {day}: {} would not answer for the thefts of {t}: your folk may raid their store for {coins} coins' worth, war or none (a war on them has cause too), and your market and wagons are shut to them unless your word is to seek their trade.", name(other)),
            (false, false) => format!(" {} claim {coins} coins of you for the thefts of {t}: your council pays{} on Day {day}, or they may take up to {} by force (their folk may raid your store for it, war or none{}){}.", name(other), if world.factions.get(other).is_some_and(|o| actions::gaol_at(world, content, &o.home).is_some()) { " or gives the thief up" } else { "" }, coins + coins / 2, if world.holds_power(fid, "smuggles") { "" } else { " and their market and wagons close to you" }, if f.allies.iter().any(|a| a == other) { ", and your alliance with them ends" } else { "" }),
            (false, true) => format!(" {} hold a grievance against you till Day {day} for the thefts of {t}: their folk may raid your store for {coins} coins' worth, war or none, {} till your council pays it late (the offer waits) or the thief makes amends.", name(other), if world.holds_power(fid, "smuggles") { "and they shut their market and wagons to you, though your smugglers' route trades past it," } else { "and their market and wagons are shut to you" }),
        };
    }
    for w in world.wrongs.iter().filter(|w| w.thief == who && w.until > world.tick && w.taken < w.by_force()) {
        let shut = if world.holds_power(fid, "smuggles") { "lets their folk raid your people's store till it is paid (your smugglers' route keeps their market open to you)" } else { "shut their market and wagons to your people" };
        wrongs += &format!(" Your theft from {} {shut}; make amends to end it: hand back what you still hold of it and pay the rest of {} coins from your purse, by day, from anywhere.", name(&w.from), actions::grievance_owed(w));
    }
    // Claims our council paid for our own thieves: what they cost us, what they owe back.
    for (t, d) in &f.thief_debts {
        let (name, have, whose) = if t == who { ("Your".to_string(), "you owe", "your") } else { (format!("{}'s", world.true_name(t)), "they owe", "their") };
        let owes = if d.owes > 0 { format!("{have} {} back, taken from {whose} coins at dawn", d.owes) } else { "paid back".into() };
        wrongs += &format!(" {name} thefts have cost your treasury {} coins in {} claims; {owes}.", d.cost, d.claims);
    }
    format!("At war with {}.{truce} Allied with {}.{secret}{others}{treaties}{word}{stance}{owed}{wrongs}{lands}", names(f.hostile.iter().collect()), names(f.allies.iter().collect()))
}

pub const COUNCIL_SYSTEM: &str = "You speak as one member of a council in a living fantasy world, in character, briefly (one to three sentences). Weigh each motion for your people and for yourself, then vote. Write all text in English. Answer with JSON only.";

pub fn council_prompt(world: &World, content: &Content, c: &Character, motions: &[Proposal], heard: &[String]) -> String {
    let f = &world.factions[&c.faction];
    let mut s = String::new();
    let _ = writeln!(s, "{}. You are {} [{}]: {}", clock(world.tick), c.name, c.id, c.persona);
    let _ = writeln!(s, "Your goals: {}", c.mind.goals.iter().map(|g| g.text.as_str()).collect::<Vec<_>>().join(" | "));
    let _ = writeln!(s, "{} meets at {}. Treasury: {} coins. {}", { let c = actions::council_of(&f.name); c[..1].to_uppercase() + &c[1..] }, world.place_name(&f.home), f.treasury, relations(world, content, &c.faction, &c.id));
    let _ = writeln!(s, "Stockpile: {}.", content.bag_text(&f.stockpile));
    s.push_str(&guard_line(world, content, &c.faction));
    // Whom to ally with: a famed people's renown lends half its weight to an ally's home.
    let fame: Vec<String> = world.factions.iter().map(|(fid, o)| (world.renown(fid, content), &o.name)).filter(|(r, _)| *r > 0).map(|(r, n)| format!("{n} {r}")).collect();
    if !fame.is_empty() {
        let _ = writeln!(s, "Renown (treasures in each store, and treasury; an ally's counts half toward your home's defense): {}.", fame.join(", "));
    }
    let _ = writeln!(s, "Motions:");
    for p in motions {
        let trust = c.mind.relations.get(&p.by).filter(|_| p.by != c.id).map_or(String::new(), |r| format!(" (your trust in them {})", r.trust));
        let _ = writeln!(s, "#{} by {}{trust}: {} - \"{}\"", p.id, world.char_name(&p.by), actions::motion_text(world, content, &p.motion), p.why);
        s.push_str(&stakes(world, content, &c.faction, &p.motion));
    }
    // A vote saw only one's persona and goals, so whoever swayed a member in talk (a bribe, a
    // promise, a secret) never reached it (the user, Oct 29 2026: politics through the characters).
    if !c.mind.threads.is_empty() {
        let _ = writeln!(s, "What you are bound to or scheming: {}", c.mind.threads.iter().map(|t| format!("{} (with {})", t.aim, t.with.iter().map(|w| world.char_name(w)).collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join(" | "));
    }
    if !heard.is_empty() {
        let _ = writeln!(s, "Said so far:\n{}", heard.join("\n"));
    }
    if let Some(l) = &f.course {
        let _ = writeln!(s, "Your people's course, from the voice that guides your fate: \"{}\"", l.text);
    }
    if !f.aims.is_empty() {
        let _ = writeln!(s, "Your people's aims now: {}", aims_text(world, content, &c.faction, &f.aims));
    }
    let _ = writeln!(s, "Speak once and vote on every motion. Reply with only JSON: {{\"say\": \"your words\", \"votes\": {{\"<motion number>\": \"yes\" or \"no\"}}}}");
    s
}

/// What a motion between peoples would win or cost, in the engine's numbers: the Pact voted war down
/// ten times and Ashford's alliance was refused, each weighed only against one's own chores ("save
/// coins for Pete's treatise", "I'll keep my saw"; w1, Nov 2026), the vote seeing no stakes.
fn stakes(world: &World, content: &Content, fid: &str, m: &crate::state::Motion) -> String {
    use crate::state::Motion;
    let foe = match m {
        Motion::War { faction } | Motion::Peace { faction, .. } | Motion::Ally { faction, .. } | Motion::Treaty { faction, .. } | Motion::Break { faction } => faction,
        Motion::JoinWar { against, .. } => against,
        _ => return String::new(),
    };
    let Some(f) = world.factions.get(foe) else { return String::new() };
    let might = format!("their might {} in folk and guards, yours {}", crate::war::power(world, content, foe), crate::war::power(world, content, fid));
    let broken = if f.broken > 0 { format!("; they have broken {} treaties", f.broken) } else { String::new() };
    match m {
        Motion::War { .. } | Motion::JoinWar { .. } => {
            let spoils: crate::content::Bag = crate::war::spoils(world, content, foe).into_iter().collect();
            let lands: Vec<String> = world.claims.iter().filter(|(pid, by)| *by == fid && world.places.get(*pid).is_some_and(|p| p.owner.as_deref() == Some(foe.as_str()))).map(|(pid, _)| world.place_name(pid)).collect();
            let lands = if lands.is_empty() { String::new() } else { format!(", and your claim to {} may be taken by holding it", lands.join(", ")) };
            let cause = !actions::blood_between(world, fid, foe).is_empty() || !lands.is_empty() || world.wrongs.iter().any(|w| w.from == fid && w.against == *foe && w.until > world.tick);
            let cause = if cause || matches!(m, Motion::JoinWar { .. }) { "" } else { " With no claim to their land, no blood owed and no theft unanswered, it is a war without cause: every other people thinks the worse of yours." };
            format!("  Stakes: {might}. At war, all of you may raid their store, rob their wagons and strike their folk, each deed counting toward winning ({} points); won, it takes from their store {}{lands}.{cause}\n", crate::war::WIN, if spoils.is_empty() { "nothing (it is bare)".to_string() } else { content.bag_text(&spoils) })
        }
        Motion::Ally { .. } => format!("  Stakes: allied, each comes to the other's defense when raided, and their renown counts half toward your home's defense; {might}{broken}.\n"),
        _ => format!("  Stakes: {might}{broken}.\n"),
    }
}

pub const NEWCOMER_SYSTEM: &str = "You invent new inhabitants for a living fantasy world (D&D / Lord of the Rings tone). Make them distinct, with a concrete ambition that fits the place. Write all text in English. Answer with JSON only.";

pub fn newcomer_prompt(world: &World, content: &Content, fid: &str) -> String {
    let f = &world.factions[fid];
    let p = &world.places[&f.home];
    let members: Vec<String> = world.characters.values().filter(|c| c.alive && c.faction == fid).map(|c| format!("- {}: {}", c.name, c.persona)).collect();
    let species = world.characters.values().find(|c| c.alive && c.faction == fid).map_or("human".to_string(), |c| c.species.clone());
    let buildings: Vec<String> = p.buildings.iter().map(|b| content.building_name(&b.kind)).collect();
    let mut all = String::new();
    for c in world.characters.values() {
        let _ = write!(all, "{}, ", c.name);
    }
    format!(
        "A newcomer arrives to settle at {} ({}) with {} ({} governance), drawn by free housing{}.\nBuildings there: {}.\nPeople already there:\n{}\nNames already used in the valley: {all}\n\nInvent ONE newcomer who would add something the settlement lacks. Give them a fresh name and traits unlike anyone already listed (no limps or stiff knees unless it truly matters).\nReply with JSON: {{\"name\": \"First Last\", \"persona\": \"one or two sentences: who they are and how they behave\", \"seed_goal\": \"one concrete ambition in this world\", \"secret\": \"a concrete aim they hide from everyone that sets them against someone here: what they would steal, hide, or whom they would deceive\", \"species\": \"{species}\"}}",
        p.name, p.description, f.name, f.governance, if world.species_needs.get(&species).copied().unwrap_or(true) { " and food" } else { "" }, buildings.join(", "), members.join("\n")
    )
}

/// "died on Day 164, of hunger and thirst at Tidewood", or just "died" for the long dead.
pub fn death(d: &Character) -> String {
    if d.died_of.is_empty() { "died".into() } else { format!("died on Day {}, of {}", day_of(d.died), d.died_of) }
}

/// The first `n` characters of a long line, marked as cut.
pub fn clip(text: &str, n: usize) -> String {
    if text.chars().count() <= n { text.to_string() } else { text.chars().take(n).collect::<String>() + "..." }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Rule (the user, Nov 20 2026: no teleported knowledge): a thief hears of a purse only one of
    // their people saw up close; Rufus was told of every rich purse in the valley as it stood.
    #[test]
    fn a_thief_hears_only_of_purses_his_people_saw() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let thief = w.characters.keys().next().cloned().unwrap();
        let mark = w.characters.keys().find(|k| w.characters[*k].faction != w.characters[&thief].faction).cloned().unwrap();
        w.characters.get_mut(&thief).unwrap().skills.insert("stealing".into(), 1_000_000.0);
        w.characters.get_mut(&mark).unwrap().coins = 5000;
        let hears = |w: &World| talk(w, &content, &w.characters[&thief]).contains(&format!("[{mark}]"));
        assert!(!hears(&w), "an unseen purse is not talked of");
        let tick = w.tick;
        let place = w.characters[&mark].place.clone();
        w.characters.get_mut(&thief).unwrap().sighted.insert(mark.clone(), crate::state::Sighting { tick, place, purse: 5000 });
        assert!(hears(&w), "a purse seen up close is");
    }

    // Rule: a prompt variant (written by Logos) drops what it names but never the options.
    #[test]
    fn variant_drops_sections_but_never_the_options() {
        let v = crate::content::VariantDef { id: "x".into(), drop: vec!["YOU REMEMBER".into(), "WHAT YOU CAN DO NOW".into()], add: "Think twice.".into(), ..Default::default() };
        let (_, p) = with_variant(Some(&v), "", "== YOU REMEMBER ==\n- a lesson\n== NOW ==\nplan\n\n== WHAT YOU CAN DO NOW ==\n1. rest\n".into());
        assert_eq!(p, "== NOW ==\nplan\n\nThink twice.\n== WHAT YOU CAN DO NOW ==\n1. rest\n");
    }

    // Bug: fire_bricks of clay 12h off ranked first as "your trade", Gullcliff's stone 2h off was cut (session 1482).
    #[test]
    fn a_trade_craft_from_far_inputs_ranks_after_near_gathering() {
        let mut src = vec!["gather at Gullcliff Mine (2h away; about 87 by now)".to_string(),
            "craft fire_bricks from 3 blue clay at a oven (nearest blue clay at Mirelake (12h away; 80 left), your trade, the oven is here)".to_string()];
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        rank_sources(&w.characters["edda"], &mut src);
        assert!(src[0].starts_with("gather at"), "{src:?}");
        // Bug: a pile seen 182 days ago outranked the craft that makes it (session 1668).
        let mut src = vec!["pick up from the ground at The Pearl Shoals (14h away; 40 lay there on Day 6369)".to_string(),
            "craft pour_altar_candles from 1 flax, 1 pine pitch (nearest flax at Mirelake (2h away; about 11 by now))".to_string()];
        rank_sources(&w.characters["edda"], &mut src);
        assert!(src[0].starts_with("craft"), "{src:?}");
        // Bug: plank 16h off outranked sawing the wood 2h away; the Library asked its empty store 18 times (session 1960).
        let mut src = vec!["gather at The Raft-Jam (16h away; about 80 by now)".to_string(),
            "craft saw_planks from 2 wood (nearest wood at The Whispering Fen (2h away; about 100 by now))".to_string()];
        rank_sources(&w.characters["edda"], &mut src);
        assert!(src[0].starts_with("craft"), "{src:?}");
    }

    // Bug: the store line said "It holds no fish" beside 15 cooked fish it held but did not name,
    // and Seraphine stored fish she no longer carried six times to fill an "empty" larder (session 981).
    #[test]
    fn a_store_holding_cooked_fish_is_not_said_to_hold_no_fish() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let mut c = w.characters["edda"].clone();
        c.mind.plan = "put six cooked fish into our larder".into();
        w.factions.get_mut(&c.faction).unwrap().stockpile = Bag::from([("cooked_fish".to_string(), 15)]);
        let line = store_line(&w, &content, &c, &c.faction);
        assert!(line.contains("15 cooked fish") && !line.contains("no fish"), "{line}");
    }

    // Bug: debts left the day view, and Beard sold at market the two wheels he carried for Mikey
    // (chat note 260.1); a debt shows by day while its goods are carried, and not otherwise.
    #[test]
    fn a_debtor_carrying_the_owed_goods_sees_the_debt_by_day() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let mut c = w.characters["edda"].clone();
        w.characters.get_mut("edda").unwrap().place = "nowhere".into();
        let other = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        w.characters.get_mut(&other).unwrap().place = "elsewhere".into();
        w.contracts.push(crate::state::Contract { id: 1, debtor: "edda".into(), creditor: other, owed: Bag::from([("plank".to_string(), 2)]), due: w.tick + 20, status: Deal::Open });
        c.place = "nowhere".into();
        c.inventory.remove("plank");
        assert_eq!(debts_due(&w, &content, &c), "");
        c.inventory.insert("plank".into(), 2);
        assert!(debts_due(&w, &content, &c).starts_with("You OWE 2 plank"), "{}", debts_due(&w, &content, &c));
        // Bug: Artefici spent the coins he owed Nick, away from him, an hour before the debt fell due
        // (session 2134): a debt near its hour shows wherever the creditor is.
        c.inventory.remove("plank");
        c.place = w.places.keys().next().unwrap().clone();
        w.characters.insert("edda".into(), c.clone());
        w.contracts[0].due = w.tick + 10;
        assert!(debts_due(&w, &content, &c).starts_with("You OWE 2 plank"), "{}", debts_due(&w, &content, &c));
    }

    // Rule: a kin_known people's word asked at night reaches the others by day, and a night
    // that asks nothing takes it back (the Brotherhood's crew word, session 1559).
    #[test]
    fn a_brothers_night_ask_is_seen_by_kin_until_the_next_night() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let mut content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let fid = w.characters["edda"].faction.clone();
        content.creeds.insert(fid.clone(), crate::content::CreedDef { text: "crew".into(), day: String::new(), no_theft_within: false, kin_known: true, calling_card: false, shared_goods: false, raise_own: false });
        let other = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
        w.characters.get_mut(&other).unwrap().faction = fid;
        crate::sim::apply_reflection(&mut w, &content, &other, &serde_json::json!({"ask": "stone to the harbour at noon"}));
        w.characters.get_mut(&other).unwrap().health = 100.0;
        assert!(crew_word(&w, &content, &w.characters["edda"]).contains("\"stone to the harbour at noon\""));
        crate::sim::apply_reflection(&mut w, &content, &other, &serde_json::json!({}));
        assert_eq!(crew_word(&w, &content, &w.characters["edda"]), "");
    }

    // Bug: Second-hand Mikey tried bark_tan_hides 9 times short of hide, never told that the
    // valley's deer and hares give it (session 1065).
    #[test]
    fn hide_is_named_as_hunted_game() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let src = sources(&w, &content, &w.characters["edda"], "hide").join(" | ");
        assert!(src.contains("hunt ") && src.contains("they give hide"), "{src}");
    }

    // Bug: Velora, starving at Ashford Fields, saw a hunt there as the first way to food, lost to the
    // deer three times and died with sure food 2h off (session 1388): a hunt comes after sure ways.
    #[test]
    fn a_starving_one_is_shown_sure_food_before_a_hunt() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        w.creatures.push(crate::state::Creature::new(9301, "deer", None, "fields"));
        let c = w.characters.get_mut("edda").unwrap();
        (c.place, c.hunger, c.thirst) = ("fields".into(), 95.0, 0.0);
        c.inventory.clear();
        let c = c.clone();
        let s = status_block(&w, &content, &c, false);
        let ways: Vec<&str> = s.lines().skip_while(|l| !l.starts_with("HUNGRY AND NO FOOD")).skip(1).take_while(|l| l.starts_with("  - ")).collect();
        assert!(!ways.is_empty() && !ways[0].contains(": hunt ") && !ways[0].contains("explore "), "{s}");
    }

    // Bug: Vittoria, 3 hours to live at Ashford Fields, saw bread from "4 wheat (here)" first, gathered
    // wild wheat at 1 per 4h and starved with honeycomb 2h off (session 1458): gathering takes hours.
    #[test]
    fn a_starving_one_is_not_shown_a_slow_harvest_first() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        for r in w.places.get_mut("fields").unwrap().resources.iter_mut().filter(|r| r.def.item == "wheat") {
            (r.def.stock, r.def.hours_per_unit) = (10.0, 8.0);
        }
        let c = w.characters.get_mut("edda").unwrap();
        (c.place, c.hunger, c.thirst) = ("fields".into(), 95.0, 0.0);
        c.inventory.clear();
        c.inventory.insert("water".into(), 5);
        c.inventory.insert("wood".into(), 2);
        let c = c.clone();
        let s = status_block(&w, &content, &c, false);
        let ways: Vec<&str> = s.lines().skip_while(|l| !l.starts_with("HUNGRY AND NO FOOD")).skip(1).take_while(|l| l.starts_with("  - ")).collect();
        assert!(!ways.is_empty() && !ways[0].contains("wheat"), "{s}");
    }

    // Bug: Seraphine, starving at the Blackthorn with bones and water, was told "craft boil_broth ...
    // at a hearth" and tried it 5 times, the nearest hearth 6h off (session 1713): say none is here.
    #[test]
    fn a_way_needing_a_station_says_none_is_here() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        w.places.get_mut("fields").unwrap().buildings.clear();
        let c = w.characters.get_mut("edda").unwrap();
        c.place = "fields".into();
        c.inventory.clear();
        let c = c.clone();
        let src = sources(&w, &content, &c, "broth").join(" | ");
        assert!(src.contains("boil_broth") && src.contains("at a hearth (none here"), "{src}");
    }

    // Bug: Vittoria starved at Ashford Fields with 112 coins while Ashford's market 2h off sold salt
    // meat, told only of markets here and at home (session 1458): the nearest other market is named.
    #[test]
    fn a_starving_one_with_coins_is_told_of_a_market_near() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        w.markets.insert("ashford".into(), crate::state::Market { stock: [("salt_meat".to_string(), 5)].into(), purse: 0 });
        w.factions.get_mut("vel").unwrap().hostile.clear();
        w.factions.get_mut("ashford").unwrap().hostile.clear();
        let c = w.characters.get_mut("edda").unwrap();
        (c.place, c.hunger, c.thirst, c.coins, c.faction) = ("fields".into(), 95.0, 0.0, 100, "vel".into());
        c.inventory.clear();
        let c = c.clone();
        let s = status_block(&w, &content, &c, false);
        assert!(s.contains("buy at the market at Ashford (2h away; salt meat 5 at"), "{s}");
    }

    // Rule (no teleported knowledge, VALUES): the night tells another people's relics by count and
    // carrier, as the site does; what lies in their store only to a web of spies.
    #[test]
    fn anothers_store_relics_are_counted_not_placed() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let relic = content.items.iter().find(|(_, d)| d.renown > 0).unwrap().0.clone();
        let c = w.characters["edda"].clone();
        let other = w.factions.keys().find(|f| **f != c.faction && crate::wyrm::of_people(&w, f).is_none()).unwrap().clone();
        bag_add(&mut w.factions.get_mut(&other).unwrap().stockpile, &relic, 2);
        let line = relic_line(&w, &content, &c);
        assert!(line.contains(&format!("{} 2.", w.factions[&other].name)) && !line.contains("store"), "{line}");
        bag_add(&mut w.factions.get_mut(&c.faction).unwrap().stockpile, &relic, 1);
        let line = relic_line(&w, &content, &c);
        assert!(line.contains("yours 1 in the store"), "{line}");
    }

    // Bug: Jack was sent to explore four wild countries for eggs, which lie only in coops (session 1097).
    #[test]
    fn eggs_are_not_sought_in_the_wild() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        assert!(w.places.values().any(|p| p.hidden), "the test needs unknown land");
        let p = w.places.values_mut().find(|p| !p.resources.is_empty()).unwrap();
        let mut r = p.resources[0].clone();
        (r.def.item, r.def.stock, r.building) = ("egg".into(), 0.0, Some(1));
        p.resources.push(r);
        let src = sources(&w, &content, &w.characters["edda"], "egg").join(" | ");
        assert!(!src.contains("explore the wild"), "{src}");
    }

    // Bug: Handyman Pete walked Bloodbriar-Ashford Fields four times to mend a war shrine, told what
    // an hour takes only there, never at home where he could take it (session 1032).
    #[test]
    fn a_mender_away_from_the_worn_building_is_told_what_to_carry() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        let mut w = World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let mut c = w.characters["edda"].clone();
        let far = w.places.keys().find(|p| **p != c.place).unwrap().clone();
        for b in w.places.get_mut(&c.place).unwrap().buildings.iter_mut() {
            b.condition = 100.0;
        }
        w.places.get_mut(&far).unwrap().buildings.push(Building { id: 998, kind: "inn".into(), faction: Some(c.faction.clone()), condition: 0.0, ..Default::default() });
        c.mind.plan = "go and repair the inn".into();
        let hints = goal_hints(&w, &content, &c);
        assert!(hints.contains("#998") && hints.contains("carry it from here"), "{hints}");
        // Bug: Ted set off from Bloodbriar for the Hollow Altar some 60 times with no plank: work at home hid the line.
        w.places.get_mut(&c.place).unwrap().buildings.push(Building { id: 997, kind: "inn".into(), faction: Some(c.faction.clone()), condition: 50.0, ..Default::default() });
        let store = &mut w.factions.get_mut(&c.faction).unwrap().stockpile;
        store.insert("plank".into(), 500);
        store.insert("stone".into(), 500);
        c.mind.plan = format!("repair the inn at {}", w.place_name(&far));
        let hints = goal_hints(&w, &content, &c);
        assert!(hints.contains("#998") && hints.contains("carry it from here"), "{hints}");
    }
}

/// Places one's goals or plan would search that hold nothing more: only the day told it, so each
/// night planned "search the Rime Barrow" again and each day walked there and back (564 of 773
/// empty bounces in sessions 1183-1202 were the Black Library's, Bennet alone 149).
fn searched_line(world: &World, content: &Content, c: &Character) -> String {
    let mind = c.mind.goals.iter().map(|g| g.text.as_str()).chain([c.mind.plan.as_str()]).collect::<Vec<_>>().join(" ").to_lowercase();
    if !["explor", "search", "chart"].iter().any(|w| mind.contains(w)) {
        return String::new();
    }
    let known = || world.places.iter().filter(|(pid, p)| !p.hidden && world.knows_way(&c.id, pid));
    // Named as the folk name it: "Ashen" for the Ashen Ruins.
    let named = |n: &str| {
        let n = n.to_lowercase();
        let n = n.strip_prefix("the ").unwrap_or(&n).to_string();
        mind.contains(&n) || n.split(' ').next().filter(|w| w.len() >= 5).is_some_and(|w| mind.contains(w))
    };
    let out: Vec<&str> = known().filter(|(pid, p)| named(&p.name) && !actions::hidden_at(world, content, c, pid)).map(|(_, p)| p.name.as_str()).collect();
    if out.is_empty() {
        return String::new();
    }
    let mut left: Vec<(u64, &str)> = known().filter(|(pid, _)| actions::hidden_at(world, content, c, pid)).filter_map(|(pid, p)| Some((world.route(&c.place, pid, &c.id)?.0, p.name.as_str()))).collect();
    left.sort();
    let ridge = content.recipes.iter().find(|(_, r)| r.rite.as_ref().is_some_and(|x| x.survey > 0) && actions::skill_level(c, &r.skill) >= r.min_skill).map_or(String::new(), |(id, _)| format!("; {id} opens searched-out country again"));
    let still = if left.is_empty() { format!("nothing you know of is still hidden{ridge}") } else { format!("still hidden: {}", left.iter().take(3).map(|(h, n)| format!("{n} ({h}h)")).collect::<Vec<_>>().join(", ")) };
    format!("Searched out, nothing left to find however long one searches: {}. A goal or plan to explore there cannot be done: aim it elsewhere ({still}) or let it go.\n", out.join(", "))
}
