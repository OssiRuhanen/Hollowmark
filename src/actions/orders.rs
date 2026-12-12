//! Store orders and their pay.

use super::*;

/// What a person may do about orders: order goods, fill one they carry the goods for, call one off.
pub(super) fn order_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    // Session 1539: told "ordering again replaces it", folk re-posted board orders at new prices 9 times
    // and were refused, as a board order stands its day (chat note 309.1): the label names until when.
    let mut held = false;
    let mine: Vec<String> = world.orders.iter().filter(|o| o.by == c.id && o.store.is_empty() && !o.ready).map(|o| {
        let name = content.item_name(&o.item);
        if !o.ready && world.tick < o.tick + 24 {
            held = true;
            let with = if o.maker.is_empty() && o.place == c.place { "on the board".to_string() } else if o.maker.is_empty() { format!("on the board at {}", world.place_name(&o.place)) } else { format!("of {}", world.characters.get(&o.maker).map_or_else(|| world.factions.get(&o.maker).map_or(o.maker.clone(), |f| f.name.clone()), |m| m.name.clone())) };
            // Sessions 1777-1796: 102 of 130 re-orders refused named the same count at a lower pay
            // (Bennet 20 and 30 for parchment standing at 149), the label never saying what it stood at.
            format!("{} {name} for {} coins in all, {with} till {}", o.count, o.pay, clock(o.tick + 24))
        } else { name }
    }).collect();
    if c.coins > 0 && mine.len() < 3 {
        // Session 228: Ansel picked this nine times "to wait for" his standing order of matched weights, and failed each time.
        let again = if held { "it stands till then unless a new pay is more in all" } else { "ordering again replaces it" };
        let standing = if mine.is_empty() { String::new() } else { format!(" (on order: {}; {again})", mine.join(", ")) };
        // Session 366: Lyra, 3 coins in purse, ordered 4 bread for 8 five times; Severine offered 89 with 4-10 three times.
        // Shown as "pay up to N coins", the purse was filled in as the pay: 15,952 for a ledger board,
        // 22,583 for 6 hoops (25 orders of 1,000 coins or more since tick 231500).
        out.push(Choice {
            // Shorter since lean_day won (session 2484): "from a maker, or on the board here with no maker", "held until delivered".
            label: format!("order goods (pay 0 asks the going price, of your {} coins){standing}", c.coins),
            template: json!({"verb":"order","item":"","count":1,"pay":0,"maker":""}),
            args: "item, count, pay, maker (optional)",
        });
    }
    // Session 1754: the League (10,515) and the Brotherhood (8,785) sat on coin while their folk, purses
    // empty, aimed at "regular paid deliveries" of stone they could not pay for; the Pact and the
    // Library counted upkeep. At home, one may spend a share of the treasury on what the store lacks.
    // Session 1904: no store order was posted, the Library's treasury at 0 and the Pact's at 406, while
    // Ilyra (6,930) and Will (5,832) sat on fat purses and Archeon, Jack and Cain ordered clay to their
    // packs. Below 500 in the treasury, a patron of 100 coins or more pays from their own purse.
    let treasury = store_cap(world, &c.faction);
    let cap = if treasury > 0 { treasury } else if c.coins >= 100 { c.coins } else { 0 };
    let theirs = world.orders.iter().filter(|o| o.store == c.faction).count();
    let at_home = theirs < STORE_ORDERS && world.factions.get(&c.faction).is_some_and(|f| f.home == c.place) && !world.orders.iter().any(|o| o.by == c.id && !o.store.is_empty() && world.tick < o.tick + 24);
    // Past the treasury, the store pays in its spare goods (named, dearest first).
    let spare = if at_home { crate::economy::keep_goods(world, content, &c.faction, &c.place, KIND_PAY, Some("")).0 } else { Bag::new() };
    if at_home && (cap > 0 || !spare.is_empty()) {
        let f = &world.factions[&c.faction];
        let mut lack: Vec<(u32, String)> = crate::economy::wants(world, &c.faction).into_iter().filter_map(|(k, n)| Some((n.checked_sub(f.stockpile.get(&k).copied().unwrap_or(0)).filter(|n| *n > 0)?, k))).collect();
        // Live 1914-1921, the big in-kind orders were for one codex that only one rival held one of, and
        // were called off unfilled: goods no other store holds more than 2 of go last, marked.
        let rare = |k: &str| !world.factions.iter().any(|(id, o)| *id != c.faction && o.stockpile.get(k).is_some_and(|n| *n > 2));
        lack.sort_by_key(|(n, k)| (rare(k), std::cmp::Reverse(*n)));
        // Each with what an order of it (50 at most) is worth at the going price, the pay a pay under a third of it becomes.
        // Session 1940: Aki and Raivo ordered 6 bread at the "≈24c" shown 8 times while their own order for it
        // stood unfilled at that pay: a lack already on order names the order and its pay instead.
        let lack = if lack.is_empty() { String::new() } else { format!("; it lacks {}", lack.iter().take(3).map(|(n, k)| {
            if let Some(o) = world.orders.iter().find(|o| o.store == c.faction && o.item == *k && !o.ready) {
                return format!("{n} {} (on order #{} at {}c, unfilled: only a higher pay replaces it)", content.item_name(k), o.id, o.pay);
            }
            let m = (*n).min(50);
            let tag = if rare(k) { ", rare: few can fill" } else { "" };
            format!("{n} {} ({m} ≈{}c{tag})", content.item_name(k), (going_price(world, content, k) * m).max(m))
        }).collect::<Vec<_>>().join(", ")) };
        let mut kinds: Vec<(&String, &u32)> = spare.iter().collect();
        kinds.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
        let kinds: Vec<String> = kinds.iter().take(3).map(|(k, _)| content.item_name(k)).collect();
        let whose = if treasury > 0 { "its treasury" } else { "your purse" };
        let pays = match (cap, kinds.is_empty()) {
            (0, _) => format!("its spare goods pay ({}…), up to {KIND_PAY} worth", kinds.join(", ")),
            (_, true) => format!("{whose} pays up to {cap}"),
            _ => format!("{whose} pays up to {cap}, its spare goods ({}…) up to {KIND_PAY} worth more", kinds.join(", ")),
        };
        out.push(Choice {
            label: format!("order goods for your people's store ({pays}; board here, or a maker of another people; one open each){lack}"),
            template: json!({"verb":"order","item":"","count":1,"pay":0,"maker":"","store":true}),
            args: "item, count, pay, maker (optional)",
        });
    }
    // Another people's store orders, filled from one's own store at home by runner, the best-paying two.
    let mut fills: Vec<&WorkOrder> = world.orders.iter().filter(|o| home_fill(world, c, o) && people_order_store(world, c, o) >= o.count).collect();
    fills.sort_by_key(|o| std::cmp::Reverse(o.pay + o.worth));
    for o in fills.into_iter().take(2) {
        let hours = world.route(&c.place, &o.place, &c.id).map_or(24, |r| r.0);
        let split = match (o.pay, o.goods.is_empty()) {
            (_, true) => "a quarter of the pay to your purse, the rest to your treasury",
            (0, false) => "the goods to your store",
            _ => "the goods to your store, a quarter of the coins to your purse, the rest to your treasury",
        };
        out.push(Choice {
            label: format!("fill order #{}: {} wants {} {}, pays {} (send from your store; a runner, {hours}h; {split})", o.id, people_name(world, &o.store), o.count, content.item_name(&o.item), order_pay(content, o)),
            template: json!({"verb":"deliver","order":o.id}),
            args: "",
        });
    }
    for o in world.orders.iter().filter(|o| !o.ready && o.by != c.id && o.store != c.faction && (o.maker.is_empty() || o.maker == c.id || o.maker == c.faction) && !home_fill(world, c, o)) {
        let Some(b) = world.characters.get(&o.by).filter(|b| b.alive || !o.store.is_empty()) else { continue };
        let b = &if o.store.is_empty() { b.clone() } else { Character { name: format!("the store of {}", people_name(world, &o.store)), place: o.place.clone(), activity: None, ..b.clone() } };
        let by_hand = b.place == c.place && !travelling(b);
        // Mara ordered 6-8 scraped parchment of the League 8 times in sessions 1733-1736 while its store at
        // Isola held 65, and Vittoria and Stellari planned to fill it: the option asked them to carry it.
        let carried = c.inventory.get(&o.item).copied().unwrap_or(0);
        let have = carried + people_order_store(world, c, o);
        let sent = !by_hand && o.place != c.place && of_us(c, o) && world.factions.get(&c.faction).is_some_and(|f| f.home == c.place);
        if (by_hand || o.place == c.place || sent) && have >= o.count {
            let runner = if sent { format!(" (a runner takes it to {})", world.place_name(&o.place)) } else { String::new() };
            let (from, take) = if carried >= o.count { ("", "take the") } else { (" from your people's store", "you a quarter and your treasury the rest of the") };
            out.push(Choice {
                label: format!("deliver order #{}: {} {}{from} to {}{runner}, and {take} {} held for it", o.id, o.count, content.item_name(&o.item), b.name, order_pay(content, o)),
                template: json!({"verb":"deliver","order":o.id}),
                args: "",
            });
        } else if by_hand && have > 0 {
            out.push(Choice {
                label: format!("deliver order #{} in part: your {have} of the {} {} to {}, for that share of its {}", o.id, o.count, content.item_name(&o.item), b.name, order_pay(content, o)),
                template: json!({"verb":"deliver","order":o.id}),
                args: "",
            });
        }
    }
    let open: Vec<u64> = world.orders.iter().filter(|o| o.by == c.id && !o.ready && (o.store.is_empty() || world.tick >= o.tick + 24)).map(|o| o.id).collect();
    if !open.is_empty() {
        // A lone order is the option's own: Bennet and Adanneon sent {} for "#86513" and were told of "order #0" (session 1644).
        let one = if open.len() == 1 { open[0] } else { 0 };
        out.push(Choice {
            label: format!("call off an order of yours ({}); its pay comes back", open.iter().map(|id| format!("#{id}")).collect::<Vec<_>>().join(", ")),
            template: json!({"verb":"unorder","order":one}),
            args: "order (#id)",
        });
    }
}

