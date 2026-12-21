//! Peoples' trade (regions, Nov 8 2026): a market at each people's home with stock and purse of its
//! own, its prices from what it holds, and each people's wagons that bring its works' goods home and
//! carry its surplus to markets and back what it lacks. No coin is made: markets only pass it on.

use crate::actions;
use crate::content::{Bag, Content};
use crate::events::Log;
use crate::state::*;

/// What a wagon carries before any carts are added, and what each added cart carries.
pub const WAGON_LOAD: u32 = 200;
pub const CART_LOAD: u32 = 100;
/// Wagons a people keeps at most; more wagon-bodies wait in the store.
pub const WAGONS_MAX: usize = 3;
/// A share of each good a market's townsfolk use up each dawn: what keeps its prices alive.
const MARKET_EATS: f32 = 0.05;
/// Strength each guard upgrade gives a wagon, and its drivers' own. At 12 a guard (world wake 2090)
/// some 50 wagons were robbed in 20 sessions and none beaten off: a lone robber stood at 50-55,
/// the most guarded wagon at 42, and the League's law "Wagon guards shall escort League salt
/// exports" was worth nothing. At 30 two guards turn a lone robber; a band of three still wins.
pub const GUARD: i32 = 30;
pub const DRIVERS: i32 = 6;
/// With no trade set, a people's wagons sell what its store holds past this.
pub const SURPLUS: u32 = 300;
/// Coins a wagon takes from the treasury to buy with, at most.
const WAGON_PURSE: u32 = 600;
/// The share of its treasury a wagon takes to buy with (one in so many), and of a market's purse it
/// may be paid at one call: shares, not sums, so that they hold in a new world too (ten days into
/// one, purses stood at 18 and 20 coins and treasuries at 0 and 46: a reserve of 300 coins and of
/// 30 days' keep, tried first, would have stopped all wagon trade there).
const TREASURY_SHARE: u32 = 5;
const PURSE_SHARE: u32 = 2;
/// The item a wagon is made from, and what each upgrade costs from the store.
pub const WAGON_ITEM: &str = "tilt_wagon";
pub const UPGRADES: [(&str, &[(&str, u32)]); 3] = [("capacity", &[("cart", 1)]), ("speed", &[("horse", 1)]), ("guards", &[("sword", 1), ("leather_armor", 1)])];
pub const UPGRADE_MAX: u32 = 3;

/// Whose knowledge of hidden ways a people's wagons go by: a living member's, the leader's first.
pub fn guide(world: &World, fid: &str) -> String {
    let mut folk: Vec<&Character> = world.characters.values().filter(|c| c.alive && c.faction == fid).collect();
    folk.sort_by_key(|c| !c.leader);
    folk.first().map_or(fid.to_string(), |c| c.id.clone())
}

fn is_market_home(world: &World, place: &str) -> bool {
    world.places.get(place).is_some_and(|p| p.plots > 0) && world.factions.values().any(|f| f.home == place)
}

/// A market opens at each people's home that has none, its purse and stock a share of the roaming
/// caravan's, which keeps to the overseas landing. Once at first it was: the Marevanti League, come
/// a day after the markets opened (Nov 11 2026), had no market and no wagon, and its six sold
/// nothing beyond their own and held 1-8 coins each.
pub fn open_markets(world: &mut World, log: &mut Log) {
    let homes: Vec<String> = world.factions.values().map(|f| f.home.clone()).filter(|h| !world.markets.contains_key(h) && is_market_home(world, h)).collect();
    if homes.is_empty() {
        return;
    }
    let n = homes.len() as u32;
    let share = (world.markets.len() + homes.len()) as u32;
    let purse = world.caravan.purse / 2 / share;
    world.caravan.purse -= purse * n;
    let stock: Bag = world.caravan.stock.iter().map(|(k, v)| (k.clone(), v / 2 / share)).filter(|(_, v)| *v > 0).collect();
    for (k, v) in &stock {
        bag_take(&mut world.caravan.stock, k, v * n);
    }
    for h in homes {
        world.markets.insert(h.clone(), Market { stock: stock.clone(), purse });
        log.push(world.tick, "market_open", Some(&h), &[], format!("A market opens at {}, with {purse} coins to buy with: its townsfolk buy and sell there, and wagons come to trade.", world.place_name(&h)));
    }
}

pub(crate) fn price_at(content: &Content, held: u32, item: &str) -> u32 {
    let Some(def) = content.items.get(item) else { return 0 };
    if actions::unique(content, item) || def.value == 0 {
        return 0;
    }
    let d = &content.caravan;
    // A good worth a coin priced (1 - 1) = 0, so no market bought or sold water, wheat, wood or flax:
    // 30 sales of wheat failed in sessions 1593-1653 ("trades nothing of that"), the Library made for
    // land rotted 110 wheat a dawn with 12 coins in its treasury, and no market held a staple to buy.
    if def.value == 1 {
        return ((held as f32) < d.bulk) as u32;
    }
    if d.bulk > 0.0 && def.value > 1 && def.kind == "material" {
        return (def.value as f32 * 0.5f32.powf((held as f32 - d.bulk).max(0.0) / d.bulk)).round() as u32;
    }
    ((def.value.saturating_sub(1)) as f32 * 0.5f32.powf(held as f32 / d.depth)).round() as u32
}

/// What a wagon would get selling up to `n` of an item at a market, never below half its worth:
/// the Brotherhood's wagons sold 400 hide at a coin each (scripted copy of w1).
fn sale_value(world: &World, content: &Content, place: &str, item: &str, n: u32) -> u32 {
    let Some(m) = world.markets.get(place) else { return 0 };
    let floor = content.items.get(item).map_or(1, |d| d.value.div_ceil(2)).max(1);
    let (mut held, mut purse, mut got) = (m.stock.get(item).copied().unwrap_or(0), m.purse / PURSE_SHARE, 0);
    for _ in 0..n {
        let p = price_at(content, held, item);
        if p < floor || p > purse {
            break;
        }
        (held, purse, got) = (held + 1, purse - p, got + p);
    }
    got
}

/// What a market pays for one more of an item now (0: it will not buy).
/// A market short of coin pays what its purse holds, down to half the price: told "it buys cut garnet
/// at 60, but its purse holds only 55", Iven asked again, and some 30 sales failed so in sessions
/// 1374-1383, most at the Athenaeum and the Stair.
pub fn pays(world: &World, content: &Content, place: &str, item: &str) -> u32 {
    let Some(m) = world.markets.get(place) else { return 0 };
    let p = price_at(content, m.stock.get(item).copied().unwrap_or(0), item);
    if p <= m.purse { p } else if m.purse * 2 >= p { m.purse } else { 0 }
}

/// What a market pays one of `fid` for one more of an item: its own people's market pays its folk
/// half, as its coin is their people's (rounded up, 1 at least); a foreign market pays in full. Library
/// and Pact folk made some 700 sales to their own markets in 66 sessions (sessions 1945-2010) while
/// the Library's treasury stood at 0-265 and left up to 368 building-dawns unkept a session.
pub fn folk_pays(world: &World, content: &Content, place: &str, item: &str, fid: &str) -> u32 {
    let p = pays(world, content, place, item);
    if p > 0 && world.factions.get(fid).is_some_and(|f| f.home == place) { p.div_ceil(2) } else { p }
}

/// What a market asks for one of an item it holds.
pub fn asks(world: &World, content: &Content, place: &str, item: &str) -> u32 {
    let Some(m) = world.markets.get(place) else { return 0 };
    let held = m.stock.get(item).copied().unwrap_or(0);
    if held == 0 {
        return 0;
    }
    ((price_at(content, held - 1, item) as f32 * 1.5).ceil() as u32).max(1)
}

/// Whether one of `fid` may trade at the market at `place`: not with a people at war with theirs,
/// nor one its owners shun. A standing grievance (a theft claim refused) shuts the robbed people's
/// market and wagons to the thief's, unless the robbed's word is to seek their trade: refusing cost
/// nothing the Brotherhood felt (paid 0 of 6 claims in session 2054, trading daily with those it robbed).
/// A smugglers' route trades past it: its thieves paid back some 250,000 coins in amends in two
/// weeks only to buy steel and grave gold again, and stole half as often (friend's thieves, Dec 4 2026).
pub fn open_to(world: &World, fid: &str, place: &str) -> bool {
    let Some(owner) = world.factions.iter().find(|(_, f)| f.home == place).map(|(k, _)| k.clone()) else { return false };
    let toward = world.factions[&owner].toward.get(fid);
    // A smugglers' route trades where ill standing, shunning or a refused claim shuts the market, not war or siege.
    let smuggled = world.holds_power(fid, "smuggles");
    let grieved = !smuggled && grievance_shut(world, &owner, fid) && !toward.is_some_and(|t| t.trade == "seek");
    owner == fid || !(grieved || world.is_hostile(fid, &owner) || (!smuggled && (world.relation(fid, &owner) < crate::state::SHUT || toward.is_some_and(|t| t.trade == "shun"))) || world.factions[&owner].besieged)
}

/// Whether `robbed` holds a grievance against `fid` still standing.
pub fn grievance_shut(world: &World, robbed: &str, fid: &str) -> bool {
    world.wrongs.iter().any(|w| w.from == robbed && w.against == fid && w.until > world.tick && w.taken < w.by_force())
}

/// How many of an item one carries the armoury lent one: the people's, not one's to sell.
fn lent(c: &Character, item: &str) -> u32 {
    c.lent.get(item).copied().unwrap_or(0).min(c.inventory.get(item).copied().unwrap_or(0))
}

/// The day option's words for the market here: what it pays for what one has, what it sells; and
/// whether there is anything to sell it.
pub fn market_label(world: &World, content: &Content, c: &Character) -> Option<(String, bool)> {
    let m = world.markets.get(&c.place)?;
    if !open_to(world, &c.faction, &c.place) {
        return None;
    }
    let own = actions::own_goods(world, c);
    let kept = actions::kept_back(world, content, c, &own);
    let mut pays_v: Vec<(u32, String)> = own.iter().filter(|(k, n)| **n > lent(c, k) + actions::worn_kept(content, c, k) as u32 && !actions::last_ride(content, c, k) && !kept.contains(*k)).map(|(k, _)| k).filter_map(|k| Some((folk_pays(world, content, &c.place, k, &c.faction), k.clone()))).filter(|(p, _)| *p > 0).collect();
    pays_v.sort_by_key(|(p, _)| std::cmp::Reverse(*p));
    // Rolled pieces of one name are told once: Nick's 27 rolled iron tools filled the list with
    // "Swift iron tools of the Merchant 30c" twice and more (session 2344).
    let mut seen = std::collections::HashSet::new();
    let mut pays_t: Vec<String> = pays_v.iter().map(|(p, k)| format!("{} {p}c", content.item_name(k))).filter(|s| seen.insert(s.clone())).take(6).collect();
    // What it holds its fill of is named too: told only what it paid for, Jaquki offered Bloodbriar
    // his honey 5 times and Aurelia hers fish 9 (42 such failed sales in sessions 1866-1912).
    let full: Vec<String> = own.iter().filter(|(k, n)| **n > 0 && m.stock.get(*k).is_some_and(|s| *s > 0) && pays(world, content, &c.place, k) == 0).map(|(k, _)| content.item_name(k)).take(3).collect();
    if !pays_t.is_empty() && !full.is_empty() {
        pays_t.push(format!("nothing now for your {}, of which it holds its fill", full.join(", ")));
    }
    // What one's goals lack is named first, then what it holds most of: the list was its glut alone
    // (belladonna, hide), and in 20 days of a copy of w1 folk sold to the markets 243 times and
    // bought 17 (Nov 10 2026).
    let lacks = actions::goal_short(world, content, c);
    let mut sells: Vec<(bool, u32, String)> = m.stock.iter().filter(|(_, n)| **n > 0).map(|(k, n)| (!lacks.contains_key(k), *n, k.clone())).collect();
    // A piece better than what one fights with is named first and said so (actions::betters).
    let ups = actions::upgrades(c, content, sells.iter().map(|(_, _, k)| k));
    sells.sort_by_key(|(other, n, k)| (!ups.contains(k), *other, std::cmp::Reverse(*n)));
    // Named apart as at stalls and the caravan: with 33 coins Father Cain asked Bloodbriar's market
    // for its 270c damask steel and 105c hive-varnish, and 163 market buys failed on the purse in
    // sessions 1713-1732, most at Bloodbriar, whose list led with a 1169c sword "better than yours".
    let (can, dear): (Vec<_>, Vec<_>) = sells.iter().take(8).map(|(_, n, k)| (*n, k, asks(world, content, &c.place, k))).partition(|(_, _, p)| *p <= c.coins);
    let mut sells_t: Vec<String> = can.iter().map(|(n, k, p)| format!("{} {p}c ({n})", actions::ware_name(content, &ups, k))).collect();
    if !dear.is_empty() {
        sells_t.push(format!("beyond your {} coins: {}", c.coins, dear.iter().map(|(_, k, p)| format!("{} {p}c", actions::ware_name(content, &ups, k))).collect::<Vec<_>>().join(", ")));
    }
    // With nothing it would pay for, selling is not offered: 66 of 131 failed sales came under
    // "its purse 0c; pays for yours: nothing you have", and 22 named what the market itself sold.
    // "when no one here will deal" names the market as the fallback, not the first resort: folk_first
    // won as a variant, deeds 48.4% vs 45.4%, failed 9.2% vs 9.8%, 3,025 decisions (session 1562).
    // At home it says why the prices are half: a foreign market pays in full.
    let half = if world.factions.get(&c.faction).is_some_and(|f| f.home == c.place) { "; your people's own market pays its folk half (its coin is your people's), a foreign market pays in full" } else { "" };
    match (pays_t.is_empty(), sells_t.is_empty()) {
        (true, true) => None,
        (true, false) => Some((format!("buy at the market here (it sells you: {}; it buys nothing you have now)", sells_t.join(", ")), false)),
        // "each sold lowers its price" went with lean_site_glosses (session 1986).
        (false, true) => Some((format!("sell at the market here (it pays you: {}; its purse {}c{half})", pays_t.join(", "), m.purse), true)),
        (false, false) => Some((format!("trade at the market here, when no one here will deal (it pays you: {}; its purse {}c{half}; it sells you: {})", pays_t.join(", "), m.purse, sells_t.join(", ")), true)),
    }
}

