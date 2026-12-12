//! The caravan, fleets and their trade.

use super::*;

/// The sailors ashore at this place: the boats' crew at the port, while they are in and have
/// shore pay left to spend.
pub fn sailors(world: &World, content: &Content, place: &str) -> u32 {
    if let Some(f) = fleet_ashore(world, place) {
        return world.fleets[f].crew;
    }
    let d = &content.caravan;
    if d.port == place && d.stay(world.tick).is_some() && world.caravan.ashore > 0 { d.crew } else { 0 }
}

/// A merchant fleet in at this place whose sailors still have shore pay.
pub(super) fn fleet_ashore(world: &World, place: &str) -> Option<usize> {
    world.fleets.iter().position(|f| f.place == place && f.comes <= world.tick && f.ashore > 0)
}

/// The shore pay the sailors here spend from: a fleet's crew's (`fleet_ashore`), else the caravan boats'.
pub(super) fn shore_pay(world: &mut World, fleet: Option<usize>) -> &mut u32 {
    match fleet {
        Some(f) => &mut world.fleets[f].ashore,
        None => &mut world.caravan.ashore,
    }
}

/// The caravan's drovers who watch one's show: as many as one's road harp draws, where its wagons stand.
pub(super) fn drovers(world: &World, content: &Content, c: &Character) -> u32 {
    let d = &content.caravan;
    if d.stay(world.tick).is_none() || d.place_at(world.tick) != c.place {
        return 0;
    }
    c.inventory.keys().filter_map(|k| content.items.get(k)).map(|i| i.drovers).max().unwrap_or(0)
}

pub(super) fn caravan_open(world: &World, content: &Content, c: &Character, place: &str) -> Result<(), String> {
    let d = &content.caravan;
    // The traders flee a lich: Nagash never deals with them (the user's wish).
    if c.lich {
        return Err("the caravan's traders will not deal with a lich: they bolt their wagons at the sight of you".into());
    }
    if caravan_here(world, content, place) {
        Ok(())
    } else {
        // No wagon route: only its boats come, to harbours ("it comes to  on Day 6917", Nick, session 1760).
        let to = match d.place_now(world.tick) { "" => "its boats at a harbour".to_string(), p => world.place_name(p) };
        Err(format!("there is no caravan here; it comes to {to} on {}", clock(d.next(world.tick))))
    }
}