/// Store orders a people may hold open at once.
pub(super) const STORE_ORDERS: usize = 5;
/// The most a store order pays in its people's spare goods, past what the treasury pays.
pub(super) const KIND_PAY: u32 = 300;

/// What an order pays: its coins, its goods in kind (with their worth), or both.
pub fn order_pay(content: &Content, o: &WorkOrder) -> String {
    match (o.pay, o.goods.is_empty()) {
        (p, true) => format!("{p} coins"),
        (0, false) => format!("{} (≈{}c)", content.bag_text(&o.goods), o.worth),
        (p, false) => format!("{p} coins and {} (≈{}c)", content.bag_text(&o.goods), o.worth + p),
    }
}

/// Goods in kind a store order pays for `part` of its count.
pub(super) fn kind_share(o: &WorkOrder, part: u32) -> Bag {
    o.goods.iter().map(|(k, n)| (k.clone(), if part >= o.count { *n } else { n * part / o.count })).filter(|(_, n)| *n > 0).collect()
}

/// The most one store order may take from a people's treasury: a fiftieth of it, from 500 coins up.
pub fn store_cap(world: &World, fid: &str) -> u32 {
    world.factions.get(fid).map_or(0, |f| if f.treasury >= 500 { f.treasury / 50 } else { 0 })
}