/// What one could make of a good the market here will not take, that it pays for: told only "sell
/// it to folk", Pete and Jack offered Bloodbriar's market flax 4 times in a session and Archeon 30
/// flax, berries and honeycomb, while linen from it sold there at 9 (session 1461).
fn made_into(world: &World, content: &Content, c: &Character, item: &str) -> String {
    let best = content.recipes.iter()
        .filter(|(_, r)| r.inputs.contains_key(item) && r.rite.is_none() && r.creature.is_none() && !r.sows)
        .filter(|(_, r)| actions::skill_level(c, &r.skill) >= r.min_skill)
        .filter(|(_, r)| (r.species.is_empty() || r.species.contains(&c.species)) && (r.factions.is_empty() || r.factions.contains(&c.faction)))
        .flat_map(|(id, r)| r.outputs.keys().filter(|o| o.as_str() != item).map(move |o| (id, o)))
        .map(|(id, o)| (folk_pays(world, content, &c.place, o, &c.faction), id, o))
        .filter(|(p, _, _)| *p > 0)
        .max_by_key(|(p, _, _)| *p);
    best.map_or(String::new(), |(p, id, o)| format!(", or make it into {} ({id}) and sell that here at {p}c", content.item_name(o)))
}

/// A character sells and buys at the market where they stand, in one deed.
pub fn trade(world: &mut World, content: &Content, cid: &str, sell: &Bag, buy: &Bag, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    if !world.markets.contains_key(&here) {
        return Err("there is no market here: each people's home has one".into());
    }
    if !open_to(world, &c.faction, &here) {
        return Err(format!("the market at {} will not deal with your people (war, a siege, their shunning, or your peoples standing below {})", world.place_name(&here), crate::state::SHUT));
    }
    if sell.is_empty() && buy.is_empty() {
        return Err("name what to sell (sell) or buy (buy)".into());
    }
    // One sells what one has of it here: 21 sales failed in session 1419 asking more, the count on
    // one's stall (Archeon's 159 nightshade), the people's store (Bennet's 39 garnets) or a price
    // (Pete's 90 oak hearts); and where none is one's own, it says where it lies.
    let own = actions::own_goods(world, &c);
    let have = |k: &str| own.get(k).copied().unwrap_or(0).saturating_sub(lent(&c, k) + actions::worn_kept(content, &c, k) as u32);
    // What lies only in the people's store at home is sold for them, the price to their treasury: the
    // Brotherhood's voice bade them sell common iron, star iron and grave gold "and bank the coins", and
    // 7 such sales failed in session 1596 before 13 withdraw-and-sell pairs (Seraphine Vex 3 tries).
    let store = |k: &str| world.factions.get(&c.faction).filter(|f| f.home == here && world.tick >= c.barred).and_then(|f| f.stockpile.get(k)).copied().unwrap_or(0);
    let why = |k: &str| {
        let name = content.item_name(k);
        let stall = world.stalls.get(cid).filter(|st| st.place == here).and_then(|st| st.goods.get(k)).copied().unwrap_or(0);
        if lent(&c, k) > 0 {
            format!("the {name} is your people's, lent you by their armoury: no market buys it; put it back in their store if you have no use for it")
        } else if actions::worn_kept(content, &c, k) {
            format!("you fight with your {name}: no market buys what you wear (a better one carried takes its place, and then it sells); hand it to someone if you mean to part with it")
        } else if stall > 0 {
            format!("your {stall} {name} stand on your stall: take them back from it (stall, take) to sell them here")
        } else {
            format!("you have no {name} here to sell")
        }
    };
    let common: Bag = sell.iter().filter(|(k, _)| have(k) == 0 && lent(&c, k) == 0 && !actions::worn_kept(content, &c, k) && store(k) > 0).map(|(k, n)| (k.clone(), (*n).min(store(k)))).collect();
    // One good that cannot be sold no longer spoils the rest: Father Cain's nine goods and Ilyra's
    // ingot and planks went unsold over a lent iron mail and sling (session 1464); it is told after.
    let unsold: Vec<&String> = sell.keys().filter(|k| have(k) == 0 && !common.contains_key(*k)).collect();
    if let Some(k) = unsold.first().filter(|_| unsold.len() == sell.len() && buy.is_empty()) {
        return Err(why(k));
    }
    let left = unsold.first().map_or(String::new(), |k| format!(" Not sold: {}.", why(k)));
    let sell: Bag = sell.iter().filter(|(k, _)| have(k) > 0).map(|(k, n)| (k.clone(), (*n).min(have(k)))).collect();
    actions::bring_out(world, cid, &sell);
    let (mut sold, mut got, mut hot, mut hot_paid) = (Bag::new(), 0u32, Bag::new(), 0u32);
    for (k, n) in &sell {
        let warm = actions::hot(world, cid, k);
        for i in 0..*n {
            let p = folk_pays(world, content, &here, k, &c.faction);
            if p == 0 {
                break;
            }
            let m = world.markets.get_mut(&here).unwrap();
            m.purse -= p;
            bag_add(&mut m.stock, k, 1);
            bag_add(&mut sold, k, 1);
            got += p;
            if i < warm {
                bag_add(&mut hot, k, 1);
                hot_paid += p;
            }
        }
    }
    let (less, back, fenced) = actions::fence(world, content, cid, &hot, hot_paid);
    got -= less;
    world.markets.get_mut(&here).unwrap().purse += back;
    let (mut banked, mut banked_got) = (Bag::new(), 0u32);
    for (k, n) in &common {
        for _ in 0..*n {
            let p = pays(world, content, &here, k);
            if p == 0 {
                break;
            }
            let m = world.markets.get_mut(&here).unwrap();
            m.purse -= p;
            bag_add(&mut m.stock, k, 1);
            bag_add(&mut banked, k, 1);
            banked_got += p;
        }
    }
    let banked_text = if banked.is_empty() { None } else {
        let f = world.factions.get_mut(&c.faction).unwrap();
        for (k, n) in &banked {
            bag_take(&mut f.stockpile, k, *n);
        }
        f.treasury += banked_got;
        f.flow("market", banked_got as i64);
        Some(format!("sells {} of {}'s store for {banked_got} coins, into its treasury", content.bag_text(&banked), f.name))
    };
    // The levy on the sale is counted before buying with it: Jack, with no coin, sold for 24, bought
    // for 24 and paid 2 to the treasury, and his purse wrapped to 4294967294 (session 1392).
    let tax = actions::market_levy(world, &here, cid, got);
    // Works of one name are many pieces: two of Aki's masterwork mummer's masks stood for sale at
    // Ashford, and Corvin's 6 buys of them by name failed "holds no" in session 1894, the name read as
    // another piece of hers elsewhere. A work not here means the pieces of its name that are.
    let stock = &world.markets[&here].stock;
    let mut want = Bag::new();
    for (k, n) in buy {
        let mut left = *n;
        if k.contains('@') && stock.get(k).copied().unwrap_or(0) == 0 {
            let name = content.item_name(k);
            for (s, v) in stock.iter().filter(|(s, v)| **v > 0 && s.contains('@') && content.item_name(s) == name) {
                let t = left.min(*v);
                bag_add(&mut want, s, t);
                left -= t;
            }
        }
        bag_add(&mut want, k, left);
    }
    let buy = &want;
    let (mut bought, mut paid) = (Bag::new(), 0u32);
    for (k, n) in buy {
        for _ in 0..*n {
            let p = asks(world, content, &here, k);
            if p == 0 || c.coins + got < paid + p + tax {
                break;
            }
            let m = world.markets.get_mut(&here).unwrap();
            bag_take(&mut m.stock, k, 1);
            m.purse += p;
            bag_add(&mut bought, k, 1);
            paid += p;
        }
    }
    if sold.is_empty() && bought.is_empty() && banked.is_empty() {
        // The cause by name: "its purse or its glut" was read 79 times in 20 days and tried again.
        // And only where it is true does it say the market trades nothing of it: told so of a mail it
        // sold for 14 while he had 1 coin, Pete asked again as "iron_mail" and "rime_mail", 7 times in
        // a day (session 1380).
        let (m, at) = (&world.markets[&here], world.place_name(&here));
        return Err(match (sell.keys().next(), buy.keys().next()) {
            (Some(k), _) => {
                let p = price_at(content, m.stock.get(k).copied().unwrap_or(0), k);
                let name = content.item_name(k);
                let made = made_into(world, content, &c, k);
                // The Athenaeum's purse stood at 1-6 coins for 20 sessions while its people's treasury was
                // empty, and 20 sales there failed on it, Bennet's spice 3 times in two hours and Iven's grave
                // gold 5 (sessions 1580-1599): the nearest market that would pay for it is named.
                let hours = world.distances(&here, cid);
                let other = world.markets.keys().filter(|p| **p != here && open_to(world, &c.faction, p))
                    .filter_map(|p| Some((*hours.get(p)?, p, folk_pays(world, content, p, k, &c.faction)))).filter(|(_, _, pay)| *pay > 0).min()
                    .map_or(String::new(), |(h, p, pay)| format!("; the market at {} ({h}h away) pays {pay}c for it", world.place_name(p)));
                // A relic is "worth too little, or one of a kind" to no one: four sales of a tourney
                // chaplet (renown 40) failed so in session 1880, Mikey's twice, none told it was a relic.
                let relic = content.items.get(k).map_or(0, |d| d.renown);
                let home = if content.items.get(k).is_some_and(|d| d.prize) { format!(" (at home your treasury buys it while the store holds under {} and it was not the store's before)", actions::STORE_WANTS) } else { String::new() };
                if relic > 0 { format!("no market deals in {name}: it is a relic, {relic} renown to the people that carries or stores it; keep it or put it in your people's store{home}, or sell it to folk (offer) or give it as a gift") } else if p == 0 && m.stock.get(k).copied().unwrap_or(0) == 0 { format!("the market at {at} does not deal in {name} (worth too little, or one of a kind): sell it to folk{made}") } else if p == 0 { format!("the market at {at} holds {} {name} and pays nothing for more until its townsfolk use them up: sell {name} to folk or another market{made}{other}", m.stock.get(k).copied().unwrap_or(0)) } else { format!("the market at {at} buys {name} at {p}, but its purse holds only {} coins, under half of it: it buys again when coin comes in (what folk and wagons buy there, the keep of its people's buildings at dawn); sell {name} to folk{made}{other}", m.purse) }
            }
            // Told only that it was not here, Raivo asked Ashford's for iron hoops 3 times in two hours and
            // Artefici Isola's for sea salt 4 (94 such failed buys in sessions 2384-2428): say where it is.
            (_, Some(k)) if m.stock.get(k).copied().unwrap_or(0) == 0 => format!("the market at {at} holds no {} now{}", content.item_name(k), actions::where_to_get(world, content, &c, k, true)),
            (_, Some(k)) => format!("you have {} coins, and the market at {at} sells one {} for {}: earn or fetch the coins first", c.coins, content.item_name(k), asks(world, content, &here, k)),
            _ => format!("the market at {at} trades nothing of that"),
        });
    }
    let me = world.characters.get_mut(cid).unwrap();
    actions::char_take(me, &sold);
    me.coins = me.coins + got - tax - paid;
    actions::char_give(me, &bought);
    let what = [(!sold.is_empty()).then(|| format!("sells {} for {got} coins", content.bag_text(&sold))), banked_text, (!bought.is_empty()).then(|| format!("buys {} for {paid}", content.bag_text(&bought)))].into_iter().flatten().collect::<Vec<_>>().join(" and ");
    let tax = if tax > 0 { format!(" ({tax} to the treasury here)") } else { String::new() };
    let own_home = world.factions.get(&c.faction).is_some_and(|f| f.home == here);
    let half = if own_home && got > 0 { " (its own people's market pays its folk half)" } else { "" };
    log.push_data(world.tick, "market", Some(&here), &[cid], format!("{} {what} at the market{tax}{half}.{fenced}{left}", world.char_name(cid)), serde_json::json!({"sold": got, "own": own_home}));
    // Trade warms two peoples to each other.
    if let Some(owner) = world.factions.iter().find(|(_, f)| f.home == here).map(|(k, _)| k.clone()) {
        world.warm(&c.faction, &owner);
    }
    Ok(())
}