/// One of a kind: a relic of the tales or a lord's (any item of renown), or a thing made for one
/// hand alone. It stays in the valley: lords' relics passed as renown-less (chat note 121.1).
/// A proof too: Bob and Velori sold the papers naming their own thefts to a market for 20-90 coins,
/// where no buy list showed them again, and Velora one against Raivo (eight proofs so, Dec 2026).
pub fn unique(content: &Content, item: &str) -> bool {
    content.explore.relics.iter().any(|r| r.item == item) || content.items.get(item).is_some_and(|i| !i.only.is_empty() || i.renown > 0 || i.proof.is_some())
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

/// One's last boat, or the one horse or boots that set one's pace, which no buyer's list offers to take
/// (it is still sold by name): Adanneon built a skiff of 12 plank, 2 rope and 2 pitch and sold it at the
/// top of the market's list for 23-29 coins some 15 times in sessions 1540-1584, against his goal to
/// keep it (chat note 358.1); Iven tamed a horse and sold it there in the same answer that said "I won't
/// sell the horse" (session 1503), and every riding horse in w1 went that way.
pub fn last_ride(content: &Content, c: &Character, item: &str) -> bool {
    c.inventory.get(item).copied().unwrap_or(0) <= 1 && (content.items.get(item).is_some_and(|d| d.sails) || boots(c, content).is_some_and(|(k, w)| k == item && w > 1.0))
}

/// Goods a line of one's goals, plan, path, whispers or a fellow's ask names, where that line says
/// nothing of selling, which no buyer's list offers to take (they are still sold by name): the
/// Brotherhood's goals and asks bade "keep every fume pot unsold" for the wyrm's lair, and its
/// thieves sold 14 poppy-fume pots at the top of Spice Isle's market list at 22c, buying 3 back at
/// 33c (sessions 1602-1605, chat note 388.1).
pub fn kept_back(world: &World, content: &Content, c: &Character, goods: &Bag) -> BTreeSet<String> {
    let mut lines: Vec<String> = c.mind.goals.iter().map(|g| g.text.clone()).collect();
    lines.extend(c.mind.plan.split('.').map(str::to_string));
    lines.extend(c.path.iter().map(|p| p.text.clone()));
    lines.extend(c.whispers.iter().filter(|w| w.done == 0).map(|w| w.text.clone()));
    lines.extend(world.characters.values().filter(|o| o.alive && o.id != c.id && o.faction == c.faction).map(|o| o.mind.ask.clone()));
    let word = |t: &str, w: &str| t.match_indices(w).any(|(i, _)| {
        let after = &t[i + w.len()..];
        !t[..i].ends_with(|x: char| x.is_alphanumeric()) && !after.trim_start_matches('s').starts_with(|x: char| x.is_alphanumeric())
    });
    let lines: Vec<String> = lines.iter().map(|l| l.to_lowercase()).filter(|l| !["sell", "sold", "selling"].iter().any(|w| word(l, w))).collect();
    goods.keys().filter(|k| {
        let name = content.item_name(k).to_lowercase();
        let id = k.replace('_', " ");
        lines.iter().any(|l| word(l, &name) || word(l, &id))
    }).cloned().collect()
}

/// What in a pack the caravan would buy one of now, with its price: "bread 2c, hide 1c".
pub(super) fn caravan_offers(world: &World, content: &Content, c: &Character) -> String {
    let kept = kept_back(world, content, c, &c.inventory);
    // Rolled pieces of one name are told once (a sale by that name draws on each of them, own_works): Nick's
    // label named "iron tools of the Mule 44c" ten times over, and he asked to sell 27 of it (session 2344).
    let mut seen = std::collections::HashSet::new();
    c.inventory.iter().filter(|(k, n)| **n > c.lent.get(*k).copied().unwrap_or(0) && !last_ride(content, c, k) && !kept.contains(*k) && !worn_kept(content, c, k)).map(|(k, _)| k)
        .map(|k| (k, caravan_pays(world, content, k)))
        .filter(|(_, p)| *p > 0 && *p <= world.caravan.purse)
        .map(|(k, p)| format!("{} {p}c", content.item_name(k)))
        .filter(|s| seen.insert(s.clone()))
        .collect::<Vec<_>>().join(", ")
}

/// The share in a hundred one's best reckoning tool carried betters a caravan sale by.
pub fn haggle(content: &Content, c: &Character) -> u32 {
    c.inventory.keys().filter_map(|k| content.items.get(k)).map(|i| i.haggle).max().unwrap_or(0)
}

/// What of `keys` the caravan holds too many of to pay for: "; it is glutted with sword (holds 84), ...".
/// Will and Nick offered it spare swords 9 times in session 1086, told the "going price" was 38c
/// while it sold 84 of them and paid nothing more for one.
pub fn caravan_glut<'a>(world: &World, content: &Content, keys: impl Iterator<Item = &'a String>) -> String {
    let full: Vec<String> = keys
        .filter(|k| !unique(content, k) && content.items.get(*k).is_some_and(|d| d.value >= 5) && caravan_pays(world, content, k) == 0)
        .take(3)
        .filter_map(|k| world.caravan.stock.get(k).filter(|n| **n > 0).map(|n| format!("{} (holds {n})", content.item_name(k))))
        .collect();
    if full.is_empty() { String::new() } else { format!("; it pays nothing for more {}: sell those to folk or from a stall", full.join(", ")) }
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
    // Pieces of one name at one price are told together, as in a pack (content.bag_text).
    let mut out: Vec<(String, u32, u32)> = Vec::new();
    for (k, n) in &st.goods {
        let (name, p) = (content.item_name(content.sold_as(k)), st.prices[k]);
        match out.iter_mut().find(|(m, q, _)| *m == name && *q == p) {
            Some(e) => e.2 += n,
            None => out.push((name, p, *n)),
        }
    }
    out.iter().map(|(name, p, n)| format!("{name} {p}c ({n} left)")).collect::<Vec<_>>().join(", ")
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