/// Why an item can be had by no order: only made by recipes past every people's path rank, and
/// none held. Archeon ordered a night mantle 7 times (up to 500 coins, of the board, Beard and
/// Cain) while no people stood past shadow rank 2 of its 15, three such orders left standing (session 1792).
pub(super) fn unmakeable(world: &World, content: &Content, item: &str) -> Option<String> {
    let mut need = None;
    for r in content.recipes.values().filter(|r| r.outputs.contains_key(item)) {
        let path = content.path_of(&r.skill).filter(|_| r.path_rank > 0)?;
        let top = world.factions.keys().map(|f| world.path_rank(content, f, path)).max().unwrap_or(0);
        if top >= r.path_rank {
            return None;
        }
        need = Some(format!("it opens at a people's {} path rank {} and the highest stands at {top}", content.paths[path].name, r.path_rank));
    }
    let held = world.characters.values().any(|o| o.alive && o.inventory.contains_key(item)) || world.factions.values().any(|f| f.stockpile.contains_key(item));
    need.filter(|_| !held).map(|n| format!("nobody in the valley can make or sell {} yet ({n}): an order for it would only hold your coins; ask for something else", content.item_name(item)))
}

/// An order for one's people's store at home, paid from its treasury: posted on the board there or of a
/// maker or people of another, its goods go into the stockpile and its pay back to the treasury if unfilled.
#[allow(clippy::too_many_arguments)]
pub(super) fn store_order(world: &mut World, content: &Content, cid: &str, action: Action, why: &str, item: String, count: u32, pay: u32, going: bool, maker: String, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let (tick, here, fid) = (world.tick, c.place.clone(), c.faction.clone());
    let Some(f) = world.factions.get(&fid).filter(|f| f.home == here) else {
        return Err("an order for your people's store is placed at its home".into());
    };
    // Below 500 coins in the treasury, the poster pays from their own purse, as a patron.
    let patron = store_cap(world, &fid) == 0;
    // Under 100 coins, the store's spare goods pay it all, as the option says.
    let cap = if !patron { store_cap(world, &fid) } else if c.coins >= 100 { c.coins } else { 0 };
    let treasury = f.treasury;
    // Read "a maker or people of another" as any maker, Handyman Pete, Nick and Roadman ordered healing
    // salve of their own Ted, Mikey and Beard; this was the top failure three sessions running (1801-1804).
    // Refused so, store orders naming one's own people or kin failed some 110 times since session 2190
    // (Beard's 32 iron hoops "of" the Pact, session 2272): as a place named, it goes on the board here,
    // where only another people fills it, and the kin named hear the store wants it of them, unpaid.
    let kin = world.characters.get(&maker).filter(|m| m.faction == fid && m.alive).map(|m| m.id.clone());
    let maker = if kin.is_some() || maker == fid { String::new() } else { maker };
    let open: Vec<&WorkOrder> = world.orders.iter().filter(|o| o.store == fid).collect();
    if let Some(o) = open.iter().find(|o| o.by == cid && tick < o.tick + 24) {
        return Err(format!("your store order #{} for {} {} stands till {}: one each, and an order takes a day to find its maker; do other work", o.id, o.count, content.item_name(&o.item), clock(o.tick + 24)));
    }
    let old = open.iter().find(|o| o.by == cid && !o.ready).map(|o| (*o).clone());
    if let Some(o) = old.as_ref().filter(|o| o.item == item && pay <= o.pay) {
        return Err(format!("your store order #{} for {} {} at {} coins stands; raise its pay or order something else", o.id, o.count, content.item_name(&o.item), o.pay));
    }
    if old.is_none() && open.len() >= STORE_ORDERS {
        return Err(format!("your people have {STORE_ORDERS} store orders open ({}); wait for one to be filled", open.iter().map(|o| format!("#{} {} {}", o.id, o.count, content.item_name(&o.item))).collect::<Vec<_>>().join(", ")));
    }
    // A pay left at 0 is the going price, for as many as the cap buys; a pay named past the cap is the cap.
    // Past the treasury's cap (all of it under 500 coins) the store pays in its spare goods, up to KIND_PAY
    // worth: in sessions 1878-1880 no store order was posted, four treasuries under 500, while the League
    // kept 276 plank and the Brotherhood 300 star iron and both lacked stone.
    let most = cap + KIND_PAY;
    let unit = (pay / count).max(1);
    let (count, pay) = if going { let n = count.min(most / unit).max(1); (n, (unit * n).min(most)) } else { (count, pay.min(most)) };
    let coins = pay.min(cap);
    let (goods, worth) = if pay > coins { crate::economy::keep_goods(world, content, &fid, &here, pay - coins, Some(&item)) } else { (Bag::new(), 0) };
    if coins == 0 && goods.is_empty() {
        return Err(format!("your people's treasury holds {treasury} (it pays for store orders from 500 coins), your purse under 100, and its store has no spare goods to pay in kind (raw goods past 40 of each that no work needs): one with coins may order for the store from their own purse"));
    }
    let me = c.name.clone();
    if let Some(o) = old {
        world.orders.retain(|x| x.id != o.id);
        let back = refund_store_order(world, &o);
        log.push_data(tick, "store_order", Some(&here), &[cid], format!("{me} calls off store order #{} for {} {}; its pay of {} goes back to {back}.", o.id, o.count, content.item_name(&o.item), order_pay(content, &o)), json!({"news_for": fid, "back": o.pay}));
    }
    let patron = patron && coins > 0;
    if patron {
        world.characters.get_mut(cid).unwrap().coins -= coins;
    }
    let f = world.factions.get_mut(&fid).unwrap();
    if !patron {
        f.treasury -= coins;
    }
    for (k, n) in &goods {
        bag_take(&mut f.stockpile, k, *n);
    }
    let id = world.new_id();
    let o = WorkOrder { id, by: cid.into(), maker: maker.clone(), place: here.clone(), item: item.clone(), count, pay: coins, tick, ready: false, due: 0, store: fid.clone(), patron, goods, worth };
    let from = match (o.goods.is_empty(), coins, patron) {
        (true, _, true) => "their own purse",
        (true, _, false) => "the treasury",
        (false, 0, _) => "the store's spare goods",
        (false, _, true) => "their own purse and the store's spare goods",
        (false, _, false) => "the treasury and the store's spare goods",
    };
    let paid = format!("{} from {from}", order_pay(content, &o));
    let kind = json!(o.goods);
    world.orders.push(o);
    let rare = !world.factions.iter().any(|(id, o)| *id != fid && o.stockpile.get(&item).is_some_and(|n| *n > 2));
    let what = format!("{count} {}{}", content.item_name(&item), if rare { " (rare: few can fill)" } else { "" });
    let whose = people_name(world, &fid).to_string();
    let from = if maker.is_empty() { format!("on the board at {}", world.place_name(&here)) } else { format!("of {}", world.characters.get(&maker).map_or_else(|| people_name(world, &maker).to_string(), |m| m.name.clone())) };
    let actors: &[&str] = if world.characters.contains_key(&maker) { &[cid, &maker] } else { &[cid] };
    log.push_data(tick, "store_order", Some(&here), actors, format!("{me} orders {what} for the store of {whose} {from} (#{id}), {paid} held for whoever brings them."), json!({"news_for": fid, "coins": coins, "patron": patron, "worth": worth, "kind": kind}));
    if let Some(k) = kin {
        let ask = format!("{:02}:00 {me} asks you for {what} for your people's store: deposit what you make of it there, unpaid (#{id} is on the board for strangers).", hour_of(tick));
        world.characters.get_mut(&k).unwrap().mind.today.push_back(ask);
    }
    start(world, cid, action, "placing an order".into(), 1, why, Bag::new());
    Ok(())
}