/// At dawn the townsfolk use up a share of each market's goods, and wagon-bodies in a people's store
/// become its wagons.
pub fn dawn(world: &mut World, content: &Content, log: &mut Log) {
    for m in world.markets.values_mut() {
        for (k, v) in m.stock.iter_mut() {
            // Rounded down: a lot under 20 is not used up at all. Rounded up, one of every good went each
            // dawn, a fifth of a lot of five, and in a new world what was sold one day was gone the next.
            // But a glutted lot (it pays nothing for more) loses one at least: 16 fish, a glut, lay at
            // the Athenaeum, Spice Isle and Isola Ardente for good, and sales of fish failed there some 20
            // times in sessions 1523-1527 on "until its townsfolk use them up".
            let glut = price_at(content, *v, k) == 0;
            *v -= (((*v as f32) * MARKET_EATS) as u32).max(glut as u32);
        }
        m.stock.retain(|_, v| *v > 0);
    }
    // The day's books are closed before the new day's keep is paid.
    let day = world.tick / 24;
    for f in world.factions.values_mut() {
        f.close_day(day);
    }
    // Coin comes home before the keep is paid: banked after it, Ashford still left 27 buildings unkept
    // on the first dawn with 9,169 coins on their way back.
    bank(world, log);
    keep(world, content, log);
    float(world);
    let tick = world.tick;
    // Each people with a market is given one wagon, once: in the first days only the two peoples that
    // had built one traded at all (a copy of w1, Nov 10 2026: Ashford and the Pact had none).
    let homes: Vec<String> = world.markets.keys().cloned().collect();
    let living: std::collections::BTreeSet<String> = world.characters.values().filter(|c| c.alive).map(|c| c.faction.clone()).collect();
    let most: std::collections::BTreeMap<String, usize> = world.factions.keys().map(|k| (k.clone(), wagons_max(world, content, k))).collect();
    for (fid, f) in world.factions.iter_mut() {
        if !f.wagon_given && homes.contains(&f.home) && living.contains(fid) {
            f.wagon_given = true;
            if f.wagons.is_empty() {
                bag_add(&mut f.stockpile, WAGON_ITEM, 1);
            }
        }
        while f.wagons.len() < most[fid] && f.stockpile.get(WAGON_ITEM).copied().unwrap_or(0) > 0 {
            bag_take(&mut f.stockpile, WAGON_ITEM, 1);
            let id = f.wagons.iter().map(|w| w.id).max().unwrap_or(0) + 1;
            f.wagons.push(Wagon { id, place: f.home.clone(), ..Default::default() });
            log.push_data(tick, "wagon", Some(&f.home.clone()), &[], format!("{} puts a wagon on the roads (wagon {id}).", f.name), serde_json::json!({"news_for": fid}));
        }
    }
}

/// The share of its treasury (one in so many) a people keeps at its market to trade with: each dawn
/// the treasury fills the market's purse up to it.
pub const FLOAT_SHARE: u32 = 100;

/// At dawn each people stands behind its market: its treasury fills the market's purse up to a
/// hundredth of itself (the user, Nov 10 2026: why are the two apart, when it is the people that
/// trades? move coin from the treasury to the market's purse). After the first market fixes folk
/// sold some 2,100 coins of goods a session and bought 700 in the w2 copy, the purses stood at
/// 2-118 coins beside treasuries of 189,000 and 70,000, and the keep alone brought 100-170 a day.
/// The two stay apart so that no sale reaches into a treasury past the day's float. No coin is made.
fn float(world: &mut World) {
    for fid in world.factions.keys().cloned().collect::<Vec<_>>() {
        let home = world.factions[&fid].home.clone();
        let Some(m) = world.markets.get_mut(&home) else { continue };
        let f = world.factions.get_mut(&fid).unwrap();
        let add = (f.treasury / FLOAT_SHARE).saturating_sub(m.purse);
        if add > 0 {
            f.treasury -= add;
            f.flow("market", -(add as i64));
            m.purse += add;
        }
    }
}

/// Coins a market keeps at the least before it banks the rest, so that a stranger selling there finds coin.
pub const BANK_FLOOR: u32 = 1_000;

/// The mirror of `float`: at dawn a market's purse past its float (and past `BANK_FLOOR`) goes back to
/// the treasury of the people whose home it is. The keep and folk's buying flowed only into the purse:
/// at session 1695 Ashford's purse held 10,162 while its treasury held 6 and could not keep 38 of its
/// buildings, the Marevanti's 4,796 beside 122, and every aim their councils put was upkeep. No coin is made.
fn bank(world: &mut World, log: &mut Log) {
    let tick = world.tick;
    for fid in world.factions.keys().cloned().collect::<Vec<_>>() {
        let home = world.factions[&fid].home.clone();
        let Some(m) = world.markets.get_mut(&home) else { continue };
        let f = world.factions.get_mut(&fid).unwrap();
        let back = m.purse.saturating_sub((f.treasury / FLOAT_SHARE).max(BANK_FLOOR));
        if back > 0 {
            m.purse -= back;
            f.treasury += back;
            f.flow("market", back as i64);
            log.push_data(tick, "bank", Some(&home), &[], format!("{}'s market pays {back} coins it held past its needs into the treasury.", f.name), serde_json::json!({"news_for": fid, "coins": back}));
        }
    }
}

/// Coins a day a people's treasury pays its townsfolk to keep one building it holds in common, for each level.
pub const KEEP: u32 = 1;

/// What keeping all of a people's common buildings would cost it a day, past what its wrights keep.
pub fn keep_cost(world: &World, content: &Content, fid: &str) -> u32 {
    let mut costs: Vec<u32> = world.places.values().flat_map(|p| &p.buildings).filter(|b| b.faction.as_deref() == Some(fid) && b.owner.is_none()).map(|b| KEEP * b.level.max(1)).collect();
    costs.sort();
    costs.iter().rev().skip(wrights(world, content, fid)).sum()
}

/// Buildings a people's wrights' lodges keep each dawn without coin (`keeps` a level): the Pact's
/// treasury could not keep 13 to 98 of its 98 buildings a dawn in session 1837.
fn wrights(world: &World, content: &Content, fid: &str) -> usize {
    world.places.values().flat_map(|p| &p.buildings).filter(|b| b.faction.as_deref() == Some(fid)).map(|b| content.buildings.get(&b.kind).map_or(0, |d| d.keeps * b.level) as usize).sum()
}

/// At dawn each people with a market pays its townsfolk to keep the buildings it holds in common: the
/// coins go from its treasury to its home market's purse (so the market can buy again: four markets
/// of 3,986 coins were sold dry in nine days of a copy of w1, Nov 10 2026, with nothing bringing
/// coin back), and a building kept does not wear that day. What the treasury cannot pay for wears
/// as ever, the buildings longest unused first. No coin is made or lost.
/// Past the wrights, the townsfolk take their keep first in the store's surplus (`keep_goods`), coin
/// only for the rest: in session 1841 four of five treasuries held 198-668 coins and left 7-62
/// buildings a dawn unkept while their stores held thousands of wheat, salt and charcoal past every want.
fn keep(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    for fid in world.factions.keys().cloned().collect::<Vec<_>>() {
        let home = world.factions[&fid].home.clone();
        if !world.markets.contains_key(&home) {
            continue;
        }
        let mut theirs: Vec<(u64, u64, u32)> = world.places.values().flat_map(|p| &p.buildings).filter(|b| b.faction.as_deref() == Some(fid.as_str()) && b.owner.is_none()).map(|b| (b.used, b.id, KEEP * b.level.max(1))).collect();
        theirs.sort_by(|a, b| b.cmp(a));
        // The wrights keep the dearest first; the treasury pays for the rest.
        let mut free: Vec<(u32, u64)> = theirs.iter().map(|&(_, id, cost)| (cost, id)).collect();
        free.sort_by(|a, b| b.cmp(a));
        let mut kept: std::collections::BTreeSet<u64> = free.iter().take(wrights(world, content, &fid)).map(|&(_, id)| id).collect();
        let (goods, worth) = keep_goods(world, content, &fid, &home, keep_cost(world, content, &fid), None);
        let treasury = world.factions[&fid].treasury;
        let (mut left, mut unkept) = (treasury + worth, 0);
        for (_, id, cost) in theirs {
            if kept.contains(&id) {
                continue;
            }
            if cost <= left {
                left -= cost;
                kept.insert(id);
            } else {
                unkept += 1;
            }
        }
        let paid = (treasury + worth - left).saturating_sub(worth);
        let f = world.factions.get_mut(&fid).unwrap();
        f.treasury -= paid;
        f.flow("keep", -(paid as i64));
        for (k, n) in &goods {
            bag_take(&mut f.stockpile, k, *n);
        }
        // The townsfolk use up the goods they take: put into the home market's stock, priced at a far
        // market's want, the Library's surplus filled its own market past glut each dawn (123 fish, 409
        // wheat), and sales to glutted markets failed some 200 times in sessions 2117-2236, Ilyra's 58 there.
        world.markets.get_mut(&home).unwrap().purse += paid;
        if !goods.is_empty() {
            log.push_data(tick, "keep_goods", Some(&home), &[], format!("{}'s townsfolk take {} from its store toward their keep (worth {worth} coins at the dearest market its wagons reach), and {paid} coins from its treasury.", world.factions[&fid].name, content.bag_text(&goods)), serde_json::json!({"news_for": fid, "worth": worth, "coins": paid}));
        }
        // The day's wear (sim's dawn) is made good beforehand.
        for b in world.places.values_mut().flat_map(|p| &mut p.buildings).filter(|b| kept.contains(&b.id)) {
            b.condition = (b.condition + actions::WEAR_PER_DAY).min(100.0 + actions::WEAR_PER_DAY);
        }
        if unkept > 0 {
            log.push_data(tick, "keep", Some(&home), &[], format!("{}'s treasury pays its townsfolk {paid} coins to keep its buildings and cannot keep {unkept} more: those wear.", world.factions[&fid].name), serde_json::json!({"news_for": fid, "unkept": unkept}));
        }
    }
}

/// What a people's store pays toward `due` coins of keep, and its worth: of what its wagons would sell
/// (raw goods past HAUL_KEEP, not SURPLUS: in session 1851 the Brotherhood held 300 each of sea-silk,
/// spice and whalebone, which its wagons sell down to exactly 300, with 22 coins in its treasury, and
/// left 149 building-dawns unkept), dearest first, at what the dearest market its wagons reach pays for
/// one more (the Library's home market, full of its bones and charcoal, came to take 10 wheat), never under half a good's
/// worth, or a fifth of it for a good the store holds in thousands. Never a treasure, find, gear, a good
/// worth 100 or more (the master's bog-oak and deep bloom), what any site still needs, or a great work's
/// rare part (named in under 10): the judge's watch on the first trial, Nov 23 2026. A store order paid
/// in kind (`order`, the good it orders) takes the same past ORDER_KEEP, never the good ordered: the
/// Library's 65 grave gold and the Pact's whalebone stood under HAUL_KEEP (session 1880).
pub fn keep_goods(world: &World, content: &Content, fid: &str, home: &str, due: u32, order: Option<&str>) -> (Bag, u32) {
    let (raw, except) = order.map_or((HAUL_KEEP, ""), |k| (ORDER_KEEP, k));
    let f = &world.factions[fid];
    let marts: Vec<&crate::state::Market> = world.factions.iter().filter(|(o, of)| (*o == fid || open_to(world, fid, &of.home)) && of.home != home).filter_map(|(_, of)| world.markets.get(&of.home)).chain(world.markets.get(home)).collect();
    let mut kept: std::collections::BTreeSet<&String> = world.places.values().flat_map(|p| &p.sites).flat_map(|s| s.needed.keys()).collect();
    kept.extend(content.buildings.values().filter(|d| d.ranks > 1).flat_map(|d| d.cost.iter().filter(|(_, n)| **n < 10).map(|(k, _)| k)));
    // (item, spare, market holds, least price, floor)
    let mut spare: Vec<(String, u32, u32, u32, u32)> = selling_past(world, content, fid, raw).into_iter().filter(|(k, _)| !kept.contains(k) && k != except).filter_map(|(k, keep)| {
        let d = content.items.get(&k).filter(|d| !d.treasure && d.found.is_none() && d.power == 0 && d.value < 100)?;
        let held = f.stockpile.get(&k).copied().unwrap_or(0);
        let fifth = d.value.div_ceil(5).max(1);
        let least = if held >= 1000 { fifth } else { d.value.div_ceil(2).max(1) };
        let floor = if held >= 1000 { fifth } else { 0 };
        let n = held.saturating_sub(keep);
        let at = marts.iter().map(|m| m.stock.get(k.as_str()).copied().unwrap_or(0)).min().unwrap_or(0);
        (n > 0).then(|| (k, n, at, least, floor))
    }).collect();
    let (mut bag, mut got) = (Bag::new(), 0);
    while let Some((p, s)) = spare.iter_mut().filter(|s| s.1 > 0).map(|s| (price_at(content, s.2, &s.0).max(s.4), s)).filter(|(p, s)| *p >= s.3 && *p <= due - got).max_by_key(|(p, _)| *p) {
        (s.1, s.2, got) = (s.1 - 1, s.2 + 1, got + p);
        bag_add(&mut bag, &s.0, 1);
    }
    (bag, got)
}

/// Load a wagon may carry.
/// How many wagons a people may keep on the roads: WAGONS_MAX and its trade works' more (the trade ladder, Ossi Nov 30 2026).
pub fn wagons_max(world: &World, content: &Content, fid: &str) -> usize {
    WAGONS_MAX + crate::state::works_sum(world, content, fid, |d, l| d.wagons * l) as usize
}

pub fn load_of(w: &Wagon) -> u32 {
    WAGON_LOAD + CART_LOAD * w.capacity
}

fn held(w: &Wagon) -> u32 {
    w.cargo.values().sum::<u32>() + w.wares.values().sum::<u32>() + w.sent.values().sum::<u32>()
}

/// What a people wants: what its works under way still need, and what its folk asked its
/// store for in vain ("the stockpile holds no plank" 204 times in 30 sessions of w1).
pub fn wants(world: &World, fid: &str) -> Bag {
    let f = &world.factions[fid];
    let mut need = Bag::new();
    for s in world.places.values().flat_map(|p| &p.sites).filter(|s| s.faction.as_deref() == Some(fid)) {
        for (k, n) in &s.needed {
            bag_add(&mut need, k, *n);
        }
    }
    for (k, n) in &f.asked {
        let e = need.entry(k.clone()).or_insert(0);
        *e = (*e).max(*n);
    }
    // Hired arms kept for bare coin take a keeping food in its stead (garrison biscuit, Nov 17 2026):
    // the Pact paid 320 coins a day for 16 sellswords while the Library's 1,145 wheat rotted. A people
    // keeping them wants 3 days of the first goods their keep may be paid in, so wagons bring it.
    let mut kinds: std::collections::BTreeMap<&str, u32> = Default::default();
    for m in world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid)) {
        *kinds.entry(m.kind.as_str()).or_default() += 1;
    }
    for (kind, count) in kinds {
        let keeps = world.upkeeps_of(fid, kind);
        if keeps[0].keys().any(|k| k != COINS) {
            continue;
        }
        if let Some(b) = keeps.into_iter().skip(1).find(|b| !b.is_empty() && !b.contains_key(COINS)) {
            for (k, n) in b {
                bag_add(&mut need, &k, n * count * 3);
            }
        }
    }
    need.remove(COINS);
    need
}

/// Of each good another people wants, a people keeps this many past its own wants before sending it
/// (half a smaller pile); and a load worth less than SENT_MIN coins is no journey (a copy of w1 sent
/// Ashford 1 wheat for 1 coin), unless it is the last a site of theirs lacks: the Black Library's
/// landmark stood at 199.7 of 200 work for want of 2 parchment while the Pact held 16 and the League 17.
const SENT_KEEP: u32 = 20;
const SENT_MIN: u32 = 20;
/// Of each good, what a haul to a far site it does not complete leaves in the store at least.
const HAUL_KEEP: u32 = 100;
/// Of each raw good, what a store order paid in kind leaves in the store at least.
const ORDER_KEEP: u32 = 40;

/// What a wagon at home takes to the people that wants most of what its store can spare, sold into
/// their store at its worth from their treasury: on Day 5683 of w1 the Pact held 4,162 wood while
/// every other people asked for wood, the Library 925 wheat while Ashford asked for it, and the
/// Brotherhood 111 iron ingots while the Pact bought iron, and no wagon carried any of it across.
fn sending(world: &World, content: &Content, fid: &str, room: u32) -> Option<(String, Bag)> {
    world.factions.iter()
        .filter(|(o, of)| *o != fid && of.treasury > 0 && world.markets.contains_key(&of.home) && open_to(world, fid, &of.home))
        .filter_map(|(o, of)| {
            let (mut bag, mut left, mut cost) = (Bag::new(), room, 0u32);
            for (v, k, m) in spare_for(world, content, fid, o) {
                let m = m.min(left).min((of.treasury - cost) / v);
                if m > 0 {
                    bag_add(&mut bag, &k, m);
                    (left, cost) = (left - m, cost + m * v);
                }
            }
            // A load that finishes a site goes first, the site with the least work left first.
            let finish = finishes(world, o, &bag).map(|(_, left)| std::cmp::Reverse((left * 10.0) as u32));
            (cost >= SENT_MIN || finish.is_some()).then(|| ((finish, cost), o.clone(), bag))
        })
        .max_by_key(|(key, _, _)| *key)
        .map(|(_, o, bag)| (o, bag))
}

/// What a wagon at home hauls from its own store to a site of its people away from home (the site,
/// the load): one that the load completes first, then the one with the least work left. Folk will
/// not plan a 19-hour road with planks (w1, sessions 1680-1693): 11 of 12 unfinished sites stood
/// away from home, Ashford's palisade lacking 209 plank while its store held 216, the Brotherhood's
/// den 32 plank with 133 in store. It keeps back what folk asked the store for in vain, what sites
/// at home still want, and a little of each; one wagon of a people hauls at a time.
fn hauling(world: &World, content: &Content, fid: &str, room: u32) -> Option<(u64, Bag)> {
    let f = &world.factions[fid];
    if f.wagons.iter().any(|w| w.haul.is_some()) {
        return None;
    }
    let mut keep = f.asked.clone();
    for s in world.places.get(&f.home).iter().flat_map(|p| &p.sites).filter(|s| s.faction.as_deref() == Some(fid)) {
        for (k, n) in &s.needed {
            bag_add(&mut keep, k, *n);
        }
    }
    // A load that completes a site leaves the store a little; one that only feeds it, half the pile and
    // at least HAUL_KEEP (a scripted copy of w1 hauled the Pact's 322 stone down to 22 into a pyramid).
    let spare = |k: &str, whole: bool| {
        let n = f.stockpile.get(k).copied().unwrap_or(0);
        n.saturating_sub(keep.get(k).copied().unwrap_or(0) + if whole { SENT_KEEP.min(n / 2) } else { HAUL_KEEP.max(n / 2) })
    };
    let load = |s: &Site, whole: bool| {
        let (mut bag, mut left) = (Bag::new(), room);
        for (k, n) in s.needed.iter().filter(|(k, _)| *k != COINS) {
            let m = (*n).min(spare(k, whole)).min(left);
            if m > 0 {
                bag_add(&mut bag, k, m);
                left -= m;
            }
        }
        bag
    };
    // At the wagons' own pace, not their guide's: Archeon carried a stolen skiff, so the Pact's three
    // wagons loaded wood for a hedge on Pearl Atoll, a sea lane away, 88 times in sessions 2115-2116
    // and never left home, as only ships in the store carry wagons over the sea.
    let far = world.distances_at(&f.home, &guide(world, fid), world.fleet_pace(fid));
    // A people's first hall of a kind raises its path rank, whoever laid it: the Brotherhood's first
    // thieves' guild at Ashford, Adanneon's, wanted 12 plank and 23 stone for 4 nights of plans while
    // the store held 48 and 138 (session 1864). A second of a kind adds nothing and stays the owner's.
    let first = |s: &Site| content.buildings[&s.kind].path.is_some()
        && !world.places.values().flat_map(|p| &p.buildings).any(|b| b.kind == s.kind && b.faction.as_deref() == Some(fid));
    world.places.iter().filter(|(pid, _)| **pid != f.home && far.contains_key(*pid)).flat_map(|(_, p)| &p.sites)
        .filter(|s| s.faction.as_deref() == Some(fid) && !s.needed.is_empty() && (!actions::own_site(content, s) || first(s)))
        .filter_map(|s| {
            let bag = load(s, true);
            let completes = s.needed.iter().all(|(k, n)| bag.get(k).copied().unwrap_or(0) >= *n);
            let bag = if completes { bag } else { load(s, false) };
            (completes || bag.values().sum::<u32>() >= SENT_MIN).then(|| ((completes, std::cmp::Reverse(((s.work_needed - s.work_done) * 10.0) as u32)), s.id, bag))
        })
        .max_by_key(|(key, _, _)| *key)
        .map(|(_, id, bag)| (id, bag))
}

/// Where the site `id` stands, if it still does.
fn site_place(world: &World, id: u64) -> Option<String> {
    world.places.iter().find(|(_, p)| p.sites.iter().any(|s| s.id == id)).map(|(k, _)| k.clone())
}

/// A site of people `o` whose wants their store and `bag` together cover in full, the least work left
/// first (its kind and that work), when `bag` brings some of what it lacks.
fn finishes<'a>(world: &'a World, o: &str, bag: &Bag) -> Option<(&'a str, f32)> {
    let stock = &world.factions[o].stockpile;
    let has = |k: &str| stock.get(k).copied().unwrap_or(0) + bag.get(k).copied().unwrap_or(0);
    world.places.values().flat_map(|p| &p.sites)
        .filter(|s| s.faction.as_deref() == Some(o) && !s.needed.is_empty())
        .filter(|s| s.needed.iter().all(|(k, n)| has(k) >= *n) && s.needed.keys().any(|k| bag.contains_key(k) && stock.get(k).copied().unwrap_or(0) < s.needed[k]))
        .map(|s| (s.kind.as_str(), s.work_needed - s.work_done))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// The kind of a site of people `o` whose wants their store now covers in full, and did not before
/// `got` came into it.
fn finished_by<'a>(world: &'a World, o: &str, got: &Bag) -> Option<&'a str> {
    let stock = &world.factions[o].stockpile;
    world.places.values().flat_map(|p| &p.sites)
        .filter(|s| s.faction.as_deref() == Some(o) && !s.needed.is_empty())
        .filter(|s| s.needed.iter().all(|(k, n)| stock.get(k).copied().unwrap_or(0) >= *n))
        .find(|s| s.needed.iter().any(|(k, n)| got.get(k).is_some_and(|g| stock.get(k).copied().unwrap_or(0) - g < *n)))
        .map(|s| s.kind.as_str())
}

/// Of what people `o` wants, what `fid`'s store can spare (worth, item, how many), dearest first.
pub fn spare_for(world: &World, content: &Content, fid: &str, o: &str) -> Vec<(u32, String, u32)> {
    let (f, of) = (&world.factions[fid], &world.factions[o]);
    let mine = wants(world, fid);
    // What wagons already carry to them: three of the Pact's took the Library the same 2 parchment.
    let mut road = Bag::new();
    for w in world.factions.values().flat_map(|f| &f.wagons).filter(|w| w.sent_to.as_deref() == Some(o)) {
        for (k, n) in &w.sent {
            bag_add(&mut road, k, *n);
        }
    }
    let spare = |k: &str| { let n = f.stockpile.get(k).copied().unwrap_or(0); n.saturating_sub(mine.get(k).copied().unwrap_or(0) + SENT_KEEP.min(n / 2)) };
    let mut want: Vec<(u32, String, u32)> = wants(world, o).into_iter().filter(|(k, _)| !actions::unique(content, k)).filter_map(|(k, n)| {
        let v = content.items.get(&k)?.value.max(1);
        let m = n.saturating_sub(of.stockpile.get(&k).copied().unwrap_or(0) + road.get(&k).copied().unwrap_or(0)).min(spare(&k));
        (m > 0).then_some((v, k, m))
    }).collect();
    want.sort_by(|a, b| b.0.cmp(&a.0));
    want
}

/// A people's trade as its own voice sees it on the site: what it wants (want, held), what other
/// peoples want of what it can spare, and what its wagons would sell now.
pub fn trade_view(world: &World, content: &Content, fid: &str) -> serde_json::Value {
    let f = &world.factions[fid];
    let wants: std::collections::BTreeMap<String, (u32, u32)> = wants(world, fid).into_iter().map(|(k, n)| { let have = f.stockpile.get(&k).copied().unwrap_or(0); (k, (n, have)) }).filter(|(_, (n, have))| have < n).collect();
    let others: std::collections::BTreeMap<String, Bag> = world.factions.iter()
        .filter(|(o, of)| *o != fid && world.markets.contains_key(&of.home))
        .map(|(o, _)| (o.clone(), spare_for(world, content, fid, o).into_iter().map(|(_, k, m)| (k, m)).collect::<Bag>()))
        .filter(|(_, b)| !b.is_empty()).collect();
    let selling: Vec<(String, u32)> = selling(world, content, fid).into_iter().map(|(k, keep)| { let n = f.stockpile.get(&k).copied().unwrap_or(0).saturating_sub(keep); (k, n) }).filter(|(_, n)| *n > 0).collect();
    serde_json::json!({"wants": wants, "others": others, "selling": selling, "raw": gathered(world, content)})
}