/// A store order's held pay back where it came from: its patron's purse (the treasury if they are
/// gone), or the treasury. Returns whose, for the line.
pub(super) fn refund_store_order(world: &mut World, o: &WorkOrder) -> String {
    let purse = world.characters.get_mut(&o.by).filter(|b| o.patron && b.alive).map(|b| {
        b.coins += o.pay;
        format!("{}'s purse", b.name)
    });
    let Some(f) = world.factions.get_mut(&o.store) else { return purse.unwrap_or_default() };
    if purse.is_none() {
        f.treasury += o.pay;
    }
    // Pay in kind goes back to the stockpile it was set aside from.
    o.goods.iter().for_each(|(k, n)| bag_add(&mut f.stockpile, k, *n));
    match (purse, o.goods.is_empty()) {
        (Some(p), true) => p,
        (Some(p), false) => format!("{p} and the store of {}", f.name),
        (None, true) => format!("the treasury of {}", f.name),
        (None, false) => format!("the store of {}", f.name),
    }
}

/// What one's people's store at home holds toward an order made of that people, or toward another
/// people's store order: it is filled from there too.
pub(super) fn people_order_store(world: &World, c: &Character, o: &WorkOrder) -> u32 {
    if !of_us(c, o) && !home_fill(world, c, o) {
        return 0;
    }
    world.factions.get(&c.faction).filter(|f| f.home == c.place).and_then(|f| f.stockpile.get(&o.item)).copied().unwrap_or(0)
}