/// A wagon come to the home of the people it carries goods for: they buy what their treasury pays
/// for at its worth into their store; the rest it sells at their market.
fn deliver(world: &mut World, content: &Content, fid: &str, to: &str, w: &mut Wagon, log: &mut Log) {
    let (mut got, mut paid) = (Bag::new(), 0u32);
    let of = world.factions.get_mut(to).unwrap();
    for (k, n) in std::mem::take(&mut w.sent) {
        let v = content.items.get(&k).map_or(1, |d| d.value.max(1));
        let m = n.min(of.treasury / v);
        if m > 0 {
            of.treasury -= m * v;
            paid += m * v;
            bag_add(&mut of.stockpile, &k, m);
            bag_add(&mut got, &k, m);
        }
        if n > m {
            bag_add(&mut w.wares, &k, n - m);
        }
    }
    w.sent_to = None;
    if got.is_empty() {
        return;
    }
    of.flow("wagons", -(paid as i64));
    let stock = of.stockpile.clone();
    of.asked.retain(|k, n| stock.get(k).copied().unwrap_or(0) < *n);
    w.purse += paid;
    let (seller, buyer, text) = (world.factions[fid].name.clone(), world.factions[to].name.clone(), content.bag_text(&got));
    let here = world.factions[to].home.clone();
    let last = finished_by(world, to, &got).map(|k| content.building_name(k));
    let tail = last.as_ref().map_or(String::new(), |b| format!(", the last they lacked for their {b}"));
    world.aim_trade(fid, to);
    // The seller's copy has no place: at the buyer's home it was the same line twice (Ossi, Dec 2 2026).
    for (news, place) in [(fid, None), (to, Some(here.as_str()))] {
        log.push_data(world.tick, "delivery", place, &[], format!("{seller}'s wagon {} brings {buyer} {text} they wanted{tail}, for {paid} coins from their treasury.", w.id), serde_json::json!({"news_for": news, "coins": paid, "finished": last.is_some()}));
    }
}

/// A people's coin: its treasury and its home market's purse.
fn wealth(world: &World, fid: &str) -> u32 {
    let f = &world.factions[fid];
    f.treasury + world.markets.get(&f.home).map_or(0, |m| m.purse)
}

/// Whether a wagon sells a good at `place`: what its voice set to sell, anywhere; the rest only to a
/// people at least as rich, so coin goes from the rich to the poor: the Pact (~100,000 coins) sold its
/// unused tumbler locks at the League's and the Library's markets and emptied them (2,731 to 178 and
/// 3,749 to 44 coins in 30 days of a scripted copy of w1), while Ashford had 1 coin to its name.
fn may_sell(world: &World, fid: &str, place: &str, item: &str) -> bool {
    let Some(owner) = world.factions.iter().find(|(_, f)| f.home == place).map(|(k, _)| k) else { return false };
    world.factions[fid].trade.get(item).is_some_and(|n| *n < 0) || wealth(world, owner) >= wealth(world, fid)
}

/// The goods gathered somewhere: at a place's sources or a building's (a farm, a well, a mine).
fn gathered<'a>(world: &'a World, content: &'a Content) -> std::collections::BTreeSet<&'a String> {
    world.places.values().flat_map(|p| p.resources.iter().map(|r| &r.def.item)).chain(content.buildings.values().filter_map(|b| b.resource.as_ref().map(|r| &r.item))).collect()
}

/// Days a made good lies untouched in a people's store before its wagons sell it, and how many of each
/// arm a people keeps however long unused, for guards and musters. A good its wagons took to sell and
/// brought back unsold counts as touched, so the next loads try other goods.
const UNUSED_DAYS: u64 = 10;
const ARMS_KEEP: u32 = 10;

/// What a people's wagons sell (item, keep at home), dearest load first: raw goods past SURPLUS, and
/// made goods no one has touched in UNUSED_DAYS (not food, drink, medicine or beasts, nothing it wants,
/// nothing one of a kind); its voice's trade rules over that. Ashford held some 48,000 coins of goods,
/// 20 tumbler locks, 59 shields, 89 toll tokens, with 1 coin in its treasury, and its wagon carried
/// flax, the only good past 300 (Day 5683 of w1).
pub fn selling(world: &World, content: &Content, fid: &str) -> Vec<(String, u32)> {
    selling_past(world, content, fid, SURPLUS)
}

/// `selling`, with raw goods past `raw` rather than SURPLUS.
fn selling_past(world: &World, content: &Content, fid: &str, raw: u32) -> Vec<(String, u32)> {
    let f = &world.factions[fid];
    let (want, today) = (wants(world, fid), world.tick / 24);
    // Raw is what is gathered somewhere, or what no recipe makes: a padlock or a tumbler lock is a
    // "material" too, and stone is fired from clay as well as quarried.
    let made: std::collections::BTreeSet<&String> = content.recipes.values().flat_map(|r| r.outputs.keys()).collect();
    let gathered = gathered(world, content);
    // A people whose scorpions stand at home keeps every crossbow bolt for them: the Pact's wagon took
    // 62 of its 72 wyrm-scale quarrels to sell (chat note 296.1), as the swoop's shots are no draw.
    let scorpions = world.places.get(&f.home).is_some_and(|p| p.buildings.iter().any(|b| b.faction.as_deref() == Some(fid) && content.buildings.get(&b.kind).is_some_and(|d| d.skyward > 0)));
    let mut sell: std::collections::BTreeMap<String, u32> = f.stockpile.iter().filter_map(|(k, n)| {
        let d = content.items.get(k)?;
        if d.value == 0 || actions::unique(content, k) || k.starts_with("broken_") || want.contains_key(k) || (scorpions && d.kind == "ammo" && d.with.iter().any(|w| w == "crossbow")) {
            return None;
        }
        let keep = match d.kind.as_str() {
            "food" | "drink" | "medicine" | "livestock" => return None,
            _ if gathered.contains(k) || !made.contains(k) => raw,
            _ if f.drawn.get(k).is_none_or(|t| today < t + UNUSED_DAYS) => return None,
            "weapon" | "armor" | "shield" | "ammo" => ARMS_KEEP,
            _ => 0,
        };
        (*n > keep).then(|| (k.clone(), keep))
    }).collect();
    for (k, n) in &f.trade {
        if *n < 0 {
            sell.insert(k.clone(), n.unsigned_abs());
        } else {
            sell.remove(k);
        }
    }
    let worth = |k: &String, keep: u32| f.stockpile.get(k).copied().unwrap_or(0).saturating_sub(keep) * content.items.get(k).map_or(0, |d| d.value);
    let mut sell: Vec<(String, u32)> = sell.into_iter().collect();
    sell.sort_by_key(|(k, keep)| std::cmp::Reverse(worth(k, *keep)));
    sell
}

/// What a people's wagons sell (item, keep at home) and buy (item, want at home): what it wants, and
/// its voice's trade rules beside it.
fn rules(world: &World, content: &Content, fid: &str) -> (Vec<(String, u32)>, Vec<(String, u32)>) {
    let mut buy = wants(world, fid);
    for (k, n) in &world.factions[fid].trade {
        if *n > 0 {
            let e = buy.entry(k.clone()).or_insert(0);
            *e = (*e).max(*n as u32);
        } else {
            buy.remove(k);
        }
    }
    (selling(world, content, fid), buy.into_iter().collect())
}

/// Where a wagon goes next: its set route in turn, else its people's works away from home with goods
/// waiting, then a market for what it carries to sell, then home.
/// What a wagon may take up at a place: what lies in its people's common works there, not coins
/// (left where they are) and not what is in a character's own building, though it bears the people's name.
fn pickup(world: &World, fid: &str, place: &str) -> u32 {
    world.places[place].buildings.iter().filter(|b| b.faction.as_deref() == Some(fid) && b.owner.is_none())
        .flat_map(|b| b.stash.iter()).filter(|(k, _)| k.as_str() != COINS).map(|(_, n)| *n).sum()
}

/// Where a wagon calls to fetch: a far place of its people's, reached from here, with 10 or more to take.
fn works_at(world: &World, fid: &str, far: &std::collections::BTreeMap<String, u64>) -> Vec<(String, u32)> {
    let home = &world.factions[fid].home;
    far.keys().filter(|p| *p != home).map(|p| (p.clone(), pickup(world, fid, p))).filter(|(_, n)| *n >= 10).collect()
}

fn next_stop(world: &World, content: &Content, fid: &str, w: &Wagon) -> String {
    let f = &world.factions[fid];
    if !w.route.is_empty() {
        return w.route[w.next % w.route.len()].clone();
    }
    let far = world.distances_at(&w.place, &guide(world, fid), world.fleet_pace(fid));
    if let Some(to) = w.sent_to.as_ref().and_then(|o| world.factions.get(o)).map(|o| o.home.clone()).filter(|h| !w.sent.is_empty() && far.contains_key(h)) {
        return to;
    }
    if let Some(to) = w.haul.and_then(|id| site_place(world, id)).filter(|p| !w.sent.is_empty() && far.contains_key(p)) {
        return to;
    }
    let near =|pids: Vec<String>| pids.into_iter().filter(|p| far.contains_key(p) || *p == w.place).min_by_key(|p| far.get(p).copied().unwrap_or(0));
    if held(w) < load_of(w) {
        let works: Vec<String> = works_at(world, fid, &far).into_iter().map(|(p, _)| p).filter(|p| *p != w.place).collect();
        if let Some(p) = near(works) {
            return p;
        }
    }
    // The market that would give most for its wares and has most of what home wants, a little less
    // for each hour away; one where it would sell and buy nothing is no stop.
    let buy = rules(world, content, fid).1;
    let worth = |p: &str| -> i64 {
        let sells: u32 = w.wares.iter().filter(|(k, _)| may_sell(world, fid, p, k)).map(|(k, n)| sale_value(world, content, p, k, *n)).sum();
        let lacks = |k: &String, want: u32| want.saturating_sub(f.stockpile.get(k).copied().unwrap_or(0) + w.cargo.get(k).copied().unwrap_or(0));
        // Only what its purse pays for: wagons with 1 or 2 coins went from market to market for weeks
        // over goods they could not buy, or full with flax no market paid for, and never came home (Ashford's, the League's, the Pact's, Nov 12 2026).
        let buys: u32 = buy.iter().map(|(k, n)| {
            let ask = asks(world, content, p, k);
            if ask == 0 || ask > w.purse || held(w) >= load_of(w) { 0 } else { world.markets[p].stock.get(k).copied().unwrap_or(0).min(lacks(k, *n)).min(w.purse / ask) * content.items.get(k).map_or(0, |d| d.value) }
        }).sum();
        (sells + buys) as i64
    };
    // A few planks its folk wait for are worth the road, however far: the hours only choose between markets.
    let best = world.markets.keys().filter(|p| **p != f.home && **p != w.place && open_to(world, fid, p) && far.contains_key(*p))
        .map(|p| (worth(p), p.clone())).filter(|(v, _)| *v > 0).map(|(v, p)| (v - 5 * far[&p] as i64, p)).max_by_key(|(v, _)| *v);
    match best {
        Some((_, p)) => p,
        None => f.home.clone(),
    }
}

/// Each hour the wagons move: at their works they load what waits, at home they unload and take on
/// wares and coins, at a market they sell and buy; on the road enemies at war may fall on them.
pub fn step(world: &mut World, content: &Content, log: &mut Log) {
    open_markets(world, log);
    let tick = world.tick;
    let fids: Vec<String> = world.factions.iter().filter(|(_, f)| !f.wagons.is_empty()).map(|(k, _)| k.clone()).collect();
    for fid in fids {
        for i in 0..world.factions[&fid].wagons.len() {
            let mut w = world.factions[&fid].wagons[i].clone();
            if w.busy_until > tick {
                continue;
            }
            let arrived = w.heading.take();
            // The last road it came by: a sea lane brings pirates.
            let came = w.way.iter().rev().nth(1).cloned().unwrap_or_else(|| w.place.clone());
            if let Some(h) = &arrived {
                w.place = h.clone();
            }
            let by_sea = arrived.is_some() && world.is_lane(&came, &w.place);
            at_stop(world, content, &fid, &mut w, log);
            // Waylaid where it calls, with what it took on there.
            if arrived.is_some() && waylaid(world, content, &fid, &mut w, by_sea, log) {
                world.factions.get_mut(&fid).unwrap().wagons[i] = w;
                continue;
            }
            let to = next_stop(world, content, &fid, &w);
            if to != w.place {
                if let Some((h, way)) = world.route_at(&w.place, &to, &guide(world, &fid), world.fleet_pace(&fid)) {
                    (w.way, w.set_out) = (way, tick);
                    let speed = w.speed + crate::state::works_sum(world, content, &fid, |d, l| d.wagon_speed * l);
                    w.busy_until = tick + ((h as f32) * 3.0 / (3.0 + speed as f32)).ceil().max(1.0) as u64;
                    w.heading = Some(to);
                    if !w.route.is_empty() {
                        w.next = (w.next + 1) % w.route.len();
                    }
                }
            } else if !w.route.is_empty() {
                w.next = (w.next + 1) % w.route.len();
            }
            world.factions.get_mut(&fid).unwrap().wagons[i] = w;
        }
    }
}

fn at_stop(world: &mut World, content: &Content, fid: &str, w: &mut Wagon, log: &mut Log) {
    let tick = world.tick;
    let home = world.factions[fid].home.clone();
    let here = w.place.clone();
    // A haul is put into its site here; what the site no longer wants (or the site gone) goes home.
    if let Some(id) = w.haul.filter(|_| here != home) {
        let at = site_place(world, id);
        if at.as_deref() == Some(here.as_str()) {
            let s = world.places.get_mut(&here).unwrap().sites.iter_mut().find(|s| s.id == id).unwrap();
            let mut got = Bag::new();
            for (k, n) in w.sent.clone() {
                let m = n.min(s.needed.get(&k).copied().unwrap_or(0));
                if m > 0 {
                    bag_take(&mut s.needed, &k, m);
                    bag_take(&mut w.sent, &k, m);
                    bag_add(&mut got, &k, m);
                }
            }
            let (kind, rest) = (s.kind.clone(), s.needed.clone());
            if !got.is_empty() {
                let tail = if rest.is_empty() { ": it has all it wants, and waits only for hands".to_string() } else { format!("; it still wants {}", content.bag_text(&rest)) };
                log.push_data(tick, "supply", Some(&here), &[], format!("{}'s wagon {} brings {} from the store at home into the {} #{id}{tail}.", world.factions[fid].name, w.id, content.bag_text(&got), content.building_name(&kind)), serde_json::json!({"news_for": fid, "haul": id, "wagon": w.id, "pieces": got.values().sum::<u32>()}));
            }
        }
        if at.is_none() || at.as_deref() == Some(here.as_str()) {
            for (k, n) in std::mem::take(&mut w.sent) {
                bag_add(&mut w.cargo, &k, n);
            }
            w.haul = None;
        }
    }
    // The people's works here hand over what their labourers left.
    let room = load_of(w).saturating_sub(held(w));
    if here != home && room > 0 {
        let mut left = room;
        let mut took = Bag::new();
        // What home holds least of first, not by name: the Pact's iron mine would have sent 7,716 clay
        // before any of its 2,380 ore.
        let stock = &world.factions[fid].stockpile;
        let mut lots: Vec<(usize, String, u32)> = world.places[&here].buildings.iter().enumerate().filter(|(_, b)| b.faction.as_deref() == Some(fid) && b.owner.is_none())
            .flat_map(|(i, b)| b.stash.iter().filter(|(k, _)| k.as_str() != COINS).map(move |(k, n)| (i, k.clone(), *n))).collect();
        lots.sort_by_key(|(_, k, _)| stock.get(k).copied().unwrap_or(0));
        let bs = &mut world.places.get_mut(&here).unwrap().buildings;
        for (i, k, n) in lots {
            let m = n.min(left);
            if m > 0 {
                bag_take(&mut bs[i].stash, &k, m);
                bag_add(&mut took, &k, m);
                left -= m;
            }
        }
        for (k, n) in &took {
            bag_add(&mut w.cargo, k, *n);
        }
    }
    if here == home {
        let f = world.factions.get_mut(fid).unwrap();
        let brought = std::mem::take(&mut w.cargo);
        for (k, n) in brought.iter().chain(w.wares.iter()).chain(w.sent.iter()) {
            bag_add(&mut f.stockpile, k, *n);
        }
        (w.wares, w.sent, w.sent_to, w.haul) = (Bag::new(), Bag::new(), None, None);
        f.asked.retain(|k, n| f.stockpile.get(k).copied().unwrap_or(0) < *n);
        f.flow("wagons", w.purse as i64);
        f.treasury += std::mem::take(&mut w.purse);
        if !brought.is_empty() {
            let name = f.name.clone();
            log.push_data(tick, "wagon", Some(&here), &[], format!("{name}'s wagon {} brings home {}.", w.id, content.bag_text(&brought)), serde_json::json!({"news_for": fid}));
        }
        // First what its people's far sites lack, unless the voice set it a route.
        if w.route.is_empty() {
            if let Some((id, bag)) = hauling(world, content, fid, load_of(w)) {
                let to = site_place(world, id).unwrap_or_default();
                let f = world.factions.get_mut(fid).unwrap();
                for (k, n) in &bag {
                    bag_take(&mut f.stockpile, k, *n);
                }
                let kind = world.places[&to].sites.iter().find(|s| s.id == id).map(|s| s.kind.clone()).unwrap_or_default();
                log.push_data(tick, "wagon", Some(&here), &[], format!("{}'s wagon {} sets out with {} from the store for the {} #{id} at {}.", world.factions[fid].name, w.id, content.bag_text(&bag), content.building_name(&kind), world.place_name(&to)), serde_json::json!({"news_for": fid, "haul": id}));
                (w.sent, w.haul) = (bag, Some(id));
            }
        }
        // One wagon at a time goes out empty to fetch, while a full load waits at its people's far works:
        // every wagon filled up with wares at home, so none had room to call there, and the Pact's iron
        // mine held 11,021 goods (7,716 clay) and its sawmill 9,079 while its folk ordered clay for
        // 1,205 coins in vain and its foundry stood 186 clay short (session 2224).
        // Counted as the wagon would go for it (a works it reaches, 10 or more there, no coins, no one's own
        // home): counted from every far store, a wagon went out empty to a works it never set out for.
        let waiting: u32 = works_at(world, fid, &world.distances_at(&home, &guide(world, fid), world.fleet_pace(fid))).iter().map(|(_, n)| n).sum();
        let fetching = world.factions[fid].wagons.iter().any(|o| o.id != w.id && o.wares.is_empty() && o.sent.is_empty() && o.heading.as_ref().unwrap_or(&o.place) != &home);
        let fetch = w.route.is_empty() && w.haul.is_none() && waiting >= load_of(w) && !fetching;
        // Wares to sell, and coins to buy with, when some market is open to them.
        if !fetch && world.markets.keys().any(|p| *p != home && open_to(world, fid, p)) {
            let mut room = load_of(w).saturating_sub(held(w));
            // Then what another people wants, unless the voice set it a route.
            if w.route.is_empty() && w.haul.is_none() {
                if let Some((to, bag)) = sending(world, content, fid, room) {
                    let f = world.factions.get_mut(fid).unwrap();
                    for (k, n) in &bag {
                        bag_take(&mut f.stockpile, k, *n);
                        room -= n;
                    }
                    (w.sent, w.sent_to) = (bag, Some(to));
                }
            }
            let (sell, buy) = rules(world, content, fid);
            let f = world.factions.get_mut(fid).unwrap();
            for (k, keep) in sell {
                let n = f.stockpile.get(&k).copied().unwrap_or(0).saturating_sub(keep).min(room);
                if n > 0 {
                    bag_take(&mut f.stockpile, &k, n);
                    bag_add(&mut w.wares, &k, n);
                    room -= n;
                }
            }
            if !buy.is_empty() {
                let n = (f.treasury / TREASURY_SHARE).min(WAGON_PURSE);
                f.treasury -= n;
                f.flow("wagons", -(n as i64));
                w.purse += n;
            }
        }
        return;
    }
    if !world.markets.contains_key(&here) || !open_to(world, fid, &here) {
        return;
    }
    if let Some(to) = w.sent_to.clone().filter(|o| world.factions.get(o).is_some_and(|of| of.home == here)) {
        deliver(world, content, fid, &to, w, log);
    }
    // A wagon calling at another people's market warms the two to each other.
    if let Some(owner) = world.factions.iter().find(|(o, f)| f.home == here && o.as_str() != fid).map(|(k, _)| k.clone()) {
        world.warm(fid, &owner);
    }
    // At a market: sell its wares, then buy what home lacks.
    // Of the purse it finds, a wagon is paid half at most: the rest is for the folk who sell there.
    let spare = world.markets[&here].purse / PURSE_SHARE;
    let (mut sold, mut got) = (Bag::new(), 0u32);
    let wares: Vec<(String, u32)> = w.wares.clone().into_iter().filter(|(k, _)| may_sell(world, fid, &here, k)).collect();
    for (k, n) in wares {
        let floor = content.items.get(&k).map_or(1, |d| d.value.div_ceil(2)).max(1);
        for _ in 0..n {
            let p = pays(world, content, &here, &k);
            if p == 0 || p < floor || got + p > spare {
                break;
            }
            let m = world.markets.get_mut(&here).unwrap();
            m.purse -= p;
            bag_add(&mut m.stock, &k, 1);
            bag_take(&mut w.wares, &k, 1);
            bag_add(&mut sold, &k, 1);
            got += p;
        }
    }
    w.purse += got;
    let (_, buy) = rules(world, content, fid);
    let (mut bought, mut paid) = (Bag::new(), 0u32);
    for (k, want) in buy {
        let have = world.factions[fid].stockpile.get(&k).copied().unwrap_or(0) + w.cargo.get(&k).copied().unwrap_or(0);
        for _ in have..want {
            let p = asks(world, content, &here, &k);
            if p == 0 || p > w.purse || held(w) >= load_of(w) {
                break;
            }
            let m = world.markets.get_mut(&here).unwrap();
            bag_take(&mut m.stock, &k, 1);
            m.purse += p;
            w.purse -= p;
            bag_add(&mut w.cargo, &k, 1);
            bag_add(&mut bought, &k, 1);
            paid += p;
        }
    }
    if !sold.is_empty() || !bought.is_empty() {
        let what = [(!sold.is_empty()).then(|| format!("sells {} for {got} coins", content.bag_text(&sold))), (!bought.is_empty()).then(|| format!("buys {} for {paid}", content.bag_text(&bought)))].into_iter().flatten().collect::<Vec<_>>().join(" and ");
        log.push_data(tick, "wagon", Some(&here), &[], format!("{}'s wagon {} {what} at the market of {}.", world.factions[fid].name, w.id, world.place_name(&here)), serde_json::json!({"news_for": fid}));
    }
}

/// Enemies at war where a wagon comes (minions holding or patrolling there, folk on patrol) fall on
/// it when they are the stronger: its load falls to them, or to the ground for those who come.
/// Who would fall on a people's wagon come into `here` by sea though no war is between them:
/// pirates, on patrol with a ship they can sail, of no people allied to it.
pub fn pirates(world: &World, fid: &str, here: &str) -> Vec<String> {
    world.characters.values()
        .filter(|c| c.alive && !c.asleep && c.place == here && c.patrol && !actions::travelling(c) && c.faction != fid && !world.spares_wagons(fid, &c.faction) && world.sail_pace(&c.id) > 1.0)
        .map(|c| c.id.clone()).collect()
}

/// A wagon's guards: those fitted to it and the riders its people's works send with every wagon.
pub fn guards(world: &World, content: &Content, fid: &str, w: &Wagon) -> u32 {
    w.guards + crate::state::works_sum(world, content, fid, |d, l| d.wagon_guards * l)
}

fn waylaid(world: &mut World, content: &Content, fid: &str, w: &mut Wagon, by_sea: bool, log: &mut Log) -> bool {
    if held(w) == 0 && w.purse == 0 {
        return false;
    }
    let here = w.place.clone();
    let foes: Vec<u64> = world.creatures.iter().filter(|m| m.place == here && m.busy_until <= world.tick && m.faction.as_deref().is_some_and(|f| world.is_hostile(f, fid)) && matches!(m.order, Order::Hold { .. } | Order::Patrol)).map(|m| m.id).collect();
    let mut folk: Vec<String> = world.characters.values().filter(|c| c.alive && !c.asleep && c.place == here && c.patrol && !actions::travelling(c) && world.is_hostile(&c.faction, fid)).map(|c| c.id.clone()).collect();
    if by_sea {
        let more: Vec<String> = pirates(world, fid, &here).into_iter().filter(|p| !folk.contains(p)).collect();
        folk.extend(more);
    }
    // A company of the roads lying in wait for this people's wagons (loot.rs `roads`).
    // Standing there (no heading), not idle by the clock: lying in wait sets busy_until an hour on
    // in creatures::step just before this hour's wagons come in, so no company of the roads ever fell
    // on a wagon (Free Company since session 1758, thief-takers twice, sessions 2043-2046).
    let wild: Vec<u64> = world.creatures.iter().filter(|m| m.place == here && m.heading.is_none() && m.faction.is_none() && m.preys.as_deref() == Some(fid)).map(|m| m.id).collect();
    if foes.is_empty() && folk.is_empty() && wild.is_empty() {
        return false;
    }
    let wild_strength: i32 = wild.iter().filter_map(|id| world.creatures.iter().find(|m| m.id == *id)).filter_map(|m| content.wild.get(&m.kind)).map(|d| d.strength).sum();
    let foes: Vec<u64> = foes.into_iter().chain(wild.iter().copied()).collect();
    let attack: i32 = wild_strength + foes.iter().filter(|id| !wild.contains(id)).filter_map(|id| world.creatures.iter().find(|m| m.id == *id)).map(|m| world.minion_strength(m)).sum::<i32>() + folk.iter().map(|id| actions::strength(&world.characters[id], content)).sum::<i32>();
    let defend = DRIVERS + GUARD * guards(world, content, fid, w) as i32;
    let roll: f32 = rand::random::<f32>() * 0.5 + 0.75;
    let (them, tick) = (world.factions[fid].name.clone(), world.tick);
    let who = foes.first().and_then(|id| world.creatures.iter().find(|m| m.id == *id)).and_then(|m| m.faction.clone()).or_else(|| folk.first().map(|c| world.characters[c].faction.clone())).unwrap_or_default();
    let company = wild.first().and_then(|id| world.creatures.iter().find(|m| m.id == *id)).and_then(|m| content.wild.get(&m.kind)).map(|d| crate::combat::many(&d.name));
    let by = world.factions.get(&who).map(|f| f.name.clone()).or(company).unwrap_or_else(|| "enemies".to_string());
    if (attack as f32) * roll <= defend as f32 {
        log.push(tick, "wagon", Some(&here), &[], format!("{by} fall on {them}'s wagon {} at {} and are beaten off by its guards.", w.id, world.place_name(&here)));
        return false;
    }
    // Piracy is no act of war: it sours the two peoples instead.
    if world.is_hostile(&who, fid) {
        crate::war::points(world, &who, fid, crate::war::WAGON);
    } else {
        world.relate(&who, fid, -10);
    }
    let mut loot = std::mem::take(&mut w.cargo);
    for (k, n) in std::mem::take(&mut w.wares).into_iter().chain(std::mem::take(&mut w.sent)) {
        bag_add(&mut loot, &k, n);
    }
    (w.sent_to, w.haul) = (None, None);
    let coins = std::mem::take(&mut w.purse);
    let text = content.bag_text(&loot);
    if let Some(m) = foes.first().and_then(|id| world.creatures.iter_mut().find(|m| m.id == *id)) {
        for (k, n) in &loot {
            bag_add(&mut m.carrying, k, *n);
        }
        bag_add(&mut m.carrying, COINS, coins);
    } else {
        let g = &mut world.places.get_mut(&here).unwrap().ground;
        for (k, n) in &loot {
            bag_add(g, k, *n);
        }
        bag_add(g, COINS, coins);
    }
    let names: Vec<&str> = folk.iter().map(|id| world.characters[id].name.as_str()).collect();
    let by = if names.is_empty() { by } else { names.join(", ") };
    log.push_data(tick, "wagon_robbed", Some(&here), &folk.iter().map(String::as_str).collect::<Vec<_>>(), format!("{by} fall on {them}'s wagon {} at {} and take {text}{}.", w.id, world.place_name(&here), if coins > 0 { format!(" and {coins} coins") } else { String::new() }), serde_json::json!({"news_for": fid}));
    w.heading = Some(world.factions[fid].home.clone());
    let (hours, way) = world.route_at(&here, &world.factions[fid].home, &guide(world, fid), world.fleet_pace(fid)).unwrap_or_default();
    (w.way, w.set_out) = (way, tick);
    w.busy_until = tick + hours.max(1);
    true
}