/// An order made of one's people or of oneself: at home it is filled from the store and sent by runner.
/// Session 2520: Alban ordered 2 iron-bound coffers of Beard twice; Beard stood at Bloodbriar with 4 in
/// the Pact's store and was offered no way to send them, as only an order of the Pact went by runner.
pub(super) fn of_us(c: &Character, o: &WorkOrder) -> bool {
    o.maker == c.faction || o.maker == c.id
}

/// A store order of a people at peace with one's own, which one may fill from one's people's store at
/// home by runner: in trial 1121-0702 the League's stone orders stood on Isola's board unfilled for three
/// sessions while the Brotherhood kept 184 stone at home, as only a carrier at Isola could fill them.
pub fn home_fill(world: &World, c: &Character, o: &WorkOrder) -> bool {
    !o.store.is_empty() && o.store != c.faction && !o.ready && o.place != c.place
        && (o.maker.is_empty() || o.maker == c.id || o.maker == c.faction)
        && !world.is_hostile(&o.store, &c.faction)
        && world.factions.get(&c.faction).is_some_and(|f| f.home == c.place)
}

/// Goods left for someone wait where they ordered them; an order nobody fills in a week is
/// called off and its pay returned.
pub fn settle_orders(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    let mut done = vec![];
    // A store order is its people's, whoever posted it: sent goods reach the stockpile, a week unfilled its pay the treasury.
    let mut stored = vec![];
    for o in world.orders.iter().filter(|o| !o.store.is_empty() && (o.ready && tick >= o.due || !o.ready && tick >= o.tick + 7 * 24)) {
        stored.push(o.clone());
    }
    for o in stored {
        world.orders.retain(|x| x.id != o.id);
        let what = format!("{} {}", o.count, content.item_name(&o.item));
        let Some(f) = world.factions.get_mut(&o.store) else { continue };
        if o.ready {
            bag_add(&mut f.stockpile, &o.item, o.count);
            log.push_data(tick, "store_deliver", Some(&o.place), &[&o.by], format!("The runner brings {what} into the store of {} (order #{}).", f.name, o.id), json!({"news_for": o.store}));
        } else {
            let back = refund_store_order(world, &o);
            log.push_data(tick, "store_order", Some(&o.place), &[&o.by], format!("Nobody filled store order #{} for {what} in a week; its pay of {} goes back to {back}.", o.id, order_pay(content, &o)), json!({"news_for": o.store, "back": o.pay}));
        }
    }
    for o in world.orders.iter().filter(|o| o.store.is_empty()) {
        let Some(b) = world.characters.get(&o.by).filter(|b| b.alive) else {
            done.push((o.id, None));
            continue;
        };
        if o.ready && tick >= o.due && b.place == o.place && !travelling(b) {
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