/// The keep of a people's buildings, for its folk at night once the treasury holds under 30 days of it.
pub fn keep_line(world: &World, content: &Content, fid: &str) -> Option<String> {
    let (f, cost) = (world.factions.get(fid)?, keep_cost(world, content, fid));
    if cost == 0 || !world.markets.contains_key(&f.home) || f.treasury >= cost * 30 {
        return None;
    }
    // Of the keepers, the one on the people's own paths: the wrights' lodge (craft) or the sea's careening dock (craft wake 2017).
    let top = world.top_paths(content, fid);
    let mut keepers: Vec<_> = content.buildings.values().filter(|d| d.keeps > 0).collect();
    keepers.sort_by_key(|d| (!d.path.as_ref().is_some_and(|p| top.contains(p)), d.path_rank));
    let lodge = keepers.first().map_or(String::new(), |d| format!(", or raise a {} ({} rank {}), whose hands keep {} of them a level for nothing", d.name, d.path.as_deref().unwrap_or(""), d.path_rank, d.keeps));
    Some(format!("Keeping your people's buildings costs {cost} coins a day: your market's townsfolk take it first in the store's surplus at their price (raw goods past {HAUL_KEEP}, made goods {UNUSED_DAYS} days untouched; nothing a site needs), then from the treasury, which holds {} ({} days). What neither pays for wears: tear down what stands idle{lodge}.", f.treasury, f.treasury / cost))
}

/// Other peoples' wagons sailing into a harbour `c` reaches before they do, within a day: a pirate's quarry.
pub fn ships_due(world: &World, c: &Character) -> Vec<String> {
    let far = world.distances(&c.place, &c.id);
    let mut due: Vec<(u64, String)> = world.factions.iter().filter(|(fid, _)| **fid != c.faction && !world.spares_wagons(fid, &c.faction)).flat_map(|(_, f)| f.wagons.iter().map(move |w| (f, w))).filter_map(|(f, w)| {
        let to = w.heading.as_ref()?;
        let came = w.way.iter().rev().nth(1).unwrap_or(&w.place);
        let left = w.busy_until.saturating_sub(world.tick);
        let reach = *far.get(to).or((to == &c.place).then_some(&0))?;
        (world.is_lane(came, to) && left <= 24 && reach <= left).then(|| (left, format!("{}'s wagon {} into {} in {left}h ({}h from you; {} coins, {} goods)", f.name, w.id, world.place_name(to), reach, w.purse, w.cargo.values().chain(w.wares.values()).sum::<u32>())))
    }).collect();
    due.sort();
    due.into_iter().take(3).map(|(_, s)| s).collect()
}

/// Hours until wagon `w` rolls through `place` on its road (not the market it makes for), if it will.
pub fn road_eta(world: &World, w: &Wagon, place: &str) -> Option<u64> {
    let (n, span) = (w.way.len() as u64, w.busy_until.saturating_sub(w.set_out).max(1));
    if w.heading.is_none() || w.busy_until <= world.tick || (w.purse == 0 && held(w) == 0) {
        return None;
    }
    let now = (world.tick.saturating_sub(w.set_out) * n / span) as usize;
    let j = w.way[..w.way.len().saturating_sub(1)].iter().enumerate().skip(now).find(|(_, p)| *p == place)?.0 as u64;
    Some((w.set_out + (j * span).div_ceil(n)).saturating_sub(world.tick))
}

/// Other peoples' wagons (no ally's) `c` can reach on their road before they pass, within a day:
/// waylay was offered 0 times in session 1451, as the wagons roll Ashford-Athenaeum by Wolf Gully,
/// Wolfcairn and Greenwood with 600-911 coins and no guard, where no one stood the hour they passed.
/// Each with one's own odds alone (session 1887: 25 nights were told of wagons, 515 coins unguarded
/// 3h off among them, and none lay in wait; the night never said what it was worth or the odds).
/// Each: hours till it passes, one's own odds alone, where, and its line.
pub fn roads_due(world: &World, content: &Content, c: &Character) -> Vec<(u64, u32, String, String)> {
    let far = world.distances(&c.place, &c.id);
    let atk = crate::actions::strength(c, content);
    let mut due: Vec<(u64, u32, String, String)> = world.factions.iter().filter(|(fid, _)| **fid != c.faction && !world.spares_wagons(fid, &c.faction)).flat_map(|(fid, f)| f.wagons.iter().map(move |w| (fid, f, w))).filter_map(|(fid, f, w)| {
        let (eta, p, reach) = w.way.iter().filter_map(|p| Some((road_eta(world, w, p)?, p, if *p == c.place { 0 } else { *far.get(p)? }))).filter(|(eta, _, reach)| reach <= eta && *eta <= 24).min_by_key(|t| t.0)?;
        let g = guards(world, content, fid, w);
        let odds = crate::actions::waylay_chance(atk, DRIVERS + GUARD * g as i32);
        Some((eta, odds, p.clone(), format!("{}'s wagon {} passes {} in {eta}h ({reach}h from you; {} coins, {} goods, {g} guards; alone you win {odds} in 100)", f.name, w.id, world.place_name(p), w.purse, held(w))))
    }).collect();
    due.sort();
    due.truncate(3);
    due
}

/// A people's wagons and trade, one line for its folk at night.
pub fn wagons_line(world: &World, content: &Content, fid: &str) -> Option<String> {
    let f = world.factions.get(fid)?;
    let (sell, buy) = rules(world, content, fid);
    let ws: Vec<String> = f.wagons.iter().map(|w| {
        let at = match &w.heading { Some(h) => format!("on the road to {}", world.place_name(h)), None => format!("at {}", world.place_name(&w.place)) };
        let sent = w.sent_to.as_ref().and_then(|o| world.factions.get(o)).filter(|_| !w.sent.is_empty()).map(|o| format!("{} wanted by {}", content.bag_text(&w.sent), o.name));
        let load = [(!w.cargo.is_empty()).then(|| content.bag_text(&w.cargo)), sent, (!w.wares.is_empty()).then(|| format!("{} to sell", content.bag_text(&w.wares)))].into_iter().flatten().collect::<Vec<_>>().join(", ");
        let load = if load.is_empty() { String::new() } else { format!(", carrying {load}") };
        format!("wagon {} {at}{load} (load {}, speed {}, guards {})", w.id, load_of(w), w.speed, guards(world, content, fid, w))
    }).collect();
    if ws.is_empty() {
        if f.stockpile.get(WAGON_ITEM).is_some() {
            return None;
        }
        return Some(format!("Your people have no wagon: a tilt wagon (a carpenter's, at 20: a handcart under 6 linen) laid in the store at home goes on the roads at dawn, bringing your works' goods home and trading your surplus at other peoples' markets."));
    }
    // The Brotherhood's wagons bought 40 blue clay at others' markets while their own Rustwater Gully
    // held 120, theirs alone to dig and untouched 120 days, beyond the night's 6h roll of places;
    // four kilns waited on clay and Mikey offered 30c a piece (session 2192).
    let own = |k: &str| {
        let lands = world.places.iter().filter(|(_, p)| p.occupier.as_ref().or(p.owner.as_ref()).is_some_and(|o| o == fid));
        let at: Vec<(&str, f32)> = lands.filter_map(|(_, p)| Some((p.name.as_str(), p.resources.iter().filter(|r| r.def.item == k).map(|r| r.def.stock).sum::<f32>())).filter(|(_, n)| *n >= 1.0)).collect();
        let first = at.first().map(|(name, _)| *name);
        first.map_or(String::new(), |name| format!(" ({:.0} lie on your own land at {name}: send hands to gather it)", at.iter().map(|(_, n)| n).sum::<f32>()))
    };
    let trade = [(!sell.is_empty()).then(|| format!("sell {}", sell.iter().take(5).map(|(k, _)| content.item_name(k)).collect::<Vec<_>>().join(", "))), (!buy.is_empty()).then(|| format!("buy up to {}", buy.iter().take(5).map(|(k, n)| format!("{n} {}{}", content.item_name(k), own(k))).collect::<Vec<_>>().join(", ")))].into_iter().flatten().collect::<Vec<_>>().join("; ");
    let trade = if trade.is_empty() { String::new() } else { format!(" They {trade}.") };
    let pace = world.fleet_pace(fid);
    let sea = if pace > 1.0 { format!(" With the ship in your store they cross the sea lanes at {pace:.1} times the pace.") } else { String::new() };
    // No tilt wagon was made in 14 days while three peoples ran one wagon each (session 1456): say a second may be had.
    // It wanted a cart shed, which stood nowhere in the valley (session 1594): now any carpenter of 20 makes one.
    let most = wagons_max(world, content, fid);
    let more = if f.wagons.len() < most && !f.stockpile.contains_key(WAGON_ITEM) { format!(" A carpenter's tilt wagon (carpentry 20, anywhere: a handcart, 6 linen, 4 hoops, 2 plank) laid in the store at home puts one more on the roads, up to {most}.") } else { String::new() };
    Some(format!("Your people's wagons (the engine drives them): {}.{trade}{sea}{more}", ws.join("; ")))
}

/// The voice's levers on wagons and trade, from the mailbox: "trade" ("iron_ore=buy 40", "wood=sell 100",
/// "wood=off"), "route" ("1=mirelake,smugglers", "1=" for the engine's own), "wagon" ("1=capacity").
/// The levers of a realm, each written "what=how": the map's panel sends them by the mailbox, and a
/// council sets them by motion. Says what was set, as "have its works make more wheat".
pub const LEVERS: [&str; 11] = ["produce", "build", "trade", "route", "wagon", "spy", "war_aim", "war_plan", "expand", "seat", "court"];
/// Buildings the voice may wish raised at once.
pub const BUILD_WISHES: usize = 3;
pub fn lever(world: &mut World, content: &Content, fid: &str, kind: &str, text: &str, log: &mut Log) -> Result<String, String> {
    let (a, b) = text.split_once('=').ok_or("write it as what=how")?;
    let (a, b) = (a.trim(), b.trim().to_lowercase());
    world.factions.get(fid).ok_or("no such people")?;
    let said = match kind {
        "trade" => {
            let item = actions::find_item(content, a);
            if !content.items.contains_key(&item) {
                return Err(format!("no good called {a}"));
            }
            let (how, n) = b.split_once(' ').map_or((b.as_str(), 0), |(h, n)| (h, n.trim().parse::<i32>().unwrap_or(0)));
            let f = world.factions.get_mut(fid).unwrap();
            match how {
                "buy" if n > 0 => { f.trade.insert(item.clone(), n); format!("buy {} up to {n}", content.item_name(&item)) }
                "sell" => { f.trade.insert(item.clone(), -n.max(0)); format!("sell {} past {}", content.item_name(&item), n.max(0)) }
                "off" => { f.trade.remove(&item); format!("leave {} be", content.item_name(&item)) }
                _ => return Err("how is buy N, sell N or off".into()),
            }
        }
        "route" => {
            let id: u64 = a.parse().map_err(|_| "name the wagon by its number")?;
            let stops: Vec<String> = b.split(',').map(str::trim).filter(|s| !s.is_empty()).map(|s| actions::find_place(world, s)).collect();
            if let Some(bad) = stops.iter().find(|s| !world.places.contains_key(*s)) {
                return Err(format!("no place called {bad}"));
            }
            let w = world.factions.get_mut(fid).unwrap().wagons.iter_mut().find(|w| w.id == id).ok_or("no such wagon")?;
            w.route = stops.clone();
            w.next = 0;
            if stops.is_empty() { format!("let wagon {id} go its own way") } else { format!("send wagon {id} round {}", stops.iter().map(|s| world.place_name(s)).collect::<Vec<_>>().join(", ")) }
        }
        "wagon" => {
            let id: u64 = a.parse().map_err(|_| "name the wagon by its number")?;
            let (_, cost) = UPGRADES.iter().find(|(k, _)| *k == b).ok_or("upgrade capacity, speed or guards")?;
            let f = world.factions.get_mut(fid).unwrap();
            let need: Bag = cost.iter().map(|(k, n)| (k.to_string(), *n)).collect();
            if !bag_has(&f.stockpile, &need) {
                return Err(format!("the store at home lacks {}", content.bag_text(&need)));
            }
            let w = f.wagons.iter_mut().find(|w| w.id == id).ok_or("no such wagon")?;
            let lvl = match b.as_str() { "capacity" => &mut w.capacity, "speed" => &mut w.speed, _ => &mut w.guards };
            if *lvl >= UPGRADE_MAX {
                return Err(format!("wagon {id}'s {b} is at its most"));
            }
            *lvl += 1;
            for (k, n) in &need {
                bag_take(&mut f.stockpile, k, *n);
            }
            format!("give wagon {id} more {b} ({})", content.bag_text(&need))
        }
        // What its works make more or less of ("iron_ore=more", "wood=less", "wheat=normal"), or hold at a
        // count ("stone=hold", at what the store holds now, or "stone=hold 300"): the engine sets its
        // labourers to work by it.
        "produce" => {
            let item = actions::find_item(content, a);
            if !content.items.contains_key(&item) {
                return Err(format!("no good called {a}"));
            }
            let f = world.factions.get_mut(fid).unwrap();
            let held = f.stockpile.get(&item).copied().unwrap_or(0);
            let (want, hold) = match b.split_whitespace().collect::<Vec<_>>()[..] {
                ["more"] => (1, None),
                ["less"] => (-1, None),
                ["normal"] => (0, None),
                ["hold"] => (0, Some(held)),
                ["hold", n] => (0, Some(n.parse::<u32>().map_err(|_| format!("hold takes a count, not {n}"))?)),
                _ => return Err("how is more, hold (a count), less or normal".into()),
            };
            if want == 0 { f.produce.remove(&item); } else { f.produce.insert(item.clone(), want); }
            match hold { Some(n) => f.hold.insert(item.clone(), n), None => f.hold.remove(&item) };
            // Its hands are sorted again at once, the wanted first: a mark that waits for the store to fill
            // changed nothing one could see (the user, Nov 18 2026: the Brotherhood marked ten goods more,
            // and its eleven hands gathered salt and belladonna). Mending hands keep at it.
            let more: Vec<String> = f.produce.iter().filter(|(_, w)| **w > 0).map(|(k, _)| k.clone()).collect();
            for m in world.creatures.iter_mut().filter(|m| m.faction.as_deref() == Some(fid)) {
                if matches!(&m.order, Order::Gather { item: i, mend: false, .. } if !more.contains(i)) {
                    m.order = Order::Idle;
                }
            }
            match hold {
                Some(n) => format!("have its store hold about {n} {} and no more", content.item_name(&item)),
                None => format!("have its works make {b} {}", content.item_name(&item)),
            }
        }
        // What its builders should raise next ("watchtower=want", "=off"), or where ("watch_post@colliers_burn=want":
        // the user, Dec 2 2026, the player chooses what is built and where, not all at the capital): read by
        // its builders at night, and a wish with a place draws them there by day.
        "build" => {
            let (what, at) = a.split_once('@').map_or((a, None), |(k, p)| (k.trim(), Some(p.trim())));
            let key = actions::norm(what);
            let kind = content.buildings.iter().find(|(id, d)| actions::norm(id) == key || actions::norm(&d.name) == key).map(|(id, _)| id.clone()).ok_or(format!("no building called {what}"))?;
            let name = content.building_name(&kind);
            let at = match at {
                Some(p) => {
                    let key = actions::norm(p);
                    let pid = world.places.iter().find(|(id, x)| actions::norm(id) == key || actions::norm(&x.name) == key).map(|(id, _)| id.clone()).ok_or(format!("no place called {p}"))?;
                    if b == "want" && !actions::land_of(world, &pid, fid) {
                        return Err(format!("{} is not your people's land: a building is wished at home or on a place your people holds", world.place_name(&pid)));
                    }
                    Some(pid)
                }
                None => None,
            };
            let wish = at.as_ref().map_or(kind.clone(), |p| format!("{kind}@{p}"));
            let there = at.as_ref().map_or(String::new(), |p| format!(" at {}", world.place_name(p)));
            let f = world.factions.get_mut(fid).unwrap();
            f.build.retain(|k| *k != wish);
            match b.as_str() {
                "off" => format!("no longer wish a {name} raised{there}"),
                "want" => {
                    f.build.insert(0, wish);
                    f.build.truncate(BUILD_WISHES);
                    format!("have its builders raise a {name}{there}")
                }
                _ => return Err("how is want or off".into()),
            }
        }
        // Its spies among another ("vel=on", "=off", "=unrest", "=claim the old delving").
        "court" => crate::war::court(world, content, fid, text, log)?,
        "spy" => {
            crate::spy::lever(world, content, fid, text, log)?;
            let among = world.people_name(&actions::find_faction(world, a));
            match b.as_str() { "on" => format!("keep spies among {among}"), "off" => format!("call its spies home from {among}"), "unrest" => format!("have its spies stir unrest among {among}"), "slander" => format!("have its spies slander {among}"), b if b.starts_with("poach") => format!("have its spies among {among} {b}"), _ => format!("have its spies among {among} forge a {b}") }
        }
        // What it would have at a war's end ("pact=land", "=tribute", "=any").
        "war_aim" => {
            let foe = actions::find_faction(world, a);
            if !world.is_hostile(fid, &foe) {
                return Err(format!("your people are not at war with '{a}'"));
            }
            if !["land", "tribute", "any"].contains(&b.as_str()) {
                return Err("the aim is land, tribute or any".into());
            }
            crate::war::aim(world, fid, &foe, &b);
            format!("seek {} at the end of its war with {}", if b == "any" { "what it can get".to_string() } else { b.clone() }, world.people_name(&foe))
        }
        // How all its folk fight, set before a war or in one ("war=attack", "=defend", "=off").
        "war_plan" => {
            let plan = match b.as_str() { "attack" | "defend" => b.clone(), "off" | "none" => String::new(), _ => return Err("the plan is attack, defend or off".into()) };
            world.factions.get_mut(fid).unwrap().war_plan = plan.clone();
            match plan.as_str() {
                "attack" => "have all its folk at war fall by themselves on enemies they would beat wherever they are and burn their unguarded buildings".into(),
                "defend" => "have all its folk at war fall by themselves on enemies they would beat on its own land".into(),
                _ => "leave each of its folk to fight a war as they choose".into(),
            }
        }
        // The free place its land grows toward, a road at a time ("cairn_ridge=on", "=off").
        "expand" => {
            let pid = actions::find_place(world, a);
            let name = world.place_name(&pid);
            if b == "off" {
                world.factions.get_mut(fid).unwrap().expand = None;
                return Ok("let its land grow where its folk choose".into());
            }
            match world.places.get(&pid) {
                None => return Err(format!("no place called {a}")),
                Some(p) => if let Some(o) = p.owner.as_ref().or_else(|| world.factions.iter().find(|(_, f)| f.home == pid).map(|(k, _)| k)) {
                    return Err(format!("{name} is the land of {}: land held is won by war or treaty, not grown toward", world.people_name(o)));
                }
            }
            let was = world.factions.get_mut(fid).unwrap().expand.replace(pid.clone());
            match world.expand_step(fid) {
                Some((_, Some(next))) if next == pid => format!("grow its land to {name}, a road from its own: a watch post there takes it"),
                Some((_, Some(next))) => format!("grow its land toward {name}, a road at a time: next {}, by a watch post there", world.place_name(&next)),
                _ => {
                    world.factions.get_mut(fid).unwrap().expand = was;
                    return Err(format!("other peoples' land shuts every road from yours to {name}"));
                }
            }
        }
        // Where its seat moves ("isle=on", "=off"): its own land with a roof of its people's, SEAT_DAYS hence.
        "seat" => {
            if b == "off" {
                world.factions.get_mut(fid).unwrap().seat = None;
                return Ok("keep its seat where it is".into());
            }
            let pid = actions::find_place(world, a);
            if let Some(e) = seat_bar(world, content, fid, &pid) {
                return Err(e);
            }
            let due = world.tick + SEAT_DAYS * 24;
            world.factions.get_mut(fid).unwrap().seat = Some((pid.clone(), due));
            format!("move its seat to {} in {SEAT_DAYS} days (Day {}): its store, council and market go there, and its old home stays its land", world.place_name(&pid), crate::state::day_of(due))
        }
        _ => return Err("no such lever".into()),
    };
    Ok(said)
}

/// Days a people's seat takes to move once the lever is set.
pub const SEAT_DAYS: u64 = 3;

/// Why a people's seat cannot move to `pid`: it must be its own land, held by none other, with a
/// roof of its people's standing there.
pub fn seat_bar(world: &World, content: &Content, fid: &str, pid: &str) -> Option<String> {
    let Some(p) = world.places.get(pid) else { return Some(format!("no place called {pid}")) };
    if world.factions[fid].home == pid {
        return Some(format!("{} is already your people's seat", p.name));
    }
    // In exile a people founds its town anew at any free place with room (path-ladders §6b), as peoples began.
    if world.factions[fid].exiled && p.owner.is_none() && !world.factions.values().any(|f| f.home == pid) && world.free_plots(pid, content) > 0 {
        return None;
    }
    if p.owner.as_deref() != Some(fid) || p.occupier.as_ref().is_some_and(|o| o != fid) {
        return Some(format!("{} is not your people's land: a watch post there (or a war won) makes it so first", p.name));
    }
    // A hideout is a roof to the folk who keep no homes (Spice Isle had no plot left for a house beside
    // the Brotherhood's, session 1505).
    let roof = world.hideout(fid, pid) || p.buildings.iter().any(|b| b.faction.as_deref() == Some(fid) && b.condition > 0.0 && content.buildings.get(&b.kind).is_some_and(|d| d.housing > 0));
    (!roof).then(|| format!("no roof of your people's stands at {}: build a house (or, for those who keep one, a hideout) there first", p.name))
}

/// Each dawn, a people's seat whose day has come moves, if the place is still fit for it: the council
/// meets there and the store, market and wagons are there from now on. Its folk keep the way to the old
/// home, hidden or not. Returns what the valley hears.
pub fn reseat(world: &mut World, content: &Content, log: &mut Log) {
    // Exile ends when a roof of theirs stands at their new home.
    let roofed: Vec<String> = world.factions.iter().filter(|(fid, f)| f.exiled && world.places.get(&f.home).is_some_and(|p| p.buildings.iter().any(|b| b.faction.as_deref() == Some(fid.as_str()) && b.condition > 0.0 && content.buildings.get(&b.kind).is_some_and(|d| d.housing > 0)))).map(|(k, _)| k.clone()).collect();
    for fid in roofed {
        let f = world.factions.get_mut(&fid).unwrap();
        f.exiled = false;
        let (name, home) = (f.name.clone(), f.home.clone());
        log.push(world.tick, "council", Some(&home), &[], format!("{name}'s exile is over: a roof of theirs stands at {}, their town founded anew.", world.place_name(&home)));
    }
    let due: Vec<(String, String)> = world.factions.iter().filter_map(|(fid, f)| f.seat.clone().filter(|s| s.1 <= world.tick).map(|s| (fid.clone(), s.0))).collect();
    for (fid, to) in due {
        world.factions.get_mut(&fid).unwrap().seat = None;
        if let Some(e) = seat_bar(world, content, &fid, &to) {
            log.push_data(world.tick, "council", None, &[], format!("{}'s seat does not move to {}: {e}.", world.people_name(&fid), world.place_name(&to)), serde_json::json!({"news_for": fid}));
            continue;
        }
        let f = world.factions.get_mut(&fid).unwrap();
        // An exiled people's new town is sheltered anew where it settles.
        if f.exiled {
            f.shelter = world.tick + crate::state::SHELTER_DAYS * 24;
        }
        let from = std::mem::replace(&mut f.home, to.clone());
        let folk: Vec<String> = world.characters.values().filter(|c| c.alive && c.faction == fid).map(|c| c.id.clone()).collect();
        let old = world.places.get_mut(&from).unwrap();
        old.owner = Some(fid.clone());
        if old.hidden {
            old.known.extend(folk.iter().filter(|c| !old.known.contains(c)).cloned().collect::<Vec<_>>());
        }
        log.push(world.tick, "council", Some(&to), &[], format!("{} move their seat from {} to {}: their council meets there now, and their store and market are there.", world.people_name(&fid), world.place_name(&from), world.place_name(&to)));
    }
}
